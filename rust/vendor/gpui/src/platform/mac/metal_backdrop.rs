//! Backdrop filters for the Metal renderer: what is already drawn under an
//! element is copied out of the drawable at a reduced scale, blurred in two
//! separable Gaussian passes and composited back inside the element's
//! rounded rectangle, like the browser renderer's backdrop pass.

use std::collections::HashMap;
use std::ffi::c_void;
use std::mem;

use metal::{MTLPixelFormat, MTLPrimitiveType, RenderPassDescriptor};

use crate::{DevicePixels, Size, scene::Backdrop};

/// The longest side of a capture, in texels.
const MAX_CAPTURE_SIDE: i32 = 1024;

#[repr(C)]
struct CopyParams {
    source: [f32; 4],
    texel: [f32; 2],
    taps: f32,
    _pad: f32,
}

#[repr(C)]
struct BlurParams {
    step: [f32; 2],
    sigma: f32,
    _pad: f32,
}

#[repr(C)]
struct CompositeParams {
    bounds: [f32; 4],
    clip: [f32; 4],
    corners: [f32; 4],
    sample: [f32; 4],
    viewport: [f32; 2],
    material: [f32; 2],
}

/// A capture and the two targets its blur alternates between.
struct Targets {
    textures: [metal::Texture; 3],
    used: bool,
}

pub(crate) struct BackdropPass {
    copy: metal::RenderPipelineState,
    blur: metal::RenderPipelineState,
    composite: metal::RenderPipelineState,
    targets: HashMap<(i32, i32), Targets>,
}

impl BackdropPass {
    pub(crate) fn new(device: &metal::DeviceRef, library: &metal::LibraryRef) -> Self {
        let pipeline = |label: &str, vertex: &str, fragment: &str, blend: bool| {
            let vertex_fn = library
                .get_function(vertex, None)
                .expect("error locating backdrop vertex function");
            let fragment_fn = library
                .get_function(fragment, None)
                .expect("error locating backdrop fragment function");
            let descriptor = metal::RenderPipelineDescriptor::new();
            descriptor.set_label(label);
            descriptor.set_vertex_function(Some(vertex_fn.as_ref()));
            descriptor.set_fragment_function(Some(fragment_fn.as_ref()));
            let attachment = descriptor.color_attachments().object_at(0).unwrap();
            attachment.set_pixel_format(MTLPixelFormat::BGRA8Unorm);
            if blend {
                attachment.set_blending_enabled(true);
                attachment.set_rgb_blend_operation(metal::MTLBlendOperation::Add);
                attachment.set_alpha_blend_operation(metal::MTLBlendOperation::Add);
                attachment.set_source_rgb_blend_factor(metal::MTLBlendFactor::SourceAlpha);
                attachment.set_source_alpha_blend_factor(metal::MTLBlendFactor::One);
                attachment
                    .set_destination_rgb_blend_factor(metal::MTLBlendFactor::OneMinusSourceAlpha);
                attachment.set_destination_alpha_blend_factor(metal::MTLBlendFactor::One);
            }
            device
                .new_render_pipeline_state(&descriptor)
                .expect("could not create backdrop pipeline state")
        };
        Self {
            copy: pipeline(
                "backdrop_copy",
                "backdrop_target_vertex",
                "backdrop_copy_fragment",
                false,
            ),
            blur: pipeline(
                "backdrop_blur",
                "backdrop_target_vertex",
                "backdrop_blur_fragment",
                false,
            ),
            composite: pipeline(
                "backdrop_composite",
                "backdrop_composite_vertex",
                "backdrop_composite_fragment",
                true,
            ),
            targets: HashMap::new(),
        }
    }

    /// Drop targets no backdrop used since the last call.
    pub(crate) fn end_frame(&mut self) {
        self.targets.retain(|_, targets| std::mem::take(&mut targets.used));
    }

