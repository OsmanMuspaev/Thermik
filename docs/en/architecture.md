# Architecture

**English** · [Русский](../ru/architecture.md)

## Layers

The engine is split into layers. A higher layer knows nothing about the details of a lower one.

```
┌──────────────────────────────────────────────┐
│  Game / application (user code)              │
├──────────────────────────────────────────────┤
│  Public API (simple commands)                │
├──────────────────────────────────────────────┤
│  Automatic tuning + diagnostics              │
├──────────────────────────────────────────────┤
│  Scene, ECS, assets, physics, audio          │
├──────────────────────────────────────────────┤
│  Renderer (render graph)                     │
├──────────────────────────────────────────────┤
│  Graphics layer (wgpu) + escape hatch        │
├──────────────────────────────────────────────┤
│  Metal / Vulkan / D3D12 / WebGPU             │
└──────────────────────────────────────────────┘
```

### Dependency rule

Dependencies point **downwards only**. The rule that matters most in practice:

- `thermik-core` never depends on the renderer, the window or the GPU. It is pure scene,
  time and events, and it must stay testable without a graphics device.
- Only `thermik-render` and `thermik-platform` know that `wgpu` exists.
- Only `thermik` (the facade) depends on everything, and it is the only crate a user names.

`thermik-render` does not depend on `thermik-platform`: it accepts any window handle, keeps no
knowledge of the windowing library, and draws a frame that the caller extracted from the scene.
`thermik-assets` fills the CPU-side data contract defined in `thermik-core` (`MeshData`,
`TextureData`, `MaterialData`), which keeps the loader and the renderer independent of each other
and lets both be tested without the other.

A violation of this rule is a review blocker, not a style preference. It is what keeps the
engine portable to the platforms that are out of scope for v1.

## Crate layout

A Cargo workspace with small crates, so that compile times stay reasonable and boundaries stay
visible:

```
thermik/
├── crates/
│   ├── thermik-core/       # scene, ECS, time, events
│   ├── thermik-render/     # renderer, render graph, materials
│   ├── thermik-assets/     # asset loading, caching, hot reload
│   ├── thermik-auto/       # automatic tuning: instancing, LOD, culling, adaptive quality
│   ├── thermik-diag/       # diagnostics, "why is it slow" overlay, clear errors
│   ├── thermik-platform/   # window, input, platform details (macOS first)
│   ├── thermik-physics/    # wrapper over rapier
│   ├── thermik-audio/
│   ├── thermik-script/     # scripting (later)
│   └── thermik/            # public facade
├── examples/               # examples, which double as feel tests
├── benches/                # the measurements that back performance claims
└── docs/
```

Rules for crates:

- **One crate, one responsibility.** If a crate needs "and" in its description, it is two crates.
- **No cyclic dependencies, including dev-dependencies.** Shared test helpers go into a
  `-testkit` crate if they are needed by more than one crate.
- **Examples are documentation.** Every feature that a user touches gets an example in
  `examples/`; examples that break are treated as failing tests.
- **Benchmarks are claims.** A performance statement in the docs must point at a benchmark in
  `benches/`.

In a Cargo workspace `examples/` and `benches/` are not single directories: each crate carries its
own, and the tree above shows them together for readability. An example that exercises the public
API lives in `crates/thermik/examples/`; one that measures a single crate lives in that crate.

## Frame lifecycle

One frame, in order:

1. **Input** — `thermik-platform` drains OS events into an event queue.
2. **Fixed update** — simulation steps with a fixed time step (required later by replay and by
   physics stability).
3. **Variable update** — game logic, animation, anything that may run once per frame.
4. **Extract** — the scene is read into data the renderer can consume without touching the ECS,
   then automation decides what to draw: frustum culling, LOD, grouping into instance batches and
   a possible quality step from the measured median frame time.
5. **Render graph** — passes execute in dependency order: shadow, scene into linear HDR, motion
   vectors, upscale, tone map. Geometry passes iterate the batches from step 4, so every instance
   keeps its own history. A debug view replaces the final pass; UI arrives with a later
   milestone.
6. **Present** — the swapchain image is presented, timing samples are collected. A quality step
   decided here is applied to the next frame, never in the middle of the current one.

Steps 2 and 3 are separate on purpose. Merging them is the usual cause of physics that behaves
differently at different frame rates, and it cannot be fixed later without breaking replays.

## Render graph

Rendering is assembled as a graph of passes: shadows, main pass, post-processing, upscale, UI.
This is needed from the start, not as a later optimisation, because:

- automatic tuning switches passes on and off;
- an upscaler has to be inserted at a specific point of the graph;
- diagnostics measure every pass separately.

A pass declares its inputs and outputs; the graph resolves ordering and allocates transient
targets. Passes must not allocate render targets themselves — otherwise the graph cannot reuse
memory or reason about the frame.

M4 implements this as a flat list, not a framework: the passes are shadow, scene, motion, upscale
and tone map, plus one debug pass when `THERMIK_DEBUG` asks for it. Every input must have a writer,
every transient target has one writer, and a violation stops the frame with an error naming the
pass and the resource. Transient textures are pooled by size, format and usage and reused across
frames; only the surface and the shadow map are imported from outside the graph. The upscaler
goes between the scene and the tone map, so M7 changes one pass instead of the scene pass.

