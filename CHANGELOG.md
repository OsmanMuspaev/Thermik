# Changelog

All notable changes to Thermik. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project follows
[Semantic Versioning](https://semver.org/).

A release is cut by merging `dev` into `main` with a merge commit and tagging it; see
[workflow](docs/en/workflow.md#releases). Entries are written by hand from the `feat` and `fix`
commits since the previous tag, in terms of what a user can see — not in terms of tasks done.

**Current milestone:** M2 — Engine structure. See [roadmap](docs/en/roadmap.md).

## [Unreleased]

Nothing yet.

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
