//! Camera-frustum planes and box tests, with no GPU types.

use glam::{Mat4, Vec3, Vec4};
use thermik_core::Aabb;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Plane {
    normal: Vec3,
    distance: f32,
}

impl Plane {
    fn from_row(row: Vec4) -> Self {
        let normal = Vec3::new(row.x, row.y, row.z);
        let length = normal.length();
        if length > 1e-8 {
            Self {
                normal: normal / length,
                distance: row.w / length,
            }
        } else {
            Self {
                normal,
                distance: row.w,
            }
        }
    }

    fn distance_to(self, point: Vec3) -> f32 {
        self.normal.dot(point) + self.distance
    }
}

/// Six planes of an unjittered view-projection matrix.
///
/// The DirectX depth range used throughout the engine is zero to one, so the near plane is the
/// third clip row. Jitter would shift the planes by a fraction of a pixel and make objects on the
/// edge flicker, which is why the caller passes the plain projection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frustum {
    planes: [Plane; 6],
}

impl Frustum {
    /// Extracts the planes from a view-projection matrix.
    pub fn from_view_projection(view_projection: Mat4) -> Self {
        let x = view_projection.row(0);
        let y = view_projection.row(1);
        let z = view_projection.row(2);
        let w = view_projection.row(3);
        Self {
            planes: [
                Plane::from_row(w + x),
                Plane::from_row(w - x),
                Plane::from_row(w + y),
                Plane::from_row(w - y),
                Plane::from_row(z),
                Plane::from_row(w - z),
            ],
        }
    }

    /// Whether a point is inside the frustum; a point on a plane counts as inside.
    pub fn contains_point(&self, point: Vec3) -> bool {
        self.planes
            .iter()
            .all(|plane| plane.distance_to(point) >= 0.0)
    }

    /// Whether any part of a world-space box is inside the frustum.
    pub fn contains_aabb(&self, bounds: Aabb) -> bool {
        if bounds.is_empty() {
            return false;
        }
        let center = bounds.center();
        let extents = bounds.extents();
        self.planes.iter().all(|plane| {
            let distance = plane.distance_to(center);
            let radius = plane.normal.abs().dot(extents);
            // A point exactly on the boundary still contributes pixels, so equality stays in.
            distance >= -radius
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view_projection() -> Mat4 {
        let projection = glam::camera::rh::proj::directx::perspective(
            45f32.to_radians(),
            16.0 / 9.0,
            0.1,
            100.0,
        );
        let view =
            glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 0.0, 8.0), Vec3::ZERO, Vec3::Y);
        projection * view
    }

    #[test]
    fn a_point_inside_the_frustum_is_kept() {
        let frustum = Frustum::from_view_projection(view_projection());
        assert!(frustum.contains_point(Vec3::ZERO));
        assert!(frustum.contains_point(Vec3::new(0.5, 0.2, 0.0)));
    }

    #[test]
    fn a_point_far_outside_the_frustum_is_culled() {
        let frustum = Frustum::from_view_projection(view_projection());
        assert!(!frustum.contains_point(Vec3::new(40.0, 0.0, 0.0)));
        assert!(!frustum.contains_point(Vec3::new(0.0, 40.0, 0.0)));
    }

    #[test]
    fn an_aabb_inside_the_frustum_is_kept() {
        let frustum = Frustum::from_view_projection(view_projection());
        let bounds = Aabb {
            min: Vec3::new(-0.2, -0.2, -0.2),
            max: Vec3::new(0.2, 0.2, 0.2),
        };
        assert!(frustum.contains_aabb(bounds));
    }

    #[test]
    fn an_aabb_that_only_touches_the_frustum_edge_is_kept() {
        // The identity matrix puts the left plane at x = -1; the box just reaches it.
        let frustum = Frustum::from_view_projection(Mat4::IDENTITY);
        let bounds = Aabb {
            min: Vec3::new(-1.5, 0.0, 0.2),
            max: Vec3::new(-1.0, 0.5, 0.8),
        };
        assert!(frustum.contains_aabb(bounds));
    }

    #[test]
    fn an_aabb_outside_the_frustum_is_culled() {
        let frustum = Frustum::from_view_projection(view_projection());
        let bounds = Aabb {
            min: Vec3::new(30.0, -0.5, -0.5),
            max: Vec3::new(32.0, 0.5, 0.5),
        };
        assert!(!frustum.contains_aabb(bounds));
    }

    #[test]
    fn an_object_behind_the_camera_is_culled() {
        let frustum = Frustum::from_view_projection(view_projection());
        assert!(!frustum.contains_point(Vec3::new(0.0, 0.0, 12.0)));
        let bounds = Aabb {
            min: Vec3::new(-1.0, -1.0, 11.0),
            max: Vec3::new(1.0, 1.0, 13.0),
        };
        assert!(!frustum.contains_aabb(bounds));
    }

    #[test]
    fn a_point_on_the_near_plane_counts_as_inside() {
        // The identity matrix keeps the DirectX planes at x=-w, x=w, z=0 and z=w.
        let frustum = Frustum::from_view_projection(Mat4::IDENTITY);
        assert!(frustum.contains_point(Vec3::new(0.0, 0.0, 0.0)));
        assert!(!frustum.contains_point(Vec3::new(0.0, 0.0, -0.01)));
    }

    #[test]
    fn an_empty_box_is_never_drawn() {
        let frustum = Frustum::from_view_projection(view_projection());
        assert!(!frustum.contains_aabb(Aabb::EMPTY));
    }
}
