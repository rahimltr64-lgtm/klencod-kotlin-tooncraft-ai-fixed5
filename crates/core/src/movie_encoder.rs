//! Which of the system's H.264 encoders a movie is made with, and how each is asked: the order the
//! interface tries them in until one starts.
//!
//! The system's own pick (the encoder it says takes the movie's format) goes first. Its pick can
//! be none even where an encoder would make the movie: what an encoder says it takes is often
//! narrower than what it does (a height of 1080 refused for not being a multiple of 16, say). So
//! after it come the encoders that say they take the movie's size, then the others; each asked
//! first for the High profile with the movie's colour described, then for the plain profile, then
//! with nothing but its size, rate and bit rate (the bit rate kept within what the encoder takes).

/// One of the system's H.264 encoders, as the system describes it.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct EncoderInfo {
    pub name: String,
    /// Made in hardware (as the system says, or else as its name says).
    pub hardware: bool,
    /// Whether the system says it takes a movie of the size asked.
    pub takes_size: bool,
    /// The widest and tallest movie it says it takes (0 when it doesn't say).
    pub max_width: u32,
    pub max_height: u32,
    /// The bit rates it says it takes (0 when it doesn't say).
    pub min_bit_rate: u32,
    pub max_bit_rate: u32,
}

/// How an encoder is asked to start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum EncoderAsk {
    /// The High profile, the movie's colour described (BT.709, video range), no B frames.
    HighProfile,
    /// The same without naming a profile.
    Plain,
    /// The size, frame rate, bit rate and the picture's layout alone.
    Bare,
}

/// One try at starting an encoder.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct EncoderTry {
    pub name: String,
    pub ask: EncoderAsk,
    pub bit_rate: u32,
}

/// The tries for a movie at `bit_rate` (bits a second), in order: the system's `pick` first (if
/// any), then the `encoders` that say they take the movie's size (in hardware first, else in the
/// system's order), then the others; each asked [`EncoderAsk::HighProfile`], then
/// [`EncoderAsk::Plain`], then [`EncoderAsk::Bare`]. An encoder named twice is tried once.
#[uniffi::export]
pub fn encoder_tries(encoders: Vec<EncoderInfo>, pick: Option<String>, bit_rate: u32) -> Vec<EncoderTry> {
    let mut order: Vec<&EncoderInfo> = Vec::new();
    let picked = pick.as_deref().and_then(|p| encoders.iter().find(|e| e.name == p));
    let mut names: Vec<&str> = Vec::new();
    if let Some(p) = pick.as_deref() {
        names.push(p);
    }
    if let Some(e) = picked {
        order.push(e);
    }
    // stable: the system's order kept within each kind
    let mut rest: Vec<&EncoderInfo> = encoders.iter().filter(|e| Some(e.name.as_str()) != pick.as_deref()).collect();
    rest.sort_by_key(|e| (!e.takes_size, !e.hardware));
    for e in rest {
        if !names.contains(&e.name.as_str()) {
            names.push(&e.name);
            order.push(e);
        }
    }
    let mut tries = Vec::new();
    // the system's pick it didn't describe: asked as it is
    if let Some(name) = pick.as_deref().filter(|_| picked.is_none()) {
        for ask in [EncoderAsk::HighProfile, EncoderAsk::Plain, EncoderAsk::Bare] {
            tries.push(EncoderTry { name: name.to_owned(), ask, bit_rate });
        }
    }
    for e in order {
        let rate = bit_rate_for(e, bit_rate);
        for ask in [EncoderAsk::HighProfile, EncoderAsk::Plain, EncoderAsk::Bare] {
            tries.push(EncoderTry { name: e.name.clone(), ask, bit_rate: rate });
        }
    }
    tries
}

/// `bit_rate` kept within what `e` says it takes.
fn bit_rate_for(e: &EncoderInfo, bit_rate: u32) -> u32 {
    let high = if e.max_bit_rate > 0 { e.max_bit_rate } else { u32::MAX };
    let low = e.min_bit_rate.min(high);
    bit_rate.clamp(low, high).max(1)
}

