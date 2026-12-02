//! A small render graph: passes declare what they read and write, the graph orders them and
//! reuses transient targets between frames.
//!
//! This is deliberately not a framework. The passes are a flat list, the resources are names, and
//! the only service the graph provides is the one the renderer cannot do safely by hand: proving
//! that every input is written by somebody and reusing the textures that back the intermediate
//! targets.

use std::collections::HashMap;
use std::fmt;

use wgpu::TextureUsages;

/// The name of one render target within a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ResourceId(pub(crate) &'static str);

/// The shape of a transient target.
///
/// Two targets with the same description are interchangeable, which is what lets the pool hand
/// out last frame's texture instead of creating a new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TextureDesc {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) format: wgpu::TextureFormat,
    pub(crate) usage: TextureUsages,
}

/// What a pass does; the renderer dispatches on this when the graph reaches the pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PassKind {
    Shadow,
    Scene,
    Motion,
    Upscale,
    Tonemap,
    DebugMotion,
    DebugDepth,
    Overlay,
}

/// One pass and the resources it touches.
pub(crate) struct PassDesc {
    pub(crate) name: &'static str,
    pub(crate) kind: PassKind,
    pub(crate) reads: &'static [ResourceId],
    pub(crate) writes: &'static [ResourceId],
}

/// Why a graph could not be ordered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphError {
    /// A pass reads a target that no pass writes and that is not imported from outside.
    UnwrittenInput {
        /// The pass that reads it.
        pass: &'static str,
        /// The target that is missing.
        resource: &'static str,
    },
    /// A pass writes a transient target without saying what shape it is.
    MissingDescriptor {
        /// The pass that writes it.
        pass: &'static str,
        /// The target without a description.
        resource: &'static str,
    },
    /// Two passes write the same target, so the order cannot decide which one wins.
    DuplicateWriter {
        /// The target written twice.
        resource: &'static str,
        /// The first pass that writes it.
        first: &'static str,
        /// The second pass that writes it.
        second: &'static str,
    },
    /// The passes depend on each other in a loop.
    Cycle {
        /// One pass left unordered by the loop.
        pass: &'static str,
    },
}

impl fmt::Display for GraphError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnwrittenInput { pass, resource } => write!(
                formatter,
                "the render graph cannot run pass '{pass}': it reads '{resource}', but no pass \
                 writes it.\n\
                 What to do: add the pass that produces '{resource}' or stop reading it; the \
                 target is not imported from outside the graph either."
            ),
            Self::MissingDescriptor { pass, resource } => write!(
                formatter,
                "the render graph cannot allocate '{resource}' for pass '{pass}': the pass \
                 writes it but the graph has no size or format for it.\n\
                 What to do: declare the target's descriptor before ordering the graph."
            ),
            Self::DuplicateWriter {
                resource,
                first,
                second,
            } => write!(
                formatter,
                "the render graph has two writers for '{resource}': '{first}' and '{second}'.\n\
                 What to do: give one of them a different target; the graph cannot choose which \
                 write the later passes should see."
            ),
            Self::Cycle { pass } => write!(
                formatter,
                "the render graph cannot order pass '{pass}': the passes depend on each other in \
                 a loop.\n\
                 What to do: break the loop by reading an earlier frame's copy instead."
            ),
        }
    }
}

impl std::error::Error for GraphError {}

/// A flat list of passes with their declared resources.
#[derive(Default)]
pub(crate) struct RenderGraph {
    passes: Vec<PassDesc>,
}

impl RenderGraph {
    /// An empty graph.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Adds a pass. The order of calls is the tie-breaker when two passes are independent.
    pub(crate) fn add(&mut self, pass: PassDesc) {
        self.passes.push(pass);
    }

    /// A pass by its index in the declaration order.
    pub(crate) fn pass(&self, index: usize) -> &PassDesc {
        &self.passes[index]
    }

    /// Checks the declarations and returns the pass indices in execution order.
    ///
    /// `external` are targets that already exist outside the graph (the surface, the shadow map).
    /// `descs` describe every transient target a pass may write.
    pub(crate) fn order(
        &self,
        external: &[ResourceId],
        descs: &HashMap<ResourceId, TextureDesc>,
    ) -> Result<Vec<usize>, GraphError> {
        let mut writer: HashMap<ResourceId, usize> = HashMap::new();
        for (index, pass) in self.passes.iter().enumerate() {
            for &resource in pass.writes {
                if !external.contains(&resource) && !descs.contains_key(&resource) {
                    return Err(GraphError::MissingDescriptor {
                        pass: pass.name,
                        resource: resource.0,
                    });
                }
                if let Some(&previous) = writer.get(&resource) {
                    return Err(GraphError::DuplicateWriter {
                        resource: resource.0,
                        first: self.passes[previous].name,
                        second: pass.name,
                    });
                }
                writer.insert(resource, index);
            }
        }

        let mut indegree = vec![0usize; self.passes.len()];
        let mut readers: Vec<Vec<usize>> = vec![Vec::new(); self.passes.len()];
        for (index, pass) in self.passes.iter().enumerate() {
            for &resource in pass.reads {
                if external.contains(&resource) {
                    continue;
                }
                let Some(&producer) = writer.get(&resource) else {
                    return Err(GraphError::UnwrittenInput {
                        pass: pass.name,
                        resource: resource.0,
                    });
                };
                if producer == index {
                    continue;
                }
                // Count each producer once even if a pass reads two targets from it.
                if !readers[producer].contains(&index) {
                    readers[producer].push(index);
                    indegree[index] += 1;
                }
            }
        }

        // Pick the smallest ready index so independent passes keep their declaration order.
        let mut ready: Vec<usize> = (0..self.passes.len())
            .filter(|&index| indegree[index] == 0)
            .collect();
        let mut ordered = Vec::with_capacity(self.passes.len());
        while !ready.is_empty() {
            let position = ready
                .iter()
                .enumerate()
                .min_by_key(|&(_, index)| *index)
                .map(|(position, _)| position)
                .unwrap_or_default();
            let index = ready.remove(position);
            ordered.push(index);
            for &reader in &readers[index] {
                indegree[reader] -= 1;
                if indegree[reader] == 0 {
                    ready.push(reader);
                }
            }
        }

        if ordered.len() != self.passes.len() {
            let stuck = indegree
                .iter()
                .position(|&value| value > 0)
                .unwrap_or_default();
            return Err(GraphError::Cycle {
                pass: self.passes[stuck].name,
            });
        }
        Ok(ordered)
    }
}

