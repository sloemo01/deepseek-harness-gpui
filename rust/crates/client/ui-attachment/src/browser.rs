//! Leptos browser presentation for the attachment surface.
//!
//! The components in this module are the browser render layer of the same
//! oracle contract implemented natively in `units/u146a`: composer file cards,
//! image chips with determinate/indeterminate upload progress, retry/refusal
//! affordances, document drag state, rail overflow controls, and original-image
//! preview. Inputs are already-localized projections; host integration owns the
//! upload service and attachment collection.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use leptos::leptos_dom::helpers::{
    TimeoutHandle, request_animation_frame, set_timeout_with_handle,
};
use leptos::portal::Portal;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{DragEvent, Element, WheelEvent};

mod artwork {
    include!("units/u146a/artwork.rs");
}

use crate::browser_model::{
    BrowserAnchorRect, BrowserAttachmentCopy, BrowserAttachmentKind, BrowserCardState,
    BrowserComposerAttachment, BrowserImageVariant, BrowserMessageImage, BrowserTooltipPlacement,
    BrowserTooltipSide, FILE_DRAG_TOKEN_TYPE, browser_image_variant, place_browser_tooltip,
    progress_width_percent, project_composer_attachment, project_message_image,
};

pub const ATTACHMENT_BROWSER_CSS: &str = r#"
.dsh-att-rail-root{position:relative;min-width:0}
.dsh-att-rail{display:flex;align-items:stretch;gap:10px;overflow-x:auto;overflow-y:hidden;scrollbar-width:none;--dsh-scrollbar-thumb:var(--dsw-alias-scrollbar-bg-l2);--dsh-scrollbar-thumb-hover:var(--dsw-alias-scrollbar-hover-l2)}
.dsh-att-rail::-webkit-scrollbar{display:none}
.dsh-att-item-wrap{flex:none;height:64px}
.dsh-att-arrow{position:absolute;top:50%;z-index:2;display:grid;place-items:center;width:24px;height:24px;padding:0;border:0;--dsw-elevation-stroke-color:var(--dsw-alias-border-l2-darkmode-thin);border-radius:999px;corner-shape:round;background:var(--dsw-specific-input-major);color:var(--dsw-alias-label-secondary);box-shadow:var(--dsw-elevation-panel);cursor:pointer;transform:translateY(-50%)}
@media (hover:hover){.dsh-att-arrow:hover{background:var(--dsw-alias-interactive-bg-hover-solid)}}
.dsh-att-arrow-left{left:4px}.dsh-att-arrow-right{right:4px}
.dsh-att-composer-rail{min-width:0;padding:2px 10px 0;margin-bottom:-6px}
.dsh-att-file-card{position:relative;display:inline-flex;align-items:center;gap:10px;width:240px;height:64px;padding:0 12px;border:.5px solid var(--dsw-alias-border-l2);border-radius:var(--dsw-radius-lg);background:var(--dsw-specific-input-major,transparent);box-sizing:border-box;text-align:left}
.dsh-att-file-card[data-state=error]{border-color:var(--dsw-alias-state-error-primary)}
.dsh-att-file-icon{display:inline-flex;flex:none;align-items:center;justify-content:center;width:28px;height:28px}
.dsh-att-file-icon-code{color:var(--dsw-static-deepseek-500)}
.dsh-att-file-icon-excel{color:var(--dsw-static-green-500)}
.dsh-att-file-icon-html,.dsh-att-file-icon-markdown{color:var(--dsw-static-deepseek-500)}
.dsh-att-file-icon-image,.dsh-att-file-icon-video{color:rgb(139 118 246)}
.dsh-att-file-icon-other{color:var(--dsw-static-neutral-bluish-300)}
.dsh-att-file-icon-pdf{color:var(--dsw-static-red-600)}
.dsh-att-file-icon-ppt{color:var(--dsw-static-amber-500)}
.dsh-att-file-icon-word{color:var(--dsw-static-deepseek-450)}
.dsh-att-spinner{width:20px;height:20px;border:2px solid currentColor;border-top-color:transparent;border-radius:50%;corner-shape:round;animation:dsh-att-spin .8s linear infinite;box-sizing:border-box}
@keyframes dsh-att-spin{to{transform:rotate(360deg)}}
.dsh-att-file-body{display:flex;flex:1;flex-direction:column;min-width:0;padding:8px 0}
.dsh-att-retry-body{padding:0;border:0;background:transparent;color:inherit;font:inherit;text-align:left;cursor:pointer}
.dsh-att-file-name{overflow:hidden;white-space:nowrap;text-overflow:ellipsis;color:var(--dsw-alias-label-primary);font-size:14px;font-weight:500;line-height:22px}
.dsh-att-file-meta{overflow:hidden;white-space:nowrap;text-overflow:ellipsis;color:var(--dsw-alias-label-tertiary);font-size:12px;line-height:15px}
.dsh-att-file-meta-error{color:var(--dsw-alias-state-error-primary)}
.dsh-att-remove{position:absolute;top:6px;right:6px;display:inline-flex;align-items:center;justify-content:center;width:18px;height:18px;padding:0;border:none;border-radius:50%;corner-shape:round;background:var(--dsw-alias-button-contrast-fill);color:var(--dsw-alias-label-primary-inverted);opacity:0;cursor:pointer;transition:opacity .2s ease-in-out}
.dsh-att-image-item .dsh-att-remove{top:4px;right:4px;z-index:1;display:grid}
.dsh-att-remove:focus-visible{opacity:1}
@media (hover:hover){.dsh-att-file-card:hover .dsh-att-remove,.dsh-att-image-item:hover .dsh-att-remove{opacity:1}}
@media (hover:none),(pointer:coarse){.dsh-att-remove{opacity:1}}
@media (prefers-reduced-motion:reduce){.dsh-att-remove{transition:none}.dsh-att-progress-bar{animation:none}.dsh-att-loading-icon{animation:none}}
.dsh-att-file-card:focus-within .dsh-att-file-name{padding-right:18px}
@media (hover:hover){.dsh-att-file-card:hover .dsh-att-file-name{padding-right:18px}}
.dsh-att-remove-error{background:var(--dsw-alias-state-error-primary);color:var(--dsw-alias-label-on-color);opacity:1}
.dsh-att-progress-track{position:absolute;right:12px;bottom:5px;left:12px;overflow:hidden;height:2px;border-radius:1px;background:var(--dsw-specific-file-upload-track)}
.dsh-att-image-item .dsh-att-progress-track{right:8px;bottom:6px;left:8px;pointer-events:none}
.dsh-att-progress-bar{display:block;width:35%;height:100%;border-radius:inherit;background:var(--dsw-alias-brand-primary);animation:dsh-att-progress 1.2s ease-in-out infinite alternate}
.dsh-att-progress-bar[data-determinate]{animation:none}
@keyframes dsh-att-progress{from{transform:translateX(-70%)}to{transform:translateX(220%)}}
.dsh-att-image-item{position:relative;width:64px;height:64px}
.dsh-att-thumbnail{width:64px;height:64px;padding:0;overflow:hidden;border:.5px solid var(--dsw-alias-border-l2-darkmode-thin);border-radius:var(--dsw-radius-xl);background:var(--dsw-alias-interactive-bg-hover);cursor:zoom-in}
.dsh-att-thumbnail img{display:block;width:100%;height:100%;object-fit:cover}
.dsh-att-thumbnail-failed{border-color:var(--dsw-alias-state-error-primary);cursor:pointer}
.dsh-att-thumbnail-failed img{opacity:.4}
.dsh-att-thumbnail-refused{cursor:default}
.dsh-att-failure-glyph{position:absolute;inset:0;display:grid;place-items:center;color:var(--dsw-alias-state-error-primary);}
.dsh-att-tooltip-bubble{display:inline-flex;align-items:safe center;gap:8px;position:fixed;z-index:1100;width:max-content;box-sizing:border-box;max-width:min(50vw,calc(100vw - 24px));max-height:calc(100vh - 24px);overflow:auto;padding:3px 7px;border-radius:var(--dsw-radius-sm);background:var(--dsw-alias-tooltip-bg);color:var(--dsw-alias-tooltip-label);font-size:13px;line-height:20px;white-space:pre-line;overflow-wrap:break-word;pointer-events:none;animation:dsh-att-tooltip-in 150ms var(--ds-ease-in-out,ease-in-out)}
.dsh-att-tooltip-bubble[data-pinned]{pointer-events:auto}
.dsh-att-tooltip-bubble[data-side=right],.dsh-att-tooltip-bubble[data-side=left]{transform:translateY(-50%)}
.dsh-att-tooltip-bubble[data-side=bottom]{transform:translateX(-50%)}
.dsh-att-tooltip-bubble[data-side=top]{transform:translate(-50%,-100%)}
@keyframes dsh-att-tooltip-in{from{opacity:0}}
@media (prefers-reduced-motion:reduce){.dsh-att-tooltip-bubble{animation:none}}
.dsh-att-drop-mask{position:fixed;inset:0;z-index:1000;display:flex;align-items:center;justify-content:center;pointer-events:none;background-color:var(--dsw-alias-bg-mask-drop);backdrop-filter:blur(10px);animation:dsh-att-fade-in 160ms ease-out}
@keyframes dsh-att-fade-in{from{opacity:0}to{opacity:1}}
@media (prefers-reduced-motion:reduce){.dsh-att-drop-mask{animation:none}}
.dsh-att-drop-wrap{display:flex;flex-direction:column;align-items:center;margin-top:-3%;padding:0 40px;color:var(--dsw-alias-label-primary);text-align:center}
.dsh-att-drop-illustration{width:115px;height:84px}
.dsh-att-drop-title{margin-top:16px;font:var(--dsw-font-l-20)}
.dsh-att-drop-desc{margin-top:16px;font:var(--dsw-font-s-14);color:var(--dsw-alias-label-tertiary);white-space:pre-wrap}
.dsh-att-gallery{display:flex;flex-wrap:wrap;gap:10px;max-width:100%}
.dsh-att-gallery[data-align=end]{justify-content:flex-end;align-self:flex-end}
.dsh-att-gallery[data-align=start]{justify-content:flex-start;align-self:flex-start}
.dsh-att-message-frame{display:grid;flex:0 0 auto;place-items:center;min-width:44px;min-height:44px;padding:0;overflow:hidden;border:.5px solid var(--dsw-alias-border-l2-darkmode-thin);border-radius:var(--dsw-radius-xl);background:var(--dsw-alias-interactive-bg-hover);cursor:zoom-in}
.dsh-att-message-frame[data-variant=tile]{width:64px;height:64px;min-width:64px;min-height:64px}
.dsh-att-message-frame img{display:block;width:100%;height:100%;object-fit:cover}
.dsh-att-message-loading,.dsh-att-message-error{color:var(--dsw-alias-label-tertiary);font-size:12px;line-height:18px}
.dsh-att-message-error{max-width:240px;padding:10px 12px;border:.5px solid var(--dsw-alias-border-l2-darkmode-thin);border-radius:var(--dsw-radius-md);background:var(--dsw-alias-interactive-bg-hover-danger);cursor:pointer}
.dsh-att-message-error[data-variant=tile]{width:64px;height:64px;padding:4px;overflow:hidden;border-radius:var(--dsw-radius-xl)}
.dsh-att-message-frame[data-variant=thumbnail],.dsh-att-message-error[data-variant=thumbnail]{box-sizing:border-box;display:grid;place-items:center;width:48px;height:48px;min-width:48px;min-height:48px;padding:2px;overflow:hidden;border-radius:var(--dsw-radius-lg)}
.dsh-att-message-frame[data-variant=thumbnail] img{object-fit:contain}
.dsh-att-loading-icon{animation:dsh-att-spin .9s linear infinite}
.dsh-att-message-frame:focus-visible,.dsh-att-message-error:focus-visible,.dsh-att-file-card:focus-visible,.dsh-att-thumbnail:focus-visible{outline:var(--dsw-focus-ring-width) solid var(--dsw-focus-ring-color,var(--dsw-alias-state-business-primary));outline-offset:2px}
.dsh-att-lightbox-backdrop{position:fixed;inset:0;z-index:1000}
.dsh-att-lightbox-stage{position:absolute;inset:var(--dsh-frame-chrome-top,0px) 0 0;display:flex;align-items:center;justify-content:center;padding:40px}
.dsh-att-lightbox-mask{position:absolute;inset:0;background:var(--dsw-alias-bg-mask-1);backdrop-filter:var(--dsw-mask-blur)}
.dsh-att-lightbox-image{position:relative;max-width:min(100%,1600px);max-height:100%;object-fit:contain;border-radius:var(--dsw-radius-lg);background:var(--dsw-specific-input-major);border:0;box-shadow:var(--dsw-elevation-prominent)}
.dsh-att-lightbox-close{position:absolute;top:20px;right:20px;z-index:1;display:grid;place-items:center;width:36px;height:36px;border:.5px solid var(--dsw-alias-border-l2-darkmode-thin);border-radius:999px;corner-shape:round;background:var(--dsw-specific-input-major);color:var(--dsw-alias-label-primary);cursor:pointer}
.dsh-att-lightbox-close:focus-visible{outline:var(--dsw-focus-ring-width) solid var(--dsw-focus-ring-color,var(--dsw-alias-state-business-primary));outline-offset:3px}
"#;

