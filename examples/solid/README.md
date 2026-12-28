# Solid — 1-Bit SIMD Bayer-Dithered 3D Polyhedron

A calm, monochrome 3D polyhedron software renderer written **once in Meta** and compiled directly to **JavaScript** (Web Canvas) and **Swift** (SwiftUI `Canvas`), using zero native UI controls and only **two** host drawing primitives (`clear` and `fillRect`).

## Highlights

- **SIMD 3D pipeline (`Float32x4`)**: Stores 3D vertices, face normals, and 3×3 rotation matrix rows as `Float32x4` vectors; performs rotation, perspective back-face culling, Lambertian face lighting, and 4-wide SIMD scanline triangle rasterization (compiling to native `SIMD4<Float>` on Swift).
- **16-byte Bayer ordered dither (`UInt8x16`)**: Packs the 4×4 Bayer threshold matrix into a single `UInt8x16` vector for flat-shaded 1-bit editorial stippling, paired with 1px Bresenham polygon perimeter edges and a floating dithered ground shadow.
- **Dirty-rect RLE framebuffer**: Clears and scans only the tight dirty bounding box and merges horizontal ink spans into minimal `fillRect` calls.
- **Ultra-thin hosts**:
  - Web host ([web/main.mjs](web/main.mjs)): ~45 lines over `CanvasRenderingContext2D` + pointer events.
  - SwiftUI host ([swift/Sources/SolidApp/App.swift](swift/Sources/SolidApp/App.swift)): ~85 lines over SwiftUI `Canvas` + `TimelineView` + hover/drag gestures.

## Interaction

- **Idle**: Slow, steady architectural rotation with gentle floating breath.
- **Move cursor**: Studio lamp follows your pointer, shifting each facet's 1-bit Bayer density in real time.
- **Drag**: Grab and spin the polyhedron directly with smooth angular inertia on release.
- **Click**: Elastic spring pop to cycle shapes (**Cube → Octahedron → Icosahedron**).

## Build & Run

Regenerate JS and Swift from [meta/Solid.meta](meta/Solid.meta):

```sh
./examples/solid/build.sh
```

Run `./examples/build.sh` to generate all examples together.

Run on Web:

```sh
python3 -m http.server 8080 --directory examples/solid/web
# Open http://localhost:8080
```

Run native macOS SwiftUI app:

```sh
cd examples/solid/swift
swift run
```
