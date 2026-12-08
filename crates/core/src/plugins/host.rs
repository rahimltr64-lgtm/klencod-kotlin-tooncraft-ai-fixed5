//! A plugin running (`docs/plugins.md`): its WebAssembly module, built against `craft@1` (or its
//! older names, `tooncraft@1` and `procraft@1`), run by the shared plugin host's engines, on a
//! thread of its own with a queue of messages. Everything that reaches it is a message (a command
//! it registered being run, an event, a touch on its panel, a filter applied, a timer, an answer
//! from the network), taken one at a time, so no plugin ever holds up the interface, the pen or
//! another plugin. Whatever it changes in the project while one message runs is one step undo takes
//! back.
//!
//! A plugin has full trust: it may call the whole API (`api.rs`). Its limits only catch mistakes: a
//! message runs for at most [`MOST_MESSAGE_TIME`] of the interpreter's steps, its memory is capped
//! at [`MOST_MEMORY`]. One that traps or runs over is switched off and says why.
//!
//! The module exports `memory`, `craft_alloc(len: i32) -> i32` (where the app may write `len`
//! bytes), `craft_start() -> i32` (once, as it's turned on: 0 for started) and
//! `craft_message(at: i32, len: i32) -> i32` (a message, JSON text), and may export `craft_stop()`
//! (or the same under its interface's older prefix). It imports only the interface's functions
//! (`craft_plugin_host::abi::IMPORTS_1`).

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use craft_plugin_host::abi::Names;
use craft_plugin_host::app::{PluginRef, Step};
use craft_plugin_host::runtime::{
    self, Caller, Engine, ErrorKind, Extern, Linker, Memory, Module, Store, StoreLimitsBuilder, TypedFunc, WasmParams,
    WasmResults,
};
use serde_json::{Value, json};

use super::caps::{AppSide, Area};
use super::{PluginAction, PluginLook, PluginSetting, Plugins};
use crate::keys::KeyCombo;

const MEMORY: &str = craft_plugin_host::abi::MEMORY;

/// The most memory a plugin may have.
pub(crate) const MOST_MEMORY: usize = 512 << 20;
const MOST_TABLE: usize = 100_000;
/// What starting may spend, and a message: the interpreter's steps, in slices, for at most so long.
pub(crate) const START_FUEL: u64 = 4_000_000_000;
pub(crate) const MESSAGE_FUEL: u64 = 4_000_000_000;
pub(crate) const MOST_MESSAGE_TIME: Duration = Duration::from_secs(20);

/// What a piece of work for a plugin may spend: the interpreter's steps and the time. A message
/// (a command, an event, a timer) has [`Budget::MESSAGE`]; work of another kind (a job in the
/// background) comes with a budget of its own, through the same queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Budget {
    pub(crate) fuel: u64,
    pub(crate) time: Duration,
}

impl Budget {
    pub(crate) const MESSAGE: Budget = Budget { fuel: MESSAGE_FUEL, time: MOST_MESSAGE_TIME };
}

/// A piece of work waiting for a plugin: what it is told, and what it may spend on it.
#[derive(Clone, Debug)]
pub(crate) struct Work {
    pub(crate) text: String,
    pub(crate) budget: Budget,
}
const STOP_FUEL: u64 = 20_000_000;
pub(crate) const FUEL_SLICE: u64 = 100_000_000;
/// The most bytes of a method's name, its arguments and a reply.
const MOST_METHOD: usize = 128;
const MOST_ARGS: usize = 64 << 20;
pub(crate) const MOST_REPLY: usize = 64 << 20;
/// The most messages waiting: past it, the oldest event goes (commands and answers never do).
pub(crate) const MOST_WAITING: usize = 1024;
/// The most pixels one read or write moves.
const MOST_PIXELS: u64 = 4096 * 4096;

/// Why a plugin stopped, or never ran. Each stays on its card, in plain words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stop {
    TooSlow,
    Crashed,
    Memory,
    Nonsense,
    Damaged,
    /// What it was doing was no longer wanted (it was turned off): nothing wrong with it.
    Cancelled,
}

impl Stop {
    pub(crate) fn text(self) -> &'static str {
        match self {
            Stop::TooSlow => "Switched off: it took too long.",
            Stop::Crashed => "Switched off: it crashed.",
            Stop::Memory => "Switched off: it asked for too much memory.",
            Stop::Nonsense => "Switched off: it gave an answer that makes no sense.",
            Stop::Damaged => "Can't run: its files don't hold up.",
            Stop::Cancelled => "Stopped: it was turned off.",
        }
    }
}

/// The names `bytes` uses as a plugin's module (the interface it imports, the prefix its exports
/// carry), if it can be one: valid, importing only the interface's functions with their types, and
/// exporting what it must. Nothing in it runs.
pub(crate) fn can_load(bytes: &[u8]) -> Option<Names> {
    catch_unwind(AssertUnwindSafe(|| craft_plugin_host::abi::can_load(bytes))).ok().flatten()
}

/// `run`, a panic in the interpreter or in our code counting as a crash of the plugin.
fn guarded<T>(run: impl FnOnce() -> Result<T, Stop>) -> Result<T, Stop> {
    catch_unwind(AssertUnwindSafe(run)).unwrap_or(Err(Stop::Crashed))
}