#[component]
pub fn AttachmentBrowserStyles() -> impl IntoView {
    view! { <style>{ATTACHMENT_BROWSER_CSS}</style> }
}

fn product_icon(kind: &'static str, size: u32) -> impl IntoView {
    match kind {
        "close-fill" => view! { <svg width=size height=size viewBox="1 1 14 14" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M3.5 3.5L12.5 12.5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M12.5 3.5L3.5 12.5" stroke="currentColor"></path></svg> }.into_any(),
        "close-outline" => view! { <svg width=size height=size viewBox="1 1 14 14" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M3.5 3.5L12.5 12.5" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M12.5 3.5L3.5 12.5" stroke="currentColor"></path></svg> }.into_any(),
        "refresh-outline" => view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M14.5001 8C14.5 9.28552 14.1188 10.5422 13.4045 11.611C12.6903 12.6799 11.6752 13.5129 10.4875 14.0049C9.29982 14.4968 7.99295 14.6255 6.73212 14.3747C5.4713 14.124 4.31314 13.505 3.4041 12.596C2.49514 11.687 1.87614 10.5288 1.62537 9.26798C1.37459 8.00716 1.50331 6.70028 1.99525 5.51261C2.48719 4.32494 3.32025 3.30981 4.3891 2.59557C5.45795 1.88134 6.71458 1.50008 8.0001 1.5C9.9001 1.5 11.7001 2.3 13.0001 3.6L14.5001 5.1" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M14.4999 1.5V5.1H10.8999" stroke="currentColor"></path></svg> }.into_any(),
        "warning-outline" => view! { <svg width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M8 14.5C11.5899 14.5 14.5 11.5899 14.5 8C14.5 4.41015 11.5899 1.5 8 1.5C4.41015 1.5 1.5 4.41015 1.5 8C1.5 11.5899 4.41015 14.5 8 14.5Z" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M8 4.29199V9.79199" stroke="currentColor"></path><path vector-effect="non-scaling-stroke" d="M8 10.708V11.708" stroke="currentColor"></path></svg> }.into_any(),
        "loading-outline" => view! { <svg class="dsh-att-loading-icon" width=size height=size viewBox="0 0 16 16" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M12.596 12.596C11.687 13.5049 10.5288 14.1239 9.26798 14.3747C8.00716 14.6255 6.70028 14.4968 5.51261 14.0048C4.32494 13.5129 3.30981 12.6798 2.59557 11.611C1.88134 10.5421 1.50008 9.2855 1.5 7.99998C1.50008 6.71446 1.88134 5.45783 2.59557 4.38898C3.30981 3.32013 4.32494 2.48707 5.51261 1.99513C6.70028 1.50319 8.00716 1.37447 9.26798 1.62524C10.5288 1.87602 11.687 2.49502 12.596 3.40398" stroke="currentColor"></path></svg> }.into_any(),
        "chevron-left-outline" => view! { <svg width=size height=size viewBox="1 1 14 14" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M10 4L6.70711 7.29289C6.31658 7.68342 6.31658 8.31658 6.70711 8.70711L10 12" stroke="currentColor"></path></svg> }.into_any(),
        _ => view! { <svg width=size height=size viewBox="1 1 14 14" fill="none" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M6 4L9.29289 7.29289C9.68342 7.68342 9.68342 8.31658 9.29289 8.70711L6 12" stroke="currentColor"></path></svg> }.into_any(),
    }
}

const FILE_BODY: &str = "M8.48924 28H19.5108C21.6479 28 22.7165 28 23.5594 27.6509C24.6833 27.1853 25.5762 26.2924 26.0417 25.1685C26.3909 24.3256 26.3909 23.257 26.3909 21.1199V8.79443C26.3909 8.32877 26.3909 8.09593 26.3471 7.87507C26.2887 7.58058 26.173 7.30042 26.0067 7.05048C25.882 6.86303 25.7177 6.69799 25.3893 6.36792L20.0611 1.01354C19.7304 0.681235 19.5651 0.515081 19.3769 0.38885C19.126 0.220541 18.8443 0.103463 18.5481 0.0443412C18.3259 0 18.0915 0 17.6226 0H8.48924C6.35209 0 5.28351 0 4.4406 0.349145C3.31672 0.814671 2.4238 1.70759 1.95828 2.83147C1.60913 3.67438 1.60913 4.74296 1.60913 6.88011V21.1199C1.60913 23.257 1.60913 24.3256 1.95828 25.1685C2.4238 26.2924 3.31672 27.1853 4.4406 27.6509C5.28351 28 6.35209 28 8.48924 28Z";
const FILE_FOLD: &str = "M26.3909 7.37445L19.0525 0V3.77445C19.0525 4.89271 19.0525 5.45184 19.2352 5.89289C19.4788 6.48096 19.946 6.94818 20.5341 7.19176C20.9751 7.37445 21.5342 7.37445 22.6525 7.37445H26.3909Z";

fn file_type_kind(name: &str) -> &'static str {
    let lower = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(name)
        .to_ascii_lowercase();
    if matches!(lower.as_str(), "changelog" | "contributing" | "readme") {
        return "markdown";
    }
    let extension = lower
        .rsplit_once('.')
        .map_or("", |(_, extension)| extension);
    match extension {
        "csv" | "tsv" | "xls" | "xlsx" | "xlsm" | "xlsb" | "xlt" | "xltx" | "xltm" | "ods"
        | "ots" | "fods" | "numbers" => "excel",
        "html" | "htm" => "html",
        "png" | "jpg" | "jpeg" | "gif" | "svg" | "webp" | "avif" | "bmp" | "ico" | "tif"
        | "tiff" | "heic" | "heif" => "image",
        "md" | "mdx" | "markdown" => "markdown",
        "pdf" => "pdf",
        "ppt" | "pptx" | "key" => "ppt",
        "mp4" | "mov" | "m4v" | "webm" | "mkv" | "avi" | "mpg" | "mpeg" => "video",
        "doc" | "docx" | "rtf" | "odt" | "pages" => "word",
        "scss" | "sass" | "less" | "vue" | "svelte" | "astro" | "bat" | "cmd" => "code",
        _ => "other",
    }
}

fn file_type_icon(name: &str) -> impl IntoView {
    let kind = file_type_kind(name);
    let class = format!("dsh-att-file-kind dsh-att-file-icon-{kind}");
    let mark = match kind {
        "excel" => view! { <path d="M14 11.5H11.4C10.5599 11.5 10.1399 11.5 9.81901 11.6635C9.53677 11.8073 9.3073 12.0368 9.16349 12.319C9 12.6399 9 13.0599 9 13.9V16.5M14 11.5H16.6C17.4401 11.5 17.8601 11.5 18.181 11.6635C18.4632 11.8073 18.6927 12.0368 18.8365 12.319C19 12.6399 19 13.0599 19 13.9V16.5M14 11.5V21.5M14 21.5H16.6C17.4401 21.5 17.8601 21.5 18.181 21.3365C18.4632 21.1927 18.6927 20.9632 18.8365 20.681C19 20.3601 19 19.9401 19 19.1V16.5M14 21.5H11.4C10.5599 21.5 10.1399 21.5 9.81901 21.3365C9.53677 21.1927 9.3073 20.9632 9.16349 20.681C9 20.3601 9 19.9401 9 19.1V16.5M19 16.5H9" stroke="currentColor" stroke-width="1.2"></path> }.into_any(),
        "code" => view! { <><path d="M10.0053 13.126L7.0236 16.3788C6.96052 16.4476 6.96052 16.5532 7.0236 16.622L10.0053 19.8748" stroke="currentColor" stroke-width="1.35"></path><path d="M17.9941 13.126L20.9759 16.3788C21.039 16.4476 21.039 16.5532 20.9759 16.622L17.9941 19.8748" stroke="currentColor" stroke-width="1.35"></path><path d="M15.2652 12.957L12.7344 20.0433" stroke="currentColor" stroke-width="1.35"></path></> }.into_any(),
        "image" => view! { <><path d="M10.4212 15.9204C10.5756 15.6558 10.9579 15.6558 11.1123 15.9204L13.6493 20.2696C13.8048 20.5362 13.6125 20.8711 13.3037 20.8711H8.22974C7.92102 20.8711 7.72868 20.5362 7.88423 20.2696L10.4212 15.9204Z" fill="currentColor"></path><path d="M15.4981 13.186C15.6505 12.9117 16.0451 12.9117 16.1975 13.186L20.1368 20.2769C20.2849 20.5435 20.0922 20.8711 19.7872 20.8711H11.9084C11.6034 20.8711 11.4107 20.5435 11.5588 20.2769L15.4981 13.186Z" fill="currentColor"></path><path d="M11.8603 11.3997C11.8603 12.286 11.1418 13.0045 10.2555 13.0045C9.36924 13.0045 8.65076 12.286 8.65076 11.3997C8.65076 10.5134 9.36924 9.79492 10.2555 9.79492C11.1418 9.79492 11.8603 10.5134 11.8603 11.3997Z" fill="currentColor"></path></> }.into_any(),
        "video" => view! { <path d="M17.5 14.634C18.1667 15.0189 18.1667 15.9811 17.5 16.366L11.5 19.8301C10.8333 20.215 10 19.7339 10 18.9641L10 12.0359C10 11.2661 10.8333 10.785 11.5 11.1699L17.5 14.634Z" fill="currentColor"></path> }.into_any(),
        "pdf" => view! { <path d="M6.80616 19.5V14.6H9.04616C9.49416 14.6 9.87916 14.6723 10.2012 14.817C10.5278 14.9617 10.7798 15.1717 10.9572 15.447C11.1345 15.7177 11.2232 16.0397 11.2232 16.413C11.2232 16.7817 11.1345 17.1013 10.9572 17.372C10.7798 17.6427 10.5278 17.8527 10.2012 18.002C9.87916 18.1467 9.49416 18.219 9.04616 18.219H7.57616L8.19216 17.617V19.5H6.80616ZM8.19216 17.764L7.57616 17.127H8.96216C9.2515 17.127 9.46616 17.064 9.60616 16.938C9.75083 16.812 9.82316 16.637 9.82316 16.413C9.82316 16.1843 9.75083 16.007 9.60616 15.881C9.46616 15.755 9.2515 15.692 8.96216 15.692H7.57616L8.19216 15.055V17.764ZM11.8989 19.5V14.6H14.2159C14.7573 14.6 15.2333 14.7003 15.6439 14.901C16.0546 15.1017 16.3743 15.384 16.6029 15.748C16.8363 16.112 16.9529 16.546 16.9529 17.05C16.9529 17.5493 16.8363 17.9833 16.6029 18.352C16.3743 18.716 16.0546 18.9983 15.6439 19.199C15.2333 19.3997 14.7573 19.5 14.2159 19.5H11.8989ZM13.2849 18.394H14.1599C14.4399 18.394 14.6826 18.3427 14.8879 18.24C15.0979 18.1327 15.2613 17.9787 15.3779 17.778C15.4946 17.5727 15.5529 17.33 15.5529 17.05C15.5529 16.7653 15.4946 16.5227 15.3779 16.322C15.2613 16.1213 15.0979 15.9697 14.8879 15.867C14.6826 15.7597 14.4399 15.706 14.1599 15.706H13.2849V18.394ZM17.6821 19.5V14.6H21.5251V15.671H19.0681V19.5H17.6821ZM18.9701 17.82V16.749H21.2311V17.82H18.9701Z" fill="currentColor"></path> }.into_any(),
        "ppt" => view! { <path d="M11.0132 20.5V13.5H14.2132C14.8532 13.5 15.4032 13.6033 15.8632 13.81C16.3299 14.0167 16.6899 14.3167 16.9432 14.71C17.1966 15.0967 17.3232 15.5567 17.3232 16.09C17.3232 16.6167 17.1966 17.0733 16.9432 17.46C16.6899 17.8467 16.3299 18.1467 15.8632 18.36C15.4032 18.5667 14.8532 18.67 14.2132 18.67H12.1132L12.9932 17.81V20.5H11.0132ZM12.9932 18.02L12.1132 17.11H14.0932C14.5066 17.11 14.8132 17.02 15.0132 16.84C15.2199 16.66 15.3232 16.41 15.3232 16.09C15.3232 15.7633 15.2199 15.51 15.0132 15.33C14.8132 15.15 14.5066 15.06 14.0932 15.06H12.1132L12.9932 14.15V18.02Z" fill="currentColor"></path> }.into_any(),
        "word" => view! { <path d="M10.5118 20.5L8.24179 13.5H10.2818L12.1918 19.56H11.1618L13.1718 13.5H14.9918L16.8918 19.56H15.9018L17.8718 13.5H19.7618L17.4918 20.5H15.3718L13.7518 15.35H14.3218L12.6318 20.5H10.5118Z" fill="currentColor"></path> }.into_any(),
        "html" => view! { <path fill-rule="evenodd" clip-rule="evenodd" d="M13.9994 9.68298C17.212 9.68298 19.8167 12.2872 19.8168 15.4997C19.8168 18.7123 17.2121 21.3171 13.9994 21.3171C10.7869 21.3169 8.18274 18.7122 8.18274 15.4997C8.1829 12.2873 10.787 9.68315 13.9994 9.68298ZM9.26213 16.0247C9.47025 17.9241 10.7936 19.4876 12.5639 20.0463C12.42 19.7977 12.2952 19.5152 12.1879 19.2116C11.885 18.3541 11.693 17.2434 11.6424 16.0247H9.26213ZM16.3565 16.0247C16.3059 17.2434 16.1145 18.3542 15.8116 19.2116C15.7044 19.5151 15.5788 19.7971 15.435 20.0456C17.2054 19.487 18.5293 17.9242 18.7374 16.0247H16.3565ZM12.6938 16.0247C12.7439 17.1459 12.9212 18.1334 13.1784 18.8616C13.332 19.2962 13.503 19.61 13.6686 19.805C13.834 19.9996 13.9473 20.0256 13.9994 20.0258C14.0514 20.0258 14.1651 20.0002 14.331 19.805C14.4966 19.61 14.6676 19.2962 14.8211 18.8616C15.0784 18.1334 15.2557 17.1459 15.3058 16.0247H12.6938ZM13.9994 10.733C13.9473 10.7331 13.834 10.7598 13.6686 10.9545C13.503 11.1494 13.3319 11.4633 13.1784 11.8978C12.903 12.6777 12.7188 13.7545 12.6849 14.9747H15.3147C15.2808 13.7545 15.0966 12.6777 14.8211 11.8978C14.6676 11.4633 14.4965 11.1494 14.331 10.9545C14.1651 10.7593 14.0514 10.733 13.9994 10.733ZM15.5888 11.0051C15.6701 11.1756 15.7444 11.3576 15.8116 11.5478C16.1343 12.4613 16.3308 13.6619 16.3647 14.9747H18.7374C18.5352 13.1307 17.2817 11.6036 15.5888 11.0051ZM12.4101 11.0051C10.7174 11.6037 9.46428 13.1308 9.26213 14.9747H11.6349C11.6688 13.6619 11.8652 12.4613 12.1879 11.5478C12.2551 11.3577 12.3288 11.1756 12.4101 11.0051Z" fill="currentColor"></path> }.into_any(),
        "markdown" => view! { <path d="M8.7588 19.5V14.6H9.8998L11.9298 17.932H11.3278L13.3018 14.6H14.4428L14.4568 19.5H13.1828L13.1688 16.539H13.3858L11.9088 19.017H11.2928L9.7738 16.539H10.0398V19.5H8.7588ZM15.4375 19.5V14.6H17.7545C18.2958 14.6 18.7718 14.7003 19.1825 14.901C19.5932 15.1017 19.9128 15.384 20.1415 15.748C20.3748 16.112 20.4915 16.546 20.4915 17.05C20.4915 17.5493 20.3748 17.9833 20.1415 18.352C19.9128 18.716 19.5932 18.9983 19.1825 19.199C18.7718 19.3997 18.2958 19.5 17.7545 19.5H15.4375ZM16.8235 18.394H17.6985C17.9785 18.394 18.2212 18.3427 18.4265 18.24C18.6365 18.1327 18.7998 17.9787 18.9165 17.778C19.0332 17.5727 19.0915 17.33 19.0915 17.05C19.0915 16.7653 19.0332 16.5227 18.9165 16.322C18.7998 16.1213 18.6365 15.9697 18.4265 15.867C18.2212 15.7597 17.9785 15.706 17.6985 15.706H16.8235V18.394Z" fill="currentColor"></path> }.into_any(),
        _ => view! {}.into_any(),
    };
    let transform = if matches!(kind, "html" | "image" | "video") {
        Some("translate(14 16) scale(1.12) translate(-14 -16)")
    } else if matches!(kind, "pdf" | "ppt" | "word" | "markdown") {
        Some("translate(14 16) scale(1.22) translate(-14 -16)")
    } else {
        None
    };
    view! {
        <svg class=class width="28" height="28" viewBox="0 0 28 28" fill="none" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
            <path d=FILE_BODY fill="currentColor"></path>
            {if kind == "other" { view! { <path d=FILE_FOLD fill="var(--dsw-static-neutral-400)"></path> }.into_any() } else { view! { <path d=FILE_FOLD fill="var(--dsw-static-neutral-00)" fill-opacity=".7"></path> }.into_any() }}
            {transform.map(|transform| view! { <g color="var(--dsw-static-neutral-00)" data-file-type-mark transform=transform>{mark}</g> })}
        </svg>
    }
}

fn progress_track(progress: Option<f64>) -> impl IntoView {
    let bar = match progress {
        Some(progress) => view! {
            <span class="dsh-att-progress-bar" data-determinate="" style:width=format!("{}%", progress_width_percent(progress))></span>
        }.into_any(),
        None => view! { <span class="dsh-att-progress-bar"></span> }.into_any(),
    };
    view! { <span class="dsh-att-progress-track" aria-hidden="true">{bar}</span> }
}

fn transfer_types(transfer: &web_sys::DataTransfer) -> Vec<String> {
    let types = transfer.types();
    (0..types.length())
        .filter_map(|index| types.get(index).as_string())
        .collect()
}

fn over_composer(event: &DragEvent) -> bool {
    event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok())
        .and_then(|element| element.closest("[data-composer-card]").ok().flatten())
        .is_some()
}

fn recognized_transfer(event: &DragEvent) -> Option<(web_sys::DataTransfer, bool)> {
    let transfer = event.data_transfer()?;
    let types = transfer_types(&transfer);
    let files = types.iter().any(|kind| kind == "Files");
    let internal = types.iter().any(|kind| kind == FILE_DRAG_TOKEN_TYPE);
    if !files && !internal {
        return None;
    }
    if internal && !over_composer(event) {
        return None;
    }
    Some((transfer, internal))
}

fn file_list(transfer: &web_sys::DataTransfer) -> Vec<web_sys::File> {
    transfer
        .files()
        .map(|files| {
            (0..files.length())
                .filter_map(|index| files.get(index))
                .collect()
        })
        .unwrap_or_default()
}

fn directory_files(
    transfer: &web_sys::DataTransfer,
    files: &[web_sys::File],
) -> Vec<web_sys::File> {
    let mut directories = Vec::new();
    let mut file_index = 0usize;
    let items = transfer.items();
    for index in 0..items.length() {
        let Some(item) = items.get(index) else {
            continue;
        };
        if item.kind() != "file" {
            continue;
        }
        let file = files.get(file_index);
        file_index += 1;
        if item
            .webkit_get_as_entry()
            .ok()
            .flatten()
            .is_some_and(|entry| entry.is_directory())
            && let Some(file) = file
        {
            directories.push(file.clone());
        }
    }
    directories
}

fn install_document_drop_events(
    can_accept_drop: Signal<bool>,
    drag_active: RwSignal<bool>,
    on_add_files: Callback<(Vec<web_sys::File>, Vec<web_sys::File>)>,
    read_file_drag: Callback<web_sys::DataTransfer, Option<web_sys::File>>,
) {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    let Some(window) = web_sys::window() else {
        return;
    };
    let depth = Rc::new(Cell::new(0usize));
    let reset = Rc::new({
        let depth = depth.clone();
        move || {
            depth.set(0);
            drag_active.set(false);
        }
    });

    let enter_depth = depth.clone();
    let enter_reset = reset.clone();
    let drag_enter = Closure::wrap(Box::new(move |event: DragEvent| {
        let Some((_transfer, internal)) = recognized_transfer(&event) else {
            return;
        };
        event.prevent_default();
        enter_depth.set(enter_depth.get() + 1);
        if !internal {
            let _ = enter_reset;
            drag_active.set(true);
        }
    }) as Box<dyn FnMut(_)>);
    let _ =
        document.add_event_listener_with_callback("dragenter", drag_enter.as_ref().unchecked_ref());

    let drag_over = Closure::wrap(Box::new(move |event: DragEvent| {
        let Some((transfer, _)) = recognized_transfer(&event) else {
            return;
        };
        event.prevent_default();
        transfer.set_drop_effect(if can_accept_drop.get_untracked() {
            "copy"
        } else {
            "none"
        });
    }) as Box<dyn FnMut(_)>);
    let _ =
        document.add_event_listener_with_callback("dragover", drag_over.as_ref().unchecked_ref());

    let leave_depth = depth.clone();
    let leave_reset = reset.clone();
    let drag_leave = Closure::wrap(Box::new(move |event: DragEvent| {
        if recognized_transfer(&event).is_none() {
            return;
        }
        leave_depth.set(leave_depth.get().saturating_sub(1));
        if leave_depth.get() == 0 {
            drag_active.set(false);
        }
        let left_viewport = event.client_x() <= 0
            || event.client_y() <= 0
            || event.client_x()
                >= web_sys::window()
                    .map(|window| {
                        window
                            .inner_width()
                            .ok()
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.) as i32
                    })
                    .unwrap_or(0)
            || event.client_y()
                >= web_sys::window()
                    .map(|window| {
                        window
                            .inner_height()
                            .ok()
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.) as i32
                    })
                    .unwrap_or(0);
        let target_root = event
            .target()
            .and_then(|target| target.dyn_into::<Element>().ok())
            .is_some_and(|element| {
                element.tag_name().eq_ignore_ascii_case("html")
                    || element.tag_name().eq_ignore_ascii_case("body")
            });
        if target_root && left_viewport {
            leave_reset();
        }
    }) as Box<dyn FnMut(_)>);
    let _ =
        document.add_event_listener_with_callback("dragleave", drag_leave.as_ref().unchecked_ref());

    let drop_reset = reset.clone();
    let drop = Closure::wrap(Box::new(move |event: DragEvent| {
        let Some((transfer, internal)) = recognized_transfer(&event) else {
            return;
        };
        event.prevent_default();
        drop_reset();
        if can_accept_drop.get_untracked() {
            let files = if internal {
                match read_file_drag.run(transfer.clone()) {
                    Some(image) => vec![image],
                    None => file_list(&transfer),
                }
            } else {
                file_list(&transfer)
            };
            if !files.is_empty() {
                let directories = directory_files(&transfer, &files);
                on_add_files.run((files, directories));
            }
        }
    }) as Box<dyn FnMut(_)>);
    let _ = document.add_event_listener_with_callback("drop", drop.as_ref().unchecked_ref());

    let dragend_reset = reset.clone();
    let dragend = Closure::wrap(Box::new(move |_event: DragEvent| {
        dragend_reset();
    }) as Box<dyn FnMut(_)>);
    let _ = window.add_event_listener_with_callback("dragend", dragend.as_ref().unchecked_ref());

    // The composer is a root-lifetime surface in the browser shell. Keeping the
    // listeners resident also preserves document-drop behavior through nested
    // replacement renders; ownership transfer to the host mount is explicit.
    drag_enter.forget();
    drag_over.forget();
    drag_leave.forget();
    drop.forget();
    dragend.forget();
}

