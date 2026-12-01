# Code style

**English** · [Русский](../ru/style.md)

The rules exist to keep the code boring to read. A reviewer should think about the change, not
about its formatting.

## Formatting

- `cargo fmt` with default settings, no `rustfmt.toml` unless there is a reason.
- `cargo clippy --all-targets -- -D warnings`. A warning is an error; suppressing one requires a
  comment explaining why.
- Maximum line width 100 characters.
- Import order: `std`, then external crates, then `crate`/`super`/`self`. `cargo fmt` groups them;
  do not hand-sort.

## Naming

| Item | Convention | Example |
| --- | --- | --- |
| Types, traits, enums | `UpperCamelCase` | `RenderGraph`, `LodLevel` |
| Functions, methods, modules | `snake_case` | `load_gltf`, `target_fps` |
| Constants, statics | `SCREAMING_SNAKE_CASE` | `MAX_LIGHTS` |
| Type parameters | Single capital or a role name | `T`, `Mat` |

Names carry units and intent: `timeout_ms`, `frame_budget_us`, `vertex_count`. `count` alone is a
question, `vertex_count` is an answer.

Booleans read as assertions: `is_ready`, `has_shadow_pass`, `supports_timestamps`.

## Comments

A comment explains **why**. The code already says what.

Rules:

- **Short and to the point.** One or two lines. A comment longer than the code it describes is a
  smell.
- **English only**, like the code and the commit messages. Russian lives in `docs/ru/`.
- **No narration.** `// increment i` is noise. `// skip the first sample: it includes shader
  compilation` is a comment.
- **No commented-out code.** Git remembers it. If it might be needed, it belongs in a branch.
- **TODO needs an owner and a reason:** `// TODO(#142): replace with a persistent buffer once the
  allocator is in place`. A bare `TODO` is not allowed.
- **Public items get rustdoc**, one summary line, then details only where a reader would
  otherwise guess wrong. Document panics, errors and `unsafe` invariants.
- **`unsafe` blocks get a `// SAFETY:` comment** stating the invariant that makes them sound. No
  exceptions.
- **Do not cite the task tracker for things the code should say itself.** "Implements issue 42"
  ages badly; explain the behaviour instead.

```rust
// Bad: repeats the code
// loop over the lights
for light in &self.lights {

// Good: explains a decision that is not visible in the code
// The shadow pass must run before the main pass, otherwise the
// depth comparison reads last frame's map and shadows lag by a frame.
shadow_pass.run(&mut graph);
```

## Error messages

An error message answers three questions, in this order:

1. **What happened** — the fact, without jargon.
2. **Why** — the cause, when it is known.
3. **What to do** — the concrete next step, naming the function to call.

```
Error: the scene has no camera, so there is nothing to show.
What to do: add scene.add(camera()).
```

Rules:

- Address the reader as "you" and use the imperative for the action.
- Name the actual path, format or value that failed, not "the file".
- Never say "invalid input" when the specific problem is known.
- Lowercase, no exclamation marks, no "Oops".
- No advice that might be wrong. If the engine does not know the cause, it says what it knows.

## Code organisation

- **One public type per file** when the type is non-trivial; small helper types may share a file
  with their owner.
- **Visibility is minimal.** `pub(crate)` before `pub`. Anything `pub` in a crate is API and
  carries the stability promise.
- **No dead code.** `#[allow(dead_code)]` is a temporary marker with a TODO, not a way of life.
- **No `unwrap` in library code** except where the invariant is proven on the line above and
  stated in a comment. Tests may `unwrap` freely.
- **Panics are for programmer errors**, not for runtime conditions. Runtime conditions return
  `Result`.

## Tests

- Test names describe the behaviour, not the function: `missing_camera_produces_actionable_error`,
  not `test_1`.
- A test that checks an error message asserts on the actionable part, not the whole string, so
  wording can improve without breaking the suite.
- Bug fixes come with a test that fails before the fix. A fix without a test is a fix that will
  come back.
