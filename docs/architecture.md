# Architecture

ToonCraft is one Rust core with two thin native interfaces.

```
 android/  (Kotlin / Jetpack Compose)        desktop/  (egui)
        \   UniFFI Kotlin bindings              /  direct calls
         \                                     /
          +-------- crates/core --------------+    state, commands, touch and pen handling
                 |                 |
          crates/engine       crates/gpu           the model (no GPU)  /  the renderer (wgpu)
```

- **`crates/core`** is the app: everything that decides what happens. Both interfaces call the same
  functions, so the two apps behave alike by construction.
- **`android/`** and **`desktop/`** draw the interface and pass on what the system gives them:
  windows and surfaces, touches and pen events, files and pickers, sharing, sound output.
- When an interface needs a number or a decision, it goes in `crates/core` first, with a test.

Today the core exports one object, `Session`: a canvas size, and `placement_in(width, height)`,
where the canvas sits in a view. The Compose screen and the egui window both draw the canvas there.