#[component]
pub fn AttachmentDropOverlay(
    disabled: bool,
    title: String,
    description: Option<String>,
) -> impl IntoView {
    let illustration = if disabled {
        artwork::UPLOAD_DISABLED_ILLUSTRATION
    } else {
        artwork::UPLOAD_ILLUSTRATION
    };
    let show_description = !disabled && description.is_some();
    let description_text = RwSignal::new(description.unwrap_or_default());
    view! {
        <Portal>
            <div class="dsh-att-drop-mask" role="status">
                <div class="dsh-att-drop-wrap">
                    <div class="dsh-att-drop-illustration" aria-hidden="true" inner_html=illustration></div>
                    <div class="dsh-att-drop-title">{title.clone()}</div>
                    <Show when=move || show_description>
                        <div class="dsh-att-drop-desc">{move || description_text.get()}</div>
                    </Show>
                </div>
            </div>
        </Portal>
    }
}

struct LightboxKeydownGuard {
    target: web_sys::EventTarget,
    callback: Closure<dyn FnMut(web_sys::KeyboardEvent)>,
}

impl Drop for LightboxKeydownGuard {
    fn drop(&mut self) {
        let _ = self.target.remove_event_listener_with_callback_and_bool(
            "keydown",
            self.callback.as_ref().unchecked_ref(),
            true,
        );
    }
}

