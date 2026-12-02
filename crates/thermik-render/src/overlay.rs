//! The GPU side of the diagnostics panel: a font atlas and one quad pass.

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::font::{self};

/// Scale of one 5 by 7 glyph in output pixels.
const GLYPH_SCALE: f32 = 2.0;
/// Vertical distance between two lines of text.
const LINE_HEIGHT: f32 = 17.0;
/// Margin around the panel, in output pixels.
const MARGIN: f32 = 10.0;
/// Longest line shown; longer advice is clipped rather than covering the picture.
const MAX_COLUMNS: usize = 64;
/// Most lines the panel can hold.
const MAX_LINES: usize = 28;
/// One background quad plus every possible glyph.
const MAX_QUADS: usize = 1 + MAX_LINES * MAX_COLUMNS;

/// Density of the panel background.
const PANEL_COLOR: [f32; 4] = [0.01, 0.015, 0.03, 0.82];
/// Text colour, in linear space.
const TEXT_COLOR: [f32; 4] = [0.92, 0.94, 1.0, 1.0];

/// One corner of one glyph quad in output pixels.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct OverlayVertex {
    position: [f32; 2],
    uv: [f32; 2],
    color: [f32; 4],
}

/// The vertex layout the overlay pipeline reads.
pub(crate) const VERTEX_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: size_of::<OverlayVertex>() as wgpu::BufferAddress,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4],
};

/// Resources that exist only while the panel is shown.
pub(crate) struct OverlayResources {
    /// Kept alive so the view stays valid for the lifetime of the renderer.
    _atlas: wgpu::Texture,
    atlas_view: wgpu::TextureView,
    vertex_buffer: wgpu::Buffer,
}

/// Everything that changes between overlay frames.
pub(crate) struct OverlayDraw<'a> {
    /// Pipeline created once by the renderer.
    pub(crate) pipeline: &'a wgpu::RenderPipeline,
    /// Queue used to upload this frame's glyphs.
    pub(crate) queue: &'a wgpu::Queue,
    /// The surface the panel writes to.
    pub(crate) target: &'a wgpu::TextureView,
    /// Text produced by `thermik-diag`.
    pub(crate) lines: &'a [String],
    /// Size of the surface, in pixels.
    pub(crate) output_size: (u32, u32),
    /// Bind group sampling COMPOSED and the atlas.
    pub(crate) bind_group: &'a wgpu::BindGroup,
}

impl OverlayResources {
    /// The atlas view the overlay bind group samples.
    pub(crate) fn atlas_view(&self) -> &wgpu::TextureView {
        &self.atlas_view
    }
}

impl OverlayResources {
    /// Creates the atlas and the reusable quad buffer on the first frame with a panel.
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let pixels = font::atlas();
        let atlas = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("thermik overlay atlas"),
                size: wgpu::Extent3d {
                    width: font::ATLAS_WIDTH,
                    height: font::ATLAS_HEIGHT,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &pixels,
        );
        let atlas_view = atlas.create_view(&wgpu::TextureViewDescriptor::default());
        let vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("thermik overlay quads"),
            size: (MAX_QUADS * 6 * size_of::<OverlayVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            _atlas: atlas,
            atlas_view,
            vertex_buffer,
        }
    }

    /// Uploads this frame's glyphs and draws them over the composed image.
    pub(crate) fn encode(&self, encoder: &mut wgpu::CommandEncoder, draw: OverlayDraw<'_>) {
        let vertices = build_vertices(draw.lines, draw.output_size);
        if vertices.is_empty() {
            return;
        }
        draw.queue
            .write_buffer(&self.vertex_buffer, 0, bytemuck::cast_slice(&vertices));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("thermik overlay pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: draw.target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    // The shader copies COMPOSED for every pixel, so there is nothing to preserve.
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(draw.pipeline);
        pass.set_bind_group(0, draw.bind_group, &[]);
        pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        pass.draw(0..vertices.len() as u32, 0..1);
    }
}

