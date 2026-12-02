# Thermik

**English** · [Русский](README.ru.md)

A 2D/3D game engine written in Rust. macOS first, other platforms later. A small API with
sensible defaults, and every claim about performance backed by a measurement.

> **Status: pre-alpha.** The engine loads a glTF model and draws it through a public API in ten
> lines: a window, a model, a camera, an orbit camera on the mouse, and a model that turns. The
> scene is lit by a sun with a shadow map and by point lights, and materials are
> metallic-roughness PBR. The renderer is upscaler-ready: it shades into linear HDR, writes motion
> vectors, jitters the projection and can render at a reduced scale. Since v0.6.0 the engine also
> instances, culls, selects LOD and tunes resolution and shadows on its own, explaining every
> decision in the F3 panel. Scene, assets and renderer are separate crates. See the
> [roadmap](docs/en/roadmap.md).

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

The public API is the way to run a model:

```bash
cargo run --example load_model
```

A 1280×720 window titled `Load model` opens with the test model — a textured cube and a plain
panel under one root — turning on a dark background. Drag with the left mouse button to orbit the
camera, scroll to move it closer or further, use the arrow keys to turn it without the mouse, and
press `Escape` to close the window.

The whole program is ten non-empty lines without comments, and the count is measured in
[metrics](docs/en/metrics.md):

```rust
use thermik::prelude::*;

fn main() -> thermik::Result<()> {
    App::new()
        .window("Load model", 1280, 720)
        .scene(|scene| {
            scene.add(model("cube.glb").spin(0.6));
            scene.add(camera().at(0.0, 2.0, 5.0));
        })
        .run()
}
```

`cargo run --example cube` stays as the low-level check of the platform and the renderer: it
draws a cube without the public API.

A second example shows the lighting path:

```bash
cargo run --example many_lights
```

A floor, a metal sphere, a plastic cube and a glossy torus stand under one sun, which casts a
shadow, and three coloured point lights, each one visibly lighting the surface nearest to it.
Setting `THERMIK_BENCH=1` prints the frame-time summary when the window closes; the recorded
numbers are in [metrics](docs/en/metrics.md).

A third example is the automatic-tuning reference scene:

```bash
cargo run --example auto_tuning
THERMIK_MANUAL=1 cargo run --example auto_tuning
```

It draws 3000 identical toruses, some behind the camera and some far away, with a floor and a sun.
The first command lets the engine instance, cull and simplify them; `THERMIK_MANUAL=1` turns every
automatic decision off, including adaptive resolution and the shadow budget. Set
`THERMIK_OBJECT_COUNT` to change the load. The on/off numbers for this scene are in
[metrics](docs/en/metrics.md#recorded-measurements).

Set `THERMIK_FRAMES` to close the window by itself after that many frames, which is how a
milestone is checked without a person watching it:

```bash
THERMIK_FRAMES=120 cargo run --example load_model
```

## Reduced resolution and debug views

Two more environment variables change what the renderer produces:

| Variable | Value | Effect |
| --- | --- | --- |
| `THERMIK_SCALE` | `1.0` (default), `0.67` | Render the scene at that fraction of the window and upscale with a bilinear filter. Depth and motion vectors follow the reduced size. Setting it is a manual fix: automatic quality will not change the scale, though it still manages the shadow budget. |
| `THERMIK_DEBUG` | `motion`, `depth` | Replace the final image with the motion vectors (direction in red and green, zero grey) or with linearized depth (near white, far black). |
| `THERMIK_MANUAL` | `1` | In `auto_tuning`, call `.manual()` and disable every automatic decision. The engine itself does not read this variable. |

```bash
THERMIK_SCALE=0.67 cargo run --example many_lights
THERMIK_DEBUG=motion cargo run --example load_model
```

At `0.67` the image is softer and slightly more stepped than at `1.0`. That is the placeholder for
the upscaler of M7, not an upscaler: temporal accumulation arrives with it.

## Diagnostics overlay

Press **F3** in any example to open the diagnostics panel; press it again to close it. The panel
starts closed and no source change is needed — the ten-line `load_model` example works as it is.

The panel shows the CPU time of the `input`, `update`, `extract` and `render` stages, the full
frame interval, and the time of every render graph pass. Each pass carries its source: `gpu` for a
real timestamp pair on an adapter that can write one, or `cpu encode` for the time spent encoding
the pass on the CPU. The two are never mixed into one column. On this machine the adapter advertises
`TIMESTAMP_QUERY` but not the encoder feature needed to write it, so the panel honestly shows
`cpu encode`; the evidence and the reasoning are in [rendering](docs/en/rendering.md#gpu-timing-on-macos).

Under the timings are draw calls, objects, triangles, point lights, the render scale and shadow
budget, the automation mode and target FPS, culling/instancing/LOD counters and the last
decisions. Each decision names its frame, feature, reason and before/after state. With
`manual()` the log is empty. The panel is a pass of the graph, not a branch in the scene shader.
For an A/B run,
`THERMIK_OVERLAY=1` starts with it open; its measured overhead is in
[metrics](docs/en/metrics.md#recorded-measurements).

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
