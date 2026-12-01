//! Uploading one image and binding the pair a material samples.

use thermik_core::{TextureColorSpace, TextureData};

/// A texture and its sampler, ready to be bound.
pub(crate) struct GpuTexture {
    pub(crate) view: wgpu::TextureView,
    pub(crate) sampler: wgpu::Sampler,
}

/// Uploads `data` and returns the view and sampler that read it.
///
/// Invalid data (zero size or a wrong byte count) becomes a white pixel rather than a panic: a
/// bad texture should show up as a flat surface, not take the process down.
pub(crate) fn create(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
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
    // The format is what tells the GPU whether to undo the sRGB curve while sampling. Using one
    // format for every image is the quiet way to corrupt roughness and metallic values.
    let format = match data.color_space {
        TextureColorSpace::Srgb => wgpu::TextureFormat::Rgba8UnormSrgb,
        TextureColorSpace::Linear => wgpu::TextureFormat::Rgba8Unorm,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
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

    GpuTexture { view, sampler }
}

/// Binds a base colour texture and a packed metallic-roughness texture for one material.
pub(crate) fn bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    label: &str,
    base_color: &GpuTexture,
    metallic_roughness: &GpuTexture,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&base_color.view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&metallic_roughness.view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                // Both slots share the base colour sampler: filtering and repeat addressing are
                // the same for colour and data in glTF.
                resource: wgpu::BindingResource::Sampler(&base_color.sampler),
            },
        ],
    })
}
