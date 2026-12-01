# Public API

**English** · [Русский](../ru/api.md)

The goal: the fewest lines for typical tasks. Everything below is a **draft**, not a final API;
names may change until v1.

## Shape

```rust
use thermik::prelude::*;

fn main() {
    App::new()
        .window("My game", 1280, 720)
        .scene(|scene| {
            scene.add(model("tree.glb"));
            scene.add(camera().at(0.0, 2.0, 5.0));
            scene.add(light::sun());
        })
        .run();
}
```

## Requirements

- A working application with a model and a camera is no longer than about 10–15 lines. This is
  a target, measured in [metrics](metrics.md), not a slogan.
- Defaults are reasonable: without any tuning the result is a correct image.
- Every automatic decision can be overridden explicitly:

```rust
scene.add(model("hero.glb").lod(Lod::Off));  // no simplification for the main character
app.quality().target_fps(60);                // target for adaptive quality
app.quality().manual();                      // turn automatic tuning off entirely
```

## Rules the API follows

1. **Builder for setup, methods for runtime.** Configuration chains; per-frame calls are plain
   methods that take `&mut self`.
2. **Nothing hidden behind a second entry point.** If a feature needs `use` of another crate to
   work, it belongs in the facade or in the prelude.
3. **Errors are values, not panics.** Setup functions return `Result`; the `App::run` loop
   reports a failed frame through a handler rather than aborting. Panics are reserved for
   programmer errors the type system cannot catch.
4. **Explicit beats clever.** `lod(Lod::Off)` is better than a boolean flag whose meaning has to
   be looked up.
5. **Units are in the names.** `target_fps`, `at(x, y, z)`, `timeout_ms`. No bare numbers where
   the unit is not obvious.
6. **No global state.** Two `App` instances in one process must not interfere. This is what makes
   tests and benchmarks honest.

## Escape hatch

The high-level API is not a cage. The native objects are reachable from the `App` and from a
render pass, and this access is documented as public API. See
[architecture](architecture.md#escape-hatch).

## Stability

Until v1, the API may change in any release. After v1, breaking changes follow the versioning
rule in [workflow](workflow.md#releases). Deprecations are announced one minor release before
removal.