    /// Blur what `drawable` holds under `backdrop` and composite it back.
    /// Encodes its own passes; the caller has ended its render encoder.
    pub(crate) fn draw(
        &mut self,
        device: &metal::DeviceRef,
        command_buffer: &metal::CommandBufferRef,
        drawable: &metal::TextureRef,
        viewport: Size<DevicePixels>,
        backdrop: &Backdrop,
    ) {
        let (vw, vh) = (viewport.width.0 as f32, viewport.height.0 as f32);
        let bounds = backdrop.bounds;
        let (x, y, width, height) = (
            bounds.origin.x.0,
            bounds.origin.y.0,
            bounds.size.width.0,
            bounds.size.height.0,
        );
        // Like a CSS backdrop filter, read only what the element covers.
        let left = x.floor().max(0.0);
        let top = y.floor().max(0.0);
        let right = (x + width).ceil().min(vw);
        let bottom = (y + height).ceil().min(vh);
        let span = [right - left, bottom - top];
        if span[0] <= 0.0 || span[1] <= 0.0 || backdrop.opacity <= 0.0 {
            return;
        }
        // Blur at a power-of-two scale that leaves sigma 4 to 8 texels wide.
        let sigma = backdrop.blur;
        let level = (sigma / 4.0).max(1.0).log2().floor() as i32;
        let level = level.min(6);
        let factor = (1 << level) as f32;
        let size = (
            ((span[0] / factor).ceil() as i32).clamp(1, MAX_CAPTURE_SIDE),
            ((span[1] / factor).ceil() as i32).clamp(1, MAX_CAPTURE_SIDE),
        );
        let targets = self.targets.entry(size).or_insert_with(|| {
            let descriptor = metal::TextureDescriptor::new();
            descriptor.set_width(size.0 as u64);
            descriptor.set_height(size.1 as u64);
            descriptor.set_pixel_format(MTLPixelFormat::BGRA8Unorm);
            descriptor.set_storage_mode(metal::MTLStorageMode::Private);
            descriptor
                .set_usage(metal::MTLTextureUsage::RenderTarget | metal::MTLTextureUsage::ShaderRead);
            Targets {
                textures: [0, 1, 2].map(|_| device.new_texture(&descriptor)),
                used: false,
            }
        });
        targets.used = true;
        let textures = targets.textures.clone();

        let pass = |target: &metal::TextureRef| {
            let descriptor = RenderPassDescriptor::new();
            let attachment = descriptor.color_attachments().object_at(0).unwrap();
            attachment.set_texture(Some(target));
            attachment.set_load_action(metal::MTLLoadAction::DontCare);
            attachment.set_store_action(metal::MTLStoreAction::Store);
            command_buffer.new_render_command_encoder(descriptor)
        };
        let bytes = |encoder: &metal::RenderCommandEncoderRef, value: *const c_void, len: usize| {
            encoder.set_fragment_bytes(0, len as u64, value);
        };

        // Copy, box-filtered down to the capture scale.
        let scale_x = span[0] / size.0 as f32;
        let copy = CopyParams {
            source: [left / vw, top / vh, span[0] / vw, span[1] / vh],
            texel: [1.0 / vw, 1.0 / vh],
            taps: (scale_x / 2.0).ceil().max(1.0),
            _pad: 0.0,
        };
        let encoder = pass(&textures[0]);
        encoder.set_render_pipeline_state(&self.copy);
        encoder.set_fragment_texture(0, Some(drawable));
        bytes(encoder, &copy as *const _ as *const c_void, mem::size_of::<CopyParams>());
        encoder.draw_primitives(MTLPrimitiveType::TriangleStrip, 0, 4);
        encoder.end_encoding();

        // Horizontal, then vertical.
        let sigma_texels = sigma / scale_x;
        let mut source = 0;
        if sigma > 0.0 {
            for (pass_index, step) in [[1.0 / size.0 as f32, 0.0], [0.0, 1.0 / size.1 as f32]]
                .into_iter()
                .enumerate()
            {
                let target = pass_index + 1;
                let params = BlurParams {
                    step,
                    sigma: sigma_texels,
                    _pad: 0.0,
                };
                let encoder = pass(&textures[target]);
                encoder.set_render_pipeline_state(&self.blur);
                encoder.set_fragment_texture(0, Some(&textures[source]));
                bytes(encoder, &params as *const _ as *const c_void, mem::size_of::<BlurParams>());
                encoder.draw_primitives(MTLPrimitiveType::TriangleStrip, 0, 4);
                encoder.end_encoding();
                source = target;
            }
        }

        // Composite into the drawable.
        let descriptor = RenderPassDescriptor::new();
        let attachment = descriptor.color_attachments().object_at(0).unwrap();
        attachment.set_texture(Some(drawable));
        attachment.set_load_action(metal::MTLLoadAction::Load);
        attachment.set_store_action(metal::MTLStoreAction::Store);
        let encoder = command_buffer.new_render_command_encoder(descriptor);
        encoder.set_viewport(metal::MTLViewport {
            originX: 0.0,
            originY: 0.0,
            width: vw as f64,
            height: vh as f64,
            znear: 0.0,
            zfar: 1.0,
        });
        let mask = backdrop.content_mask.bounds;
        let corners = backdrop.corner_radii;
        let params = CompositeParams {
            bounds: [x, y, width, height],
            clip: [
                mask.origin.x.0,
                mask.origin.y.0,
                mask.size.width.0,
                mask.size.height.0,
            ],
            corners: [
                corners.top_left.0,
                corners.top_right.0,
                corners.bottom_right.0,
                corners.bottom_left.0,
            ],
            sample: [left, top, span[0], span[1]],
            viewport: [vw, vh],
            material: [backdrop.saturation, backdrop.opacity],
        };
        encoder.set_render_pipeline_state(&self.composite);
        encoder.set_vertex_bytes(
            0,
            mem::size_of::<CompositeParams>() as u64,
            &params as *const _ as *const c_void,
        );
        encoder.set_fragment_texture(0, Some(&textures[source]));
        bytes(encoder, &params as *const _ as *const c_void, mem::size_of::<CompositeParams>());
        encoder.draw_primitives(MTLPrimitiveType::TriangleStrip, 0, 4);
        encoder.end_encoding();
    }
}