fn engine() -> Engine {
    craft_plugin_host::abi::engine()
}

fn stop_of(error: &runtime::Error) -> Stop {
    match error.kind() {
        ErrorKind::OutOfFuel | ErrorKind::OutOfTime => Stop::TooSlow,
        ErrorKind::Cancelled => Stop::Cancelled,
        // its imports checked before, all that can keep one from starting is the caps
        ErrorKind::Memory | ErrorKind::Instantiation => Stop::Memory,
        _ => Stop::Crashed,
    }
}

/// What a plugin can be told of as it happens, if it subscribed (`events.subscribe`): the events
/// every app shares, each a bit.
pub(crate) use craft_plugin_host::events::Event as PluginEvent;

/// A command a plugin added (`commands.register`): run by name, `<plugin id>:<name>`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OwnCommand {
    pub name: String,
    pub label: String,
    pub group: String,
}

/// A row a plugin put somewhere (`ui.menu_item`): `key` is `<plugin id>.<id>`, and tapping it runs
/// `command`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MenuItem {
    pub action: PluginAction,
    pub command: String,
}

/// The panel a plugin shows (`ui.show_panel`): its id, the key of each row (if it gave one) and the
/// panel as the apps draw it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ShownPanel {
    pub id: String,
    pub keys: Vec<Option<String>>,
    pub shows: super::PluginPanel,
    /// A filter's panel: which filter, and the layers it goes over.
    pub filter: Option<String>,
}

/// A filter a plugin offers (`filters.register`): `key` is `<plugin id>.<id>`; its settings, shown
/// on its panel as it is applied.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Filter {
    pub id: String,
    pub key: String,
    pub label: String,
    pub settings: Vec<PluginSetting>,
}

/// A brush engine a plugin is (`brushes.engine`): the endings of the brush files it reads.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BrushEngine {
    pub id: String,
    pub label: String,
    pub accepts: Vec<String>,
}

/// Keys a plugin bound to a command (`keys.bind`), used only where the app's own keys have none.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct KeyBinding {
    pub keys: KeyCombo,
    pub command: String,
}

/// What a plugin has put in the app: read by the interface's thread, written by the plugin's.
#[derive(Debug, Default)]
pub(crate) struct Registry {
    pub commands: Vec<OwnCommand>,
    pub menu_items: Vec<MenuItem>,
    /// Its settings (`ui.settings`), shown on its card: their keys are `<plugin id>.<key>`.
    pub settings: Vec<PluginSetting>,
    pub panel: Option<ShownPanel>,
    pub filters: Vec<Filter>,
    pub engines: Vec<BrushEngine>,
    pub keys: Vec<KeyBinding>,
    pub look: PluginLook,
    /// The values of the app's own features it holds (`app.hold`), by key.
    pub holds: Vec<(String, i64)>,
}

/// A timer a plugin set: when it is due, and how often after (none: once).
#[derive(Clone, Copy, Debug)]
struct Timer {
    id: u64,
    due: Instant,
    every: Option<Duration>,
}

#[derive(Default)]
struct Queue {
    /// Each message's text, and the event it is if only the latest of it matters.
    waiting: VecDeque<(Option<PluginEvent>, String)>,
    timers: Vec<Timer>,
    /// A message taken from the queue is being handled (set as it is taken, under the same lock,
    /// so a message is never neither waiting nor at work).
    busy: bool,
}

/// What a running plugin and the app share: who it is, what it has put in the app, its queue.
pub(crate) struct HostShared {
    pub id: String,
    /// What it is called (its manifest's `name`).
    pub name: String,
    pub version: String,
    /// The plugin folder it is kept in.
    pub store: Option<PathBuf>,
    pub plugins: Weak<Plugins>,
    /// The app's capabilities it reaches the project and the app's commands through.
    pub(crate) app: AppSide,
    registry: Mutex<Registry>,
    /// The events it subscribed to, as bits.
    events: AtomicU64,
    queue: Mutex<Queue>,
    ready: Condvar,
    /// Asked to stop: its thread ends after the message it is on, which is cut short.
    stopping: AtomicBool,
    /// Its thread has ended: nothing of it runs any more (what it wrote is all written).
    ended: AtomicBool,
    /// Its start is done: what it does as it starts (its subscriptions, say) is all done.
    started: AtomicBool,
    /// It changed something the interface reads, since the interface was last woken.
    dirty: AtomicBool,
    /// Numbers for its timers and requests.
    next: AtomicU64,
    /// What it stores (`storage.*`) and its settings' values, as kept in `storage.json`.
    pub(crate) kept: Mutex<super::api::Kept>,
    /// Messages it has been handed, and the interpreter's steps they took (for the log and tests).
    pub(crate) handled: AtomicU64,
    pub(crate) fuel_used: AtomicU64,
}

impl std::fmt::Debug for HostShared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostShared").field("id", &self.id).finish_non_exhaustive()
    }
}

