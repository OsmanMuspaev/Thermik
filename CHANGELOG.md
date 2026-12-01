# Changelog

All notable changes to Thermik. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project follows
[Semantic Versioning](https://semver.org/).

A release is cut by merging `dev` into `main` with a merge commit and tagging it; see
[workflow](docs/en/workflow.md#releases). Entries are written by hand from the `feat` and `fix`
commits since the previous tag, in terms of what a user can see — not in terms of tasks done.

**Current milestone:** M4 — Upscaler-ready. See [roadmap](docs/en/roadmap.md).

## [Unreleased]

Nothing yet.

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