/// What the person is told when no encoder starts for a `width` × `height` movie, `encoders` being
/// all there are: what to do instead, and the largest size they say they take when the movie is
/// larger than all of them.
#[uniffi::export]
pub fn encoder_failure(width: u32, height: u32, encoders: Vec<EncoderInfo>) -> String {
    if encoders.is_empty() {
        return "This device has no movie encoder. Export the animation as a GIF, an image sequence or a ProRes \
                4444 movie instead."
            .to_owned();
    }
    let largest = encoders
        .iter()
        .filter(|e| e.max_width > 0 && e.max_height > 0)
        .max_by_key(|e| u64::from(e.max_width) * u64::from(e.max_height));
    let (long, short) = (width.max(height), width.min(height));
    match largest {
        Some(e) if long > e.max_width.max(e.max_height) || short > e.max_width.min(e.max_height) => format!(
            "This device's movie encoders make movies up to {} × {}; this one is {width} × {height}. Export it at a \
             smaller Resolution, or as a GIF or an image sequence.",
            e.max_width, e.max_height
        ),
        _ => format!(
            "None of this device's movie encoders would make a {width} × {height} movie. Try a smaller \
             Resolution, or export it as a GIF or an image sequence."
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enc(name: &str, hardware: bool, takes_size: bool) -> EncoderInfo {
        EncoderInfo {
            name: name.to_owned(),
            hardware,
            takes_size,
            max_width: 4096,
            max_height: 2304,
            min_bit_rate: 1,
            max_bit_rate: 120_000_000,
        }
    }

    fn names(tries: &[EncoderTry]) -> Vec<(&str, EncoderAsk)> {
        tries.iter().map(|t| (t.name.as_str(), t.ask)).collect()
    }

    #[test]
    fn the_systems_pick_goes_first_then_those_that_take_the_size_hardware_first_then_the_rest() {
        use EncoderAsk::*;
        let all = vec![enc("soft", false, true), enc("hard-a", true, false), enc("hard-b", true, true)];
        let tries = encoder_tries(all.clone(), Some("hard-a".into()), 10_000_000);
        assert_eq!(
            names(&tries),
            vec![
                ("hard-a", HighProfile),
                ("hard-a", Plain),
                ("hard-a", Bare),
                ("hard-b", HighProfile),
                ("hard-b", Plain),
                ("hard-b", Bare),
                ("soft", HighProfile),
                ("soft", Plain),
                ("soft", Bare),
            ]
        );
        // no pick (the system said none takes the format, as on the tester's device): every encoder
        // is still tried, the one that says it takes 1920 × 1080 first
        let tries = encoder_tries(all, None, 10_000_000);
        assert_eq!(tries.len(), 9);
        assert_eq!(tries.iter().map(|t| t.name.as_str()).step_by(3).collect::<Vec<_>>(), ["hard-b", "soft", "hard-a"]);
        // none described: nothing to try
        assert!(encoder_tries(Vec::new(), None, 1).is_empty());
        // a pick the list doesn't describe: tried as it is, first
        let tries = encoder_tries(vec![enc("soft", false, true)], Some("vendor".into()), 5);
        assert_eq!(
            names(&tries)[..4],
            [("vendor", HighProfile), ("vendor", Plain), ("vendor", Bare), ("soft", HighProfile)]
        );
    }

    #[test]
    fn each_encoder_is_asked_a_bit_rate_it_takes_and_named_once() {
        let mut slow = enc("slow", true, true);
        slow.max_bit_rate = 6_000_000;
        let mut floor = enc("floor", true, true);
        floor.min_bit_rate = 20_000_000;
        let mut unsaid = enc("unsaid", false, true);
        (unsaid.min_bit_rate, unsaid.max_bit_rate) = (0, 0);
        let twice = enc("slow", false, false);
        let tries = encoder_tries(vec![slow, floor, unsaid, twice], None, 9_953_280);
        let rate = |n: &str| tries.iter().find(|t| t.name == n).map(|t| t.bit_rate);
        assert_eq!(rate("slow"), Some(6_000_000));
        assert_eq!(rate("floor"), Some(20_000_000));
        assert_eq!(rate("unsaid"), Some(9_953_280));
        assert_eq!(tries.iter().filter(|t| t.name == "slow").count(), 3);
    }

    #[test]
    fn the_failure_says_what_to_do_and_the_largest_size_when_the_movie_is_too_big() {
        let mut small = enc("small", true, false);
        (small.max_width, small.max_height) = (1280, 720);
        let told = encoder_failure(1920, 1080, vec![small.clone()]);
        assert!(told.contains("up to 1280 × 720") && told.contains("1920 × 1080"), "{told}");
        // portrait movies against a landscape bound
        assert!(encoder_failure(720, 1280, vec![small.clone()]).contains("None of"), "fits turned round");
        let told = encoder_failure(1920, 1080, vec![enc("big", true, true)]);
        assert!(told.contains("None of") && told.contains("GIF"), "{told}");
        assert!(encoder_failure(1920, 1080, Vec::new()).contains("no movie encoder"));
    }
}