pub(crate) fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl HostShared {
    pub(crate) fn new(
        id: String,
        name: String,
        version: String,
        store: Option<PathBuf>,
        plugins: Weak<Plugins>,
        app: AppSide,
    ) -> Arc<HostShared> {
        let kept = super::api::Kept::read(store.as_deref(), &id);
        Arc::new(HostShared {
            id,
            name,
            version,
            store,
            plugins,
            app,
            registry: Mutex::new(Registry::default()),
            events: AtomicU64::new(0),
            queue: Mutex::new(Queue::default()),
            ready: Condvar::new(),
            stopping: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            started: AtomicBool::new(false),
            dirty: AtomicBool::new(false),
            next: AtomicU64::new(1),
            kept: Mutex::new(kept),
            handled: AtomicU64::new(0),
            fuel_used: AtomicU64::new(0),
        })
    }

    pub(crate) fn registry(&self) -> MutexGuard<'_, Registry> {
        locked(&self.registry)
    }

    /// A number of its own, for a timer or a request.
    pub(crate) fn number(&self) -> u64 {
        self.next.fetch_add(1, Ordering::Relaxed)
    }

    pub(crate) fn mark_dirty(&self) {
        self.dirty.store(true, Ordering::Relaxed);
    }

    pub(crate) fn events(&self) -> u64 {
        self.events.load(Ordering::Relaxed)
    }

    pub(crate) fn set_events(&self, bits: u64) {
        self.events.store(bits, Ordering::Relaxed);
    }

    pub(crate) fn stopping(&self) -> bool {
        self.stopping.load(Ordering::Relaxed)
    }

    /// Whether its thread has ended (after it was asked to stop, or stopped by itself): what it
    /// was writing is written.
    pub(crate) fn has_ended(&self) -> bool {
        self.ended.load(Ordering::Acquire)
    }

    /// Whether its start is done (its code made ready, what it does as it starts done).
    #[cfg(test)]
    pub(crate) fn has_started(&self) -> bool {
        self.started.load(Ordering::Acquire)
    }

    /// Asks it to stop: it ends after the message it is on, which is cut short.
    pub(crate) fn stop(&self) {
        self.stopping.store(true, Ordering::Relaxed);
        let _queue = locked(&self.queue);
        self.ready.notify_all();
    }

    /// `message` for it to take in turn. Past [`MOST_WAITING`] waiting, the oldest event goes.
    pub(crate) fn post(&self, message: Value) {
        self.post_as(None, message);
    }

    fn post_as(&self, event: Option<PluginEvent>, message: Value) {
        if self.stopping() {
            return;
        }
        let text = message.to_string();
        let mut queue = locked(&self.queue);
        // only the latest of some matters
        if let Some(event) = event.filter(|e| e.coalesces())
            && let Some(waiting) = queue.waiting.iter_mut().find(|(e, _)| *e == Some(event))
        {
            waiting.1 = text;
            return;
        }
        if queue.waiting.len() >= MOST_WAITING {
            match queue.waiting.iter().position(|(e, _)| e.is_some()) {
                Some(oldest) => {
                    queue.waiting.remove(oldest);
                }
                None if event.is_some() => return,
                None => {}
            }
        }
        queue.waiting.push_back((event, text));
        self.ready.notify_all();
    }

    /// `event` happened, with `fields`: told if it subscribed.
    pub(crate) fn post_event(&self, event: PluginEvent, fields: &Value) {
        if self.events() & event.bit() == 0 {
            return;
        }
        let mut message = json!({ "type": "event", "event": event.name() });
        if let (Some(message), Some(fields)) = (message.as_object_mut(), fields.as_object()) {
            for (k, v) in fields {
                message.insert(k.clone(), v.clone());
            }
        }
        self.post_as(Some(event), message);
    }

    /// How many messages wait.
    #[cfg(test)]
    pub(crate) fn waiting(&self) -> usize {
        locked(&self.queue).waiting.len()
    }

    /// A timer, due in `after` and then every `every` (none: once): its number.
    pub(crate) fn set_timer(&self, after: Duration, every: Option<Duration>) -> u64 {
        let id = self.number();
        let mut queue = locked(&self.queue);
        queue.timers.push(Timer { id, due: Instant::now() + after, every });
        self.ready.notify_all();
        id
    }

    pub(crate) fn cancel_timer(&self, id: u64) -> bool {
        let mut queue = locked(&self.queue);
        let before = queue.timers.len();
        queue.timers.retain(|t| t.id != id);
        queue.timers.len() != before
    }

    /// The next message, waiting for one (a timer's, when it is due); none once it is to stop.
    pub(crate) fn next_message(&self) -> Option<Work> {
        let mut queue = locked(&self.queue);
        loop {
            if self.stopping() {
                return None;
            }
            let now = Instant::now();
            // a timer due goes first
            if let Some(at) = queue.timers.iter().position(|t| t.due <= now) {
                let timer = queue.timers.remove(at);
                if let Some(every) = timer.every {
                    queue.timers.push(Timer { due: now + every, ..timer });
                }
                let text = json!({ "type": "timer", "timer": timer.id }).to_string();
                queue.busy = true;
                return Some(Work { text, budget: Budget::MESSAGE });
            }
            if let Some((_, text)) = queue.waiting.pop_front() {
                queue.busy = true;
                return Some(Work { text, budget: Budget::MESSAGE });
            }
            let wait = queue.timers.iter().map(|t| t.due.saturating_duration_since(now)).min();
            queue = match wait {
                Some(wait) => self.ready.wait_timeout(queue, wait).map_or_else(|e| e.into_inner().0, |(q, _)| q),
                None => self.ready.wait(queue).unwrap_or_else(std::sync::PoisonError::into_inner),
            };
        }
    }

    /// The message taken last is done.
    fn done(&self) {
        locked(&self.queue).busy = false;
    }

    /// Whether it has started and nothing waits for it and nothing is at work (its timers aside):
    /// what was posted to it is done. (What is at work and what waits are read together, under the
    /// queue's lock, under which its thread takes a message and says it is at work on it: a message
    /// taken between the two reads can't read as neither.)
    pub(crate) fn idle(&self) -> bool {
        let queue = locked(&self.queue);
        self.started.load(Ordering::Acquire) && !queue.busy && queue.waiting.is_empty()
    }

    /// The interface woken to read what it changed, if it changed anything.
    fn wake_if_dirty(&self) {
        if self.dirty.swap(false, Ordering::Relaxed)
            && let Some(plugins) = self.plugins.upgrade()
        {
            plugins.wake();
        }
    }
}

