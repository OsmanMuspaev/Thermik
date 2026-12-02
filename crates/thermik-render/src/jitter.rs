//! Sub-pixel camera jitter for the temporal upscaler of a later milestone.
//!
//! The scene is drawn from a projection shifted by a fraction of a pixel, so that several frames
//! sample different points inside the same pixel. The jitter must not reach the motion vectors:
//! a temporal filter would read the shift as movement and smear the picture.

use glam::{Mat4, Vec2};

/// How many points the Halton sequence cycles through before repeating.
///
/// Eight is enough to spread the samples and short enough that a still frame does not visibly
/// crawl without temporal accumulation, which arrives with the upscaler.
pub(crate) const JITTER_SAMPLES: u32 = 8;

/// The two matrices a frame needs: the jittered one for the scene, the plain one for motion.
pub(crate) struct Projection {
    /// Projection times view, shifted by the current jitter sample.
    pub(crate) scene: Mat4,
    /// Projection times view without the shift; motion vectors reproject with this one.
    pub(crate) motion: Mat4,
}

/// Builds the scene and motion matrices for one sample.
pub(crate) fn projection(view_projection: Mat4, sample: u32, size: Vec2) -> Projection {
    let offset = offset_pixels(sample);
    Projection {
        scene: clip_shift(offset, size) * view_projection,
        motion: view_projection,
    }
}

/// The sample's offset in render pixels, in `[-0.5, 0.5)`.
pub(crate) fn offset_pixels(sample: u32) -> Vec2 {
    let index = sample % JITTER_SAMPLES;
    Vec2::new(halton(index + 1, 2) - 0.5, halton(index + 1, 3) - 0.5)
}

/// A matrix that shifts clip space by `offset` pixels of a target of `size`.
///
/// The shift is added to the `w` row, so it survives the perspective divide as a constant offset
/// in normalized device coordinates: a full pixel is two NDC units.
fn clip_shift(offset: Vec2, size: Vec2) -> Mat4 {
    let mut shift = Mat4::IDENTITY;
    shift.w_axis.x = 2.0 * offset.x / size.x.max(1.0);
    shift.w_axis.y = 2.0 * offset.y / size.y.max(1.0);
    shift
}

/// The radical inverse of `index` in `base`: the Halton sequence.
fn halton(mut index: u32, base: u32) -> f32 {
    let mut result = 0.0;
    let mut fraction = 1.0 / base as f32;
    while index > 0 {
        result += fraction * (index % base) as f32;
        index /= base;
        fraction /= base as f32;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_offset_stays_inside_half_a_pixel() {
        for sample in 0..JITTER_SAMPLES {
            let offset = offset_pixels(sample);
            assert!((-0.5..0.5).contains(&offset.x), "{offset:?}");
            assert!((-0.5..0.5).contains(&offset.y), "{offset:?}");
        }
    }

    #[test]
    fn the_sequence_does_not_repeat_inside_one_cycle() {
        let mut seen = Vec::new();
        for sample in 0..JITTER_SAMPLES {
            let offset = offset_pixels(sample);
            assert!(!seen.contains(&offset), "duplicate sample {offset:?}");
            seen.push(offset);
        }
    }

    #[test]
    fn a_full_pixel_offset_moves_ndc_by_two_units() {
        let shift = clip_shift(Vec2::new(1.0, -1.0), Vec2::new(100.0, 50.0));
        let shifted = shift * glam::Vec4::new(0.0, 0.0, 0.0, 1.0);

        assert!((shifted.x - 0.02).abs() < 1e-6);
        assert!((shifted.y + 0.04).abs() < 1e-6);
    }

    #[test]
    fn the_scene_matrix_moves_with_the_sample_but_the_motion_matrix_does_not() {
        let view_projection = Mat4::from_translation(glam::Vec3::new(0.0, 0.0, -5.0));
        let first = projection(view_projection, 0, Vec2::new(1280.0, 720.0));
        let second = projection(view_projection, 3, Vec2::new(1280.0, 720.0));

        assert_ne!(first.scene, second.scene);
        assert_eq!(first.motion, second.motion);
        assert_eq!(first.motion, view_projection);
    }
}
