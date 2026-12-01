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
4. **Extract** — the scene is read into data the renderer can consume without touching the ECS.
5. **Render graph** — passes execute in dependency order: shadows, main pass, post-processing,
   upscale, UI.
6. **Present** — the swapchain image is presented, timing samples are collected.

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

## Technology stack

| Task | Choice | Note |
| --- | --- | --- |
| Language | Rust | |
| Graphics | `wgpu` | Metal on macOS, D3D12/Vulkan elsewhere, WebGPU in the browser |
| Window and input | `winit` | |
| Math | `glam` or `nalgebra` | Pick one, see open questions |
| Model loading | glTF (`gltf` crate) | Primary format |
| Scene | ECS (own or existing) | Decide at the start of stage 3 |
| Physics | `rapier` | Use it, do not write one |
| Audio | `kira` or `rodio` | Decide during implementation |
| Shaders | WGSL | Native to `wgpu` |
| Scripting | see below | |

**Verify:** current library versions and their mutual compatibility at the start of work.
Versions in the Rust ecosystem move quickly, and different libraries may require different
versions of `wgpu`, which is the most common source of an unbuildable workspace.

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