/// What a plugin's module reaches while it runs.
pub(crate) struct HostState {
    pub(crate) shared: Arc<HostShared>,
    /// The reply to its last call, until it takes it.
    reply: Vec<u8>,
    /// What it changes in the project goes into one step, from its first change in a message.
    step: Step,
    /// What its last utility made (`craft_plugin_host::utilities`), until it reads it.
    answer: Vec<u8>,
}

impl craft_plugin_host::utilities::UtilityData for HostState {
    fn answer(&mut self) -> &mut Vec<u8> {
        &mut self.answer
    }
}

/// A picture decoded for the utilities' `decode_image`: PNG, JPEG and the others the project
/// reads, straight RGBA8.
fn decode_for_plugins(bytes: &[u8]) -> Option<craft_plugin_host::utilities::Decoded> {
    let rgba = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some((w, h, rgba.into_raw()))
}

/// The app's picture decoder given to the shared host's utilities, once.
pub(crate) fn give_decoder() {
    craft_plugin_host::utilities::set_decoder(decode_for_plugins);
}

impl HostState {
    /// A state for calling the API with no module around it.
    #[cfg(test)]
    pub(crate) fn bare(shared: Arc<HostShared>) -> HostState {
        HostState { shared, reply: Vec::new(), step: Step::default(), answer: Vec::new() }
    }

    /// Who it is, and the step what it changes goes into.
    pub(crate) fn parts(&mut self) -> (PluginRef<'_>, &mut Step) {
        (PluginRef { id: &self.shared.id, name: &self.shared.name }, &mut self.step)
    }

    /// The message's changes, if it made any, one undo step; the screen drawn again.
    pub(crate) fn end_step(&mut self) {
        let artwork = Arc::clone(&self.shared.app.artwork);
        let by = PluginRef { id: &self.shared.id, name: &self.shared.name };
        artwork.end_step(by, &mut self.step);
    }
}

/// The module's exports the app calls.
struct Calls {
    alloc: TypedFunc<i32, i32>,
    message: TypedFunc<(i32, i32), i32>,
    stop: Option<TypedFunc<(), ()>>,
    memory: Memory,
}

/// A plugin's module, started.
pub(crate) struct Running {
    store: Store<HostState>,
    calls: Calls,
}

/// `func` called with `params` on `left` steps, in slices, until `until` (put off by the time it
/// waited for the pen); cut short once the plugin is asked to stop.
fn long_call<P: WasmParams, R: WasmResults>(
    store: &mut Store<HostState>,
    func: &TypedFunc<P, R>,
    params: P,
    left: &mut u64,
    until: Instant,
) -> Result<R, Stop> {
    let budget = runtime::Budget {
        left,
        slice: FUEL_SLICE,
        until,
        later: |state: &HostState| state.step.waited,
        cancelled: |state: &HostState| state.shared.stopping(),
    };
    func.call_sliced(store, params, budget).map_err(|e| stop_of(&e))
}

fn memory_of(caller: &Caller<'_, HostState>) -> Option<Memory> {
    caller.get_export(MEMORY).and_then(Extern::into_memory)
}

/// `len` bytes of the module's memory from `at`, at most `most`.
fn read_bytes(caller: &Caller<'_, HostState>, at: i32, len: i32, most: usize) -> Option<Vec<u8>> {
    let len = usize::try_from(len).ok().filter(|&n| n <= most)?;
    let at = usize::try_from(at).ok()?;
    let memory = memory_of(caller)?;
    let mut bytes = vec![0_u8; len];
    memory.read(caller, at, &mut bytes).ok()?;
    Some(bytes)
}

fn write_bytes(caller: &mut Caller<'_, HostState>, at: i32, bytes: &[u8]) -> bool {
    let (Some(memory), Ok(at)) = (memory_of(caller), usize::try_from(at)) else { return false };
    memory.write(caller, at, bytes).is_ok()
}

/// The rectangle `x`, `y`, `w` × `h` if it has pixels and isn't too many of them: its pixel count.
fn rect_count(w: i32, h: i32) -> Option<usize> {
    let (w, h) = (u64::try_from(w).ok()?, u64::try_from(h).ok()?);
    let n = w.checked_mul(h)?;
    (n > 0 && n <= MOST_PIXELS).then_some(n as usize)
}

