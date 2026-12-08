# The stock brush library

ToonCraft comes with 48 stock brushes in 8 sets (Sketch, Ink, Paint, Vectors, Pixels, Airbrushes,
Watercolors and Fills), and with the brushes of its earlier versions in a set of their own,
Legacy, after them.

## How the stock brushes are made

- **Settings.** Each stock brush is ToonCraft's own variant of a familiar default brush type. Its
  settings are the brush editor's controls, modelled on that type, and every value is then moved
  by 1% to 3%, up or down, so that no brush copies another's. How far each value moves is fixed by
  the brush's name, so the library is the same in every build. Switches and choices stay as they
  are: brush modes, blend modes and the like. So do values of none, values at either end of their
  control and whole numbers too small to move within 3%, where moving would change what the
  control does (no jitter stays no jitter). Two values keep what they mean for pixel brushes:
  spacing of stamps that just touch only moves closer, and a grain laid at its own size stays at
  it.
- **Names.** Every brush and set has a name of its own.
- **Shapes and grains.** Every shape and grain is drawn for ToonCraft, in code
  (`crates/engine/src/brush/textures/stock.rs`): our own noise, weaves, strokes and patterns, each
  drawn to the size, proportions, tone, coverage and feature size its brushes need. Each is drawn
  the first time a brush needs it, and brushes that use the same one share it.
- **Previews.** The library draws each brush's preview with ToonCraft's own engine, from the
  brush's own settings.

No brush file, shape or grain picture, preview or text from elsewhere is in ToonCraft.

The settings live in `crates/core/src/stock_brushes.rs`, written by a script, and
`crates/core/src/stock.rs` builds the brushes from them.

## Your brushes and the Legacy set

Brushes are known by their ids, so the update changes nothing about them:

- The brushes of earlier versions ship as they were, in the Legacy set.
- A brush you changed keeps its changes, and the brushes your tools hold stay held.
- The first time a library kept by an earlier version opens, the stock sets join it after your
  own collections, and its collections of earlier brushes go into the Legacy set at the end. This
  only applies to collections left as they shipped: under their own name, and holding nothing but
  brushes that shipped in them. Collections you renamed or added brushes to stay where they are.
  The library is then written back whole, each file written beside and moved over, and the list
  naming them last.
- Reset puts a stock or Legacy brush back as it ships.
