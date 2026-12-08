# Attribution

Every non-code asset in ToonCraft, with its author, source and licence. ToonCraft's own code and
original assets are MIT OR Apache-2.0 (see [`LICENSE-MIT`](LICENSE-MIT),
[`LICENSE-APACHE`](LICENSE-APACHE) and [`NOTICE`](NOTICE)). When you add an asset, add a row here
in the same change; third-party assets must be openly licensed and keep their licence file next to
them.

## Bundled in the app

| Path | Title | Author | Source | Licence |
|---|---|---|---|---|
| `assets/app-icon/*` (the narwhal's two pictures in `source/`, the tile, its `.ico`, its Linux `hicolor` sizes and the mark), `android/app/src/main/res/drawable-*dpi/ic_launcher_{background,foreground,monochrome}.png`, `android/app/src/main/res/mipmap-anydpi/ic_launcher.xml` | The app icon: a white narwhal with a glowing rainbow tusk on a dark tile; `assets/app-icon/SOURCE.md` | drones14s ([Instagram](https://www.instagram.com/drones14s/), [TikTok](https://www.tiktok.com/@drones.14s)) | Drawn for ToonCraft by the artist; its flat ground taken out for the two pictures, every size written from them by `tools/app-icon/make_icon.py` (Pillow) | Given by the artist to ToonCraft as its icon |
| `assets/fonts/Inter-{Regular,Medium,SemiBold,Bold}.ttf` | Inter 4.1 (interface font; built into `crates/engine` as the font text layers are drawn in, standing in for the fonts a project names) | The Inter Project Authors | <https://github.com/rsms/inter/releases/tag/v4.1> (`Inter-4.1.zip`, `extras/ttf/`; `SOURCE.md` beside them) | SIL OFL 1.1, [`Inter-OFL.txt`](assets/fonts/Inter-OFL.txt) |
| `crates/engine/src/brush/textures.rs`, `crates/engine/src/brush/textures/stock.rs` (drawn in code at run time; no picture files) | Brush shapes (Hard Round, Soft Round, Mist, Chalk, Charcoal Block, Bristles, Flat Tip, Splatter, Speckle, Square, Leaf, Star; and the stock brushes' Firm Round, Full, Single Pixel, Pixel Disc, Chalk Scrub, Chalk Haze, Dabbed Stick, Wax Stick, Wax Blob, Dry Scrub, Bristle Rows, Swirl, Pebbles, Wide Wash, Wash Blob, Wash Patch, Scribble Ball) and grains (Plain, Paper, Woven, Noise, Fibre, Sponge, Hatching, Stipple, Clouds; and the stock brushes' Fine Noise, Dark Speckle, Sketch Paper, Fibre Mat, Flakes, Cold Press, Rag Paper, Mottled Paper, Fine Weave, Basket Weave, Gauze, Checker, Plus, Dot Grid, Columns, Rows) | ToonCraft contributors | Original work: procedural noise and geometry, each stock picture drawn to the size, proportions, tone, coverage and feature size its brushes need | MIT OR Apache-2.0 |
| `crates/core/src/brushes/legacy.rs` (settings in code) | The Legacy collection: our brushes from before the stock sets (first shipped in Sketching, Inking, Painting, Vector and Texture) | ToonCraft contributors | Original work | MIT OR Apache-2.0 |
| `crates/core/src/stock_brushes.rs` (settings in code, built into brushes by `crates/core/src/stock.rs`) | The stock brushes: 48 brushes in 8 sets (Sketch, Ink, Paint, Vectors, Pixels, Airbrushes, Watercolors, Fills) | ToonCraft contributors | ToonCraft's own variants of familiar default brush types: each brush's settings modelled on its type, every value then moved by 1 % to 3 % so that each brush differs; names of our own; shapes and grains drawn for ToonCraft (above); previews drawn by the app. No brush file, picture, preview or text from elsewhere. How they are made: [`docs/stock-brushes.md`](docs/stock-brushes.md) | MIT OR Apache-2.0 |
| `crates/core/src/palettes.rs` (colours in code) | The default colour palettes (Basic, Skin, Greys) | ToonCraft contributors | Original work: colours chosen by simple rules (ten hues strong, light and dark; skin tones light to deep; neutral, warm and cool greys) | MIT OR Apache-2.0 |
| `assets/icons/tooncraft/*.svg` (masters), `crates/core/src/icons/drawn.rs` (their outlines, written by `tools/icons/draw_icons.py`) | Every interface icon: the bars, tools, timeline, rows, panels, menus, Settings, Export and the effects (each one's idea in `docs/icons/STYLE_GUIDE.md`) | ToonCraft contributors | Original work, drawn from plain geometry | MIT OR Apache-2.0 |
| `assets/icons/tooncraft/Undo.svg`, `Redo.svg` | Undo and Redo: a U-turn arrow (Redo mirrored) | Josh (the project's author) | Original work | MIT OR Apache-2.0 |

## In the repository (not in the app)

| Path | Title | Author | Source | Licence |
|---|---|---|---|---|
| `docs/images/{canvas,brushes,editor,layers,colour,timeline,library,bones,effects,transform,export}.jpg`, `docs/images/demo.webp`, `docs/images/demo.mp4` | The README's screenshots and demo: ToonCraft on a tablet, animating *Hop* | ToonCraft contributors | Original work: the animation made in the app by `tools/showcase/animate_hop.py`, captured from the screen | MIT OR Apache-2.0 |
| `docs/images/discord-badge.svg` | The README's "Join us on Discord" badge | ToonCraft contributors; the Discord mark from Simple Icons | Drawn to match the download badges beside it; the mark's path from <https://simpleicons.org> (simple-icons 13.21.0, `icons/discord.svg`) | MIT OR Apache-2.0; the mark CC0 1.0 (Discord's trademark, shown to link to the project's server) |

## Libraries

The libraries the apps are built with are credited in [`NOTICE`](NOTICE) with their licences; among
them usvg (Apache-2.0 OR MIT, <https://github.com/linebender/resvg>), which reads the SVG files
taken in as path layers (no picture, font or text of it is bundled).
