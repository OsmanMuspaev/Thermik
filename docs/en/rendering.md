# Rendering

**English** · [Русский](../ru/rendering.md)

## Baseline

- Forward or clustered renderer as the starting point; decided at stage 4.
- PBR materials.
- Shadows: start simple, add complexity only when a scene needs it.
- Post-processing: tone mapping, bloom when required.

## Light and materials (M3)

M3 shades with the Cook-Torrance model in the metallic-roughness form glTF already stores. The
normal distribution is GGX, the geometry term is Smith's with the Schlick-GGX approximation, and
Fresnel is Schlick's. The diffuse lobe is multiplied by `(1 - F)` and by `(1 - metallic)`: energy
that is reflected cannot also be scattered, and a metal has no diffuse lobe at all. The packed
metallic-roughness texture is read from glTF, green as roughness and blue as metallic, multiplied
by the material factors.

Normals go through the inverse transpose of the model's linear part, computed on the CPU and
passed in the object uniform. Multiplying a normal by the model matrix, which M2 did, tilts it
wrongly under non-uniform scale.

### Surface and colour space

**Decision: the surface is an sRGB format and the shader writes linear colour.** The hardware
performs the only encoding step in the frame, so the shader cannot double-encode by accident, and
a pale picture cannot be mistaken for a lighting bug. The renderer refuses to start when the
surface offers no sRGB format instead of falling back to a linear one: the fallback would move the
encoding step into the shader, where the two paths would have to stay in sync forever.

Textures are split by kind. Base colour is authored in sRGB and uploaded as `Rgba8UnormSrgb`, so
the sampler converts it to linear. Metallic-roughness is data and is uploaded as `Rgba8Unorm`; a
data texture read through the sRGB curve changes every roughness value without raising an error.
The loader marks each image from the glTF slot that references it.

### Lights

A scene has one directional light and up to eight point lights; the shader's uniform array has a
fixed size and extraction stops at it. Point lights fall off as the inverse square with a smooth
window that reaches zero at the radius, because a hard cutoff leaves a visible step on the floor.
A hemispheric ambient term, a cheap stand-in for the sky and the ground, keeps shadowed sides from
going pure black. There is no image-based lighting in M3.

### Shadows

A square depth map, drawn in a depth-only pass. In M4 its size was fixed at 2048; since M6 the
budget is automatic and steps through 2048, 1024 and 512 texels per side. `manual()` forces it
back to 2048. The light camera is an orthographic
projection fitted to the bounds of the extracted objects, not to a fixed box, so the map follows
the scene. Casters are pushed into the surface along their normal by two shadow texels before
projection: a depth bias alone cannot remove acne without detaching an object from its own shadow.
A small constant and slope bias cover the rest, and the main pass samples a 3 by 3 kernel. Outside
the map the surface counts as lit, so geometry beyond it cannot be darkened by a caster that is not
there.

The light camera depends on the objects, not on the view camera, so moving the camera cannot make
the shadow edge crawl.

### Tone mapping

The frame is multiplied by an exposure constant, mapped through the fitted ACES curve, and dithered
by half a step of interleaved gradient noise in encoded space before the surface encodes it. The
dither turns 8-bit banding in smooth gradients into grain that the eye does not read as an error.
Exposure is one constant in the renderer; the public call for it arrives with the milestone that
needs it.

Since M4 the curve, the exposure and the dither live in the final pass, after the upscale; the
scene writes linear HDR colour. The behaviour is unchanged, only the place in the frame moved.

**Not in M3:** normal maps, occlusion, emissive, image-based lighting and transparency. Each is
separate work, and adding them would make the milestone larger than its goal.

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

- [x] writes motion vectors for dynamic geometry
- [x] writes correct depth
- [x] accepts a jittered projection matrix
- [x] works at any render resolution, including non-integer scale factors
- [x] declares its outputs to the render graph so the upscaler can be inserted between passes

All five are true since M4: the scene pass writes depth, the motion pass writes vectors, the
projection is jittered, every target follows the render size, and each pass declares its outputs
to the graph.

## The frame graph (M4)

The frame is a flat list of passes. Each pass declares the targets it reads and writes; the graph
checks that every input has a writer and orders the passes so a producer runs before its readers.
The list is small on purpose: shadow, scene, motion, upscale, tone map, plus one debug pass when
asked. There is no automatic synchronisation beyond what `wgpu` requires and no async compute.
Frustum culling happens before the graph: the renderer only sees the objects that survived it.

