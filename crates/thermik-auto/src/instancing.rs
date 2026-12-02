//! Pure grouping of identical drawables into batches.

use std::collections::HashMap;

use thermik_core::{MaterialId, MeshId};

/// What has to match before two objects can share one draw call.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BatchKey {
    /// Geometry to draw.
    pub mesh: MeshId,
    /// Material to draw it with.
    pub material: MaterialId,
    /// Draw layer; batching must never reorder layers.
    pub layer: i16,
}

/// Indices of the items that form one instance draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Batch {
    /// The shared mesh, material and layer.
    pub key: BatchKey,
    /// Positions of the items in the input slice.
    pub indices: Vec<u32>,
}

/// Groups input items by [`BatchKey`] without changing their first-seen order.
///
/// The caller passes items in layer order, so the resulting batches keep that order too. Nothing
/// here reads geometry or GPU state: separate entity ids remain available at the same indices.
pub fn group_batches<T>(items: &[T], key_of: impl Fn(&T) -> BatchKey) -> Vec<Batch> {
    let mut groups: Vec<Batch> = Vec::new();
    let mut slots: HashMap<BatchKey, usize> = HashMap::new();
    for (index, item) in items.iter().enumerate() {
        let key = key_of(item);
        match slots.get(&key) {
            Some(&slot) => groups[slot].indices.push(index as u32),
            None => {
                slots.insert(key, groups.len());
                groups.push(Batch {
                    key,
                    indices: vec![index as u32],
                });
            }
        }
    }
    groups
}

/// How many draw calls the batches save compared with drawing every item on its own.
pub fn draw_calls_saved(item_count: usize, batches: &[Batch]) -> usize {
    item_count.saturating_sub(batches.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy)]
    struct Item {
        mesh: u32,
        material: u32,
        layer: i16,
    }

    fn key(item: &Item) -> BatchKey {
        BatchKey {
            mesh: MeshId(item.mesh),
            material: MaterialId(item.material),
            layer: item.layer,
        }
    }

    #[test]
    fn identical_meshes_share_one_batch() {
        let items = [
            Item {
                mesh: 1,
                material: 2,
                layer: 0,
            },
            Item {
                mesh: 1,
                material: 2,
                layer: 0,
            },
            Item {
                mesh: 1,
                material: 2,
                layer: 0,
            },
        ];
        let batches = group_batches(&items, key);

        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].indices, vec![0, 1, 2]);
        assert_eq!(draw_calls_saved(items.len(), &batches), 2);
    }

    #[test]
    fn different_materials_do_not_share_a_batch() {
        let items = [
            Item {
                mesh: 1,
                material: 2,
                layer: 0,
            },
            Item {
                mesh: 1,
                material: 3,
                layer: 0,
            },
        ];
        let batches = group_batches(&items, key);

        assert_eq!(batches.len(), 2);
        assert_eq!(draw_calls_saved(items.len(), &batches), 0);
    }

    #[test]
    fn different_layers_do_not_share_a_batch() {
        let items = [
            Item {
                mesh: 1,
                material: 2,
                layer: 0,
            },
            Item {
                mesh: 1,
                material: 2,
                layer: 1,
            },
        ];
        let batches = group_batches(&items, key);

        assert_eq!(batches.len(), 2);
        assert_eq!(batches[0].key.layer, 0);
        assert_eq!(batches[1].key.layer, 1);
    }

    #[test]
    fn a_mixed_slice_groups_only_what_matches() {
        let items = [
            Item {
                mesh: 1,
                material: 2,
                layer: 0,
            },
            Item {
                mesh: 2,
                material: 2,
                layer: 0,
            },
            Item {
                mesh: 1,
                material: 2,
                layer: 0,
            },
            Item {
                mesh: 1,
                material: 2,
                layer: 1,
            },
        ];
        let batches = group_batches(&items, key);

        assert_eq!(batches.len(), 3);
        assert_eq!(batches[0].indices, vec![0, 2]);
        assert_eq!(batches[1].indices, vec![1]);
        assert_eq!(batches[2].indices, vec![3]);
        assert_eq!(draw_calls_saved(items.len(), &batches), 1);
    }

    #[test]
    fn an_empty_slice_produces_no_batches() {
        let items: [Item; 0] = [];
        assert!(group_batches(&items, key).is_empty());
        assert_eq!(draw_calls_saved(0, &[]), 0);
    }
}
