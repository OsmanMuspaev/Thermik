//! The frame plan the facade hands to the renderer, before any GPU work.

use std::collections::HashMap;

use glam::Mat4;
use thermik_auto::{group_batches, level_for, projected_coverage, BatchKey, Frustum, LodLevel};
use thermik_core::{Aabb, MeshId};
use thermik_render::{DrawBatch, DrawItem};

/// Counts the automatic work done while building one frame plan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AutomationSummary {
    /// Objects outside the camera frustum.
    pub culled_object_count: usize,
    /// Objects that share an instance draw with at least one other object.
    pub instanced_object_count: usize,
    /// Instance draws the renderer will encode.
    pub batch_count: usize,
    /// Objects drawn with generated simplified geometry.
    pub simplified_object_count: usize,
}

/// The items and instance draws of one frame, after culling, LOD and batching.
#[derive(Debug)]
pub(crate) struct FramePlan {
    /// Drawable objects in layer order, regrouped so each batch is contiguous.
    pub items: Vec<DrawItem>,
    /// One draw per group of identical mesh, material and layer.
    pub batches: Vec<DrawBatch>,
    /// What automation did to get here.
    pub summary: AutomationSummary,
}

/// Builds a frame plan from extracted objects.
///
/// With `enabled` false nothing is culled, simplified or batched: the one switch really removes
/// every automatic decision, not just adaptive quality.
pub(crate) fn build_frame_plan(
    extracted: &[DrawItem],
    mesh_bounds: &HashMap<MeshId, Aabb>,
    lod_meshes: &HashMap<MeshId, MeshId>,
    lod_levels: &mut HashMap<u64, LodLevel>,
    auto_lod: &HashMap<u64, bool>,
    view_projection: Mat4,
    enabled: bool,
) -> FramePlan {
    let mut summary = AutomationSummary::default();

    if !enabled {
        let mut items = extracted.to_vec();
        items.sort_by_key(|item| item.layer);
        let batches: Vec<DrawBatch> = items
            .iter()
            .enumerate()
            .map(|(index, item)| DrawBatch {
                mesh: item.mesh,
                material: item.material,
                layer: item.layer,
                first: index as u32,
                instance_count: 1,
            })
            .collect();
        summary.batch_count = batches.len();
        return FramePlan {
            items,
            batches,
            summary,
        };
    }

    let frustum = Frustum::from_view_projection(view_projection);
    let mut visible = Vec::with_capacity(extracted.len());
    for item in extracted {
        let bounds = mesh_bounds.get(&item.mesh).copied().unwrap_or(Aabb::EMPTY);
        if !frustum.contains_aabb(bounds.transformed(item.transform)) {
            summary.culled_object_count += 1;
            continue;
        }
        let mut drawable = *item;
        if let Some(&simplified_mesh) = lod_meshes.get(&item.mesh) {
            let current = lod_levels.get(&item.id).copied().unwrap_or(LodLevel::Full);
            let allowed = auto_lod.get(&item.id).copied().unwrap_or(true);
            let coverage = projected_coverage(view_projection, item.transform, bounds);
            let level = level_for(current, coverage, allowed);
            lod_levels.insert(item.id, level);
            if level == LodLevel::Simplified {
                drawable.mesh = simplified_mesh;
                summary.simplified_object_count += 1;
            }
        }
        visible.push(drawable);
    }

    visible.sort_by_key(|item| item.layer);
    let groups = group_batches(&visible, |item| BatchKey {
        mesh: item.mesh,
        material: item.material,
        layer: item.layer,
    });

    // Regrouping makes each batch a contiguous slice, which the shader can address with one
    // offset into the instance buffer. Group order keeps the layer order of the sorted items.
    let mut items = Vec::with_capacity(visible.len());
    let mut batches = Vec::with_capacity(groups.len());
    for group in groups {
        let first = items.len() as u32;
        let count = group.indices.len() as u32;
        for &index in &group.indices {
            items.push(visible[index as usize]);
        }
        if count > 1 {
            summary.instanced_object_count += count as usize;
        }
        batches.push(DrawBatch {
            mesh: group.key.mesh,
            material: group.key.material,
            layer: group.key.layer,
            first,
            instance_count: count,
        });
    }
    summary.batch_count = batches.len();

    FramePlan {
        items,
        batches,
        summary,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;
    use thermik_core::MaterialId;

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

    fn item(id: u64, mesh: u32, x: f32, z: f32) -> DrawItem {
        DrawItem {
            id,
            mesh: MeshId(mesh),
            material: MaterialId(0),
            transform: Mat4::from_translation(Vec3::new(x, 0.0, z)),
            layer: 0,
        }
    }

    fn bounds() -> HashMap<MeshId, Aabb> {
        let mut bounds = HashMap::new();
        bounds.insert(
            MeshId(1),
            Aabb {
                min: Vec3::splat(-0.5),
                max: Vec3::splat(0.5),
            },
        );
        bounds
    }

    #[test]
    fn auto_mode_culls_objects_behind_the_camera() {
        let extracted = [item(1, 1, 0.0, 0.0), item(2, 1, 0.0, 12.0)];
        let mut levels = HashMap::new();
        let mut plan = build_frame_plan(
            &extracted,
            &bounds(),
            &HashMap::new(),
            &mut levels,
            &HashMap::new(),
            view_projection(),
            true,
        );

        assert_eq!(plan.items.len(), 1);
        assert_eq!(plan.summary.culled_object_count, 1);
        plan.items.sort_by_key(|item| item.id);
        assert_eq!(plan.items[0].id, 1);
    }

    #[test]
    fn auto_mode_instances_identical_meshes_in_one_contiguous_batch() {
        let extracted = [item(1, 1, -0.3, 0.0), item(2, 1, 0.3, 0.0)];
        let mut levels = HashMap::new();
        let plan = build_frame_plan(
            &extracted,
            &bounds(),
            &HashMap::new(),
            &mut levels,
            &HashMap::new(),
            view_projection(),
            true,
        );

        assert_eq!(plan.items.len(), 2);
        assert_eq!(plan.batches.len(), 1);
        assert_eq!(plan.batches[0].first, 0);
        assert_eq!(plan.batches[0].instance_count, 2);
        assert_eq!(plan.summary.instanced_object_count, 2);
    }

    #[test]
    fn distant_objects_use_the_generated_lod_mesh() {
        let mut lod_meshes = HashMap::new();
        lod_meshes.insert(MeshId(1), MeshId(101));
        let extracted = [item(1, 1, 0.0, -40.0)];
        let mut levels = HashMap::new();
        let plan = build_frame_plan(
            &extracted,
            &bounds(),
            &lod_meshes,
            &mut levels,
            &HashMap::new(),
            view_projection(),
            true,
        );

        assert_eq!(plan.items[0].mesh, MeshId(101));
        assert_eq!(plan.summary.simplified_object_count, 1);
        assert_eq!(levels.get(&1), Some(&LodLevel::Simplified));
    }

    #[test]
    fn an_auto_lod_override_keeps_the_full_mesh() {
        let mut lod_meshes = HashMap::new();
        lod_meshes.insert(MeshId(1), MeshId(101));
        let mut overrides = HashMap::new();
        overrides.insert(1u64, false);
        let extracted = [item(1, 1, 0.0, -40.0)];
        let mut levels = HashMap::new();
        let plan = build_frame_plan(
            &extracted,
            &bounds(),
            &lod_meshes,
            &mut levels,
            &overrides,
            view_projection(),
            true,
        );

        assert_eq!(plan.items[0].mesh, MeshId(1));
        assert_eq!(plan.summary.simplified_object_count, 0);
    }

    #[test]
    fn manual_mode_keeps_every_object_and_every_draw_call() {
        let extracted = [
            item(1, 1, 0.0, 0.0),
            item(2, 1, 0.3, 0.0),
            item(3, 1, 0.0, 12.0),
        ];
        let mut levels = HashMap::new();
        let plan = build_frame_plan(
            &extracted,
            &bounds(),
            &HashMap::new(),
            &mut levels,
            &HashMap::new(),
            view_projection(),
            false,
        );

        assert_eq!(plan.items.len(), 3);
        assert_eq!(plan.batches.len(), 3);
        assert!(plan.batches.iter().all(|batch| batch.instance_count == 1));
        assert_eq!(plan.summary.culled_object_count, 0);
        assert_eq!(plan.summary.instanced_object_count, 0);
        assert_eq!(plan.summary.simplified_object_count, 0);
        assert!(levels.is_empty());
    }
}