Transient targets live in a pool keyed by their description: size, format and usage. A frame asks
for a target by name, the pool returns a free texture with the same shape or creates one, and the
texture survives into the next frame. Nothing in the frame loop creates a target per frame. A
scale change reuses the targets of that scale on later frames. The shadow map is not pooled: it is
recreated only when the automatic budget changes, not when the window resizes.

A pass that reads a target nobody writes fails with an error naming the pass and the target,
instead of drawing a black frame. Two writers for one target and a dependency cycle are errors for
the same reason: the graph cannot decide which write the later passes should see.

The insertion point for the upscaler is between the scene and the tone map. The scene writes
`hdr`, the placeholder upscale reads it and writes `upscaled`, and the tone map reads that and
writes the surface. Replacing the placeholder with MetalFX or FSR in M7 changes the upscale pass,
not the scene pass.

Since M5 the graph has a second form. With the diagnostics panel open, the final pass writes
linear colour into `COMPOSED` instead of the surface, and an `overlay` pass reads `COMPOSED` and
writes the surface:

```
shadow → scene → motion → upscale → tonemap → COMPOSED → overlay → surface
```

With the panel closed the M4 form is unchanged: the final pass writes the surface directly, and
neither `COMPOSED` nor the font atlas is allocated. Both forms go through the same input/output
check, including the debug views that replace the final image. `COMPOSED` is `Rgba16Float` at
output size, so the hardware still performs the only sRGB encode and the dither is applied once,
before the overlay samples it.

Since v0.5.1 each of the three final passes exists twice. The tone map, the motion debug view and
the depth debug view have one pipeline built for the surface format and one built for
`COMPOSED`; a pipeline declares the format of the target it writes, so a single pipeline cannot
serve both forms. The target and the pipeline are chosen by the same value, and a test compares
that choice with the format the graph allocates for the target. The colour scheme does not change:
`fs_tonemap` writes linear colour either way, and only the hardware encodes it, once, when the
overlay pass writes the surface. Before v0.5.1 the pipeline was built only for the surface, and
opening the panel aborted the first frame with a validation error.

## HDR and the final pass (M4)

The scene shades into `RGBA16Float`, linear, with no tone mapping. Highlights above one survive
until the final pass, which is where an upscaler has to see them; compressing them in the scene
would lose information that no later pass can recover. The final pass applies exposure, the ACES
curve and the dither, and writes linear colour to the sRGB surface; the hardware performs the only
encode in the frame.

The background is not tone mapped. The scene clears to transparent black and marks covered pixels
with alpha one; the final pass adds the background where alpha is zero. That keeps the colour that
used to be the surface clear exactly as it was, instead of running an unlit colour through the
curve.

## Motion vectors (M4)

The buffer is `RG16Float` at render resolution. The value is `current NDC - previous NDC`, with Y
pointing up, in the range [-1, 1]. NDC rather than pixels keeps the buffer independent of the
render resolution; an upscaler converts it by multiplying with half the render size. A still
object under a still camera produces exactly zero, and an object moving right produces a positive
X.

Static geometry reprojects with the previous view-projection. A moving object also uses its
previous model matrix, which the renderer keeps per object id in the instance buffer and updates
after the frame is submitted. Instancing does not merge histories: every instance keeps its own
model and previous model, so shadows and vectors are computed per object rather than once for the
batch. An object seen for the first time, or one that skipped a frame, uses its current matrix,
so its vector is zero rather than a stale value from the buffer.
A resize clears the history, because the old matrices describe a different image.

Neither matrix carries the jitter. The motion pass uses the unjittered projection; with the
jittered one, the sub-pixel shift would read as motion and any temporal filter would smear the
picture.

The motion pass redraws the geometry over the scene's depth buffer, which costs a second geometry
pass. A second colour target in the scene pass would avoid the redraw but would couple every
geometry pipeline to the motion buffer. At this size the second pass measured below the refresh
interval; M7 can fold it into the scene pass if the cost starts to matter.

## Jitter (M4)

The sequence is Halton in bases 2 and 3, eight samples. The offset is in pixels of the render
resolution, in [-0.5, 0.5), and is applied in clip space: a shift of `2 * offset / size` on the `w`
row of the projection. The sequence is symmetric, so the sign of the offset does not change the
image; what matters is that the motion pass never sees it.

Without temporal accumulation the jitter can move silhouette edges by a fraction of a pixel. The
upscaler of M7 is what turns several samples into one sharper image; M4 ships the capability, not
the stability.

## Reduced resolution and the upscale placeholder (M4)