#[component]
pub fn AttachmentLightbox(
    src: String,
    alt: String,
    dialog_label: String,
    close_label: String,
    on_close: Callback<()>,
) -> impl IntoView {
    let close_ref = NodeRef::<leptos::html::Button>::new();
    let restore = StoredValue::new_local(None::<web_sys::HtmlElement>);
    if let Some(active) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.active_element())
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
    {
        restore.set_value(Some(active));
    }
    close_ref.on_load(move |element| {
        let _ = element.focus();
    });
    on_cleanup(move || {
        if let Some(active) = restore.get_value() {
            let _ = active.focus();
        }
    });
    if let Some(window) = web_sys::window() {
        let keydown = Closure::wrap(Box::new(move |event: web_sys::KeyboardEvent| {
            if event.default_prevented() {
                return;
            }
            if event.key() == "Escape" {
                event.stop_propagation();
                on_close.run(());
            }
            if event.key() == "Tab" {
                event.prevent_default();
                if let Some(close) = close_ref.get() {
                    let _ = close.focus();
                }
            }
        }) as Box<dyn FnMut(_)>);
        let target: web_sys::EventTarget = window.unchecked_into();
        if target
            .add_event_listener_with_callback_and_bool(
                "keydown",
                keydown.as_ref().unchecked_ref(),
                true,
            )
            .is_ok()
        {
            StoredValue::new_local(LightboxKeydownGuard {
                target,
                callback: keydown,
            });
        }
    }
    view! {
        <Portal>
            <div class="dsh-att-lightbox-backdrop" role="dialog" aria-modal="true" aria-label=dialog_label.clone()>
                <div class="dsh-att-lightbox-stage">
                    <div class="dsh-att-lightbox-mask" aria-hidden="true" on:mousedown=move |_| on_close.run(())></div>
                    <img class="dsh-att-lightbox-image" src=src.clone() alt=alt.clone()/>
                    <button node_ref=close_ref type="button" class="dsh-att-lightbox-close" aria-label=close_label.clone() on:click=move |_| on_close.run(())>{product_icon("close-outline", 16)}</button>
                </div>
            </div>
        </Portal>
    }
}

