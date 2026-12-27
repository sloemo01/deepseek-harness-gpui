//! Stored images for model requests: the attachment service behind the pi-ai
//! adapter's image input.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use dsh_attachment_attachment::units::u009a::store::AttachmentStore;
use dsh_attachment_attachment::units::u009a::types as attachment;
use dsh_cordis::Context;
use dsh_llm_llm::units::u085a::{ImageAttachmentRef, LlmError, RequestImageAttachment};
use dsh_llm_llm_deepseek::units::u087b::images::DeepSeekImages;
use dsh_llm_llm_deepseek::units::u087b::types::ImageAttachmentAccess;
use dsh_llm_llm_pi_ai::units::u084b::context::{ImageRequestTarget, PiAttachmentStore};
use dsh_llm_llm_pi_ai::units::u084b::plugin::PiAiImages;
use tokio_util::sync::CancellationToken;

use super::ptc_factories::ComposedImageAccess;

struct ModelImages(Arc<dyn AttachmentStore>);

impl PiAttachmentStore for ModelImages {
    fn read_image_request<'a>(
        &'a self,
        reference: &'a ImageAttachmentRef,
        target: ImageRequestTarget,
        signal: Option<CancellationToken>,
    ) -> Pin<Box<dyn Future<Output = Result<RequestImageAttachment, LlmError>> + Send + 'a>> {
        Box::pin(async move {
            let read = self.0.read_image_request(
                reference,
                attachment::ImageRequestTarget {
                    width: target.width,
                    height: target.height,
                    max_image_bytes: target.max_image_bytes,
                    image_target_bytes: target.image_target_bytes,
                },
            );
            let cancelled = async {
                match &signal {
                    Some(signal) => signal.cancelled().await,
                    None => std::future::pending().await,
                }
            };
            dsh_prelude::tokio::select! {
                image = read => image.map_err(|error| LlmError::new(error.message, error.code)),
                () = cancelled => Err(LlmError::new("The request was cancelled.", "ABORTED")),
            }
        })
    }
}

/// Use the same verified attachment service for additional native model routes.
pub fn request_context(
    store: Arc<dyn AttachmentStore>,
) -> dsh_llm_llm_pi_ai::units::u084b::context::PiImageRequestContext {
    let limits = store.image_limits();
    dsh_llm_llm_pi_ai::units::u084b::context::PiImageRequestContext {
        attachments: Arc::new(ModelImages(store.clone())),
        max_request_image_bytes: Some(limits.max_message_image_bytes),
        max_request_images: Some(limits.max_images_per_message.into()),
        image_offload_count_quantum: None,
        request_image_policy: None,
        resolve_image_access: Arc::new(move |reference| store.image_host_path(reference)),
    }
}

/// Image access over the composition's `attachments` service.
pub(super) fn mount(ctx: &Context) -> PiAiImages {
    let images = Arc::new(ComposedImageAccess::local(
        ctx.weak_services(),
        &super::env::dsh_home(),
    ));
    let paths = images.clone();
    PiAiImages {
        attachments: Box::new(move || Some(Arc::new(ModelImages(images.store())) as _)),
        access: Arc::new(move |reference| paths.readable_path(reference)),
    }
}

/// Image access of DeepSeek's own routes over the same `attachments` service.
pub(super) fn mount_deepseek(ctx: &Context) -> DeepSeekImages {
    let images = Arc::new(ComposedImageAccess::local(
        ctx.weak_services(),
        &super::env::dsh_home(),
    ));
    let paths = images.clone();
    DeepSeekImages {
        read: Arc::new(move |reference, target, signal| {
            let store = ModelImages(images.store());
            Box::pin(async move {
                let target = ImageRequestTarget {
                    width: target.width as u32,
                    height: target.height as u32,
                    max_image_bytes: target.max_image_bytes,
                    image_target_bytes: target.image_target_bytes,
                };
                store.read_image_request(&reference, target, signal).await
            })
        }),
        access: Arc::new(move |reference| {
            paths
                .readable_path(reference)
                .map(|readonly_path| ImageAttachmentAccess { readonly_path })
        }),
    }
}