/// `tooncraft@1`'s functions, put in `linker`.
fn link_1(linker: &mut Linker<HostState>) -> Result<(), runtime::Error> {
    for family in craft_plugin_host::format::FAMILIES {
        let interface = craft_plugin_host::format::interface(family, craft_plugin_host::abi::API);
        link_1_as(linker, &interface)?;
        craft_plugin_host::utilities::link(linker, &interface)?;
    }
    Ok(())
}

/// The first interface's functions, put in `linker` as `interface`'s.
fn link_1_as(linker: &mut Linker<HostState>, interface: &str) -> Result<(), runtime::Error> {
    linker.func_wrap(
        interface,
        "call",
        |mut caller: Caller<'_, HostState>, method: i32, method_len: i32, args: i32, args_len: i32| -> i32 {
            let name = read_bytes(&caller, method, method_len, MOST_METHOD).and_then(|b| String::from_utf8(b).ok());
            let given = read_bytes(&caller, args, args_len, MOST_ARGS);
            let parsed =
                given.map(|bytes| if bytes.is_empty() { Ok(Value::Null) } else { serde_json::from_slice(&bytes) });
            let answer = match (name, parsed) {
                (Some(name), Some(Ok(args))) => super::api::call(caller.data_mut(), &name, args),
                _ => Err(super::api::ApiError::bad("the method or its arguments couldn't be read")),
            };
            let (ok, value) = match answer {
                Ok(value) => (true, value),
                Err(error) => (false, error.to_json()),
            };
            let mut bytes = serde_json::to_vec(&value).unwrap_or_default();
            let mut ok = ok;
            if bytes.len() > MOST_REPLY {
                bytes = serde_json::to_vec(&super::api::too_big().to_json()).unwrap_or_default();
                ok = false;
            }
            let len = i32::try_from(bytes.len()).unwrap_or(0);
            caller.data_mut().reply = bytes;
            if ok { len } else { -len - 1 }
        },
    )?;
    linker.func_wrap(interface, "reply", |mut caller: Caller<'_, HostState>, to: i32| -> i32 {
        let reply = std::mem::take(&mut caller.data_mut().reply);
        i32::from(write_bytes(&mut caller, to, &reply))
    })?;
    linker.func_wrap(
        interface,
        "read_pixels",
        |mut caller: Caller<'_, HostState>, layer: i64, x: i32, y: i32, w: i32, h: i32, to: i32| -> i32 {
            if rect_count(w, h).is_none() {
                return 0;
            }
            let area = Area { x, y, w: w as u32, h: h as u32 };
            let pixels = caller.data().shared.app.artwork.read_pixels(layer as u64, area);
            match pixels {
                Some(pixels) => i32::from(write_bytes(&mut caller, to, &pixels)),
                None => 0,
            }
        },
    )?;
    linker.func_wrap(
        interface,
        "write_pixels",
        |mut caller: Caller<'_, HostState>, layer: i64, x: i32, y: i32, w: i32, h: i32, from: i32| -> i32 {
            let Some(count) = rect_count(w, h) else { return 0 };
            let Some(part) = read_bytes(&caller, from, i32::try_from(count * 4).unwrap_or(-1), MOST_ARGS) else {
                return 0;
            };
            let (id, area) = (layer as u64, Area { x, y, w: w as u32, h: h as u32 });
            let state = caller.data_mut();
            let artwork = Arc::clone(&state.shared.app.artwork);
            // a layer that can't take it is refused before the pen is waited for
            if !artwork.can_write(id) {
                return 0;
            }
            let (shared, step) = state.parts();
            i32::from(artwork.write_pixels(shared, step, id, area, &part))
        },
    )?;
    linker.func_wrap(
        interface,
        "read_mask",
        |mut caller: Caller<'_, HostState>, x: i32, y: i32, w: i32, h: i32, to: i32| -> i32 {
            if rect_count(w, h).is_none() {
                return 0;
            }
            let mask = caller.data().shared.app.artwork.read_mask(Area { x, y, w: w as u32, h: h as u32 });
            match mask {
                Some(mask) => i32::from(write_bytes(&mut caller, to, &mask)),
                None => 0,
            }
        },
    )?;
    linker.func_wrap(
        interface,
        "write_mask",
        |mut caller: Caller<'_, HostState>, x: i32, y: i32, w: i32, h: i32, from: i32| -> i32 {
            let Some(count) = rect_count(w, h) else { return 0 };
            let Some(part) = read_bytes(&caller, from, i32::try_from(count).unwrap_or(-1), MOST_ARGS) else {
                return 0;
            };
            let state = caller.data_mut();
            let artwork = Arc::clone(&state.shared.app.artwork);
            let (shared, step) = state.parts();
            i32::from(artwork.write_mask(shared, step, Area { x, y, w: w as u32, h: h as u32 }, &part))
        },
    )?;
    linker.func_wrap(interface, "log", |caller: Caller<'_, HostState>, level: i32, at: i32, len: i32| {
        let Some(text) = read_bytes(&caller, at, len, 4096).map(|b| String::from_utf8_lossy(&b).into_owned()) else {
            return;
        };
        let id = &caller.data().shared.id;
        match level {
            2 => log::error!("plugin {id}: {text}"),
            1 => log::warn!("plugin {id}: {text}"),
            _ => log::info!("plugin {id}: {text}"),
        }
    })?;
    Ok(())
}

