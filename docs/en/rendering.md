# Rendering

**English** · [Русский](../ru/rendering.md)

## Baseline

- Forward or clustered renderer as the starting point; decided at stage 4.
- PBR materials.
- Shadows: start simple, add complexity only when a scene needs it.
- Post-processing: tone mapping, bloom when required.

## Preparing for upscalers

This is planned from the start, not added later. Every modern upscaler needs the engine to
provide:

- **motion vectors** — where each pixel moved between frames;
- **a depth buffer**;
- **camera jitter** — a sub-pixel shift of the projection each frame;
- rendering at a reduced resolution, then scaling up.

If these are missing from the renderer, a large part of it has to be rewritten later. That is
why stage 5 of the [roadmap](roadmap.md) cannot be postponed.

Checklist for a pass that must be upscaler-ready:

- [ ] writes motion vectors for dynamic geometry
- [ ] writes correct depth
- [ ] accepts a jittered projection matrix
- [ ] works at any render resolution, including non-integer scale factors
- [ ] declares its outputs to the render graph so the upscaler can be inserted between passes

## Upscaling on macOS

First option: **MetalFX**, Apple's native upscaler.

**Verify:**

- how to use MetalFX together with `wgpu`. It likely requires access to native Metal objects
  through the low-level layer (`wgpu-hal`) and `unsafe` code. Feasible, but harder than ordinary
  use;
- which MetalFX modes (including frame generation) are available on which macOS versions and
  chips.

Fallback if this proves difficult: **FSR**, which is open and works on any GPU.

DLSS and XeSS: only after other platforms exist, as optional modules.

## Why not ray tracing in v1

Ray tracing changes the shape of the renderer: different acceleration structures, different
passes, different memory budget. Adding it to v1 would compete with the priority order in
[vision](vision.md) — clarity and stable frame time come before image quality. It is not
rejected, only postponed.
