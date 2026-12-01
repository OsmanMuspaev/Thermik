//! Light sources as scene components.
//!
//! A light is data, not a renderer feature: it lives on an entity like a transform, and the
//! renderer receives it through the extracted frame. That keeps this crate free of `wgpu` and
//! lets two applications in one process own separate lighting.

use glam::Vec3;

/// Closest distance a point light is evaluated at, in world units.
///
/// The inverse-square term divides by the squared distance; without a floor, a light at the
/// surface would produce an infinite value.
const MIN_DISTANCE: f32 = 0.01;

/// A directional light: parallel rays from one direction, like the sun.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DirectionalLight {
    /// Direction the light travels, from the source toward the scene. Unit length.
    pub direction: Vec3,
    /// Linear RGB colour.
    pub color: Vec3,
    /// Brightness multiplier. The engine has no physical units yet.
    pub intensity: f32,
}

impl Default for DirectionalLight {
    fn default() -> Self {
        Self {
            // From above, ahead and to the left, which reads as daylight on a default scene.
            direction: Vec3::new(-0.35, -1.0, -0.45).normalize(),
            color: Vec3::ONE,
            intensity: 3.0,
        }
    }
}

impl DirectionalLight {
    /// A white sun from the default direction, as bright as the engine's default.
    pub fn new() -> Self {
        Self::default()
    }

    /// Points the light along a direction; a zero vector keeps the previous one.
    pub fn direction(mut self, x: f32, y: f32, z: f32) -> Self {
        if let Some(direction) = Vec3::new(x, y, z).try_normalize() {
            self.direction = direction;
        }
        self
    }

    /// Sets the linear RGB colour.
    pub fn color(mut self, r: f32, g: f32, b: f32) -> Self {
        self.color = Vec3::new(r, g, b);
        self
    }

    /// Sets the brightness multiplier.
    pub fn intensity(mut self, intensity: f32) -> Self {
        self.intensity = intensity;
        self
    }
}

/// A point light: a small source at a position, fading with distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointLight {
    /// Position in world units.
    pub position: Vec3,
    /// Linear RGB colour.
    pub color: Vec3,
    /// Brightness multiplier before the distance falloff.
    pub intensity: f32,
    /// Distance at which the light reaches zero, in world units.
    pub radius: f32,
}

impl Default for PointLight {
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            color: Vec3::ONE,
            intensity: 10.0,
            radius: 10.0,
        }
    }
}

impl PointLight {
    /// A white light at the origin with the engine's default brightness and reach.
    pub fn new() -> Self {
        Self::default()
    }

    /// Places the light at a position in world units.
    pub fn at(mut self, x: f32, y: f32, z: f32) -> Self {
        self.position = Vec3::new(x, y, z);
        self
    }

    /// Sets the linear RGB colour.
    pub fn color(mut self, r: f32, g: f32, b: f32) -> Self {
        self.color = Vec3::new(r, g, b);
        self
    }

    /// Sets the brightness multiplier before the distance falloff.
    pub fn intensity(mut self, intensity: f32) -> Self {
        self.intensity = intensity;
        self
    }

    /// Sets the distance at which the light reaches zero.
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// The falloff at a distance, on the same curve the fragment shader uses.
    pub fn attenuation(&self, distance: f32) -> f32 {
        attenuation(distance, self.radius)
    }
}

/// Inverse-square falloff with a smooth window that reaches zero at `radius`.
///
/// A hard cutoff leaves a visible step on the floor where the light stops. The window is smooth
/// in value and slope, so the edge cannot be seen, and it is squared to make the last stretch
/// fall faster than the inverse square alone would.
///
/// The fragment shader implements the same curve; change both together.
pub fn attenuation(distance: f32, radius: f32) -> f32 {
    if radius <= 0.0 {
        return 0.0;
    }
    let distance = distance.max(MIN_DISTANCE);
    let inverse_square = 1.0 / (distance * distance);
    let ratio = (distance / radius).clamp(0.0, 1.0);
    let window = 1.0 - ratio.powi(4);
    inverse_square * window * window
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zero_direction_keeps_a_usable_one() {
        let light = DirectionalLight::new().direction(0.0, 0.0, 0.0);
        assert!((light.direction.length() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn a_direction_is_normalised() {
        let light = DirectionalLight::new().direction(0.0, -2.0, 0.0);
        assert!((light.direction - Vec3::NEG_Y).length() < 1e-5);
    }

    #[test]
    fn attenuation_falls_monotonically_and_reaches_zero_at_the_radius() {
        let light = PointLight::new().radius(5.0);
        let mut previous = f32::INFINITY;
        for step in 1..=500 {
            let distance = step as f32 * 5.0 / 500.0;
            let value = light.attenuation(distance);
            assert!(
                value <= previous + 1e-6,
                "attenuation rose at {distance}: {value} > {previous}"
            );
            assert!(value >= 0.0);
            previous = value;
        }
        assert_eq!(light.attenuation(5.0), 0.0);
        assert_eq!(light.attenuation(6.0), 0.0);
    }

    #[test]
    fn attenuation_is_finite_at_the_light_position() {
        let light = PointLight::new().radius(5.0);
        let value = light.attenuation(0.0);
        assert!(value.is_finite());
        assert!(value > 0.0);
    }

    #[test]
    fn a_light_with_no_radius_contributes_nothing() {
        assert_eq!(attenuation(1.0, 0.0), 0.0);
    }
}