#[component]
pub fn AttachmentRail(
    item_count: Signal<usize>,
    copy: Signal<BrowserAttachmentCopy>,
    children: ChildrenFn,
) -> impl IntoView {
    let rail_ref = NodeRef::<leptos::html::Div>::new();
    let edges = RwSignal::new((false, false));
    let prior_count = StoredValue::new_local(None::<usize>);

    let update_edges = Rc::new(move || {
        let Some(element) = rail_ref.get() else {
            return;
        };
        let element: &Element = element.unchecked_ref();
        let left = element.scroll_left() > 1;
        let right = element.scroll_left() < element.scroll_width() - element.client_width() - 1;
        if edges.get_untracked() != (left, right) {
            edges.set((left, right));
        }
    });

    let wheel_update = update_edges.clone();
    rail_ref.on_load(move |element| {
        let element_ref: &web_sys::HtmlElement = element.unchecked_ref();
        let scroll_element = element_ref.clone();
        let wheel = Closure::wrap(Box::new(move |event: WheelEvent| {
            if event.delta_y() == 0. {
                return;
            }
            let scale = if event.delta_mode() == WheelEvent::DOM_DELTA_LINE {
                16.
            } else if event.delta_mode() == WheelEvent::DOM_DELTA_PAGE {
                scroll_element.client_width() as f64
            } else {
                1.
            };
            event.prevent_default();
            let left = if event.delta_x() != 0. {
                event.delta_x() * scale
            } else {
                event.delta_y().signum() * (event.delta_y().abs() * scale).min(60.)
            };
            let options = web_sys::ScrollToOptions::new();
            options.set_left(left);
            options.set_behavior(web_sys::ScrollBehavior::Auto);
            scroll_element.scroll_by_with_scroll_to_options(&options);
            wheel_update();
        }) as Box<dyn FnMut(_)>);
        let options = web_sys::AddEventListenerOptions::new();
        options.set_passive(false);
        let element_target: &web_sys::EventTarget = element_ref.unchecked_ref();
        let _ = element_target.add_event_listener_with_callback_and_add_event_listener_options(
            "wheel",
            wheel.as_ref().unchecked_ref(),
            &options,
        );
        wheel.forget();
    });

    let resize_update = update_edges.clone();
    Effect::new(move |_| {
        if web_sys::window().is_none() || rail_ref.get().is_none() {
            return;
        }
        let Some(element) = rail_ref.get() else {
            return;
        };
        let update = resize_update.clone();
        let callback = Closure::wrap(Box::new(move || {
            update();
        }) as Box<dyn FnMut()>);
        if let Ok(observer) = web_sys::ResizeObserver::new(callback.as_ref().unchecked_ref()) {
            observer.observe(element.unchecked_ref());
            callback.forget();
            on_cleanup(move || observer.disconnect());
        }
    });

    let count_update_edges = update_edges.clone();
    Effect::new(move |_| {
        let count = item_count.get();
        let grew = prior_count
            .get_value()
            .is_some_and(|previous| count > previous);
        prior_count.set_value(Some(count));
        if grew && let Some(element) = rail_ref.get() {
            let element: &Element = element.unchecked_ref();
            element.set_scroll_left(element.scroll_width() - element.client_width());
        }
        count_update_edges();
    });

    let page = {
        move |direction: f64| {
            let Some(element) = rail_ref.get() else {
                return;
            };
            let element: &web_sys::HtmlElement = element.unchecked_ref();
            let distance = ((element.client_width() as f64) - 64.).max(200.);
            let options = web_sys::ScrollToOptions::new();
            options.set_left(direction * distance);
            let reduce = web_sys::window()
                .and_then(|window| {
                    window
                        .match_media("(prefers-reduced-motion: reduce)")
                        .ok()
                        .flatten()
                })
                .is_some_and(|query| query.matches());
            options.set_behavior(if reduce {
                web_sys::ScrollBehavior::Auto
            } else {
                web_sys::ScrollBehavior::Smooth
            });
            element.scroll_by_with_scroll_to_options(&options);
        }
    };

    view! {
        <div class="dsh-att-rail-root">
            {move || edges.get().0.then(|| {
                let copy = copy.get();
                view! { <button type="button" class="dsh-att-arrow dsh-att-arrow-left" aria-label=copy.attachment_scroll_left on:click=move |_| page(-1.)>{product_icon("chevron-left-outline", 16)}</button> }
            })}
            <div node_ref=rail_ref class="dsh-att-rail" role="group" aria-label=move || copy.get().attachment_pending on:scroll=move |_| update_edges()>
                {children()}
            </div>
            {move || edges.get().1.then(|| {
                let copy = copy.get();
                view! { <button type="button" class="dsh-att-arrow dsh-att-arrow-right" aria-label=copy.attachment_scroll_right on:click=move |_| page(1.)>{product_icon("chevron-right-outline", 16)}</button> }
            })}
        </div>
    }
}