`THERMIK_SCALE` sets the fraction; 1.0 is the default. The render target is
`max(1, round(output * scale))`, and depth and motion follow it. Setting the variable is a
manual fix: automatic quality still manages the shadow budget but never changes the scale. With
no variable set, M6 steps the scale through 1.0, 0.85 and 0.67. The projection keeps the output
aspect, so changing the scale does not reframe the scene.

The placeholder upscale is bilinear. It samples at `frag_coord / output_size`, which lands exactly
on texel centres when the sizes match and on the correct continuous position otherwise; adding
half a source texel is the usual cause of a picture that drifts at a non-integer scale. This is a
placeholder, not an upscaler: at 0.67 the image is softer and slightly more stepped, and that is
expected until M7 adds temporal accumulation.

## Automatic draw reduction (M6)

Three passes run over the objects the facade extracted, before `FrameData` reaches the renderer.

**Instancing.** Objects are grouped by `(mesh, material, layer)`; each group becomes one draw
with `instance_count`. The renderer writes model, normal matrix and previous model into a storage
buffer of instance data, and the vertex stage reads them through `instance_index`. Entity ids are
not part of the grouping key: they remain the keys of the previous-model history. The shadow and
motion passes iterate the same batches, so every instance casts its own shadow and gets its own
vector.

**Frustum culling.** Six planes come from the unjittered view-projection, so the sub-pixel jitter
cannot move an object across a plane between passes. The box tested is the world-space AABB stored
once in `MeshData` and transformed by the object's global matrix; no frame walks vertices to find
bounds. A rejected object enters no batch, no shadow pass and no motion pass.

**LOD.** Screen coverage is the rectangle of the eight projected AABB corners, from the real
view-projection and the object's transform. Full geometry stays until coverage drops below the
first threshold and returns only above the second, so an object on the boundary does not flicker.
Meshes with fewer than 24 triangles are not simplified. The coarse mesh is a box generated from
the mesh's own bounds, not an external asset. `auto_lod(false)` keeps a model at full detail.

## Adaptive quality (M6)

The controller reads the median of presented frame intervals after the one-second warmup. It
uses discrete steps rather than invented continuous optima:

| Level | Render scale | Shadow budget |
| --- | --- | --- |
| 0 | 1.0 | 2048 |
| 1 | 0.85 | 1024 |
| 2 | 0.67 | 512 |

A sustained median above the target steps down; a sustained surplus steps back up. Short bursts
and frames inside the hysteresis band change nothing. `App::target_fps(fps)` sets the target in
frames per second, 60 by default. `manual()` disables the controller and forces the shadow budget
to 2048; it also disables instancing, culling and LOD, so the log stays empty.

## Debug views (M4)

`THERMIK_DEBUG=motion` shows the vectors as colour: X in red, Y in green, zero grey, with the
length amplified so slow movement is visible. `THERMIK_DEBUG=depth` shows linearized depth in
grey, near white and far black, normalized on a log scale so a scene that fills a few units of a
hundred-unit range stays readable. Both are passes of the graph that replace the final image; the
scene shader has no debug branch.

## Upscaling on macOS

First option: **MetalFX**, Apple's native upscaler.

**Answered on 2026-12-01: reachable, at a known price.** This is no longer a guess about what
might be possible: `bevy_metalfx` runs MetalFX inside a `wgpu`-based engine today, so the path
exists in practice and not only on paper.

How it is reached, in the order the code has to do it:

1. `wgpu::Device::as_hal::<wgpu_hal::metal::Api>()` gives the `wgpu-hal` device, whose
   `raw_device()` returns the `MTLDevice`. The same works for a queue, where `as_raw()` returns
   the `MTLCommandQueue`, and for a texture, where `raw_handle()` returns the `MTLTexture`.
2. `objc2-metal-fx` turns those into an `MTLFXSpatialScaler` or an `MTLFXTemporalScaler`.
3. The scaler is encoded into an `MTLCommandBuffer` that the engine creates from that command
   queue, because the command buffer `wgpu` uses is private inside `wgpu-hal` and cannot be
   reached from outside.

The cost, in the order it hurts:

- **Unsafe of a kind that does not compile its way to safety.** Every step is a raw pointer
  crossing a crate boundary; a mistake is a crash or a corrupted frame, not a type error.
- **No render graph integration.** The upscale happens outside the graph, after `wgpu` submits, so
  the graph cannot order against it, reuse its targets, or time it as a pass.
- **Version coupling.** `objc2-metal-fx` 0.3.2 wants `objc2-metal` 0.3, which is what `wgpu-hal`
  30 uses today. A `wgpu` upgrade that moves `objc2-metal` breaks the bridge, and the fix is not in
  this project's hands.
