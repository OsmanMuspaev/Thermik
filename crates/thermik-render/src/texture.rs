//! One material as the GPU sees it: a texture bind group and the base colour.

use thermik_core::TextureData;

/// A texture and its sampler, already bound together.
pub(crate) struct GpuTexture {
    pub(crate) bind_group: wgpu::BindGroup,
}

/// Uploads `data` and returns a bind group that samples it.
///
/// Invalid data (zero size or a wrong byte count) becomes a white pixel rather than a panic: a
/// bad texture should show up as a flat surface, not take the process down.
pub(crate) fn create(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    label: &str,
    data: &TextureData,
) -> GpuTexture {
    let expected = data.width as usize * data.height as usize * 4;
    let valid = data.width > 0 && data.height > 0 && data.pixels.len() == expected;
    let (width, height) = if valid {
        (data.width, data.height)
    } else {
        (1, 1)
    };
    let pixels = if valid {
        data.pixels.as_slice()
    } else {
        &[255, 255, 255, 255]
    };

    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // Base colour textures are authored in sRGB; sampling converts them to linear.
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        texture.as_image_copy(),
        pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        size,
    );

    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some(label),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        address_mode_w: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });

    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    });

    GpuTexture { bind_group }
}
