# Thermik

**English** · [Русский](README.ru.md)

A 2D/3D game engine written in Rust. macOS first, other platforms later. A small API with
sensible defaults, and every claim about performance backed by a measurement.

> **Status: pre-alpha.** The engine has its first frame: a window with a rotating cube, an orbit
> camera and a depth buffer, and nothing more. The rest of the repository is still design
> documentation. See the [roadmap](docs/en/roadmap.md).

## What it aims to be

- **Simple on the surface.** A window, a model and a camera in about ten lines of code.
- **Automatic where it matters.** Instancing, culling, LOD and adaptive quality are on by
  default, and each decision can be overridden with one call.
- **Transparent.** The engine shows what it decided and why, instead of silently changing
  the picture.
- **Honest.** Unsupported things produce a clear message, not a black screen.
- **Escape hatches.** When the high-level API is not enough, you can drop to the native
  graphics API without leaving the engine.

The order of priorities is deliberate: **clarity first, stable frame time second, image
quality third.** When they conflict, the higher one wins.

## Documentation

All documentation is written in English and Russian. Each page has a language switch at the
top, and the two trees mirror each other file by file.

| Document | Contents |
| --- | --- |
| [Documentation index](docs/en/index.md) | Entry point and reading order |
| [Vision and scope](docs/en/vision.md) | What the engine is, its principles, what v1 includes |
| [Architecture](docs/en/architecture.md) | Layers, crate layout, render graph, stack |
| [Public API](docs/en/api.md) | API goals and shape |
| [Features](docs/en/features.md) | The differentiating features in detail |
| [Rendering](docs/en/rendering.md) | Renderer design and upscaler preparation |
| [Roadmap](docs/en/roadmap.md) | Milestones, their task lists and exit criteria |
| [Metrics](docs/en/metrics.md) | How success is measured |
| [Workflow](docs/en/workflow.md) | Branches, commits, pull requests, releases, CI |
| [Code style](docs/en/style.md) | Formatting, naming, comments |
| [Risks and open questions](docs/en/risks.md) | What can go wrong and what is still undecided |

## Requirements

- Rust (stable toolchain, edition 2021 or newer)
- macOS on Apple Silicon is the primary target for v1

## Building

The first milestone is a prototype, not an engine API yet, so the way to run it is an example:

```bash
cargo run --example cube
```

A 1280×720 window titled `Thermik` opens with a cube turning on a dark background. Drag with the
left mouse button to orbit the camera, scroll to move it closer or further, use the arrow keys to
turn it without the mouse, and press `Escape` to close the window.

Set `THERMIK_FRAMES` to close the window by itself after that many frames, which is how the
milestone is checked without a person watching it:

```bash
THERMIK_FRAMES=120 cargo run --example cube
```

## Contributing

Read [workflow](docs/en/workflow.md) before opening a branch. Short version: work happens in
a short-lived branch, merged into `dev` with a linear history; `main` only receives release
merges.

## License

[PolyForm Small Business 1.0.0](LICENSE). Free to use, including in commercial games, as long as
your company has fewer than 100 people and less than 1,000,000 USD revenue in the prior tax year.
Above that threshold a commercial license is required. No royalties and no revenue reporting at
any level.

This is not an OSI open source license: the code is source-available. The plain-language version
is in [Licensing](docs/en/licensing.md).