- **Presentation is the hard part.** Spatial and temporal scaling write into a texture the engine
  already presents, which is ordinary work. Frame interpolation produces a frame that has to be
  presented on its own drawable ahead of the real one, and `bevy_metalfx` calls that path
  experimental without certifying its latency.

Modes and their floors: spatial and temporal from macOS 13, frame interpolation from macOS 26 with
Metal 4. The probe machine reports Metal 4 on macOS 27.2.1, so all three are nominally available
there.

**Verify:** whether a command buffer committed to the same `MTLCommandQueue` after
`wgpu::Queue::submit` is ordered correctly against the present step on every frame, resize path
included. That is an experiment for the upscaler milestone, not a conclusion of this one.

Sources: [`bevy_metalfx`](https://docs.rs/bevy_metalfx/latest/bevy_metalfx/) for the modes, the
version floors and the `as_hal` to `raw_device` route; [`objc2-metal-fx`](https://docs.rs/objc2-metal-fx/latest/objc2_metal_fx/)
for the scaler classes; [Apple's MetalFX documentation](https://developer.apple.com/documentation/metalfx/)
for the framework itself; and `wgpu-hal` 30.0.2, where `metal/device.rs` exposes `raw_device`,
`metal/mod.rs` exposes `raw_handle` and `as_raw`, and the command buffer stays private.

Fallback if this proves difficult in practice: **FSR**, which is open and works on any GPU.

DLSS and XeSS: only after other platforms exist, as optional modules.

## GPU timing on macOS

Measured on 2026-12-01 with `cargo run -p thermik-render --example probe`, on Apple M5 with ten
cores, Metal 4, macOS 27.2.1, `wgpu` 30.0.2:

```
adapter      Apple M5
backend      Metal
device type  IntegratedGpu
timestamp query
  TIMESTAMP_QUERY                 true
  TIMESTAMP_QUERY_INSIDE_ENCODERS false
  TIMESTAMP_QUERY_INSIDE_PASSES   false
```

**Conclusion: timestamp queries are advertised and unusable.** `TIMESTAMP_QUERY` alone lets the
engine create a query set but never write to it: a write on an encoder needs
`TIMESTAMP_QUERY_INSIDE_ENCODERS`, and a write inside a pass needs `TIMESTAMP_QUERY_INSIDE_PASSES`.
The probe tries anyway, and the device rejects it:

```
Validation Error
Caused by:
  In a CommandEncoder, label = 'probe'
    Features ... TIMESTAMP_QUERY_INSIDE_ENCODERS ... are required but not enabled on the device
```

The reason is in `wgpu-hal`: it maps encoder timestamps to Metal counter sampling at blit
boundaries and in-pass timestamps to draw and dispatch boundaries. This adapter accepts counter
sampling at stage boundaries and at none of the other three points, so it reports the one
capability it has and neither of the two `wgpu` needs.

For the diagnostics milestone this means per-pass GPU timing cannot be built on timestamp queries
on this platform today. The fallback — timing from the CPU around a submit and a wait for
completion — measured 1.6 to 3.0 ms per iteration across six runs of the same probe. That spread
is the wait, not the work: the number moves by almost a factor of two between runs of the same
command, so it cannot stand in for a per-pass measurement.

**State in v0.5.0:** `Renderer::new` asks the adapter for `TIMESTAMP_QUERY` together with
`TIMESTAMP_QUERY_INSIDE_ENCODERS`, and requests those features only when both are present. On this
Apple M5 they are not, so the device is created without timestamp features and no write is ever
attempted. Each pass is timed with a CPU `Instant` around its `encode_*` call, and the panel prints
the source as `cpu encode`. That number is encode time, not GPU time, and it is never added to a
GPU column. On an adapter that does advertise both features, a query pair is written around each
pass, resolved after submit and read back asynchronously; the panel then prints `gpu`.

The fallback was chosen over a submit-and-wait measurement because that measurement moved by a
factor of two on identical work: it measured waiting, not the pass. Nothing here touches
`wgpu-hal` and no `unsafe` was added.

**Verify:** whether a `wgpu-hal` level implementation can sample Metal counters at stage
boundaries and expose them per pass. That remains the route left on Apple silicon, and it crosses
the same `unsafe` boundary as the MetalFX work. It is still a separate task, not part of v0.5.0.

## Why not ray tracing in v1

Ray tracing changes the shape of the renderer: different acceleration structures, different
passes, different memory budget. Adding it to v1 would compete with the priority order in
[vision](vision.md) — clarity and stable frame time come before image quality. It is not
rejected, only postponed.
