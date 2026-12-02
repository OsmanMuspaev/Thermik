// The diagnostics overlay: one quad per glyph over the tone-mapped image.
//
// The pass reads COMPOSED, the linear colour after tone mapping, and writes the sRGB surface. The
// hardware performs the only encode; the dither was applied once by the tone map before this pass.

struct OverlayUniforms {
    output_size: vec2<f32>,
    _padding: vec2<f32>,
};

@group(0) @binding(0) var<uniform> overlay: OverlayUniforms;
@group(0) @binding(1) var source_texture: texture_2d<f32>;
@group(0) @binding(2) var atlas_texture: texture_2d<f32>;
@group(0) @binding(3) var atlas_sampler: sampler;

struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    // The fragment stage cannot also declare @builtin(position), so carry the pixel coordinate.
    @location(2) pixel: vec2<f32>,
};

@vertex
fn vs_quad(input: VertexInput) -> VertexOutput {
    let ndc = input.position / overlay.output_size * 2.0 - vec2<f32>(1.0, 1.0);
    var output: VertexOutput;
    output.clip = vec4<f32>(ndc.x, -ndc.y, 0.0, 1.0);
    output.uv = input.uv;
    output.color = input.color;
    output.pixel = input.position;
    return output;
}

@fragment
fn fs_quad(input: VertexOutput) -> @location(0) vec4<f32> {
    let source = textureLoad(source_texture, vec2<i32>(input.pixel), 0);
    let coverage = textureSample(atlas_texture, atlas_sampler, input.uv).r;
    let color = mix(source.rgb, input.color.rgb, input.color.a * coverage);
    return vec4<f32>(color, 1.0);
}
