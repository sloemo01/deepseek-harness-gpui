//! Legacy content-projection shim: the canonical implementations are
//! single-owned by `u085c` (oracle `content.ts` cross-lane helpers) and
//! `u085b::request_images` (oracle `request-images.ts`).

pub use crate::units::u085b::request_images::{
    IMAGE_OFFLOAD_REQUIRED_CODE, base64_length, request_image_budget_failure, required_image_offload,
    unique_request_image_refs,
};
pub use crate::units::u085c::content::{
    ImageAttachmentAccess, ProjectedToolUpdates, content_has_file, content_has_image,
    file_handle_text, offloaded_image_text, project_files_to_text, project_images_for_text_model,
    project_offloaded_images, project_tool_updates, request_image_handle_text,
    resolve_image_attachment_access, text_only_image_text,
};