#[derive(Clone)]
struct BrowserChipTooltip {
    id: String,
    label: String,
    anchor: BrowserAnchorRect,
    pinned: bool,
    open_on_click: bool,
}

type ChipTooltipSignal = RwSignal<Option<BrowserChipTooltip>>;
type TooltipTimer = StoredValue<Option<TimeoutHandle>, leptos::reactive::owner::LocalStorage>;

fn event_anchor_rect(target: Option<web_sys::EventTarget>) -> Option<BrowserAnchorRect> {
    let element = target?.dyn_into::<web_sys::HtmlElement>().ok()?;
    let rect = element.get_bounding_client_rect();
    Some(BrowserAnchorRect {
        left: rect.left(),
        right: rect.right(),
        top: rect.top(),
        bottom: rect.bottom(),
    })
}

fn cancel_tooltip_timer(timer: TooltipTimer) {
    if let Some(handle) = timer.get_value() {
        handle.clear();
        timer.set_value(None);
    }
}

fn schedule_chip_tooltip(
    tooltip: ChipTooltipSignal,
    timer: TooltipTimer,
    id: String,
    label: String,
    anchor: BrowserAnchorRect,
    delay_ms: u64,
    open_on_click: bool,
) {
    cancel_tooltip_timer(timer);
    let handle = set_timeout_with_handle(
        move || {
            tooltip.set(Some(BrowserChipTooltip {
                id,
                label,
                anchor,
                pinned: false,
                open_on_click,
            }));
        },
        Duration::from_millis(delay_ms),
    );
    timer.set_value(handle.ok());
}

fn hide_unpinned_chip_tooltip(tooltip: ChipTooltipSignal, id: &str) {
    if tooltip
        .get_untracked()
        .is_some_and(|state| state.id == id && !state.pinned)
    {
        tooltip.set(None);
    }
}