impl Running {
    /// `bytes` started for `shared`: instantiated, then `tooncraft_start` called.
    pub(crate) fn start(bytes: &[u8], shared: Arc<HostShared>) -> Result<Running, Stop> {
        use craft_plugin_host::abi::{ALLOC, MESSAGE, START, STOP};
        // the names its exports carry
        let names = can_load(bytes).ok_or(Stop::Damaged)?;
        let module = Module::new(&engine(), bytes).map_err(|_| Stop::Damaged)?;
        let engine = module.engine();
        let limits = StoreLimitsBuilder::new()
            .memory_size(MOST_MEMORY)
            .table_elements(MOST_TABLE)
            .instances(1)
            .memories(1)
            .tables(1)
            .trap_on_grow_failure(true)
            .build();
        let mut store = Store::new(
            engine,
            HostState { shared, reply: Vec::new(), step: Step::default(), answer: Vec::new() },
            limits,
        );
        store.set_fuel(START_FUEL).map_err(|_| Stop::Damaged)?;
        let mut linker = Linker::new(engine);
        link_1(&mut linker).map_err(|_| Stop::Damaged)?;
        let instance = linker.instantiate_and_start(&mut store, &module).map_err(|e| stop_of(&e))?;
        let calls = Calls {
            alloc: instance.get_typed_func(&mut store, &names.export(ALLOC)).map_err(|_| Stop::Damaged)?,
            message: instance.get_typed_func(&mut store, &names.export(MESSAGE)).map_err(|_| Stop::Damaged)?,
            stop: instance.get_typed_func(&mut store, &names.export(STOP)).ok(),
            memory: instance.get_memory(&mut store, MEMORY).ok_or(Stop::Damaged)?,
        };
        let start: TypedFunc<(), i32> =
            instance.get_typed_func(&mut store, &names.export(START)).map_err(|_| Stop::Damaged)?;
        let mut running = Running { store, calls };
        let mut left = START_FUEL;
        let started = long_call(&mut running.store, &start, (), &mut left, Instant::now() + MOST_MESSAGE_TIME);
        running.store.data_mut().end_step();
        if started? != 0 {
            return Err(Stop::Nonsense);
        }
        Ok(running)
    }

    /// `work` told to it, as a message, within its budget: the steps it took.
    pub(crate) fn deliver(&mut self, work: &Work) -> Result<u64, Stop> {
        let text = &work.text;
        let len = i32::try_from(text.len()).map_err(|_| Stop::Nonsense)?;
        let mut left = work.budget.fuel;
        let until = Instant::now() + work.budget.time;
        self.store.data_mut().step.waited = Duration::ZERO;
        let answer = (|| {
            let at = long_call(&mut self.store, &self.calls.alloc, len, &mut left, until)?;
            let at = usize::try_from(at).map_err(|_| Stop::Nonsense)?;
            self.calls.memory.write(&mut self.store, at, text.as_bytes()).map_err(|_| Stop::Nonsense)?;
            long_call(&mut self.store, &self.calls.message, (at as i32, len), &mut left, until)
        })();
        // what it changed in the project is one step, however it ended
        self.store.data_mut().end_step();
        answer.map(|_| work.budget.fuel.saturating_sub(left))
    }

    /// Told it is being turned off, briefly.
    fn stop(&mut self) {
        if let Some(stop) = &self.calls.stop {
            let mut left = STOP_FUEL;
            let _ = long_call(&mut self.store, stop, (), &mut left, Instant::now() + Duration::from_secs(1));
            self.store.data_mut().end_step();
        }
    }
}

