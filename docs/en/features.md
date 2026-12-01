# Features

**English** · [Русский](../ru/features.md)

These are the parts that justify the project. Each one has a criterion for being done, and none
of them is considered done because it compiles.

## Automatic performance tuning

The engine turns on optimisations the developer may not know about.

| Mechanism | What it does | Example |
| --- | --- | --- |
| Instancing | Identical objects are drawn in one call | 100 trees → 1 draw call instead of 100 |
| Culling | Skips what is outside the frustum or fully occluded | Objects behind the camera are skipped |
| LOD | Distant objects are drawn simplified | A tree on the horizon with few polygons |
| Adaptive quality | Adjusts resolution and shadows to the target frame rate | Frame overruns → render resolution drops |
| Device detection | Different starting settings for weak and strong Macs | |

Conditions without which it does not work:

- the engine sees how a frame spends its time (see the diagnostics overlay), otherwise there is
  nothing to decide on;
- every decision is logged and visible;
- every decision can be turned off.

**Risk:** automation can get it wrong — for example simplify the main character. Hence the
override and the transparency requirements.

**Done when:** on the same scene, with no manual tuning, the engine gives a noticeably better
frame rate than the same scene with automation disabled; the difference is measured and recorded
in [metrics](metrics.md).

## Clear errors and hints

Instead of a black screen or a panic deep inside a library, the engine says what is wrong and
what to do.

```
Error: the scene has no camera, so there is nothing to show.
What to do: add scene.add(camera()).
```

Covered first:

- no camera, no light;
- model or texture file not found, naming where it was looked for;
- unsupported format;
- shader error with a line number and a readable description;
- texture too large for the device.

**Done when:** every error in the list has a test that checks the message.

## "Why is it slow" overlay

One key opens a panel showing:

- time spent per render pass and per logic stage;
- draw call, object and triangle counts;
- what automatic tuning is currently doing;
- advice in plain language, for example: "5000 objects are drawn one by one, enable instancing
  for model X".

The basis is GPU and CPU timing per render graph pass.

**Verify:** the accuracy and overhead of GPU timestamps on Metal through `wgpu`. Timestamp query
support depends on the device and the driver.

## Hot reload

- **Shaders, textures, models:** change the file, the image updates without a restart. In v1.
- **Rust code:** requires moving logic into a dynamic library; hard and unreliable. Not in v1.

## Record and replay

The engine records input and fixes the simulation step, so a recording can be played back.

Useful for reproducing bugs and for automated checks.

Limits:

- requires a fixed physics step and a deterministic update order;
- floating-point results can differ slightly between processors, so the guarantee holds on the
  same machine, not between arbitrary systems.

Timing: after the base is stable, not before stage 7.

## 2D and 3D in one scene

UI and 2D elements over a 3D world, without separate systems. This has to be in the scene design
from the start (shared transform system, draw layers), even if the full implementation comes
later.

## One command to build for every platform

Target: `thermik build --all` for Mac, Windows, Linux and web. The real difficulty is code
signing, package formats and store rules. v1 builds for Mac only.

## Small size and fast startup

Measurable goals instead of the words "small engine". Concrete numbers are chosen after the
first measurements, see [metrics](metrics.md):

- size of an empty application;
- time from launch to first frame.
