// Post-processing: the upscale placeholder and the final tone map.
//
// Everything here reads linear HDR colour and writes linear colour. The surface is sRGB, so the
// hardware performs the only encode in the frame; the dither is applied in encoded space and
// decoded again for exactly that reason.

struct PostUniforms {
    // Size of the target being written, in pixels. A fullscreen pass derives its texture
    // coordinate from the pixel centre divided by this, which keeps a non-integer upscale from
    // drifting by half a texel.
    output_size: vec2<f32>,
    exposure: f32,
    // How far a motion vector is stretched in the debug view.
    motion_gain: f32,
    near: f32,
    far: f32,
    background: vec4<f32>,
};

@group(0) @binding(0) var<uniform> post: PostUniforms;
@group(0) @binding(1) var source_texture: texture_2d<f32>;
@group(0) @binding(2) var source_sampler: sampler;
@group(0) @binding(3) var depth_texture: texture_depth_2d;

@vertex
fn vs_fullscreen(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    // One triangle large enough to cover the viewport: (-1,-1), (3,-1), (-1,3).
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    return vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
}

/// Bilinear upscale. This is the placeholder for the real upscaler of M7, not an attempt at one.
///
/// The sample coordinate is the pixel centre in the output divided by the output size. That maps
/// to exactly the texel centres when the sizes match and to the correct continuous position
/// otherwise; adding half a source texel here is the usual cause of a picture that drifts.
@fragment
fn fs_upscale(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = position.xy / post.output_size;
    return textureSample(source_texture, source_sampler, uv);
}

/// ACES filmic curve, Narkowicz's fitted version.
fn aces_fitted(color: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp(
        (color * (a * color + b)) / (color * (c * color + d) + e),
        vec3<f32>(0.0),
        vec3<f32>(1.0),
    );
}

/// The exact sRGB transfer functions, not a 2.2 power: the hardware applies the piecewise curve
/// to the surface, and the dither has to live in the same encoded space.
fn srgb_encode(color: vec3<f32>) -> vec3<f32> {
    let low = color * 12.92;
    let high = 1.055 * pow(max(color, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, color <= vec3<f32>(0.0031308));
}

fn srgb_decode(color: vec3<f32>) -> vec3<f32> {
    let low = color / 12.92;
    let high = pow(max(color + 0.055, vec3<f32>(0.0)) / 1.055, vec3<f32>(2.4));
    return select(high, low, color <= vec3<f32>(0.04045));
}

/// Half a step of interleaved gradient noise, in encoded units.
fn dither(pixel: vec2<f32>) -> f32 {
    let noise = fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715))));
    return (noise - 0.5) / 255.0;
}

/// Exposure, tone mapping, the background and the dither, in that order.
///
/// The background is added after the curve rather than before it: it is a display-referred
/// colour that used to be the surface clear, and running it through the curve would change it.
/// Alpha is zero where nothing was drawn, which is what selects the background.
@fragment
fn fs_tonemap(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let texel = vec2<i32>(position.xy);
    let hdr = textureLoad(source_texture, texel, 0);
    let mapped = aces_fitted(hdr.rgb * post.exposure);
    let background = post.background.rgb * (1.0 - hdr.a);
    let noise = select(0.0, dither(position.xy), hdr.a > 0.0);
    let encoded = srgb_encode(clamp(mapped + background, vec3<f32>(0.0), vec3<f32>(1.0))) + noise;
    return vec4<f32>(srgb_decode(clamp(encoded, vec3<f32>(0.0), vec3<f32>(1.0))), 1.0);
}

/// Motion vectors as colour: X in red, Y in green, zero in grey.
///
/// The vector is an NDC delta with Y up, so a pixel that moved right and up turns red and green.
/// The gain is what makes a slow object visible at all; without it most of a real scene sits
/// within a few steps of grey.
@fragment
fn fs_debug_motion(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let source_size = vec2<f32>(textureDimensions(source_texture));
    let coordinate = vec2<i32>(position.xy / post.output_size * source_size);
    let motion = textureLoad(source_texture, coordinate, 0).xy;
    let amplified = clamp(motion * post.motion_gain, vec2<f32>(-1.0), vec2<f32>(1.0));
    let color = vec3<f32>(0.5 + 0.5 * amplified.x, 0.5 + 0.5 * amplified.y, 0.5);
    // The surface is sRGB and the hardware encodes what the shader returns, so the display
    // value has to be decoded first to arrive unchanged.
    return vec4<f32>(srgb_decode(color), 1.0);
}

/// Depth in grey, linearized: the near plane is white and the far plane is black.
@fragment
fn fs_debug_depth(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let source_size = vec2<f32>(textureDimensions(depth_texture));
    let coordinate = vec2<i32>(position.xy / post.output_size * source_size);
    let depth = textureLoad(depth_texture, coordinate, 0);
    // DirectX depth: 0 at the near plane, 1 at the far plane.
    let linear = post.near * post.far / (post.far - depth * (post.far - post.near));
    // A linear ramp over the whole near-to-far range is white almost everywhere in a scene that
    // occupies a few units of a hundred-unit range. The log scale keeps the near objects apart.
    let normalized = clamp(
        log(max(linear, post.near) / post.near) / log(post.far / post.near),
        0.0,
        1.0,
    );
    return vec4<f32>(srgb_decode(vec3<f32>(1.0 - normalized)), 1.0);
}
