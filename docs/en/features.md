# Features

**English** · [Русский](../ru/features.md)

These are the parts that justify the project. Each one has a criterion for being done, and none
of them is considered done because it compiles.

## Automatic performance tuning

The engine turns on optimisations the developer did not ask for, and explains each one.

| Mechanism | What it does | Example |
| --- | --- | --- |
| Instancing | Extracted objects with the same mesh, material and layer share one draw call; each instance keeps its own model, normal matrix and previous model in the instance buffer | 100 trees → 1 draw call instead of 100 |
| Frustum culling | Six planes from the unjittered view-projection reject world-space AABBs; a culled object enters no batch, shadow pass or motion pass | Objects behind the camera are skipped |
| LOD | Screen coverage from the real projection chooses the full mesh or a generated coarse box; hysteresis stops flicker at the boundary | A tree on the horizon uses fewer triangles |
| Adaptive quality | A median frame time above the target steps the render scale and shadow budget through 1.0/0.85/0.67 and 2048/1024/512 | Frame overruns → render resolution drops |
| Device detection | Different starting settings for weak and strong Macs | Not implemented; do not assume it exists |

Conditions without which it does not work:

- the engine sees how a frame spends its time (see the diagnostics overlay), otherwise there is
  nothing to decide on;
- every decision is logged with a human-readable reason and the before/after state;
- `manual()` turns off all of it, not just adaptive quality.

The decision log belongs to the `App`, not to global state. Culling, instancing and LOD are
aggregated once per frame, so `culled 176 of 3001` and `2825 objects in 2 draws` appear as single
lines. Quality changes carry their measured median, the target budget and the new scale and
shadow budget. Manual mode writes nothing to the log because it makes no decisions.

`THERMIK_SCALE` is a manual fix of the render scale: when it is set, automatic quality still
manages the shadow budget but never changes the scale. `.auto_lod(false)` opts one model out of
LOD so a hero object keeps its silhouette.

**Risk:** automation can get it wrong — for example simplify the main character. Hence the
override, the log and the off switch, which are part of the feature rather than polish.

**Done when:** on the same scene, with no manual tuning, the engine gives a noticeably better
frame rate than the same scene with automation disabled; the difference is measured and recorded
in [metrics](metrics.md#recorded-measurements). On the 3000-object reference scene the median is
16.65 ms with automation and 48.13 ms without it.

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

The catalogue is split into the cases that produce an error and the one that is closed by a
default. Every row has a test that checks the message, not the internal error type.

| Error | Type | Test | What the engine now says |
| --- | --- | --- | --- |
| No camera | `SceneError::NoCamera`, in `thermik-core/src/scene.rs` | `missing_camera_produces_an_actionable_error` | The scene has no camera, so there is nothing to show; add `scene.add(camera())`. |
| No light | No error: `prepare` inserts a default sun | `a_scene_without_lights_gets_the_default_sun` | Nothing is said, because the scene is lit; the case is closed by the default, not by a message. |
| Model file not found | `AssetError::NotFound`, in `thermik-assets/src/error.rs` | `a_missing_file_names_the_path_that_was_searched` and `a_missing_model_is_reported_before_the_window_opens` | The requested model was not found, names the absolute path searched and says to check it. |
| Texture file not found | `AssetError::Texture`: the glTF reader's plain I/O error, wrapped with the image URI | `a_missing_external_texture_names_the_image_and_the_model` | Names the texture URI and the model, says the external image is missing, and tells you where to put it. |
| Unsupported surface format | `RendererError::NoFormat` / `NoSrgbFormat`, in `thermik-render/src/renderer.rs` | `an_unsupported_surface_format_answer_has_all_three_parts` | Names the missing format, explains why the picture cannot be encoded once, and says to report the adapter. |
| Shader error with a line number | `RendererError::Shader`, formatted by `format_shader_error` inside a validation error scope | `a_shader_error_names_the_line_and_the_next_step` and `a_shader_error_without_a_line_does_not_invent_one` | Quotes the compiler, names the line when it has one, and says to fix that line; no process abort. |
| Texture too large for the device | `RenderError::TextureTooLarge`, checked against `device.limits().max_texture_dimension_2d` before upload | `the_texture_limit_is_checked_before_upload` and `an_oversized_texture_message_names_size_and_limit` | Names the slot, the requested size and the device limit, and says to downscale the image. |

**Done when:** every error in the list has a test that checks the message.

## "Why is it slow" overlay

**F3** opens the panel; it starts closed and F3 closes it again. No new public call is needed, so
`load_model` is unchanged. The panel shows:

- CPU time of the `input`, `update`, `extract` and `render` stages, and the full frame interval,
  each as a median and a maximum in milliseconds;
- CPU encode or GPU timestamp time of every graph pass in milliseconds, with the source printed
  next to it: `gpu` or `cpu encode`;
- draw calls, objects, triangles, point lights, the render scale and the shadow budget;
- automation mode, target FPS, culling/instancing/LOD counters and the last decisions;
- advice lines derived from the numbers, prefixed with `>`.

Advice only appears when the data supports it: repeated models with many draw calls in manual
mode name the model and suggest removing `.manual()`; a median over the 60 Hz budget at
`THERMIK_SCALE=1.0` suggests `THERMIK_SCALE=0.67`; a real point-light counter suggests reducing
it; a large object count in manual mode mentions culling and LOD. With automation on, the panel
shows the decisions themselves instead of advice to turn automation on.

The panel is a pass of the graph, not a branch in the scene shader. When it is open the final pass
writes linear colour into `COMPOSED` and the overlay pass reads it and writes the sRGB surface.
When it is closed the graph is exactly as in M4. The text uses a built-in 5 by 7 ASCII atlas and
one quad pass, with no new dependency.

The panel was checked in a running window, not only on the graph. With `THERMIK_OVERLAY=1` the
tone map writes `COMPOSED`, the overlay reads it back and the surface receives the text; the same
holds with `THERMIK_DEBUG=motion` and `THERMIK_DEBUG=depth` while the panel is open. That check is
what v0.5.1 restored: v0.5.0 built the final pipelines only for the surface format, so the first
frame with the panel open failed validation and the process exited with code 101. A valid graph
says that every input has a writer, not that a pipeline can draw into the target it was handed.

The overhead is recorded in [metrics](metrics.md#recorded-measurements): a median difference of
0.01 ms of the full frame interval, with 1199 of 1200 frames presented in each of the six runs.
That is a difference of the whole frame as the benchmark times it, not a separate GPU time for the
panel. At 60 Hz both states sit on the refresh interval, so the difference is the rounding of
16.667 ms rather than the panel's cost, and the row says what it does and does not show. Timestamp
support on this adapter is recorded in [rendering](rendering.md#gpu-timing-on-macos).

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
