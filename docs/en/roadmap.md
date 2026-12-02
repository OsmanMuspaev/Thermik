# Roadmap

**English** · [Русский](../ru/roadmap.md)

The order of work. A milestone is a shippable state, not a folder of tasks: it ends with a tag, a
changelog entry and a demo that someone can run.

Sizes are relative, not promises: **S** — a few evenings, **M** — a couple of weeks of evenings,
**L** — about a month. They show which milestones are heavy; they do not predict dates.

## How we move

1. **One milestone at a time.** Nothing from the next milestone starts before the current one is
   closed, except a spike that unblocks it.
2. **A milestone closes when its exit criteria are demonstrable by a command**, not when the code
   looks finished.
3. **Closing means**, in this order: exit criteria met → documents updated → numbers recorded in
   [metrics](metrics.md) → changelog entry → tag.
4. **Scope is cut, never stretched.** If a milestone drags, the extra work moves to
   [deferred](#deferred), not to a later end date.
5. **The API may break freely until 1.0.** After 1.0 the versioning rule in
   [workflow](workflow.md#versioning) applies.

## Critical path

```
M0  groundwork                    no tag
 └─ M1  first frame                v0.1.0
     └─ M2  engine structure       v0.2.0
         └─ M3  light and materials    v0.3.0
             └─ M4  upscaler-ready      v0.4.0   cannot be skipped
                 └─ M5  diagnostics         v0.5.0
                     └─ M6  automatic tuning    v0.6.0   the reason the project exists
                         └─ M7  upscaler            v0.7.0
                             └─ M8  hot reload          v0.8.0
                                 └─ M9  physics and audio   v0.9.0
                                     └─ M10 stabilisation       v1.0.0
```

The chain is strictly sequential. There is one developer, and every milestone changes the
foundation the next one stands on. Parallel work is allowed only as a spike.

## M0 — Groundwork

**Size:** S. **Covers:** nothing from the original stage list. **Goal:** a workspace that builds,
checks itself and has its versions pinned, so no later milestone argues about tooling.

- [x] Workspace with the empty crates from [architecture](architecture.md)
- [x] `rust-toolchain.toml` pinning the stable toolchain
- [x] `cargo fmt` and `cargo clippy` configured, CI green for the first time
- [x] Spike: compatible versions of `wgpu`, `winit`, `rapier`, `gltf`, recorded in
      [architecture](architecture.md#pinned-versions)
- [x] Spike: GPU timestamp queries on Apple Silicon — available, accurate, what overhead
- [x] Probe binary that prints adapter information and supported features, kept next to the
      renderer so the result can be reproduced
- [x] Spike: MetalFX reachable through `wgpu-hal` — yes or no, and at what cost
- [x] Decide the math library, `glam` or `nalgebra`; record it in [risks](risks.md#open-questions)
- [x] Decide the benchmark harness: criterion, or a custom frame-time loop

**Exit criteria:** `cargo build`, `cargo clippy`, `cargo test` pass; CI is green, or — while no
remote exists — the exact command sequence CI runs passes locally; the version matrix, the math
decision and the harness decision are written down.

**What goes wrong here:** picking versions by copying a tutorial, then discovering three crates
disagree about `wgpu`. That is why the spike comes first and the code second.

## M1 — First frame

**Size:** M. **Covers:** stages 1–2. **Tag:** `v0.1.0`.

**Goal:** a window on macOS with a spinning cube, a controllable camera and a working depth
buffer. Nothing abstract, nothing reusable yet.

- [x] Window and surface through `winit`, clean shutdown
- [x] `wgpu` device, queue, swapchain, resize handling
- [x] Coloured triangle, then vertex and index buffers
- [x] Depth texture
- [x] Uniform buffer with model, view and projection matrices
- [x] Orbit or fly camera on keyboard and mouse
- [x] Example `cube`

**Exit criteria:** `cargo run --example cube` opens a window, the cube rotates, the camera
responds, resizing does not crash, and validation prints nothing with validation enabled.

**What goes wrong here:** surface and swapchain lifetimes on macOS, and a validation error that
takes an evening to read. Both are normal for a first renderer.

## M2 — Engine structure

**Size:** L. **Covers:** stage 3. **Tag:** `v0.2.0`.

**Goal:** a model from a glTF file appears on screen through the public API, in about fifteen
lines of user code. This is where the API is designed, and where the M1 prototype gets rewritten.

- [x] Split the code into the crates from [architecture](architecture.md), dependency rule enforced
- [x] Decide the ECS: own or an existing crate; record it in [risks](risks.md#open-questions)
- [x] Scene with transforms, hierarchy and draw layers, designed so 2D over 3D fits later
- [x] Asset loading with a cache, and a "file not found" error that names the path it searched
- [x] glTF import: meshes, materials, textures
- [x] Public `App`, `Scene`, `model()`, `camera()` and the prelude
- [x] Example `load_model`, with its line count recorded in [metrics](metrics.md)

`light::sun()` moved to M3: M2 has no lighting system, and a call that changes nothing on screen
would be worse than no call at all. The entry is in the M3 list.

**Exit criteria:** the example renders a glTF model in no more than 15 lines; the "Simplicity"
row in [metrics](metrics.md) has a real number instead of a target.

**What goes wrong here:** abstracting before the second use case exists. If a trait has one
implementation, it is not a trait yet.

## M3 — Light and materials

**Size:** M. **Covers:** stage 4. **Tag:** `v0.3.0`.

**Goal:** a scene with several objects and several lights looks correct, not merely lit.

- [x] PBR metallic-roughness material, read from glTF
- [x] Directional light with configurable direction and colour
- [x] Public `light::sun()`, wired to the directional light and its prelude entry
- [x] Point lights with distance attenuation, and the public `light::point()`
- [x] Shadow map for the directional light, one cascade
- [x] Tone mapping and gamma-correct output
- [x] Reference scene `many_lights` in `examples/`
- [x] Frame time of the reference scene measured and recorded in [metrics](metrics.md)

`light::point()` was added to the list while the milestone was open: the reference scene needs
point lights, and a public call that does nothing on screen would be worse than no call. Normal
maps, occlusion, emissive, image-based lighting and transparency are deliberately not part of M3;
each is separate work and arrives with the milestone that needs it.

**Exit criteria:** the reference scene looks correct next to a reference render; no banding;
shadows do not shimmer while the camera is still.

## M4 — Upscaler-ready

**Size:** M. **Covers:** stage 5. **Tag:** `v0.4.0`.

**Goal:** the renderer produces everything an upscaler needs. **This milestone cannot be
skipped**: retrofitting motion vectors and jitter means rewriting every pass that draws geometry.

- [x] Render graph: passes declare inputs and outputs, transient targets are reused
- [x] Extract step: the scene is read into renderer data without touching the ECS
- [x] Motion vector pass for dynamic and static geometry
- [x] Jittered projection matrix
- [x] Every pass renders correctly at any resolution, including non-integer scale
- [x] Debug view of motion vectors and depth
- [x] Tick off the checklist in [rendering](rendering.md#preparing-for-upscalers)

The extract step was already true when M2 split the renderer from the scene: `FrameData` is the
only thing the renderer sees. M4 confirms it rather than rebuilding it.

**Exit criteria:** the debug view shows plausible motion vectors for a moving object; rendering
at 0.67 scale and upscaling with a simple filter looks correct; the rendering checklist is fully
ticked.

**What goes wrong here:** "we will add vectors later". Later never comes, and the cost grows with
every pass added in between.

## M5 — Diagnostics

**Size:** M. **Covers:** stage 6. **Tag:** `v0.5.0`.

**Goal:** when something is slow or broken, the engine says why, in words a beginner understands.

- [x] CPU timing per frame stage
- [x] GPU timing per pass, using timestamp queries where available, with a documented fallback
- [x] Overlay on one key: pass timings, draw calls, objects, triangles, current automation state
- [x] Error catalogue from [features](features.md#clear-errors-and-hints), each entry with a test
- [x] Advice strings generated from the actual frame data

**Exit criteria:** every error in the catalogue is covered by a test; the overlay shows per-pass
time; the overlay's own overhead is measured and under 1 ms.

**Fixed after the release.** v0.5.0 shipped the panel unable to open: with `THERMIK_OVERLAY=1`
the first frame failed validation and the process exited with code 101, because the final
pipelines were built only for the surface format while the panel sends that pass into the
`Rgba16Float` target `COMPOSED`. v0.5.1 adds the HDR variants, so the panel draws and presents,
and the overhead row was measured again with the window presented: 0.01 ms median difference,
which at 60 Hz is the rounding of the refresh interval rather than the panel's cost. The 1 ms
limit is therefore not demonstrated by that measurement, and
[metrics](metrics.md#recorded-measurements) records what it does show.

v0.5.2 closes two gaps left by that note: a benchmark with fewer than three presented intervals
no longer prints a median, and the pass-name handoff in the GPU timestamp path has a test that
would fail if names were cleared globally. The 1 ms limit remains unconfirmed, as recorded in
[risks](risks.md#open-questions).

## M6 — Automatic tuning

**Size:** L. **Covers:** stage 7. **Tag:** `v0.6.0`.

**Goal:** the feature the project exists for. The engine turns on optimisations the developer did
not ask for, and can explain each one.

- [x] Instancing for identical meshes
- [x] Frustum culling
- [x] LOD selection from screen coverage, with a per-object override
- [x] Adaptive quality: resolution and shadow budget against a target frame rate
- [x] Per-decision log, visible in the overlay
- [x] One switch that turns the whole thing off
- [x] Benchmark comparing automation on and off on the reference scenes

**Exit criteria:** the difference between automation on and off on the reference scenes is
measured and recorded in [metrics](metrics.md); every decision appears in the log; `manual()`
disables everything.

**Closed in v0.6.0.** The engine groups identical objects into instance draws, culls by the
camera frustum, switches distant objects to generated coarse geometry and steps the render scale
and shadow budget against a target frame rate. Every step is written to the F3 log with the
reason and the before/after state. `manual()` removes all of it, including adaptive resolution
and the shadow budget, and leaves the log empty. The 3000-object reference scene measures a
16.65 ms median with automation and 48.13 ms without it; the three runs per state and their
presented counts are in [metrics](metrics.md#recorded-measurements).

**What goes wrong here:** automation that silently degrades the main character. Hence the
override, the log and the off switch — they are part of the feature, not polish.

## M7 — Upscaler

**Size:** M, and the riskiest milestone in the plan. **Covers:** stage 8. **Tag:** `v0.7.0`.

**Goal:** reduced-resolution rendering with an upscaler that actually gains frame rate.

- [ ] MetalFX through the native Metal objects behind `wgpu-hal`
- [ ] FSR as the fallback, selected when MetalFX is unavailable
- [ ] Integration at the graph position chosen in M4
- [ ] Comparison on the reference scenes: off, FSR, MetalFX

**Exit criteria:** a measured frame rate gain on a reference scene at comparable image quality;
the fallback path works on a machine without MetalFX.

**What goes wrong here:** this is the one milestone allowed to end differently than planned. If
MetalFX proves unreachable, ship FSR, write down why, and move on. The result is a working
upscaler either way.

## M8 — Hot reload

**Size:** S. **Covers:** stage 9. **Tag:** `v0.8.0`.

**Goal:** changing a shader, texture or model updates the picture without a restart.

- [ ] File watcher on the asset directories
- [ ] Shader recompilation without restarting the process
- [ ] Texture and model reload
- [ ] A broken shader shows an error overlay and keeps the last working version

**Exit criteria:** editing a shader updates the frame within a second; a syntax error in a shader
does not kill the app.

## M9 — Physics and audio

**Size:** S. **Covers:** stage 10. **Tag:** `v0.9.0`.

**Goal:** a scene with things that fall, collide and make noise.

- [ ] `rapier` behind a thin wrapper, no physics types in the public API
- [ ] Fixed timestep wired into the frame lifecycle
- [ ] Audio: load, play, volume, positional sound
- [ ] Example `physics_playground`

**Exit criteria:** objects fall and collide; physics behaves the same at 30 and 144 FPS; sound
starts and stops with the scene.

## M10 — Stabilisation

**Size:** M. **Covers:** the gap between "works" and "1.0". **Tag:** `v1.0.0`.

**Goal:** the promises in the README are true and reproducible.

- [ ] API review: every public item has rustdoc, nothing is `pub` that should be `pub(crate)`
- [ ] An example for every feature a user touches
- [ ] A benchmark for every number in [metrics](metrics.md), runnable by one command
- [ ] Error catalogue at 100% coverage
- [ ] Size and startup time measured and recorded
- [ ] README, docs and reality agree

**Exit criteria:** no row in [metrics](metrics.md) is empty; a person who has never seen the
project can build it and run the examples using the README alone.

## Deferred

Not rejected, just not now. Each item states what must be true before it can be reconsidered.

| Item | Why not now | Reconsider when |
| --- | --- | --- |
| Scripting (Lua or Python) | Needs a stable API first; bindings break with every API change | After 1.0, from a tagged release |
| Record and replay | Needs a fixed step and deterministic ordering, which M9 provides | After M9 |
| 2D UI rendering over 3D | The scene supports draw layers from M2; the renderer path is separate work | After 1.0 |
| Windows, Linux, mobile, web | The dependency rule keeps them possible; they cost support and testing | After 1.0, one platform at a time |
| DLSS, XeSS, frame generation | Tied to other platforms and vendors | After other platforms exist |
| Ray tracing | Changes the renderer's shape and memory budget | After 1.0, as an optional path |
| Visual editor | A product of its own | Not planned |
| Application-style UI (forms, tables, accessibility) | A different problem from game rendering | Not planned |

## Tracking progress

- Tasks are the checkboxes in this file. All of a milestone's boxes are ticked before it closes.
- Every closed milestone gets a changelog entry naming the user-visible result, not the tasks.
- The current milestone is stated at the top of the changelog.
