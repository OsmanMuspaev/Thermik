# Changelog

All notable changes to Thermik. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project follows
[Semantic Versioning](https://semver.org/).

A release is cut by merging `dev` into `main` with a merge commit and tagging it; see
[workflow](docs/en/workflow.md#releases). Entries are written by hand from the `feat` and `fix`
commits since the previous tag, in terms of what a user can see — not in terms of tasks done.

**Current milestone:** M7 — Upscaler. See [roadmap](docs/en/roadmap.md).

## [Unreleased]

The automatic-tuning milestone is closed in 0.6.0; no further user-visible change is recorded yet.

## [0.6.0] - 2026-12-02

### Added

- Automatic tuning is on by default. The engine groups identical meshes into instance draws while
  keeping shadows and motion vectors per instance, culls objects outside the camera frustum,
  switches distant meshes to generated coarse geometry and steps render scale and shadow budget
  against `App::target_fps(fps)`, which defaults to 60 fps.
- Every automatic action is visible in the F3 panel with its frame, feature, plain-language reason
  and before/after state. Culling, instancing and LOD are aggregated once per frame. The log
  belongs to the application, so two apps in one process do not share decisions.
- `App::manual()` turns off instancing, culling, LOD, adaptive resolution and the shadow budget,
  returns the shadow map to 2048 and leaves the decision log empty. `ModelSpec::auto_lod(false)`
  keeps one model at full detail. Setting `THERMIK_SCALE` fixes the render scale while leaving the
  shadow budget automatic.
- The `auto_tuning` example draws 3000 repeated objects with some behind the camera and some far
  away. `THERMIK_MANUAL=1` runs the same scene with every automatic decision off.
- `thermik-auto` holds the pure controller, frustum, instancing and LOD logic with no GPU, window
  or ECS dependency.

### Changed

- Cell shading draws batches through an instance buffer. Material factors are per batch; model,
  normal matrix and previous model are per instance, and the entity id remains the history key.
- The directional shadow map now uses a managed budget of 2048, 1024 or 512 instead of a fixed
  2048. Transient targets are reused across the discrete scale changes.
- The overlay shows automation mode, target FPS, scale, shadow budget, instancing/culling/LOD
  counters and recent decisions instead of the old `M6 not in this build` line. Advice now asks
  for automation to be enabled only when it is actually off.
- The on/off benchmark on the 3000-object reference scene records a 16.65 ms median with
  automation and 48.13 ms without it, over three runs per state with presented counts. The first
  attempt at 600 objects showed no difference and was replaced by a heavier scene rather than
  reported as a gain. See [metrics](docs/en/metrics.md#recorded-measurements).

## [0.5.2] - 2026-12-02

### Fixed

- `THERMIK_BENCH` printed a median from one or two presented frames. A run now needs at least
  three intervals after the one-second warmup; otherwise it prints `nothing measured` together
  with the presented count. The measurement protocol and the verification checklist say so.
- GPU pass timing could apply one frame's pass names to another frame's readback when the map
  arrived late. Each frame's names now move into the readback slot they were written for, and a
  test checks that a late readback keeps them.

## [0.5.1] - 2026-12-02

### Fixed

- The diagnostics panel aborted the application when it was switched on. With `THERMIK_OVERLAY=1`,
  or `F3` in a running example, the first frame failed validation and the process exited with code
  101: the tone map and both debug views were built only for the surface format, while the panel
  sends that pass into the `Rgba16Float` target `COMPOSED`. Each of the three now has a variant
  built for that target, and the target and the pipeline come from one value so they cannot
  disagree. A test compares that choice with the format the graph allocates, which the graph test
  alone could not see.
- The benchmark counted frames that never reached the display, so a run whose window was not
  presented reported the CPU loop as a frame time. An interval is now recorded only after a frame
  is presented, the summary prints `presented N/M`, and a run that presented nothing says so
  instead of printing a median.
- Per-pass GPU timing could label a late readback with another frame's passes: the pass names were
  cleared every frame while the single readback buffer was still in use. The names now travel with
  the buffer they were written for, and three buffers can be in flight.

### Changed

- The overlay overhead row was measured again with the window presented: 1199 of 1200 frames in
  each of six runs, median difference 0.01 ms. At 60 Hz both states sit on the refresh interval,
  so that difference is the rounding of the interval rather than the panel's cost; the row records
  what it shows and the earlier 0.07 against 0.08 ms figure is withdrawn as invalid.

## [0.5.0] - 2026-12-02

### Added

- `F3` opens a diagnostics panel in any example. It shows CPU time for the four frame stages and
  the full frame interval, every render graph pass with its source (`gpu` or `cpu encode`), draw
  calls, objects, triangles, point lights, resolution, the automation state and advice derived
  from the measured numbers. No new public call was added, so `load_model` is still ten lines.
- Per-pass timing. On an adapter that can write timestamps, a query pair surrounds each pass and
  the panel prints `gpu`; this machine cannot write them, so it prints CPU encode time labelled
  `cpu encode` instead of presenting a wait as GPU work.
- A second graph form for the panel: the final pass writes linear colour into `COMPOSED`, and an
  overlay pass reads it and writes the sRGB surface. With the panel closed the M4 graph is
  unchanged. Both forms pass the input and output check, and the text uses a small built-in ASCII
  atlas with no new dependency.
- An error catalogue with a test for every case. A missing external image now names the image and
  the model; a shader compile failure names its line and returns an error instead of aborting; an
  oversized texture is rejected against the device limit before upload.

### Changed

- Advice is generated from the frame's own numbers: repeated models and many draw calls, a slow
  median at full scale, a real point-light counter, a large object count. Without supporting data
  the panel prints no advice. Automation itself is still absent; the panel says so.
- The overlay's overhead is recorded in [metrics](docs/en/metrics.md): median difference 0.01 ms
  of full frame time, under the 1 ms limit. The window could not be presented during the run, so
  the caveat is written next to the number.

## [0.4.0] - 2026-12-02

### Added

- The frame runs through a render graph: every pass declares what it reads and writes, the graph
  orders the passes and checks that each input has a writer, and intermediate targets are pooled
  and reused between frames. A pass that reads a texture nobody writes stops the frame with an
  error naming both, instead of drawing a black image.
- The scene shades into a linear `RGBA16Float` target, and exposure, ACES tone mapping and the
  dither moved to a final pass. Bright values survive until the upscaler's insertion point, and
  the picture is unchanged from 0.3.0.
- Motion vectors for static and moving geometry, written into an `RG16Float` target at render
  resolution: current minus previous in NDC, Y up, zero for an object with no history and after a
  resize. The vectors ignore the camera jitter.
- A jittered projection: eight Halton points, at most half a pixel of render resolution, applied
  in clip space. The motion pass uses the unjittered matrix.
- `THERMIK_SCALE` renders the scene at a fraction of the window and upscales with a bilinear
  filter that samples at output pixel centres, so a non-integer scale does not drift. The shadow
  map stays 2048.
- `THERMIK_DEBUG=motion` and `THERMIK_DEBUG=depth` replace the final image with a motion-vector or
  depth view. Both are passes of the graph, not branches in the scene shader.
- Frame time of `many_lights` at scale 1.0 and 0.67 recorded in [metrics](docs/en/metrics.md).

### Changed

- The scene pass no longer tone maps; the final pass writes linear colour and the sRGB surface
  performs the only encode in the frame.
- A window opened with `THERMIK_BENCH` stays above other applications. macOS stops presenting an
  occluded window at the display rate, and the frame-time summary would otherwise measure the
  loop instead of the frame.

M4 — Upscaler-ready is closed.

## [0.3.0] - 2026-12-02

### Added

- Materials are metallic-roughness PBR: a metal tints its highlight with its base colour and loses
  the diffuse response, while roughness decides how wide that highlight is, driven by the base
  colour and the packed metallic-roughness texture of a glTF file. Each texture is read in the
  colour space it is meant for, so a roughness map is not gamma-corrected as if it were a
  photograph.
- A sun and up to eight point lights, each one a scene entity made by `light::sun()` or
  `light::point()`. Point lights fall off with the inverse square and end smoothly at their radius
  instead of stopping at a visible sphere; a hemisphere ambient term keeps the unlit side of an
  object from going black.
- The sun casts a shadow from a 2048×2048 map fitted to the scene, softened by a 3×3 filter.
  Surfaces outside the map are lit rather than dark, so nothing turns black at the edge of the
  scene.
- ACES tone mapping with a fixed exposure, so a bright light rolls off to white instead of clipping
  to a flat patch, and a small dither that keeps the sky-facing gradients free of bands.
- `.at()`, `.scale()` and `.rotate_y()` on models and the camera, so a scene is composed by placing
  objects where they belong instead of by editing transforms by hand.
- `cargo run --example many_lights`: a floor, a metal sphere, a plastic cube and a glossy torus
  under one sun and three coloured point lights. `THERMIK_BENCH=1` prints the frame-time summary on
  exit; the recorded numbers are in [metrics](docs/en/metrics.md).

### Changed

- `load_model` is still ten lines. A scene that declares no light is lit by a default sun, so the
  short example did not grow a lighting section.
- The renderer requires an sRGB surface format. An adapter that offers none stops the run with a
  clear error rather than drawing a washed-out or double-corrected picture.

M3 — Light and materials is closed.

## [0.2.0] - 2026-12-02

### Added

- A model from a glTF file reaches the screen through the public API in ten lines: `App`, `Scene`,
  `model()`, `camera()` and a prelude. `cargo run --example load_model` opens a window with the
  test model turning, and the camera orbits with the mouse, the wheel or the arrow keys. The line
  count is measured in [metrics](docs/en/metrics.md).
- A scene with transforms, parent-child hierarchy, draw layers and a camera as an entity, built on
  a small ECS of the engine's own. Two applications in one process share no state.
- An asset store with a cache: a model requested twice is read from disk once. A missing file
  stops the run before the window opens and names the full path that was searched.
- glTF import of meshes, indices, normals, texture coordinates, materials and textures, including
  node hierarchy and several primitives in one model.
- A renderer that draws an extracted frame: per-object transforms, base colour, textures, depth
  and draw layers. It no longer depends on the windowing crate.

### Changed

- The M1 prototype is gone. `cargo run --example cube` remains as the low-level check of the
  platform and the renderer.
- `light::sun()` moved to M3: M2 has no lighting, and a call that changes nothing on screen would
  be worse than no call.

M2 — Engine structure is closed.

## [0.1.1] - 2026-12-02

### Fixed

- The arrow keys turn the camera at a steady speed while they are held. They used to move it by
  one step per key event, which meant waiting out the system's repeat delay and then moving in
  stutters, because the repeat rate is not the frame rate.

## [0.1.0] - 2026-12-01

### Added

- Documentation in English and Russian: vision and scope, architecture, public API, features,
  rendering, roadmap, metrics, workflow, code style, licensing, risks.
- Repository conventions: Conventional Commits, linear `dev`, release-only `main`.
- CI: pull request title format, English/Russian documentation mirror check, Rust checks.
- License: PolyForm Small Business 1.0.0.
- The groundwork: the engine builds as a workspace of ten crates on one pinned toolchain, and
  `cargo fmt`, `clippy`, `test` and `doc` pass locally — the exact sequence CI runs. Versions of
  `wgpu`, `winit`, `rapier3d`, `gltf` and `glam` are pinned and recorded in
  [architecture](docs/en/architecture.md#pinned-versions), so no later milestone argues about
  tooling.
- A probe that reports what a machine's GPU offers and whether its timestamp queries can be
  written, kept with the renderer so any machine can answer for itself.
- The first frame. `cargo run --example cube` opens a 1280×720 window in which a cube turns on a
  dark background, each side its own colour, nearer sides hiding the ones behind them. Dragging
  with the left button orbits the camera, the wheel moves it closer or further, the arrow keys turn
  it without the mouse, and `Escape` or the close button ends the run without a panic. Setting
  `THERMIK_FRAMES` closes the window after that many frames, so the milestone can be checked
  without a person watching it.

### Changed

- Two questions turned into answers with evidence behind them. GPU timing on Apple silicon is a
  known problem rather than an open one: timestamp queries are advertised and rejected on write.
  MetalFX is reachable through `wgpu-hal`, at a price written down next to it. Both are in
  [rendering](docs/en/rendering.md).
- The repository is no longer documentation only: there is code to run, and the README says how.

M0 — Groundwork is closed.

M1 — First frame is closed.
