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

One 2048 by 2048 depth map, drawn in a depth-only pass. The light camera is an orthographic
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

- [ ] writes motion vectors for dynamic geometry
- [ ] writes correct depth
- [ ] accepts a jittered projection matrix
- [ ] works at any render resolution, including non-integer scale factors
- [ ] declares its outputs to the render graph so the upscaler can be inserted between passes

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

**Verify:** whether a `wgpu-hal` level implementation can sample Metal counters at stage
boundaries and expose them per pass. That is the route left on Apple silicon, and it crosses the
same `unsafe` boundary as the MetalFX work.

## Why not ray tracing in v1

Ray tracing changes the shape of the renderer: different acceleration structures, different
passes, different memory budget. Adding it to v1 would compete with the priority order in
[vision](vision.md) — clarity and stable frame time come before image quality. It is not
rejected, only postponed.
