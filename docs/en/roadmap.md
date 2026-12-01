# Roadmap

**English** · [Русский](../ru/roadmap.md)

The order matters. Stage 5 cannot be postponed, otherwise the renderer has to be redone later.
A stage is not started before the previous one meets its exit criteria.

| # | Stage | Result | Done when |
| --- | --- | --- | --- |
| 1 | Window and triangle | `winit` + `wgpu`, a coloured triangle on macOS | Window opens, triangle draws, closing is clean |
| 2 | Cube with a camera | Vertices, indices, matrices, depth buffer, camera controls | Cube rotates, camera responds to input |
| 3 | Engine structure | Scene, ECS, glTF loading, textures, the workspace from [architecture](architecture.md) | A model loaded from a file is shown through the public API |
| 4 | Light and materials | Basic lighting, PBR, simple shadows | A scene with several objects and lights looks correct |
| 5 | Upscaler preparation | Motion vectors, jitter, reduced-resolution rendering, render graph | The data an upscaler needs is produced and verified |
| 6 | Diagnostics | Per-pass timing, "why is it slow" overlay, clear errors | Every listed error is covered by a test, the panel shows pass timings |
| 7 | Automatic tuning | Instancing, culling, LOD, adaptive quality | The difference on reference scenes is measured and recorded |
| 8 | Upscaler | MetalFX, or FSR as a fallback | Reduced-resolution rendering with upscaling gives a frame rate gain on a reference scene |
| 9 | Hot reload | Shaders, textures, models | Editing a file updates the image without a restart |
| 10 | Physics and audio | `rapier`, audio | A basic scene with physics and sound |
| 11 | Scripting | One language over a stable API | An example game written in a script |
| 12 | Additional | Replay, 2D UI in a 3D scene, other platforms, other upscalers | By decision |

## Notes on the stages

- **Stages 1–2 are the longest part** for someone without graphics experience. That is normal, and
  it is not a reason to skip them: everything later rests on the same three things — a device, a
  pipeline and a buffer.
- **Stage 3 is where the API is designed.** Everything before it is a prototype that will be
  rewritten. Do not build abstractions on top of stage 1–2 code.
- **Stage 5 is the trap.** It looks like something that can be added later. It cannot: motion
  vectors and jitter have to exist in every pass that renders geometry.
- **Stage 7 is where the project earns its reason to exist.** If the measured difference between
  automation on and off is not significant, the central feature is not real and the direction
  should be reconsidered honestly.

## How a stage is closed

1. The exit criterion is met and demonstrable by a command in the repository.
2. The result is recorded in [metrics](metrics.md) if it is a number.
3. The relevant document is updated. A stage that changes the design updates the design.
4. The stage is tagged in the changelog entry for the release it lands in.