/// Textures that back transient targets, kept between frames.
#[derive(Default)]
pub(crate) struct TransientPool {
    entries: Vec<PooledTexture>,
}

struct PooledTexture {
    desc: TextureDesc,
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    in_use: bool,
}

impl TransientPool {
    /// A pool with no textures yet.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Marks every texture free at the start of a frame.
    pub(crate) fn begin_frame(&mut self) {
        for entry in &mut self.entries {
            entry.in_use = false;
        }
    }

    /// A view of a texture with `desc`, reusing a free one when the shape matches.
    pub(crate) fn acquire(
        &mut self,
        device: &wgpu::Device,
        desc: TextureDesc,
    ) -> wgpu::TextureView {
        let free = self
            .entries
            .iter_mut()
            .find(|entry| !entry.in_use && entry.desc == desc);
        if let Some(entry) = free {
            entry.in_use = true;
            return entry.view.clone();
        }

        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("thermik transient"),
            size: wgpu::Extent3d {
                width: desc.width,
                height: desc.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: desc.format,
            usage: desc.usage,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.entries.push(PooledTexture {
            desc,
            _texture: texture,
            view: view.clone(),
            in_use: true,
        });
        view
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: ResourceId = ResourceId("a");
    const B: ResourceId = ResourceId("b");
    const OUT: ResourceId = ResourceId("out");

    fn pass(
        name: &'static str,
        reads: &'static [ResourceId],
        writes: &'static [ResourceId],
    ) -> PassDesc {
        PassDesc {
            name,
            kind: PassKind::Scene,
            reads,
            writes,
        }
    }

    fn desc() -> HashMap<ResourceId, TextureDesc> {
        let mut descs = HashMap::new();
        for resource in [A, B, OUT] {
            descs.insert(
                resource,
                TextureDesc {
                    width: 8,
                    height: 8,
                    format: wgpu::TextureFormat::Rgba16Float,
                    usage: TextureUsages::RENDER_ATTACHMENT,
                },
            );
        }
        descs
    }

    #[test]
    fn a_pass_that_reads_an_unwritten_target_names_the_pass_and_the_target() {
        let mut graph = RenderGraph::new();
        graph.add(pass("scene", &[A], &[OUT]));
        let error = graph.order(&[], &desc()).expect_err("a has no writer");

        let message = error.to_string();
        assert!(message.contains("scene"));
        assert!(message.contains("'a'"));
        assert!(message.contains("no pass writes it"));
    }

    #[test]
    fn the_graph_orders_a_pass_after_its_producer_even_when_declared_first() {
        let mut graph = RenderGraph::new();
        graph.add(pass("consumer", &[A], &[OUT]));
        graph.add(pass("producer", &[], &[A]));

        let order = graph.order(&[], &desc()).expect("the graph is acyclic");
        let names: Vec<&str> = order.iter().map(|&i| graph.pass(i).name).collect();
        assert_eq!(names, vec!["producer", "consumer"]);
    }

    #[test]
    fn two_passes_writing_the_same_target_are_reported() {
        let mut graph = RenderGraph::new();
        graph.add(pass("first", &[], &[A]));
        graph.add(pass("second", &[], &[A]));

        let error = graph.order(&[], &desc()).expect_err("a has two writers");
        let message = error.to_string();
        assert!(message.contains("first"));
        assert!(message.contains("second"));
    }

    #[test]
    fn a_loop_between_passes_is_reported() {
        let mut graph = RenderGraph::new();
        graph.add(pass("one", &[B], &[A]));
        graph.add(pass("two", &[A], &[B]));

        let error = graph
            .order(&[], &desc())
            .expect_err("the passes form a loop");
        assert!(error.to_string().contains("loop"));
    }

    #[test]
    fn an_imported_target_satisfies_a_read_without_a_writer() {
        let mut graph = RenderGraph::new();
        graph.add(pass("scene", &[A], &[OUT]));
        let descs = desc();
        let order = graph.order(&[A], &descs).expect("a is imported");
        assert_eq!(order, vec![0]);
    }

    #[test]
    fn a_transient_write_without_a_description_is_reported() {
        let mut graph = RenderGraph::new();
        graph.add(pass("scene", &[], &[A]));
        let error = graph
            .order(&[], &HashMap::new())
            .expect_err("no descriptor");
        assert!(error.to_string().contains("no size or format"));
    }
}
