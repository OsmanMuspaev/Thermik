# Public API

**English** · [Русский](../ru/api.md)

The goal: the fewest lines for typical tasks. This page describes the API as it exists in
v0.6.0; names may still change until v1.

## Shape

```rust
use thermik::prelude::*;

fn main() -> thermik::Result<()> {
    App::new()
        .window("My game", 1280, 720)
        .scene(|scene| {
            scene.add(model("cube.glb").spin(0.6));
            scene.add(camera().at(0.0, 2.0, 5.0));
        })
        .run()
}
```

The scene declares no light, so the engine adds one sun with its default direction, colour and
intensity. Without it the model would be black, and a black screen reads as a broken engine rather
than a choice.

The same program is `crates/thermik/examples/load_model.rs`: ten non-empty, non-comment lines.
The number is measured in [metrics](metrics.md), not promised.

## What v0.6.0 contains

| Call | What it does |
| --- | --- |
| `App::new()` | An application with a 1280 by 720 window and an empty scene |
| `.window(title, width, height)` | Sets the title and the size in logical pixels |
| `.scene(|scene| ...)` | Describes the scene; the closure cannot fail |
| `.manual()` | Turns off instancing, culling, LOD and adaptive quality for this app |
| `.target_fps(fps)` | Target frame rate in frames per second; 60 by default |
| `model(path)` | A glTF model, resolved as described below |
| `.at(x, y, z)` | Places the model's origin at a point in world units |
| `.scale(factor)` | Uniform size multiplier; one is the size in the file |
| `.rotate_y(radians)` | Turns the model around its own Y axis |
| `.spin(radians_per_second)` | Turns the model every frame, on top of its placement |
| `.layer(number)` | Draw layer; higher layers cover lower ones |
| `.auto_lod(enabled)` | Opt one model out of automatic LOD with `false`; `true` is the default |
| `camera()` | The scene camera, looking at the origin |
| `.at(x, y, z)` | Places the camera at an eye position |
| `light::sun()` | The scene's directional light, white from above by default |
| `.direction(x, y, z)` | Direction the light travels, toward the scene |
| `.color(r, g, b)` | Linear RGB colour |
| `.intensity(multiplier)` | Brightness multiplier, not a physical unit |
| `light::point()` | A point light at the origin, fading to nothing at its radius |
| `.at(x, y, z)` | Places a point light in world units |
| `.radius(world_units)` | Distance at which the point light reaches zero |
| `scene.add(item)` | Adds a model, a camera or a light, returns its entity |
| `.run()` | Loads the assets, opens the window and runs until it closes |

One sun and up to eight point lights reach the shader. Further point lights are ignored rather
than silently shifting the uniform data, and several suns are not supported in v0.6.0.

**F3** toggles the diagnostics panel; it is off at startup. No build call is involved, so the
example above stays ten lines. `THERMIK_OVERLAY=1` starts with the panel open, which is how the
benchmark in [metrics](metrics.md#recorded-measurements) takes its A/B runs. The panel shows the
four CPU frame stages, the full frame interval, every graph pass with its `gpu` or `cpu encode`
source, draw calls, objects, triangles, point lights, the render scale and shadow budget, the
automation mode and target FPS, culling/instancing/LOD counters and the last decisions. With
`manual()` the log is empty. It is a pass of the render graph, not a branch in the scene shader,
and it uses an in-tree 5 by 7 ASCII atlas. See [features](features.md#why-is-it-slow-overlay).

`thermik::prelude` brings `App`, `model`, `camera`, `light`, `Error` and `Result` in one line.
Nothing in the prelude requires another crate to be named.

## Rules the API follows

1. **Builder for setup, methods for runtime.** Configuration chains; per-frame calls are plain
   methods. M2 ships one built-in motion, `spin`, instead of a general update callback: a callback
   system needs a reason beyond one example, and it arrives when a game needs it.
2. **Nothing hidden behind a second entry point.** If a feature needs `use` of another crate to
   work, it belongs in the facade or in the prelude.
3. **Errors are values, not panics.** Setup and `run()` return `thermik::Result`. A failed frame
   prints what went wrong, what to do, and ends the run with a non-zero exit code instead of
   aborting the process.
4. **Explicit beats clever.** `layer(2)` says more than a boolean flag whose meaning has to be
   looked up.
5. **Units are in the names.** `spin(radians_per_second)`, `target_fps`, `frame_ms`,
   `shadow_size`, `triangle_count`, `at(x, y, z)`, `width`, `height`. No bare numbers where the
   unit is not obvious.
6. **No global state.** Two `App` instances in one process do not interfere: the scene, the asset
   cache and the renderer belong to the instance.
7. **A default exists when its absence would look like a bug.** The camera, the sun and the
   exposure are filled in by the engine, because a scene without them is not dark, it is broken
   from the user's point of view. Declaring one replaces the default.

## Assets and paths

- A relative model path is resolved against the engine's `examples/assets` directory. The path is
  anchored at compile time to `CARGO_MANIFEST_DIR` of the crate that ships the examples, so
  `cargo run --example load_model` works from any working directory.
- An absolute path is used as written, which is how an application points at its own files in
  v0.3.0. A configurable asset root arrives with the asset pipeline.
- A missing file stops the run before the window opens and names the full path that was searched,
  not just the file name.

## Deliberately absent

- Normal maps, occlusion, emissive, image-based lighting and transparency: later milestones.
  v0.3.0 shades base colour, metallic and roughness only.
- A public exposure call: the renderer holds one exposure constant until a milestone needs the
  call. A setter that no example uses would be a guess about its shape.
- A general per-frame update callback, several cameras, several suns, 2D drawing, animation and
  physics: each arrives with the milestone that needs it.

## Escape hatch

The high-level API is not a cage. The crates behind it are re-exported (`thermik::render`,
`thermik::core` and the rest), and the renderer accepts an extracted frame directly. This access
is documented as public API. See [architecture](architecture.md#escape-hatch).

## Stability

Until v1, the API may change in any release. After v1, breaking changes follow the versioning
rule in [workflow](workflow.md#releases). Deprecations are announced one minor release before
removal.
