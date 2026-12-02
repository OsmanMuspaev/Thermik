// Motion vectors: where each pixel moved between the previous frame and this one.
//
// Convention, fixed here and in docs/en/rendering.md:
//   value = current NDC - previous NDC, in the range [-1, 1], Y pointing up.
// NDC rather than pixels keeps the buffer independent of the render resolution, and the upscaler
// of M7 converts it by multiplying with half the render size. A static camera and a static
// object produce exactly zero; an object moving right produces a positive X.
//
// Neither matrix carries the camera jitter. If the jittered projection were used for
// reprojection, the sub-pixel offset would read as motion and every temporal filter would smear
// the picture.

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

fn instance_at(index: u32) -> InstanceData {
    return instances[batch.first_instance.x + index];
}

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @builtin(instance_index) instance_index: u32,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_position: vec3<f32>,
    @location(1) previous_world_position: vec3<f32>,
};

@vertex
fn vs_motion(input: VertexInput) -> VertexOutput {
    let instance = instance_at(input.instance_index);
    let world = instance.model * vec4<f32>(input.position, 1.0);
    let previous = instance.previous_model * vec4<f32>(input.position, 1.0);
    var output: VertexOutput;
    output.clip_position = frame.motion_view_projection * world;
    output.world_position = world.xyz;
    output.previous_world_position = previous.xyz;
    return output;
}

@fragment
fn fs_motion(input: VertexOutput) -> @location(0) vec2<f32> {
    // Projecting the interpolated world position per fragment, rather than interpolating the
    // vertex clip positions, keeps the vector correct across a rotating object.
    let current = frame.motion_view_projection * vec4<f32>(input.world_position, 1.0);
    let previous = frame.previous_view_projection * vec4<f32>(input.previous_world_position, 1.0);
    // A point behind either camera has no screen position; the upscaler resolves those pixels
    // from depth, so a zero is the honest value here.
    if current.w <= 1e-6 || previous.w <= 1e-6 {
        return vec2<f32>(0.0);
    }
    let current_ndc = current.xy / current.w;
    let previous_ndc = previous.xy / previous.w;
    return current_ndc - previous_ndc;
}