fn composer_attachment_row(
    attachment: BrowserComposerAttachment,
    copy: Signal<BrowserAttachmentCopy>,
    on_remove_attachment: Callback<String>,
    on_retry_file: Callback<String>,
    preview: RwSignal<Option<String>>,
    chip_tooltip: ChipTooltipSignal,
    chip_tooltip_timer: TooltipTimer,
) -> AnyView {
    let copy_row = copy.get();
    let row = project_composer_attachment(&attachment, &copy_row);
    let id = row.id.clone();
    let remove_id = row.id.clone();
    let retry_id = row.id.clone();
    let open_id = row.id.clone();
    let name = row.name.clone();
    let remove_label = row.remove_label.clone();
    let retry_label = row.retry_label.clone();
    let uploading = row.state == BrowserCardState::Uploading;
    let failed = row.state == BrowserCardState::Error;
    let inner = if row.kind == BrowserAttachmentKind::File {
        let meta_class = if failed {
            "dsh-att-file-meta dsh-att-file-meta-error"
        } else {
            "dsh-att-file-meta"
        };
        let body = if row.retryable {
            view! {
                                        <button type="button" class="dsh-att-file-body dsh-att-retry-body" aria-label=retry_label.clone() on:click=move |_| on_retry_file.run(retry_id.clone())>
                                            <span class="dsh-att-file-name">{name.clone()}</span>
                                            <span class=meta_class>{row.meta.clone()}</span>
                                        </button>
                                    }.into_any()
        } else {
            view! {
                <span class="dsh-att-file-body" aria-label=copy_row.file_pending.clone()>
                    <span class="dsh-att-file-name">{name.clone()}</span>
                    <span class=meta_class>{row.meta.clone()}</span>
                </span>
            }
            .into_any()
        };
        view! {
                                    <div class="dsh-att-file-card" title=name.clone() data-state=if uploading { "uploading" } else if failed { "error" } else { "ready" }>
                                        <span class="dsh-att-file-icon" aria-hidden="true">{if uploading { view! { <span class="dsh-att-spinner"></span> }.into_any() } else { file_type_icon(&name).into_any() }}</span>
                                        {body}
                                        <button type="button" class=if failed { "dsh-att-remove dsh-att-remove-error" } else { "dsh-att-remove" } aria-label=remove_label.clone() on:click=move |_| on_remove_attachment.run(remove_id.clone())>{product_icon("close-fill", 12)}</button>
                                        {uploading.then(|| progress_track(row.progress))}
                                    </div>
                                }.into_any()
    } else {
        let preview_url = row.preview_url.clone();
        let img = preview_url
            .clone()
            .map(|url| view! { <img src=url alt=name.clone()/> }.into_any());
        let failure_img = preview_url
            .clone()
            .map(|url| view! { <img src=url alt=""/> }.into_any());
        let thumbnail = if let Some(refusal) = row.refusal.clone() {
            let pin_id = row.id.clone();
            let enter_id = row.id.clone();
            let leave_id = row.id.clone();
            let focus_id = row.id.clone();
            let blur_id = row.id.clone();
            let described_id = row.id.clone();
            let enter_label = refusal.clone();
            let focus_label = refusal.clone();
            view! {
                <button type="button" class="dsh-att-thumbnail dsh-att-thumbnail-failed dsh-att-thumbnail-refused" aria-label=refusal.clone() aria-describedby=move || {
                    chip_tooltip.get().and_then(|state| {
                        (state.id == described_id).then_some("dsh-attachment-chip-tooltip")
                    })
                } on:pointerenter=move |event| {
                    if event.pointer_type() == "touch" {
                        return;
                    }
                    if let Some(anchor) = event_anchor_rect(event.current_target()) {
                        schedule_chip_tooltip(chip_tooltip, chip_tooltip_timer, enter_id.clone(), enter_label.clone(), anchor, 300, true);
                    }
                } on:pointerleave=move |_| {
                    cancel_tooltip_timer(chip_tooltip_timer);
                    hide_unpinned_chip_tooltip(chip_tooltip, &leave_id);
                } on:focus=move |event| {
                    if let Some(anchor) = event_anchor_rect(event.current_target()) {
                        schedule_chip_tooltip(chip_tooltip, chip_tooltip_timer, focus_id.clone(), focus_label.clone(), anchor, 500, true);
                    }
                } on:blur=move |_| {
                    cancel_tooltip_timer(chip_tooltip_timer);
                    hide_unpinned_chip_tooltip(chip_tooltip, &blur_id);
                } on:click=move |event| {
                    cancel_tooltip_timer(chip_tooltip_timer);
                    let Some(anchor) = event_anchor_rect(event.current_target()) else {
                        return;
                    };
                    if chip_tooltip
                        .get_untracked()
                        .is_some_and(|state| state.pinned && state.id == pin_id)
                    {
                        chip_tooltip.set(None);
                    } else {
                        chip_tooltip.set(Some(BrowserChipTooltip {
                            id: pin_id.clone(),
                            label: refusal.clone(),
                            anchor,
                            pinned: true,
                            open_on_click: true,
                        }));
                    }
                }>
                    {failure_img}
                    <span class="dsh-att-failure-glyph" aria-hidden="true">{product_icon("warning-outline", 16)}</span>
                </button>
            }.into_any()
        } else if row.retryable {
            let retry_tip = copy_row.file_upload_failed.clone();
            let enter_id = row.id.clone();
            let leave_id = row.id.clone();
            let focus_id = row.id.clone();
            let blur_id = row.id.clone();
            let enter_label = retry_tip.clone();
            let focus_label = retry_tip.clone();
            view! {
                <button type="button" class="dsh-att-thumbnail dsh-att-thumbnail-failed" aria-label=retry_label.clone() on:pointerenter=move |event| {
                    if event.pointer_type() == "touch" {
                        return;
                    }
                    if let Some(anchor) = event_anchor_rect(event.current_target()) {
                        schedule_chip_tooltip(chip_tooltip, chip_tooltip_timer, enter_id.clone(), enter_label.clone(), anchor, 300, false);
                    }
                } on:pointerleave=move |_| {
                    cancel_tooltip_timer(chip_tooltip_timer);
                    hide_unpinned_chip_tooltip(chip_tooltip, &leave_id);
                } on:focus=move |event| {
                    if let Some(anchor) = event_anchor_rect(event.current_target()) {
                        schedule_chip_tooltip(chip_tooltip, chip_tooltip_timer, focus_id.clone(), focus_label.clone(), anchor, 500, false);
                    }
                } on:blur=move |_| {
                    cancel_tooltip_timer(chip_tooltip_timer);
                    hide_unpinned_chip_tooltip(chip_tooltip, &blur_id);
                } on:click=move |_| {
                    cancel_tooltip_timer(chip_tooltip_timer);
                    chip_tooltip.set(None);
                    on_retry_file.run(retry_id.clone());
                }>
                    {failure_img}
                    <span class="dsh-att-failure-glyph" aria-hidden="true">{product_icon("refresh-outline", 16)}</span>
                </button>
            }.into_any()
        } else {
            view! {
                <button type="button" class="dsh-att-thumbnail" title=row.open_label.clone() aria-busy=row.busy.to_string() on:click=move |_| preview.set(Some(open_id.clone()))>
                    {img}
                </button>
            }.into_any()
        };
        view! {
                                    <div class="dsh-att-image-item">
                                        {thumbnail}
                                        {uploading.then(|| progress_track(row.progress))}
                                        <button type="button" class=if failed { "dsh-att-remove dsh-att-remove-error" } else { "dsh-att-remove" } aria-label=remove_label.clone() on:click=move |_| on_remove_attachment.run(remove_id.clone())>{product_icon("close-fill", 12)}</button>
                                    </div>
                                }.into_any()
    };
    view! { <div class="dsh-att-item-wrap" data-attachment-id=id>{inner}</div> }.into_any()
}

fn point_inside_anchor(x: i32, y: i32, anchor: BrowserAnchorRect) -> bool {
    let x = x as f64;
    let y = y as f64;
    x >= anchor.left && x <= anchor.right && y >= anchor.top && y <= anchor.bottom
}

fn install_chip_tooltip_dismissal(tooltip: ChipTooltipSignal) {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    let pointer = Closure::wrap(Box::new(move |event: web_sys::PointerEvent| {
        let Some(state) = tooltip.get_untracked() else {
            return;
        };
        if point_inside_anchor(event.client_x(), event.client_y(), state.anchor) {
            return;
        }
        if let Some(document) = web_sys::window().and_then(|window| window.document())
            && let Some(bubble) = document.get_element_by_id("dsh-attachment-chip-tooltip")
        {
            let rect = bubble.get_bounding_client_rect();
            let x = event.client_x() as f64;
            let y = event.client_y() as f64;
            if x >= rect.left() && x <= rect.right() && y >= rect.top() && y <= rect.bottom() {
                return;
            }
        }
        tooltip.set(None);
    }) as Box<dyn FnMut(_)>);
    let target: &web_sys::EventTarget = document.unchecked_ref();
    let _ = target.add_event_listener_with_callback_and_bool(
        "pointerdown",
        pointer.as_ref().unchecked_ref(),
        true,
    );
    pointer.forget();

    let keyboard = Closure::wrap(Box::new(move |event: web_sys::KeyboardEvent| {
        if event.key() != "Escape" && event.key() != "Tab" {
            return;
        }
        if tooltip.get_untracked().is_none() {
            return;
        }
        if event.key() == "Escape" {
            event.prevent_default();
            event.stop_propagation();
        }
        tooltip.set(None);
    }) as Box<dyn FnMut(_)>);
    let _ = target.add_event_listener_with_callback_and_bool(
        "keydown",
        keyboard.as_ref().unchecked_ref(),
        true,
    );
    keyboard.forget();
}

