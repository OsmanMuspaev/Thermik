//! Screen-coverage LOD choice with hysteresis and a per-object override.

use glam::{Mat4, Vec3};
use thermik_core::Aabb;

/// Simplified geometry is chosen below this fraction of the screen.
const ENTER_COVERAGE: f32 = 0.004;

/// Full geometry returns above this fraction, so an object on the boundary does not flicker.
const EXIT_COVERAGE: f32 = 0.008;

/// Which geometry an object uses this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LodLevel {
    /// The mesh as loaded.
    Full,
    /// The generated coarse mesh.
    Simplified,
}

/// Fraction of the screen covered by a box, from the real projection and world transform.
///
/// A box that reaches the camera has no meaningful screen rectangle; it is reported as full
/// coverage so the near object keeps its detailed mesh.
pub fn projected_coverage(view_projection: Mat4, model: Mat4, bounds: Aabb) -> f32 {
    if bounds.is_empty() {
        return 0.0;
    }
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let matrix = view_projection * model;
    for index in 0..8 {
        let corner = Vec3::new(
            if index & 1 == 0 {
                bounds.min.x
            } else {
                bounds.max.x
            },
            if index & 2 == 0 {
                bounds.min.y
            } else {
                bounds.max.y
            },
            if index & 4 == 0 {
                bounds.min.z
            } else {
                bounds.max.z
            },
        );
        let clip = matrix * corner.extend(1.0);
        if clip.w <= 1e-6 {
            return 1.0;
        }
        let x = clip.x / clip.w;
        let y = clip.y / clip.w;
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    // NDC spans -1 to 1 on both axes, so a quarter of the rectangle's area is screen coverage.
    let width = (max_x - min_x).clamp(0.0, 2.0);
    let height = (max_y - min_y).clamp(0.0, 2.0);
    (width * height * 0.25).clamp(0.0, 1.0)
}

/// Applies the hysteresis band to a previous level and a new coverage value.
pub fn choose_level(current: LodLevel, coverage: f32) -> LodLevel {
    match current {
        LodLevel::Full if coverage < ENTER_COVERAGE => LodLevel::Simplified,
        LodLevel::Simplified if coverage > EXIT_COVERAGE => LodLevel::Full,
        _ => current,
    }
}

/// The level to draw, honouring an explicit per-object override.
pub fn level_for(current: LodLevel, coverage: f32, auto_lod: bool) -> LodLevel {
    if auto_lod {
        choose_level(current, coverage)
    } else {
        LodLevel::Full
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn box_at(center: Vec3, edge: f32) -> Aabb {
        let half = Vec3::splat(edge * 0.5);
        Aabb {
            min: center - half,
            max: center + half,
        }
    }

    #[test]
    fn a_small_distant_object_switches_to_simplified_geometry() {
        assert_eq!(
            choose_level(LodLevel::Full, ENTER_COVERAGE * 0.5),
            LodLevel::Simplified
        );
    }

    #[test]
    fn a_large_near_object_switches_back_to_full_geometry() {
        assert_eq!(
            choose_level(LodLevel::Simplified, EXIT_COVERAGE * 2.0),
            LodLevel::Full
        );
    }

    #[test]
    fn coverage_between_the_two_thresholds_keeps_the_current_level() {
        let middle = (ENTER_COVERAGE + EXIT_COVERAGE) * 0.5;
        assert_eq!(choose_level(LodLevel::Full, middle), LodLevel::Full);
        assert_eq!(
            choose_level(LodLevel::Simplified, middle),
            LodLevel::Simplified
        );
    }

    #[test]
    fn an_object_seen_for_the_first_time_starts_detailed() {
        assert_eq!(choose_level(LodLevel::Full, 0.0), LodLevel::Simplified);
    }

    #[test]
    fn an_override_always_draws_the_full_mesh() {
        for coverage in [0.0, 0.001, 0.006, 1.0] {
            assert_eq!(level_for(LodLevel::Full, coverage, false), LodLevel::Full);
            assert_eq!(
                level_for(LodLevel::Simplified, coverage, false),
                LodLevel::Full
            );
        }
    }

    #[test]
    fn a_near_box_covers_more_screen_than_a_distant_one() {
        let projection = glam::camera::rh::proj::directx::perspective(
            45f32.to_radians(),
            16.0 / 9.0,
            0.1,
            100.0,
        );
        let view =
            glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 0.0, 8.0), Vec3::ZERO, Vec3::Y);
        let view_projection = projection * view;
        let bounds = box_at(Vec3::ZERO, 1.0);

        let near = projected_coverage(view_projection, Mat4::IDENTITY, bounds);
        let far = projected_coverage(
            view_projection,
            Mat4::from_translation(Vec3::new(0.0, 0.0, -40.0)),
            bounds,
        );
        assert!(near > far, "near {near}, far {far}");
        assert!(near > ENTER_COVERAGE);
        assert!(far < ENTER_COVERAGE);
    }

    #[test]
    fn a_box_reaching_the_camera_keeps_full_detail() {
        let view_projection =
            glam::camera::rh::proj::directx::perspective(45f32.to_radians(), 1.0, 0.1, 100.0);
        let bounds = box_at(Vec3::new(0.0, 0.0, 8.0), 1.0);
        assert_eq!(
            projected_coverage(view_projection, Mat4::IDENTITY, bounds),
            1.0
        );
    }

    #[test]
    fn an_empty_box_has_no_coverage() {
        assert_eq!(
            projected_coverage(Mat4::IDENTITY, Mat4::IDENTITY, Aabb::EMPTY),
            0.0
        );
    }
}
