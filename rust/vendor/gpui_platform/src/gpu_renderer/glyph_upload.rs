//! Writes glyphs into the atlas by drawing them.
//!
//! Text that streams in rasterizes new glyphs all the time, and copying each
//! into the atlas would make Metal keep the driver memory [`SharedBuffers`]
//! avoids.

use super::atlas::PendingUpload;
use super::shared_buffers::SharedBuffers;
use crate::{AtlasTextureId, AtlasTextureKind};

/// Words per glyph: bounds, first byte, bytes per row and atlas size.
const INSTANCE: usize = 8 * size_of::<u32>();

pub(super) struct GlyphUpload {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
}

impl GlyphUpload {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::include_wgsl!("glyph_upload.wgsl"));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glyph upload"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("glyph upload"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("glyph upload"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_glyph"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: INSTANCE as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Uint32x4, 1 => Uint32x4],
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_glyph"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::TextureFormat::R8Unorm.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self { layout, pipeline }
    }

    /// Draw the glyphs among `uploads` into their atlas textures and take them
    /// out of the list. They stay there when they exceed what a shader can
    /// read at once.
    pub(super) fn draw<'a>(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        shared: &mut SharedBuffers,
        uploads: &mut Vec<PendingUpload>,
        texture: impl Fn(AtlasTextureId) -> Option<&'a wgpu::Texture>,
    ) {
        let is_glyph = |upload: &PendingUpload| upload.texture.kind == AtlasTextureKind::Monochrome;
        let bytes: usize = uploads
            .iter()
            .filter(|upload| is_glyph(upload))
            .map(|upload| upload.bytes.len() + INSTANCE)
            .sum();
        if bytes as u64 > device.limits().max_storage_buffer_binding_size as u64 {
            return;
        }
        let mut glyphs = uploads
            .extract_if(.., |upload| is_glyph(upload))
            .filter_map(|upload| Some((texture(upload.texture)?, upload)))
            .collect::<Vec<_>>();
        if glyphs.is_empty() {
            return;
        }
        // Stable, so that a place written twice keeps its latest glyph.
        glyphs.sort_by_key(|(_, upload)| upload.texture.index);

        let mut data = Vec::new();
        let mut source = glyphs.len() * INSTANCE;
        for (texture, upload) in &glyphs {
            let bounds = upload.bounds;
            let words = [
                bounds.origin.x.0 as u32,
                bounds.origin.y.0 as u32,
                bounds.size.width.0 as u32,
                bounds.size.height.0 as u32,
                source as u32,
                bounds.size.width.0 as u32,
                texture.width(),
                texture.height(),
            ];
            data.extend(words.into_iter().flat_map(u32::to_ne_bytes));
            source += upload.bytes.len();
        }
        for (_, upload) in &glyphs {
            data.extend_from_slice(&upload.bytes);
        }
        data.resize(data.len().next_multiple_of(4), 0);

        let Some(size) = std::num::NonZeroU64::new(data.len() as u64) else { return };
        let buffer = shared.write(device, &data);
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glyph upload"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buffer,
                    offset: 0,
                    size: Some(size),
                }),
            }],
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut first = 0;
        for glyphs in glyphs.chunk_by(|a, b| a.1.texture.index == b.1.texture.index) {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("glyph upload"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &glyphs[0].0.create_view(&Default::default()),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            let count = glyphs.len() as u32;
            pass.draw(0..4, first..first + count);
            first += count;
        }
        queue.submit([encoder.finish()]);
        shared.give_back(buffer);
    }
}