/// Runs plugin `shared`'s module `bytes` on a thread of its own until it is asked to stop or stops
/// itself; `ended` is told how it ended (none: asked to). False if the thread couldn't start.
pub(crate) fn run(shared: Arc<HostShared>, bytes: Vec<u8>, ended: Box<dyn FnOnce(Option<Stop>) + Send>) -> bool {
    let name = format!("plugin {}", shared.id);
    let spawned = std::thread::Builder::new().name(name).stack_size(8 << 20).spawn(move || {
        let outcome = (|| {
            let started = Instant::now();
            let mut running = guarded(|| Running::start(&bytes, Arc::clone(&shared)))?;
            log::info!("plugin {} started in {} ms", shared.id, started.elapsed().as_millis());
            shared.started.store(true, Ordering::Release);
            shared.wake_if_dirty();
            while let Some(work) = shared.next_message() {
                let at = Instant::now();
                let used = guarded(|| running.deliver(&work));
                // (a long one named in the log's slow frames it ran beside)
                let what = || crate::applog::frame_costs::message_what(&work.text);
                crate::applog::frame_costs::plugin_call(&shared.id, what, at, at.elapsed());
                shared.done();
                let used = used?;
                shared.handled.fetch_add(1, Ordering::Relaxed);
                shared.fuel_used.fetch_add(used, Ordering::Relaxed);
                shared.wake_if_dirty();
            }
            running.stop();
            Ok(())
        })();
        shared.wake_if_dirty();
        shared.ended.store(true, Ordering::Release);
        match outcome {
            Ok(()) | Err(Stop::Cancelled) => ended(None),
            Err(stop) => {
                log::warn!("a plugin stopped: {}: {stop:?}", shared.id);
                ended(Some(stop));
            }
        }
    });
    spawned.map_err(|e| log::warn!("a plugin's thread couldn't start: {e}")).is_ok()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::artwork::ToonApp;
    use super::*;

    /// Idle means what was posted is done, however the threads fall: its thread taking a message
    /// as idle is asked (two busy threads beside them, as a build's load; never every core, which
    /// would starve the timed tests running beside it) never reads as idle with the message not
    /// yet done.
    #[test]
    fn a_plugin_is_never_idle_while_a_message_posted_to_it_is_still_to_be_done() {
        let shared = HostShared::new(
            "jane.test".into(),
            "Test".into(),
            "1.0.0".into(),
            None,
            Weak::new(),
            ToonApp::new(Weak::new()).side(),
        );
        assert!(!shared.idle(), "not before it has started");
        shared.started.store(true, Ordering::Release);
        let done = Arc::new(AtomicU64::new(0));
        let plugin = {
            let (shared, done) = (Arc::clone(&shared), Arc::clone(&done));
            std::thread::spawn(move || {
                while shared.next_message().is_some() {
                    done.fetch_add(1, Ordering::Relaxed);
                    shared.done();
                }
            })
        };
        let spinning = Arc::new(AtomicBool::new(true));
        let load: Vec<_> = (0..2)
            .map(|_| {
                let spinning = Arc::clone(&spinning);
                std::thread::spawn(move || {
                    while spinning.load(Ordering::Relaxed) {
                        std::hint::spin_loop();
                    }
                })
            })
            .collect();
        let mut early = 0;
        for posted in 1..=20_000_u64 {
            shared.post(json!({ "type": "setting", "key": "n", "value": posted }));
            while !shared.idle() {
                std::hint::spin_loop();
            }
            if done.load(Ordering::Relaxed) != posted {
                early += 1;
                while done.load(Ordering::Relaxed) != posted {
                    std::hint::spin_loop();
                }
            }
        }
        spinning.store(false, Ordering::Relaxed);
        shared.stop();
        plugin.join().unwrap();
        for spinner in load {
            spinner.join().unwrap();
        }
        assert_eq!(early, 0, "idle with the message posted not yet done, {early} times in 20000");
    }

    /// A module of `tooncraft@1` in the text format: `body` inside it, after what every plugin
    /// needs (its memory, a bump allocator).
    pub(crate) fn module(body: &str) -> Vec<u8> {
        wat::parse_str(format!(
            r#"(module
                (import "tooncraft@1" "call" (func $call (param i32 i32 i32 i32) (result i32)))
                (import "tooncraft@1" "reply" (func $reply (param i32) (result i32)))
                (memory (export "memory") 2)
                (global $next (mut i32) (i32.const 4096))
                (func (export "tooncraft_alloc") (param $n i32) (result i32)
                    (local $at i32)
                    global.get $next
                    local.set $at
                    global.get $next
                    local.get $n
                    i32.add
                    global.set $next
                    local.get $at)
                {body})"#
        ))
        .unwrap()
    }

    pub(crate) const START_AND_MESSAGE: &str = r#"(func (export "tooncraft_start") (result i32) i32.const 0)
        (func (export "tooncraft_message") (param i32 i32) (result i32) i32.const 0)"#;

    #[test]
    fn a_module_must_import_only_the_interface_and_export_what_it_is_called_by() {
        let family = |bytes: &[u8]| can_load(bytes).map(|names| names.family);
        let start = START_AND_MESSAGE;
        assert_eq!(family(&module(start)), Some("tooncraft"));
        // with a stop of the right type, and not of the wrong one
        assert_eq!(family(&module(&format!(r#"{start} (func (export "tooncraft_stop"))"#))), Some("tooncraft"));
        let wrong_stop = format!(r#"{start} (func (export "tooncraft_stop") (param i32))"#);
        assert_eq!(family(&module(&wrong_stop)), None);
        // missing what it is called by
        assert_eq!(family(&module(r#"(func (export "tooncraft_start") (result i32) i32.const 0)"#)), None);
        // anything else from outside
        let other = wat::parse_str(format!(
            r#"(module (import "env" "notice" (func (param i32 i32)))
                (memory (export "memory") 1)
                (func (export "tooncraft_alloc") (param i32) (result i32) i32.const 0) {start})"#
        ))
        .unwrap();
        assert_eq!(family(&other), None);
        let wrong_type = wat::parse_str(format!(
            r#"(module (import "tooncraft@1" "call" (func (param i32) (result i32)))
                (memory (export "memory") 1)
                (func (export "tooncraft_alloc") (param i32) (result i32) i32.const 0) {start})"#
        ))
        .unwrap();
        assert_eq!(family(&wrong_type), None);
        let newer = wat::parse_str(format!(
            r#"(module (import "tooncraft@2" "call" (func (param i32 i32 i32 i32) (result i32)))
                (memory (export "memory") 1)
                (func (export "tooncraft_alloc") (param i32) (result i32) i32.const 0) {start})"#
        ))
        .unwrap();
        assert_eq!(family(&newer), None);
        // the interface under its other names: the neutral one, and another app's (whether it runs
        // here is its manifest's `apps`, asked as its file is read)
        for name in ["craft", "procraft"] {
            let named = wat::parse_str(format!(
                r#"(module (import "{name}@1" "call" (func (param i32 i32 i32 i32) (result i32)))
                    (memory (export "memory") 1)
                    (func (export "{name}_alloc") (param i32) (result i32) i32.const 0)
                    (func (export "{name}_start") (result i32) i32.const 0)
                    (func (export "{name}_message") (param i32 i32) (result i32) i32.const 0))"#
            ))
            .unwrap();
            assert_eq!(family(&named), Some(name));
        }
        // one name for its imports and its exports
        let mixed = wat::parse_str(format!(
            r#"(module (import "craft@1" "call" (func (param i32 i32 i32 i32) (result i32)))
                (memory (export "memory") 1)
                (func (export "tooncraft_alloc") (param i32) (result i32) i32.const 0) {start})"#
        ))
        .unwrap();
        assert_eq!(family(&mixed), None);
        assert_eq!(family(b"\0asm not a module"), None);
    }

    #[test]
    fn only_the_latest_of_a_coalescing_event_waits_and_the_queue_has_an_end() {
        let shared = HostShared::new(
            "jane.test".into(),
            "Test".into(),
            "1.0.0".into(),
            None,
            Weak::new(),
            ToonApp::new(Weak::new()).side(),
        );
        shared.set_events(PluginEvent::ColourChange.bit() | PluginEvent::StrokeEnd.bit());
        shared.post_event(PluginEvent::ColourChange, &json!({ "rgb": 1 }));
        shared.post_event(PluginEvent::ColourChange, &json!({ "rgb": 2 }));
        shared.post_event(PluginEvent::StrokeEnd, &json!({}));
        shared.post_event(PluginEvent::ToolChange, &json!({ "tool": "brush" }));
        let first: Value = serde_json::from_str(&shared.next_message().unwrap().text).unwrap();
        assert_eq!(first, json!({ "type": "event", "event": "colour.change", "rgb": 2 }));
        let second: Value = serde_json::from_str(&shared.next_message().unwrap().text).unwrap();
        assert_eq!(second["event"], "stroke.end");
        // events past the most waiting push the oldest event out, never a command
        shared.post(json!({ "type": "command", "command": "jane.test:a" }));
        for _ in 0..MOST_WAITING + 10 {
            shared.post_event(PluginEvent::StrokeEnd, &json!({}));
        }
        assert_eq!(shared.waiting(), MOST_WAITING);
        let first: Value = serde_json::from_str(&shared.next_message().unwrap().text).unwrap();
        assert_eq!(first["type"], "command");
        shared.stop();
        assert!(shared.next_message().is_none());
    }

    #[test]
    fn a_timer_comes_when_it_is_due_and_again_if_it_repeats() {
        let shared = HostShared::new(
            "jane.test".into(),
            "Test".into(),
            "1.0.0".into(),
            None,
            Weak::new(),
            ToonApp::new(Weak::new()).side(),
        );
        let once = shared.set_timer(Duration::from_millis(30), None);
        let every = shared.set_timer(Duration::from_millis(10), Some(Duration::from_millis(15)));
        let started = Instant::now();
        let timers: Vec<u64> = (0..3)
            .map(|_| {
                serde_json::from_str::<Value>(&shared.next_message().unwrap().text).unwrap()["timer"].as_u64().unwrap()
            })
            .collect();
        assert!(started.elapsed() >= Duration::from_millis(25), "{:?}", started.elapsed());
        assert_eq!(timers.iter().filter(|t| **t == once).count(), 1);
        assert_eq!(timers.iter().filter(|t| **t == every).count(), 2);
        assert!(shared.cancel_timer(every) && !shared.cancel_timer(once));
    }

    #[test]
    fn a_piece_of_work_is_held_to_its_own_budget() {
        let spins = r#"(func (export "tooncraft_start") (result i32) i32.const 0)
            (func (export "tooncraft_message") (param i32 i32) (result i32) (loop $l (br $l)) i32.const 0)"#;
        let shared = HostShared::new(
            "jane.test".into(),
            "Test".into(),
            "1.0.0".into(),
            None,
            Weak::new(),
            ToonApp::new(Weak::new()).side(),
        );
        let mut running = Running::start(&module(spins), shared).unwrap();
        // a budget of its own: a tenth of a message's time, a tenth of a slice of steps
        let budget = Budget { fuel: FUEL_SLICE / 10, time: MOST_MESSAGE_TIME / 10 };
        let started = Instant::now();
        let ended = running.deliver(&Work { text: "{}".into(), budget });
        let took = started.elapsed();
        assert_eq!(ended.unwrap_err(), Stop::TooSlow);
        println!("a runaway loop given {} steps stopped in {} ms", budget.fuel, took.as_millis());
        assert!(took < budget.time + Duration::from_secs(1), "{took:?}");
        assert_eq!(Budget::MESSAGE, Budget { fuel: MESSAGE_FUEL, time: MOST_MESSAGE_TIME });
    }
}
