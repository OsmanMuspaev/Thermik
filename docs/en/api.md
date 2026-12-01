# Public API

**English** · [Русский](../ru/api.md)

The goal: the fewest lines for typical tasks. This page describes the API as it exists in
v0.2.0; names may still change until v1.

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

The same program is `crates/thermik/examples/load_model.rs`: ten non-empty, non-comment lines.
The number is measured in [metrics](metrics.md), not promised.

## What v0.2.0 contains

| Call | What it does |
| --- | --- |
| `App::new()` | An application with a 1280 by 720 window and an empty scene |
| `.window(title, width, height)` | Sets the title and the size in logical pixels |
| `.scene(|scene| ...)` | Describes the scene; the closure cannot fail |
| `model(path)` | A glTF model, resolved as described below |
| `.spin(radians_per_second)` | Turns the model around its Y axis every frame |
| `.layer(number)` | Draw layer; higher layers cover lower ones |
| `camera()` | The scene camera, looking at the origin |
| `.at(x, y, z)` | Places the camera at an eye position |
| `scene.add(item)` | Adds a model or a camera, returns its entity |
| `.run()` | Loads the assets, opens the window and runs until it closes |

`thermik::prelude` brings `App`, `model`, `camera`, `Error` and `Result` in one line. Nothing in
the prelude requires another crate to be named.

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
5. **Units are in the names.** `spin(radians_per_second)`, `at(x, y, z)`, `width`, `height`. No
   bare numbers where the unit is not obvious.
6. **No global state.** Two `App` instances in one process do not interfere: the scene, the asset
   cache and the renderer belong to the instance.

## Assets and paths

- A relative model path is resolved against the engine's `examples/assets` directory. The path is
  anchored at compile time to `CARGO_MANIFEST_DIR` of the crate that ships the examples, so
  `cargo run --example load_model` works from any working directory.
- An absolute path is used as written, which is how an application points at its own files in
  v0.2.0. A configurable asset root arrives with the asset pipeline.
- A missing file stops the run before the window opens and names the full path that was searched,
  not just the file name.

## Deliberately absent

- `light::sun()` and any lighting: M3. A call that changes nothing on screen would be worse than
  no call.
- A general per-frame update callback, several cameras, 2D drawing, animation and physics: each
  arrives with the milestone that needs it.

## Escape hatch

The high-level API is not a cage. The crates behind it are re-exported (`thermik::render`,
`thermik::core` and the rest), and the renderer accepts an extracted frame directly. This access
is documented as public API. See [architecture](architecture.md#escape-hatch).

## Stability

Until v1, the API may change in any release. After v1, breaking changes follow the versioning
rule in [workflow](workflow.md#releases). Deprecations are announced one minor release before
removal.