/// Builds the quads for the panel background and its text, without touching a GPU.
pub(crate) fn build_vertices(lines: &[String], output_size: (u32, u32)) -> Vec<OverlayVertex> {
    let mut vertices = Vec::new();
    let lines = &lines[..lines.len().min(MAX_LINES)];
    if lines.is_empty() || output_size.0 == 0 || output_size.1 == 0 {
        return vertices;
    }
    let columns = lines
        .iter()
        .map(|line| line.chars().take(MAX_COLUMNS).count())
        .max()
        .unwrap_or(0);
    let glyph_width = font::GLYPH_WIDTH as f32 * GLYPH_SCALE;
    let glyph_height = font::GLYPH_HEIGHT as f32 * GLYPH_SCALE;
    let panel_x = MARGIN * 0.4;
    let panel_y = MARGIN * 0.4;
    let panel_width = (columns as f32 * glyph_width + MARGIN * 2.0)
        .min(output_size.0 as f32 - panel_x - 1.0)
        .max(1.0);
    let panel_height = (lines.len() as f32 * LINE_HEIGHT + MARGIN * 2.0)
        .min(output_size.1 as f32 - panel_y - 1.0)
        .max(1.0);
    push_quad(
        &mut vertices,
        panel_x,
        panel_y,
        panel_width,
        panel_height,
        font::block_uv(),
        PANEL_COLOR,
    );

    for (row, line) in lines.iter().enumerate() {
        let mut column = 0usize;
        for ch in line.chars().take(MAX_COLUMNS) {
            let Some(index) = font::glyph_index(ch) else {
                continue;
            };
            let x = MARGIN + column as f32 * glyph_width;
            let y = MARGIN + row as f32 * LINE_HEIGHT;
            if x + glyph_width > output_size.0 as f32 || y + glyph_height > output_size.1 as f32 {
                break;
            }
            push_quad(
                &mut vertices,
                x,
                y,
                glyph_width,
                glyph_height,
                font::glyph_uv(index),
                TEXT_COLOR,
            );
            column += 1;
        }
    }
    vertices
}

fn push_quad(
    vertices: &mut Vec<OverlayVertex>,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    uv: [[f32; 2]; 2],
    color: [f32; 4],
) {
    let [[u0, v0], [u1, v1]] = uv;
    let corners = [
        ([x, y], [u0, v0]),
        ([x + width, y], [u1, v0]),
        ([x, y + height], [u0, v1]),
        ([x + width, y], [u1, v0]),
        ([x + width, y + height], [u1, v1]),
        ([x, y + height], [u0, v1]),
    ];
    vertices.extend(corners.map(|(position, uv)| OverlayVertex {
        position,
        uv,
        color,
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_panel_uploads_nothing() {
        assert!(build_vertices(&[], (1280, 720)).is_empty());
    }

    #[test]
    fn one_line_produces_a_background_and_one_quad_per_glyph() {
        let vertices = build_vertices(&["ab".to_string()], (1280, 720));
        assert_eq!(vertices.len(), 3 * 6);
    }

    #[test]
    fn characters_without_a_glyph_are_skipped() {
        let vertices = build_vertices(&["a".to_string()], (1280, 720));
        let unicode = build_vertices(&["я".to_string()], (1280, 720));
        assert_eq!(unicode.len(), 6);
        assert_eq!(vertices.len(), 12);
    }

    #[test]
    fn a_long_panel_is_clipped_to_the_output() {
        let line = "x".repeat(200);
        let vertices = build_vertices(&[line], (200, 100));
        assert!(vertices.len() <= MAX_QUADS * 6);
        for vertex in &vertices {
            assert!(vertex.position[0] <= 200.0);
            assert!(vertex.position[1] <= 100.0);
        }
    }

    #[test]
    fn the_vertex_buffer_holds_at_most_the_declared_number_of_quads() {
        let lines: Vec<String> = (0..MAX_LINES).map(|_| "x".repeat(MAX_COLUMNS)).collect();
        let vertices = build_vertices(&lines, (4000, 4000));
        assert!(vertices.len() <= MAX_QUADS * 6);
    }
}