#[component]
pub fn ComposerAttachmentSurface(
    #[prop(into)] attachments: Signal<Vec<BrowserComposerAttachment>>,
    #[prop(into)] copy: Signal<BrowserAttachmentCopy>,
    #[prop(into)] can_accept_drop: Signal<bool>,
    #[prop(into)] drop_limits: Signal<Option<(usize, String)>>,
    on_add_files: Callback<(Vec<web_sys::File>, Vec<web_sys::File>)>,
    on_remove_attachment: Callback<String>,
    on_retry_file: Callback<String>,
    read_file_drag: Callback<web_sys::DataTransfer, Option<web_sys::File>>,
) -> impl IntoView {
    let preview = RwSignal::new(None::<String>);
    let chip_tooltip = RwSignal::new(None::<BrowserChipTooltip>);
    let chip_tooltip_timer = StoredValue::new_local(None::<TimeoutHandle>);
    let tooltip_layout = RwSignal::new(None::<BrowserTooltipPlacement>);
    let tooltip_ref = NodeRef::<leptos::html::Span>::new();
    let drag_active = RwSignal::new(false);
    install_document_drop_events(can_accept_drop, drag_active, on_add_files, read_file_drag);
    install_chip_tooltip_dismissal(chip_tooltip);

    Effect::new(move |_| {
        let rows = attachments.get();
        if let Some(current) = preview.get()
            && !rows.iter().any(|row| row.id == current)
        {
            preview.set(None);
        }
        if let Some(state) = chip_tooltip.get()
            && !rows.iter().any(|row| row.id == state.id)
        {
            chip_tooltip.set(None);
        }
    });

    Effect::new(move |_| {
        let Some(state) = chip_tooltip.get() else {
            tooltip_layout.set(None);
            return;
        };
        let expected = state.id.clone();
        request_animation_frame(move || {
            if !chip_tooltip
                .get_untracked()
                .is_some_and(|current| current.id == expected)
            {
                return;
            }
            let Some(element) = tooltip_ref.get() else {
                return;
            };
            let element: &web_sys::HtmlElement = element.unchecked_ref();
            let width = element.offset_width() as f64;
            let height = element.offset_height() as f64;
            let Some(window) = web_sys::window() else {
                return;
            };
            let viewport_width = window
                .inner_width()
                .ok()
                .and_then(|value| value.as_f64())
                .unwrap_or(0.);
            let viewport_height = window
                .inner_height()
                .ok()
                .and_then(|value| value.as_f64())
                .unwrap_or(0.);
            tooltip_layout.set(Some(place_browser_tooltip(
                state.anchor,
                width,
                height,
                viewport_width,
                viewport_height,
                8.,
                BrowserTooltipSide::Top,
            )));
        });
    });

    view! {
        {move || {
            if !drag_active.get() {
                return view! {}.into_any();
            }
            let copy = copy.get();
            let accepting = can_accept_drop.get();
            let (title, description) = if accepting {
                let description = drop_limits.get().map(|(count, size)| copy.drop_description(count, &size));
                (copy.attachment_drop_title, description)
            } else {
                (copy.attachment_drop_blocked, None)
            };
            view! { <AttachmentDropOverlay disabled=!accepting title=title description=description/> }.into_any()
        }}
        {move || {
            let rows = attachments.get();
            if rows.is_empty() {
                return view! {}.into_any();
            }
            view! {
                <div class="dsh-att-composer-rail">
                    <AttachmentRail item_count=Signal::derive(move || attachments.get().len()) copy=copy>
                        {move || attachments.get().into_iter().map(|attachment| {
                            composer_attachment_row(attachment, copy, on_remove_attachment, on_retry_file, preview, chip_tooltip, chip_tooltip_timer)
                        }).collect_view()}
                    </AttachmentRail>
                </div>
            }.into_any()
        }}
        {move || {
            let Some(state) = chip_tooltip.get() else {
                return view! {}.into_any();
            };
            let label = state.label.clone();
            let anchor = state.anchor;
            let pinned = state.pinned;
            let open_on_click = state.open_on_click;
            view! {
                <Portal>
                    <span node_ref=tooltip_ref id=open_on_click.then_some("dsh-attachment-chip-tooltip") class="dsh-att-tooltip-bubble" role="tooltip" data-side=move || match tooltip_layout.get().map(|placement| placement.side) {
                        Some(BrowserTooltipSide::Right) => "right",
                        Some(BrowserTooltipSide::Left) => "left",
                        Some(BrowserTooltipSide::Bottom) => "bottom",
                        _ => "top",
                    } data-pinned=pinned.then_some("true") style=move || {
                        if let Some(placement) = tooltip_layout.get() {
                            let mut left = placement.left;
                            let mut top = placement.top;
                            match placement.side {
                                BrowserTooltipSide::Right | BrowserTooltipSide::Left => top += placement.height / 2.,
                                BrowserTooltipSide::Bottom => left += placement.width / 2.,
                                BrowserTooltipSide::Top => {
                                    left += placement.width / 2.;
                                    top += placement.height;
                                }
                            }
                            format!("left:{}px;top:{}px;visibility:visible", left, top)
                        } else {
                            format!("left:{}px;top:{}px;visibility:hidden", anchor.left, anchor.bottom)
                        }
                    }>{label.clone()}</span>
                </Portal>
            }.into_any()
        }}
        {move || {
            let Some(selected) = preview.get() else {
                return view! {}.into_any();
            };
            let rows = attachments.get();
            let Some(attachment) = rows.iter().find(|row| row.id == selected) else {
                return view! {}.into_any();
            };
            let Some(src) = attachment.preview_url.clone() else {
                return view! {}.into_any();
            };
            let copy = copy.get();
            let alt = if attachment.name.is_empty() { copy.image_original } else { attachment.name.clone() };
            view! {
                <AttachmentLightbox src=src alt=alt dialog_label=copy.image_preview close_label=copy.image_close_preview on_close=Callback::new(move |_| preview.set(None))/>
            }.into_any()
        }}
    }
}

#[component]
pub fn MessageImageGalleryBrowser(
    #[prop(into)] images: Signal<Vec<BrowserMessageImage>>,
    #[prop(into)] copy: Signal<BrowserAttachmentCopy>,
    #[prop(into)] align_end: Signal<bool>,
    #[prop(into)] compact: Signal<bool>,
    #[prop(into)] thumbnail: Signal<bool>,
    #[prop(into)] on_retry_image: Callback<String>,
) -> impl IntoView {
    let open = RwSignal::new(None::<String>);
    view! {
        {move || {
            let rows = images.get();
            let copy_now = copy.get();
            let Some(variant) = browser_image_variant(rows.len(), compact.get(), thumbnail.get()) else {
                return view! {}.into_any();
            };
            let projections = rows
                .iter()
                .map(|image| project_message_image(image, variant, &copy_now))
                .collect::<Vec<_>>();
            view! {
                <div class="dsh-att-gallery" data-align=if align_end.get() { "end" } else { "start" }>
                    {projections.into_iter().map(|row| {
                        let open_key = row.key.clone();
                        if row.error {
                            let text = copy.get().image_load_failed;
                            let content = if row.variant == BrowserImageVariant::Thumbnail {
                                view! { <span aria-hidden="true">{product_icon("refresh-outline", 16)}</span> }.into_any()
                            } else {
                                view! { {text.clone()} }.into_any()
                            };
                            let retry_key = row.key.clone();
                            let thumbnail_error = row.variant == BrowserImageVariant::Thumbnail;
                            let failure_label = thumbnail_error.then(|| copy.get().image_load_failed);
                            return view! {
                                <button type="button" class="dsh-att-message-error" data-variant=match row.variant { BrowserImageVariant::Single => "single", BrowserImageVariant::Tile => "tile", BrowserImageVariant::Thumbnail => "thumbnail" } title=failure_label.clone() aria-label=failure_label on:click=move |_| on_retry_image.run(retry_key.clone())>{content}</button>
                            }.into_any();
                        }
                        let style = row.fit.map(|fit| format!("width:{}px;height:{}px", fit.width, fit.height));
                        let object_position = row.fit.map(|fit| fit.object_position.css()).unwrap_or("center");
                        let loading = row.loading;
                        view! {
                            <button type="button" class="dsh-att-message-frame" data-variant=match row.variant { BrowserImageVariant::Single => "single", BrowserImageVariant::Tile => "tile", BrowserImageVariant::Thumbnail => "thumbnail" } style=style title=if loading { copy.get().image_loading } else { copy.get().image_open_original } aria-label=if loading { copy.get().image_loading } else { row.open_label.clone() } aria-busy=(loading && row.variant == BrowserImageVariant::Thumbnail).then_some("true") on:click=move |_| if row.source.is_some() { open.set(Some(open_key.clone())) }>
                                {match row.source.clone() {
                                    Some(src) => view! { <img src=src alt=row.label.clone() style:object-position=object_position/> }.into_any(),
                                    None if row.variant == BrowserImageVariant::Thumbnail => view! { <span class="dsh-att-message-loading" aria-hidden="true">{product_icon("loading-outline", 16)}</span> }.into_any(),
                                    None => view! { <span class="dsh-att-message-loading">{copy.get().image_loading}</span> }.into_any(),
                                }}
                            </button>
                        }.into_any()
                    }).collect_view()}
                </div>
                {move || {
                    let Some(selected) = open.get() else {
                        return view! {}.into_any();
                    };
                    let rows = images.get();
                    let Some(image) = rows.iter().find(|image| image.key == selected) else {
                        return view! {}.into_any();
                    };
                    let Some(src) = image.source.clone() else {
                        return view! {}.into_any();
                    };
                    let copy = copy.get();
                    view! { <AttachmentLightbox src=src alt=image.label.clone() dialog_label=copy.image_preview close_label=copy.image_close_preview on_close=Callback::new(move |_| open.set(None))/> }.into_any()
                }}
            }.into_any()
        }}
    }
}
