//! Position, rotation and scale, and the matrix they produce.

use glam::{Mat4, Quat, Vec3};

/// A local transform: translation, rotation and scale, applied in that order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    /// Offset from the parent, in world units.
    pub translation: Vec3,
    /// Rotation around the entity's own origin.
    pub rotation: Quat,
    /// Scale along the entity's own axes.
    pub scale: Vec3,
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Transform {
    /// No offset, no rotation, unit scale.
    pub const IDENTITY: Self = Self {
        translation: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        scale: Vec3::ONE,
    };

    /// A transform that only translates.
    pub fn at(x: f32, y: f32, z: f32) -> Self {
        Self {
            translation: Vec3::new(x, y, z),
            ..Self::IDENTITY
        }
    }

    /// A transform that only translates, from a vector.
    pub fn from_translation(translation: Vec3) -> Self {
        Self {
            translation,
            ..Self::IDENTITY
        }
    }

    /// Scales uniformly along every axis; one is unchanged size.
    pub fn scaled(mut self, factor: f32) -> Self {
        self.scale = Vec3::splat(factor);
        self
    }

    /// Rotates around the entity's own Y axis, in radians.
    pub fn rotated_y(mut self, radians: f32) -> Self {
        self.rotation = Quat::from_rotation_y(radians);
        self
    }

    /// Takes a matrix apart into translation, rotation and scale.
    ///
    /// glTF stores node transforms as matrices, and the scene stores them decomposed so that a
    /// later animation system can change one part without rebuilding the others.
    pub fn from_matrix(matrix: Mat4) -> Self {
        let (scale, rotation, translation) = matrix.to_scale_rotation_translation();
        Self {
            translation,
            rotation,
            scale,
        }
    }

    /// The local matrix this transform describes.
    pub fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_matrix_survives_the_round_trip() {
        let transform = Transform {
            translation: Vec3::new(1.0, -2.0, 3.0),
            rotation: Quat::from_rotation_y(0.7),
            scale: Vec3::splat(2.0),
        };
        let restored = Transform::from_matrix(transform.matrix());
        assert!((restored.translation - transform.translation).length() < 1e-5);
        assert!(restored.rotation.dot(transform.rotation).abs() > 0.999);
        assert!((restored.scale - transform.scale).length() < 1e-5);
    }

    #[test]
    fn the_identity_matrix_comes_from_the_default() {
        assert_eq!(Transform::default().matrix(), Mat4::IDENTITY);
    }

    #[test]
    fn a_scaled_transform_changes_size_on_every_axis() {
        let transform = Transform::IDENTITY.scaled(2.5);
        assert!((transform.scale - Vec3::splat(2.5)).length() < 1e-5);
        let corner = transform.matrix().transform_point3(Vec3::ONE);
        assert!((corner - Vec3::splat(2.5)).length() < 1e-5);
    }

    #[test]
    fn a_y_rotation_turns_the_forward_axis() {
        let transform = Transform::IDENTITY.rotated_y(std::f32::consts::FRAC_PI_2);
        let forward = transform.rotation * Vec3::Z;
        assert!((forward - Vec3::X).length() < 1e-5);
    }
}