## Automatic tuning boundary

`thermik-auto` is a pure crate: it takes measurements and extracted draw data and returns
decisions. It has no `wgpu`, window or ECS dependency and does not depend on `thermik-diag`.
`thermik-diag` stores and formats the decision log but has no GPU dependency either. The facade
is the only place that knows both: it turns auto decisions into log entries and applies them to
the renderer and the frame plan.

- Culling uses six planes from the unjittered view-projection and world-space AABBs already
  stored in `MeshData`. A rejected object never reaches a batch, the shadow pass or the motion
  pass.
- LOD uses screen coverage from the real projection, with hysteresis and a per-object
  `auto_lod(false)` override.
- Instancing groups by mesh, material and layer. The renderer receives contiguous batches and an
  instance buffer; entity ids remain the keys of the previous-model history, so shadows and
  motion vectors stay per instance.
- Adaptive quality steps render scale and shadow budget. `THERMIK_SCALE` locks the scale and
  `manual()` removes every decision, including culling, LOD, instancing and shadow resizing.

Nothing is global: two `App` instances own separate controllers, logs, histories and pooled
targets.

## Technology stack

| Task | Choice | Note |
| --- | --- | --- |
| Language | Rust | |
| Graphics | `wgpu` | Metal on macOS, D3D12/Vulkan elsewhere, WebGPU in the browser |
| Window and input | `winit` | |
| Math | `glam` | Chosen: rapier exposes glam types, so the scene and the physics world share one vector type |
| Model loading | glTF (`gltf` crate) | Primary format |
| Scene | Own minimal ECS | No archetypes or parallelism; see [risks](risks.md#open-questions), question 3 |
| Physics | `rapier3d` | Use it, do not write one; `rapier2d` arrives when 2D needs it |
| Benchmarks | `criterion`, plus a custom frame-time loop | Criterion's statistics assume a repeated pure call; a frame has a GPU, a present and a clock |
| Audio | `kira` or `rodio` | Decide during implementation |
| Shaders | WGSL | Native to `wgpu` |
| Scripting | see below | |

Versions and their mutual compatibility are pinned in [Pinned versions](#pinned-versions); that
section, not this table, answers "which version".

## Pinned versions

Checked on 2026-12-02 by building the workspace, by `cargo tree -d` for duplicates and by the
probe in `crates/thermik-render/examples/probe.rs`. This table is the single source of truth about
versions: a bump updates it in the same pull request.

| What | Version | Note |
| --- | --- | --- |
| Rust, `rust-toolchain.toml` | 1.100.1 | `stable`, released 2026-11-25 |
| `wgpu` | 30.0.2 | |
| `winit` | 0.30.13 | 0.31 is still a beta |
| `rapier3d` | 0.36.1 | brings `parry3d` 0.31.1 and its glam |
| `gltf` | 1.4.1 | |
| `glam` | 0.33.12 | Not the newest, see below |
| `bytemuck` | 1.25.2 | Derives `Pod` for vertex and uniform data, which `wgpu` requires to upload them |
| `pollster` | 1.0.3 | Blocks on `wgpu`'s asynchronous adapter and device request inside the synchronous window callback |

Two things explain why these numbers are not simply "the latest":

- `glam` 0.34.3 exists, but rapier 0.36 reaches glam through `parry3d`, which is on 0.33. A second
  copy of glam in the tree would put a conversion on every vector that crosses the physics
  boundary. The engine stays on 0.33.12 until rapier moves; the upgrade is one line here and one
  in `thermik-core` when it does.
- `cargo tree -d` lists `objc2`, `block2` and `bitflags` twice: `winit` 0.30 and `wgpu` 30 were
  built against different `objc2` majors. This is harmless, because the surface is created from a
  raw window handle and no `objc2` type crosses that boundary. A duplicate that carries a type
  across a boundary is the kind that matters, and there is none.

## Escape hatch

The public API covers common cases. For the rest there is a documented way to reach the native
objects:

- access to the `wgpu::Device`, `Queue` and the surface;
- access to the underlying Metal device and command buffer on macOS;
- the ability to inject a custom pass into the render graph.

The escape hatch is part of the public API, not an internal detail. It must be stable enough to
rely on, and unsafe code behind it must document its invariants. If the escape hatch is the
only way to do something common, that is a signal the high-level API is missing a feature.

## Scripting

**Decision for v1:** games are written in Rust. Scripting is added later.

Reason: while the engine API is changing, any binding to another language breaks along with it.
A stable API has to exist before languages are attached to it.

Options for later:

1. **Embedded interpreter.** Python through PyO3, or Lua through mlua. Python is convenient but
   slower, and is problematic on iOS, consoles and in the browser. Suitable for game logic
   (rules, dialogue, events), not for processing thousands of objects per frame.
2. **C interface (FFI).** The engine exposes C-style functions, and a thin wrapper is written
   per language.

Either way, a script tells the engine **what** to do; the heavy work (rendering, physics,
collisions) stays in Rust. Recommendation: add one language first, the rest after the API
stabilises.
