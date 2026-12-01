//! A model as the scene sees it: a tree of nodes with transforms and drawable meshes.

use thermik_core::{MaterialId, MeshId, Transform};

/// One node of a loaded model.
#[derive(Clone, Debug)]
pub struct ModelNode {
    /// Name from the file, or `"node"` when the file has none.
    pub name: String,
    /// Local transform relative to the parent node.
    pub transform: Transform,
    /// Meshes drawn by this node, each with its material. A glTF mesh with several primitives
    /// produces several entries.
    pub meshes: Vec<(MeshId, MaterialId)>,
    /// Child node indices into [`Model::nodes`].
    pub children: Vec<usize>,
}

/// A model loaded from glTF, flattened to a node tree.
#[derive(Clone, Debug)]
pub struct Model {
    /// Every node of the file, in file order.
    pub nodes: Vec<ModelNode>,
    /// Indices of the nodes that have no parent.
    pub roots: Vec<usize>,
}
