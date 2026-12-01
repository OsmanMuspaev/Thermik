// Lighting before the BRDF lands: a sun, point lights and a hemispheric ambient term.

const PI: f32 = 3.141592653589793;
const MAX_POINT_LIGHTS: u32 = 8u;

// The inverse-square term divides by the squared distance; a light exactly on a surface would
// otherwise produce an infinite value. The same floor exists in thermik-core.
const MIN_LIGHT_DISTANCE: f32 = 0.01;

struct SunUniform {
    direction_intensity: vec4<f32>,
    color: vec4<f32>,
};

struct PointUniform {
    position_radius: vec4<f32>,
    color_intensity: vec4<f32>,
};

struct FrameUniforms {
    view_projection: mat4x4<f32>,
    light_view_projection: mat4x4<f32>,
    camera_position: vec4<f32>,
    exposure: f32,
    ambient_strength: f32,
    shadow_texel: f32,
    shadow_normal_offset: f32,
    ambient_sky: vec4<f32>,
    ambient_ground: vec4<f32>,
    sun: SunUniform,
    counts: vec4<u32>,
    points: array<PointUniform, 8>,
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
    @location(0) world_position: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    let world = object.model * vec4<f32>(input.position, 1.0);
    output.clip_position = frame.view_projection * world;
    output.world_position = world.xyz;
    // M2 multiplied the normal by the model matrix, which is wrong under non-uniform scale.
    output.world_normal = (object.model * vec4<f32>(input.normal, 0.0)).xyz;
    output.uv = input.uv;
    return output;
}

/// Inverse-square falloff with a smooth window that reaches zero at the radius.
fn attenuation(distance: f32, radius: f32) -> f32 {
    if radius <= 0.0 {
        return 0.0;
    }
    let d = max(distance, MIN_LIGHT_DISTANCE);
    let inverse_square = 1.0 / (d * d);
    let ratio = clamp(d / radius, 0.0, 1.0);
    let window = 1.0 - pow(ratio, 4.0);
    return inverse_square * window * window;
}

/// Lambert diffuse for one light.
fn shade(normal: vec3<f32>, to_light: vec3<f32>, radiance: vec3<f32>, albedo: vec3<f32>) -> vec3<f32> {
    let n_dot_l = max(dot(normal, to_light), 0.0);
    return albedo / PI * radiance * n_dot_l;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    // The sampler undoes the sRGB curve of the colour texture only; the packed texture is bound
    // as linear data, so its values arrive as authored.
    let albedo = textureSample(base_color_texture, base_color_sampler, input.uv).rgb * object.base_color.rgb;
    let normal = normalize(input.world_normal);

    var color = vec3<f32>(0.0);

    if frame.counts.x > 0u {
        let sun = frame.sun;
        let to_light = -sun.direction_intensity.xyz;
        let radiance = sun.color.xyz * sun.direction_intensity.w;
        color += shade(normal, to_light, radiance, albedo);
    }

    let point_count = min(frame.counts.y, MAX_POINT_LIGHTS);
    for (var index = 0u; index < point_count; index = index + 1u) {
        let light = frame.points[index];
        let offset = light.position_radius.xyz - input.world_position;
        let distance = length(offset);
        let to_light = offset / max(distance, MIN_LIGHT_DISTANCE);
        let radiance = light.color_intensity.xyz * light.color_intensity.w
            * attenuation(distance, light.position_radius.w);
        color += shade(normal, to_light, radiance, albedo);
    }

    // Without a background term the sides facing away from every light are pure black, which
    // reads as a bug. A hemisphere is the cheapest term that still has a direction.
    let hemisphere = mix(frame.ambient_ground.xyz, frame.ambient_sky.xyz, normal.y * 0.5 + 0.5);
    color += hemisphere * frame.ambient_strength * albedo;

    return vec4<f32>(color, 1.0);
}
