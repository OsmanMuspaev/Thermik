# Changelog

All notable changes to Thermik. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project follows
[Semantic Versioning](https://semver.org/).

A release is cut by merging `dev` into `main` with a merge commit and tagging it; see
[workflow](docs/en/workflow.md#releases). Entries are written by hand from the `feat` and `fix`
commits since the previous tag, in terms of what a user can see — not in terms of tasks done.

**Current milestone:** M1 — First frame. See [roadmap](docs/en/roadmap.md).

## [Unreleased]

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

### Changed

- Two questions turned into answers with evidence behind them. GPU timing on Apple silicon is a
  known problem rather than an open one: timestamp queries are advertised and rejected on write.
  MetalFX is reachable through `wgpu-hal`, at a price written down next to it. Both are in
  [rendering](docs/en/rendering.md).

M0 — Groundwork is closed.
