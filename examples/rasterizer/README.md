# Rasterizer

Edit a Bézier outline and watch a software rasterizer draw it at 16, 32, 64,
128 or 256 pixels per side. The same Meta module runs on Web Canvas and
macOS SwiftUI Canvas. The hosts supply four drawing operations (rectangle,
line, circle and text), frame timing, sizing and input events.

## Run

From the repository root, generate both targets before the first run and after editing Meta files.

```sh
./examples/rasterizer/build.sh
```

Run `./examples/build.sh` to generate all examples together.

For the web example, run the following command and open
[the local preview](http://127.0.0.1:8768/).

```sh
python3 -m http.server 8768 --bind 127.0.0.1 --directory examples/rasterizer/web
```

For the macOS app, use Swift 6 and macOS 14 or later.

```sh
swift run --package-path examples/rasterizer/swift -c release
```

## Explore

- Drag a square anchor to move its attached handles. Drag a circular handle
  to change the curvature independently.
- Move across either drawing to inspect a scanline. The left badge shows
  the zero-based row. The right badge shows the percentage of the line
  inside the outline at the row center.
- Click the raster to cycle sizes or select a size in the bottom strip.
  Choosing another glyph discards edits to the current one.
- Double-click the vector stage to spring back to the original outline.
  In the standalone web example, Space toggles playback and R resets the outline.
- The [website](../../website/README.md) provides its own playback and reset
  controls using `isPaused()`, `togglePause()` and `reset()` on the same scene.

## Source

- [Glyphs.meta](meta/Glyphs.meta) contains four editable outlines simplified
  from [Inter Bold](https://github.com/google/fonts/tree/ba5b6e57f9ba58c967fbe54dafb5eaa12fcc77c9/ofl/inter)
  at weight 700. The outlines are covered by the [SIL OFL 1.1](meta/inter-OFL.txt).
  No font file is needed at runtime.
- [Outline.meta](meta/Outline.meta) models straight, quadratic and cubic
  segments with an enum. Both panels use the same flattened edges.
- [Scanline.meta](meta/Scanline.meta) sorts intersections and applies the
  nonzero winding rule. Try the overlapping strokes of **t** and the hole in
  **a**. Four vertical samples per row and horizontal overlap in groups of
  four columns yield antialiased coverage. Equal neighboring values are
  combined into runs for drawing.
- [Rasterizer.meta](meta/Rasterizer.meta) manages input, animation and the
  raster cache. [Stage.meta](meta/Stage.meta) draws both panels and their controls.
