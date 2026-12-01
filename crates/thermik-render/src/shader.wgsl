struct FrameUniforms {
    view_projection: mat4x4<f32>,
};

struct ObjectUniforms {
    model: mat4x4<f32>,
    base_color: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: FrameUniforms;
@group(1) @binding(0) var<uniform> object: ObjectUniforms;
@group(2) @binding(0) var base_color_texture: texture_2d<f32>;
@group(2) @binding(1) var metallic_roughness_texture: texture_2d<f32>;
@group(2) @binding(2) var base_color_sampler: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    let world = object.model * vec4<f32>(input.position, 1.0);
    output.clip_position = frame.view_projection * world;
    output.world_normal = (object.model * vec4<f32>(input.normal, 0.0)).xyz;
    output.uv = input.uv;
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    // The sampler undoes the sRGB curve of the colour texture only; the packed texture is bound
    // as linear data, so its values arrive as authored.
    let albedo = textureSample(base_color_texture, base_color_sampler, input.uv) * object.base_color;
    // One fixed direction, not a light: it keeps the shape readable until M3 brings real lights.
    let to_light = normalize(vec3<f32>(0.35, 0.85, 0.4));
    let shade = 0.35 + 0.65 * max(dot(normalize(input.world_normal), to_light), 0.0);
    return vec4<f32>(albedo.rgb * shade, albedo.a);
}
