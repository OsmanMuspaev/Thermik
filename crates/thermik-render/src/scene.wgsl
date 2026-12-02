// Cook-Torrance metallic-roughness shading into a linear HDR target.
//
// Tone mapping, dither and the sRGB encode live in the post shader: an upscaler has to see
// linear values before the highlights are compressed.

const PI: f32 = 3.141592653589793;
const MAX_POINT_LIGHTS: u32 = 8u;

// The inverse-square term divides by the squared distance; a light exactly on a surface would
// otherwise produce an infinite value. The same floor exists in thermik-core.
const MIN_LIGHT_DISTANCE: f32 = 0.01;

// glTF allows a roughness of zero. The GGX denominator then reaches zero at the highlight and
// the pixel turns into a NaN; this floor keeps it finite without visibly dulling the surface.
const MIN_ROUGHNESS: f32 = 0.045;

// Reflectance of a dielectric at normal incidence. Four percent is the value the glTF spec and
// every PBR reference use; metals take their reflectance from the base colour instead.
const DIELECTRIC_F0: f32 = 0.04;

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
    motion_view_projection: mat4x4<f32>,
    previous_view_projection: mat4x4<f32>,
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

struct BatchUniforms {
    base_color: vec4<f32>,
    factors: vec4<f32>,
    first_instance: vec4<u32>,
};

struct InstanceData {
    model: mat4x4<f32>,
    normal_matrix: mat3x3<f32>,
    previous_model: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> frame: FrameUniforms;
@group(1) @binding(0) var<uniform> batch: BatchUniforms;
@group(1) @binding(1) var<storage, read> instances: array<InstanceData>;

// The entity id is not part of the batching key: every instance keeps its own matrix and its own
// previous matrix, so shadows and motion vectors remain per object.
fn instance_at(index: u32) -> InstanceData {
    return instances[batch.first_instance.x + index];
}
@group(2) @binding(0) var base_color_texture: texture_2d<f32>;
@group(2) @binding(1) var metallic_roughness_texture: texture_2d<f32>;
@group(2) @binding(2) var base_color_sampler: sampler;
@group(3) @binding(0) var shadow_map: texture_depth_2d;

// Depth bias for the comparison, in the light camera's normalized depth. The normal offset in
// the shadow vertex stage removes the acne at the source; this covers the precision left over.
const SHADOW_DEPTH_BIAS: f32 = 0.0005;

// One texel each way is a 3 by 3 kernel: enough to soften the edge without a second pass.
const PCF_RADIUS: i32 = 1;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @builtin(instance_index) instance_index: u32,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_position: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    let instance = instance_at(input.instance_index);
    var output: VertexOutput;
    let world = instance.model * vec4<f32>(input.position, 1.0);
    output.clip_position = frame.view_projection * world;
    output.world_position = world.xyz;
    output.world_normal = instance.normal_matrix * input.normal;
    output.uv = input.uv;
    return output;
}

/// Depth-only pass for the directional light.
///
/// The vertex is pushed into the surface along its normal by a fraction of a shadow texel before
/// projection. Acne comes from a texel storing the depth of a neighbouring point, which on a
/// slope is closer to the light than the point being shaded; moving the caster away from the
/// light makes that stored depth larger, so the receiver compares as lit. Pushing it the other
/// way, toward the light, makes the acne worse.
@vertex
fn vs_shadow(input: VertexInput) -> @builtin(position) vec4<f32> {
    let instance = instance_at(input.instance_index);
    var world = instance.model * vec4<f32>(input.position, 1.0);
    let normal = instance.normal_matrix * input.normal;
    let length_squared = dot(normal, normal);
    let unit_normal = select(
        vec3<f32>(0.0),
        normal * inverseSqrt(length_squared),
        length_squared > 1e-12,
    );
    world = vec4<f32>(world.xyz - unit_normal * frame.shadow_normal_offset, 1.0);
    return frame.light_view_projection * world;
}

