//! A camera that orbits a point, so a shape can be looked at from every side.

use glam::{Mat4, Vec3};

/// How far the camera may tilt before it looks straight down or straight up.
///
/// At exactly a quarter turn the view direction is parallel to the up vector and the view matrix
/// degenerates, so the limit stops just short of it.
const MAX_PITCH: f32 = 89.0 * std::f32::consts::PI / 180.0;

/// Closest the camera may come to its target, in world units.
const MIN_DISTANCE: f32 = 0.5;

/// Furthest the camera may go from its target, in world units.
const MAX_DISTANCE: f32 = 50.0;

/// A camera component: it circles a target and builds the view-projection matrix.
///
/// The camera is an entity like any other, so two scenes in one process each own their camera
/// instead of sharing a global one.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    target: Vec3,
    yaw: f32,
    pitch: f32,
    distance: f32,
    fov_y: f32,
    near: f32,
    far: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            target: Vec3::ZERO,
            yaw: 0.6,
            pitch: 0.35,
            distance: 5.0,
            fov_y: 45f32.to_radians(),
            near: 0.1,
            far: 100.0,
        }
    }
}

impl Camera {
    /// A camera looking at the origin from a three-quarter angle.
    pub fn new() -> Self {
        Self::default()
    }

    /// Places the camera at an eye position, keeping its target.
    ///
    /// The distance is clamped to the orbit range, so an extreme position still produces a
    /// usable matrix rather than a camera inside the near plane.
    pub fn at(mut self, x: f32, y: f32, z: f32) -> Self {
        let offset = Vec3::new(x, y, z) - self.target;
        let distance = offset.length();
        if distance > f32::EPSILON {
            self.distance = distance.clamp(MIN_DISTANCE, MAX_DISTANCE);
            self.pitch = (offset.y / distance).asin().clamp(-MAX_PITCH, MAX_PITCH);
            self.yaw = offset.x.atan2(offset.z);
        }
        self
    }

    /// Turns the camera around the target. Angles are in radians.
    pub fn orbit(&mut self, delta_yaw: f32, delta_pitch: f32) {
        self.yaw += delta_yaw;
        self.pitch = (self.pitch + delta_pitch).clamp(-MAX_PITCH, MAX_PITCH);
    }

    /// Moves the camera closer by a factor below one, or further by a factor above one.
    pub fn zoom(&mut self, factor: f32) {
        self.distance = (self.distance * factor).clamp(MIN_DISTANCE, MAX_DISTANCE);
    }

    /// The point the camera orbits.
    pub fn target(&self) -> Vec3 {
        self.target
    }

    /// Distance to the near plane, in world units.
    pub fn near(&self) -> f32 {
        self.near
    }

    /// Distance to the far plane, in world units.
    pub fn far(&self) -> f32 {
        self.far
    }

    /// Where the camera stands.
    pub fn eye(&self) -> Vec3 {
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();
        let offset = Vec3::new(cos_pitch * sin_yaw, sin_pitch, cos_pitch * cos_yaw);
        self.target + offset * self.distance
    }

    /// Projection times view, for a surface of the given aspect ratio.
    pub fn view_projection(&self, aspect: f32) -> Mat4 {
        // A minimised window reports a zero size; the aspect must stay positive even then, or
        // the projection fills with infinities.
        let aspect = aspect.max(f32::EPSILON);
        // The DirectX depth range, 0 to 1, is the one wgpu expects; the OpenGL range would put
        // half the scene behind the near plane.
        let projection =
            glam::camera::rh::proj::directx::perspective(self.fov_y, aspect, self.near, self.far);
        let view = glam::camera::rh::view::look_at_mat4(self.eye(), self.target, Vec3::Y);
        projection * view
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pitch_stops_short_of_vertical() {
        let mut camera = Camera::new();
        camera.orbit(0.0, 10.0);
        assert!(camera.pitch <= MAX_PITCH);
        camera.orbit(0.0, -20.0);
        assert!(camera.pitch >= -MAX_PITCH);
    }

    #[test]
    fn a_steep_camera_still_produces_a_usable_matrix() {
        let mut camera = Camera::new();
        camera.orbit(0.0, 10.0);
        let matrix = camera.view_projection(16.0 / 9.0);
        assert!(matrix.to_cols_array().iter().all(|value| value.is_finite()));
        assert!(matrix.determinant().abs() > f32::EPSILON);
    }

    #[test]
    fn placing_the_camera_puts_the_eye_at_the_requested_point() {
        let camera = Camera::new().at(0.0, 2.0, 5.0);
        assert!((camera.eye() - Vec3::new(0.0, 2.0, 5.0)).length() < 1e-5);
    }

    #[test]
    fn zoom_stays_within_reach() {
        let mut camera = Camera::new();
        for _ in 0..100 {
            camera.zoom(0.5);
        }
        assert!(camera.distance >= MIN_DISTANCE);
        for _ in 0..100 {
            camera.zoom(2.0);
        }
        assert!(camera.distance <= MAX_DISTANCE);
    }

    #[test]
    fn a_zero_aspect_does_not_produce_infinities() {
        let camera = Camera::new();
        let matrix = camera.view_projection(0.0);
        assert!(matrix.to_cols_array().iter().all(|value| value.is_finite()));
    }
}