/// 1 when the surface is lit, 0 when it is in shadow, with a 3 by 3 soft edge.
///
/// Outside the map there is no caster to compare against, so the surface counts as lit; clamping
/// to the border instead would smear the edge texel across the whole scene.
fn shadow_factor(world_position: vec3<f32>) -> f32 {
    let clip = frame.light_view_projection * vec4<f32>(world_position, 1.0);
    let uv = vec2<f32>(clip.x * 0.5 + 0.5, 0.5 - clip.y * 0.5);
    if uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 {
        return 1.0;
    }
    let depth = clip.z;
    if depth <= 0.0 || depth >= 1.0 {
        return 1.0;
    }

    let dimensions = vec2<i32>(textureDimensions(shadow_map));
    let base = vec2<i32>(uv * vec2<f32>(dimensions));
    var lit = 0.0;
    var samples = 0.0;
    for (var y = -PCF_RADIUS; y <= PCF_RADIUS; y = y + 1) {
        for (var x = -PCF_RADIUS; x <= PCF_RADIUS; x = x + 1) {
            let coordinate = clamp(
                base + vec2<i32>(x, y),
                vec2<i32>(0),
                dimensions - vec2<i32>(1),
            );
            let stored = textureLoad(shadow_map, coordinate, 0);
            lit += select(0.0, 1.0, depth - SHADOW_DEPTH_BIAS <= stored);
            samples += 1.0;
        }
    }
    return lit / samples;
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

/// Trowbridge-Reitz (GGX) normal distribution: how much of the microsurface faces the half
/// vector. This is what turns roughness into the width of a highlight.
fn distribution_ggx(n_dot_h: f32, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let denominator = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    return a2 / max(PI * denominator * denominator, 1e-7);
}

/// Smith's geometry term for direct lighting, with the Schlick-GGX approximation.
fn geometry_schlick_ggx(n_dot_x: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = r * r / 8.0;
    return n_dot_x / (n_dot_x * (1.0 - k) + k);
}

fn geometry_smith(n_dot_v: f32, n_dot_l: f32, roughness: f32) -> f32 {
    return geometry_schlick_ggx(n_dot_v, roughness) * geometry_schlick_ggx(n_dot_l, roughness);
}

/// Schlick's approximation of Fresnel: more reflective at grazing angles.
fn fresnel_schlick(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
    let x = clamp(1.0 - cos_theta, 0.0, 1.0);
    return f0 + (vec3<f32>(1.0) - f0) * pow(x, 5.0);
}

/// One light's contribution through the Cook-Torrance BRDF.
fn shade_surface(
    normal: vec3<f32>,
    to_camera: vec3<f32>,
    to_light: vec3<f32>,
    radiance: vec3<f32>,
    albedo: vec3<f32>,
    metallic: f32,
    roughness: f32,
    f0: vec3<f32>,
) -> vec3<f32> {
    let n_dot_l = max(dot(normal, to_light), 0.0);
    if n_dot_l <= 0.0 {
        return vec3<f32>(0.0);
    }
    let half_vector = normalize(to_camera + to_light);
    let n_dot_v = max(dot(normal, to_camera), 1e-4);
    let n_dot_h = max(dot(normal, half_vector), 0.0);
    let v_dot_h = max(dot(to_camera, half_vector), 0.0);

    let distribution = distribution_ggx(n_dot_h, roughness);
    let geometry = geometry_smith(n_dot_v, n_dot_l, roughness);
    let fresnel = fresnel_schlick(v_dot_h, f0);
    let specular = distribution * geometry * fresnel / (4.0 * n_dot_v * n_dot_l + 1e-4);

    // Energy that is not reflected has to be the only part available for diffuse scattering,
    // and a metal has no diffuse lobe at all. Without the second factor a metal glows.
    let kd = (vec3<f32>(1.0) - fresnel) * (1.0 - metallic);
    let diffuse = kd * albedo / PI;

    return (diffuse + specular) * radiance * n_dot_l;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    // The sampler undoes the sRGB curve of the colour texture only; the packed texture is bound
    // as linear data, so its values arrive as authored.
    let albedo = textureSample(base_color_texture, base_color_sampler, input.uv).rgb * batch.base_color.rgb;
    // Green is roughness, blue is metallic; the factors multiply the texture, which is what glTF
    // defines and what lets one texture serve many materials.
    let packed = textureSample(metallic_roughness_texture, base_color_sampler, input.uv);
    let metallic = clamp(batch.factors.x * packed.b, 0.0, 1.0);
    let roughness = clamp(batch.factors.y * packed.g, MIN_ROUGHNESS, 1.0);

    let normal = normalize(input.world_normal);
    let to_camera = normalize(frame.camera_position.xyz - input.world_position);
    let f0 = mix(vec3<f32>(DIELECTRIC_F0), albedo, metallic);

    var color = vec3<f32>(0.0);

    if frame.counts.x > 0u {
        let sun = frame.sun;
        let to_light = -sun.direction_intensity.xyz;
        let radiance = sun.color.xyz * sun.direction_intensity.w;
        // Only the sun casts shadows in M3; point lights are unshadowed.
        let shadow = shadow_factor(input.world_position);
        color += shade_surface(normal, to_camera, to_light, radiance, albedo, metallic, roughness, f0) * shadow;
    }

    let point_count = min(frame.counts.y, MAX_POINT_LIGHTS);
    for (var index = 0u; index < point_count; index = index + 1u) {
        let light = frame.points[index];
        let offset = light.position_radius.xyz - input.world_position;
        let distance = length(offset);
        let to_light = offset / max(distance, MIN_LIGHT_DISTANCE);
        let radiance = light.color_intensity.xyz * light.color_intensity.w
            * attenuation(distance, light.position_radius.w);
        color += shade_surface(normal, to_camera, to_light, radiance, albedo, metallic, roughness, f0);
    }

    // Without a background term the sides facing away from every light are pure black, which
    // reads as a bug. A hemisphere is the cheapest term that still has a direction; image-based
    // lighting replaces it in a later milestone.
    let hemisphere = mix(frame.ambient_ground.xyz, frame.ambient_sky.xyz, normal.y * 0.5 + 0.5);
    color += hemisphere * frame.ambient_strength * albedo;

    // Linear, not tone mapped: the upscaler sits between this pass and the tonemap, and it
    // cannot recover highlights that were already compressed here. Alpha marks coverage so the
    // tonemap can put the background behind the geometry without tone mapping it.
    return vec4<f32>(color, 1.0);
}
