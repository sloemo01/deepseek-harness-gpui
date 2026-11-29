//! Browser/Leptos approval presentation consumable by the Rust WASM shell.
//!
//! The DOM, copy flow, stylesheet geometry, keyboard ordering, answer locking,
//! and risk-popover lifetime are direct ports of `ApprovalCard.tsx`,
//! `ApprovalWarning.tsx`, `ApprovalPanel.module.css`, and the primitive
//! Button/Tag/StateDot/MenuSurface pieces they compose.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use leptos::portal::Portal;
use leptos::prelude::*;
use wasm_bindgen::{JsCast, closure::Closure};

use crate::units::u124a::locales::ApprovalCopy;

pub const APPROVAL_BROWSER_CSS: &str = r#"
.dsh-approval-root{display:flex;flex-direction:column;align-items:center;padding:8px calc(var(--dsh-composer-side-clearance) + 16px) 12px}
.dsh-approval-card{overflow:hidden;width:100%;max-width:var(--dsh-chat-content-width);border:1px solid var(--dsw-alias-state-warn-secondary);border-radius:var(--dsw-radius-xl);background:var(--dsw-specific-input-major);box-shadow:var(--dsw-shadow-lv2);--dsh-scrollbar-thumb:var(--dsw-alias-scrollbar-bg-l2);--dsh-scrollbar-thumb-hover:var(--dsw-alias-scrollbar-hover-l2)}
.dsh-approval-strip{display:flex;align-items:center;gap:8px;padding:10px 16px;background:var(--dsw-alias-state-warn-tertiary);color:var(--dsw-alias-state-warn-primary);font-size:13px;line-height:18px}
.dsh-approval-body{display:flex;flex-direction:column;gap:6px;box-sizing:border-box;max-height:var(--dsh-composer-text-max-height);overflow-y:auto;padding:12px 16px 0}
.dsh-approval-headline{color:var(--dsw-alias-label-primary);font-size:15px;font-weight:500;line-height:24px}
.dsh-approval-heading{display:flex;align-items:center;flex-wrap:wrap;gap:4px 8px}
.dsh-approval-warning-trigger{padding:0;flex-shrink:0}
.dsh-approval-warning-tag{gap:4px}
.dsh-approval-heading .dsh-approval-warning-trigger:active:not(:disabled){background:transparent}
@media (hover:hover){.dsh-approval-heading .dsh-approval-warning-trigger:hover:not(:disabled){background:transparent}.dsh-approval-warning-trigger:hover:not(:disabled) .dsh-approval-warning-tag{background:color-mix(in srgb,var(--dsw-alias-state-warn-primary) 18%,transparent)}}
.dsh-approval-warning-trigger:active:not(:disabled) .dsh-approval-warning-tag{background:color-mix(in srgb,var(--dsw-alias-state-warn-primary) 22%,transparent)}
.dsh-approval-warning-popover{--dsh-warning-window-top:max(12px,var(--dsh-frame-overlay-top,12px));--dsh-scrollbar-thumb:var(--dsw-alias-scrollbar-bg-l2);--dsh-scrollbar-thumb-hover:var(--dsw-alias-scrollbar-hover-l2);border:0;box-shadow:var(--dsw-elevation-panel);position:fixed;position-area:none;top:var(--dsh-warning-window-top);bottom:max(12px,calc(anchor(top) + 8px));left:12px;right:max(12px,anchor(right));align-self:end;justify-self:end;margin:0;position-try-fallbacks:--dsh-warning-wide-above,--dsh-warning-below,--dsh-warning-wide-below,--dsh-warning-window,--dsh-warning-wide-window;z-index:1100;box-sizing:border-box;width:420px;max-width:calc(100vw - 24px);height:fit-content;max-height:calc(100dvh - 12px - var(--dsh-warning-window-top));overflow-y:auto;padding:24px;color:var(--dsw-alias-label-secondary);font-size:13px;line-height:20px}
@position-try --dsh-warning-wide-above{right:12px;justify-self:safe end}
@position-try --dsh-warning-below{top:max(var(--dsh-warning-window-top),calc(anchor(bottom) + 8px));bottom:12px;align-self:start}
@position-try --dsh-warning-wide-below{top:max(var(--dsh-warning-window-top),calc(anchor(bottom) + 8px));bottom:12px;right:12px;align-self:start;justify-self:safe end}
@position-try --dsh-warning-window{top:var(--dsh-warning-window-top);bottom:12px;align-self:safe start}
@position-try --dsh-warning-wide-window{top:var(--dsh-warning-window-top);bottom:12px;right:12px;align-self:safe start;justify-self:safe end}
.dsh-approval-warning-popover p{margin:16px 0 0}
.dsh-approval-warning-popover p+p:last-child{border-top:.5px solid var(--dsw-alias-border-l2);padding-top:16px;color:var(--dsw-alias-label-primary);font-weight:500}
.dsh-approval-warning-title{margin:0;color:var(--dsw-alias-label-primary);font-size:15px;line-height:24px;font-weight:500}
.dsh-approval-command{color:var(--dsw-alias-label-tertiary);font-family:var(--ds-font-family-code);font-size:13px;line-height:20px;word-break:break-all}
.dsh-approval-action-row{display:flex;justify-content:flex-end;gap:8px;padding:14px 16px}
@media (hover:hover){.dsh-approval-reject:hover:not(:disabled){background:var(--dsw-alias-interactive-bg-hover-danger);color:var(--dsw-alias-state-error-primary);--dsh-button-outline-color:transparent}}
.dsh-approval-subject{display:flex;align-items:center;gap:12px;color:var(--dsw-alias-label-primary);font-size:16px}
.dsh-approval-subject img{flex-shrink:0;object-fit:contain}
.dsh-approval-description{margin:0;color:var(--dsw-alias-label-secondary);font-size:13px;line-height:20px}
.dsh-approval-with-subject .dsh-approval-body{text-align:left}
.dsh-approval-with-subject .dsh-approval-action-row{flex-wrap:wrap}
.dsh-approval-button{box-sizing:border-box;display:inline-flex;align-items:center;justify-content:center;gap:4px;border:none;border-radius:var(--dsw-radius-md);cursor:pointer;font-size:14px;line-height:22px;color:var(--dsw-alias-label-primary);background:transparent;padding:0 14px;height:36px}
.dsh-approval-button:disabled{cursor:not-allowed;opacity:.4}
.dsh-approval-button-sm{height:28px;font-size:12px;line-height:18px;padding:0 10px;border-radius:var(--dsw-radius-sm)}
.dsh-approval-button-primary{background:var(--dsw-alias-button-primary-fill);color:var(--dsw-alias-label-primary-foreground)}
@media (hover:hover){.dsh-approval-button-primary:hover:not(:disabled){background:var(--dsw-alias-button-primary-hover)}.dsh-approval-button-outline:hover:not(:disabled){background:var(--dsw-alias-interactive-bg-hover)}}
.dsh-approval-button-outline{border:.5px solid transparent;background:transparent;box-shadow:inset 0 0 0 var(--dsh-hairline-width,.5px) var(--dsh-button-outline-color,var(--dsw-alias-border-l3))}
.dsh-approval-tag{display:inline-flex;align-items:center;border-radius:999px;corner-shape:round;padding:1px 8px;font-size:11px;line-height:17px;font-weight:500;white-space:nowrap;background:color-mix(in srgb,var(--dsw-alias-state-warn-primary) 12%,transparent);color:var(--dsw-alias-state-warn-primary)}
.dsh-approval-dot{position:relative;display:inline-block;flex:none;width:10px;height:10px;color:var(--dsw-alias-state-warn-primary)}
.dsh-approval-dot::after{content:"";position:absolute;inset:20%;border-radius:50%;corner-shape:round;background:currentColor}
.dsh-approval-spinner{flex:none;color:var(--dsw-alias-label-tertiary)}
.dsh-approval-spinner-motion{transform-origin:center;animation:dsh-approval-state-dot-spin 1.5s linear infinite}
.dsh-approval-spinner-track,.dsh-approval-spinner-arc{fill:none;stroke:currentColor;stroke-width:2;stroke-linecap:round}
.dsh-approval-spinner-track{opacity:.25}
.dsh-approval-spinner-arc{stroke-dasharray:12 150;animation:dsh-approval-state-dot-dash 1.5s ease-in-out infinite}
@keyframes dsh-approval-state-dot-spin{to{transform:rotate(360deg)}}
@keyframes dsh-approval-state-dot-dash{0%{stroke-dasharray:12 150;stroke-dashoffset:0}50%{stroke-dasharray:24 150;stroke-dashoffset:-6}100%{stroke-dasharray:12 150;stroke-dashoffset:0}}
@media (prefers-reduced-motion:reduce){.dsh-approval-spinner-motion,.dsh-approval-spinner-arc{animation:none}.dsh-approval-spinner-arc{stroke-dasharray:18 150;stroke-dashoffset:-3}}
.dsh-approval-menu-surface{position:relative;anchor-name:var(--dsh-menu-anchor);isolation:isolate;border-radius:var(--dsw-radius-lg)}
.dsh-approval-menu-material{position:absolute;inset:0;z-index:-1;border-radius:inherit;background:var(--dsw-menu-surface-fill);backdrop-filter:var(--dsw-menu-backdrop-filter);pointer-events:none}
.dsh-approval-menu-backing{display:none;border-radius:var(--dsw-radius-lg)}
html[data-platform='darwin'] .dsh-approval-menu-backing{display:block;position:fixed;position-anchor:var(--dsh-menu-anchor);top:anchor(top);left:anchor(left);width:anchor-size(width,0px);height:anchor-size(height,0px);z-index:-1;background:var(--dsw-alias-bg-base);pointer-events:none}
"#;

#[component]
pub fn ApprovalBrowserStyles() -> impl IntoView {
    view! { <style>{APPROVAL_BROWSER_CSS}</style> }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserApprovalWarningCopy {
    pub label: String,
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserApprovalSubject {
    pub name: String,
    pub icon: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BrowserDecision {
    Allow,
    Reject,
    Always,
}

pub type ApprovalAnswerFuture = Pin<Box<dyn Future<Output = Result<(), ()>>>>;
pub type ApprovalAnswer = UnsyncCallback<(), ApprovalAnswerFuture>;

/// Adapt an async caller-owned answer channel to the card. Error completion is
/// the exact oracle catch path: the same still-answerable request becomes
/// answerable again instead of leaking its disabled state into a replacement.
pub fn approval_answer<F, Fut>(send: F) -> ApprovalAnswer
where
    F: Fn() -> Fut + 'static,
    Fut: Future<Output = Result<(), ()>> + 'static,
{
    UnsyncCallback::new(move |_| -> ApprovalAnswerFuture { Box::pin(send()) })
}

fn document() -> web_sys::Document {
    web_sys::window()
        .expect("browser window")
        .document()
        .expect("document")
}

struct EventGuard {
    target: web_sys::EventTarget,
    event: &'static str,
    callback: Closure<dyn FnMut(web_sys::Event)>,
    capture: bool,
}

impl EventGuard {
    fn new(
        target: web_sys::EventTarget,
        event: &'static str,
        capture: bool,
        callback: impl FnMut(web_sys::Event) + 'static,
    ) -> Option<Self> {
        let callback = Closure::wrap(Box::new(callback) as Box<dyn FnMut(web_sys::Event)>);
        target
            .add_event_listener_with_callback_and_bool(
                event,
                callback.as_ref().unchecked_ref(),
                capture,
            )
            .ok()?;
        Some(Self {
            target,
            event,
            callback,
            capture,
        })
    }
}

impl Drop for EventGuard {
    fn drop(&mut self) {
        let _ = self.target.remove_event_listener_with_callback_and_bool(
            self.event,
            self.callback.as_ref().unchecked_ref(),
            self.capture,
        );
    }
}

fn contains_node(container: Option<web_sys::Node>, target: Option<web_sys::EventTarget>) -> bool {
    let (Some(container), Some(target)) = (container, target) else {
        return false;
    };
    target
        .dyn_into::<web_sys::Node>()
        .ok()
        .is_some_and(|node| container.contains(Some(&node)))
}

fn focus_visible(element: &web_sys::HtmlElement) -> bool {
    element.matches(":focus-visible").unwrap_or(false)
}

fn any_hover() -> bool {
    web_sys::window()
        .and_then(|window| window.match_media("(any-hover: hover)").ok().flatten())
        .is_some_and(|query| query.matches())
}

fn warning_icon() -> impl IntoView {
    view! { <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><path vector-effect="non-scaling-stroke" d="M8 2.2L14.4 13.4H1.6L8 2.2Z" stroke-linejoin="round"></path><path vector-effect="non-scaling-stroke" d="M8 6.3V9.2" stroke-linecap="round"></path><circle cx="8" cy="11.5" r=".55" fill="currentColor" stroke="none"></circle></svg> }
}

fn state_dot(answered: bool) -> impl IntoView {
    if answered {
        view! {
            <svg class="dsh-approval-spinner" data-state="ongoing" width="14" height="14" viewBox="0 0 24 24" aria-hidden="true">
                <g class="dsh-approval-spinner-motion">
                    <circle class="dsh-approval-spinner-track" cx="12" cy="12" r="9.5"></circle>
                    <circle class="dsh-approval-spinner-arc" cx="12" cy="12" r="9.5"></circle>
                </g>
            </svg>
        }.into_any()
    } else {
        view! { <span class="dsh-approval-dot" data-state="warning" aria-hidden="true"></span> }
            .into_any()
    }
}

#[derive(Clone, Default)]
struct CompositionState {
    composing: Arc<AtomicBool>,
    ended: Arc<AtomicBool>,
}

impl CompositionState {
    fn guards(&self, event: &web_sys::KeyboardEvent) -> bool {
        let guarded = self.composing.load(Ordering::Relaxed)
            || self.ended.load(Ordering::Relaxed)
            || event.is_composing()
            || event.key_code() == 229;
        self.ended.store(false, Ordering::Relaxed);
        guarded
    }
}

/// Risk-details trigger and anchored dialog. `behind_modal` is the host modal
/// owner's foreground predicate; when absent the component behaves as if no
/// modal is foreground, while every ordering rule that is local to the oracle
/// warning remains exact.
#[component]
pub fn ApprovalWarning(
    warning: BrowserApprovalWarningCopy,
    #[prop(optional)] behind_modal: Option<UnsyncCallback<(), bool>>,
) -> impl IntoView {
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let dialog_id = format!("dsh-approval-warning-{id}");
    let title_id = format!("{dialog_id}-title");
    let anchor_name = format!("--dsh-approval-warning-anchor-{id}");
    let menu_anchor = format!("--dsh-approval-warning-menu-{id}");
    let open = RwSignal::new(false);
    let close_generation = Arc::new(AtomicU64::new(0));
    let trigger_ref = NodeRef::<leptos::html::Button>::new();
    let panel_ref = NodeRef::<leptos::html::Div>::new();
    let composition = CompositionState::default();

    let cancel_close = {
        let close_generation = close_generation.clone();
        move || {
            close_generation.fetch_add(1, Ordering::Relaxed);
        }
    };
    let show = {
        let cancel_close = cancel_close.clone();
        let behind_modal = behind_modal.clone();
        move || {
            if behind_modal.is_some_and(|callback| callback.run(())) {
                return;
            }
            cancel_close();
            open.set(true);
        }
    };
    let arm_close = {
        let close_generation = close_generation.clone();
        move || {
            let generation = close_generation
                .fetch_add(1, Ordering::Relaxed)
                .wrapping_add(1);
            let close_generation = close_generation.clone();
            let trigger_ref = trigger_ref;
            let panel_ref = panel_ref;
            wasm_bindgen_futures::spawn_local(async move {
                gloo_timers::future::TimeoutFuture::new(200).await;
                if close_generation.load(Ordering::Relaxed) != generation {
                    return;
                }
                let trigger_focus = trigger_ref
                    .get()
                    .is_some_and(|element| focus_visible(element.unchecked_ref()));
                let panel_focus = panel_ref.get().is_some_and(|element| {
                    let element: &web_sys::HtmlElement = element.unchecked_ref();
                    element.contains(document().active_element().as_deref())
                        && focus_visible(element)
                });
                if !trigger_focus && !panel_focus {
                    open.set(false);
                }
            });
        }
    };

    let guards = Rc::new(RefCell::new(Vec::<EventGuard>::new()));
    {
        let guards = guards.clone();
        let trigger_ref = trigger_ref;
        let panel_ref = panel_ref;
        let cancel_close = cancel_close.clone();
        Effect::new(move |_| {
            if !guards.borrow().is_empty() {
                return;
            }
            let document_target: web_sys::EventTarget = document().unchecked_into();
            let window_target: web_sys::EventTarget =
                web_sys::window().expect("window").unchecked_into();
            let start_composition = composition.clone();
            if let Some(guard) = EventGuard::new(
                document_target.clone(),
                "compositionstart",
                true,
                move |_| {
                    start_composition.composing.store(true, Ordering::Relaxed);
                },
            ) {
                guards.borrow_mut().push(guard);
            }
            let end_composition = composition.clone();
            if let Some(guard) =
                EventGuard::new(document_target.clone(), "compositionend", true, move |_| {
                    end_composition.composing.store(false, Ordering::Relaxed);
                    end_composition.ended.store(true, Ordering::Relaxed);
                })
            {
                guards.borrow_mut().push(guard);
            }
            let release_composition = composition.clone();
            if let Some(guard) =
                EventGuard::new(document_target.clone(), "keyup", true, move |_| {
                    release_composition.ended.store(false, Ordering::Relaxed);
                })
            {
                guards.borrow_mut().push(guard);
            }
            let blur_composition = composition.clone();
            let blur_cancel_close = cancel_close.clone();
            if let Some(guard) = EventGuard::new(window_target.clone(), "blur", false, move |_| {
                blur_composition.composing.store(false, Ordering::Relaxed);
                blur_composition.ended.store(false, Ordering::Relaxed);
                open.set(false);
                blur_cancel_close();
            }) {
                guards.borrow_mut().push(guard);
            }

            let escape_cancel_close = cancel_close.clone();
            let escape_composition = composition.clone();
            let escape_behind_modal = behind_modal.clone();
            if let Some(guard) =
                EventGuard::new(document_target.clone(), "keydown", true, move |event| {
                    if !open.get_untracked() {
                        return;
                    }
                    let Ok(event) = event.dyn_into::<web_sys::KeyboardEvent>() else {
                        return;
                    };
                    if escape_composition.guards(&event)
                        || escape_behind_modal.is_some_and(|callback| callback.run(()))
                        || event.default_prevented()
                        || event.ctrl_key()
                        || event.alt_key()
                        || event.meta_key()
                        || event.shift_key()
                        || event.key() != "Escape"
                    {
                        return;
                    }
                    event.prevent_default();
                    event.stop_propagation();
                    if event.repeat() {
                        return;
                    }
                    escape_cancel_close();
                    let panel_has_focus = panel_ref.get().is_some_and(|panel| {
                        let panel: &web_sys::HtmlElement = panel.unchecked_ref();
                        panel.contains(document().active_element().as_deref())
                    });
                    if panel_has_focus && let Some(trigger) = trigger_ref.get() {
                        let trigger: &web_sys::HtmlElement = trigger.unchecked_ref();
                        let _ = trigger.focus();
                    }
                    open.set(false);
                })
            {
                guards.borrow_mut().push(guard);
            }

            let focus_cancel_close = cancel_close.clone();
            if let Some(guard) =
                EventGuard::new(document_target.clone(), "focusin", false, move |event| {
                    if !open.get_untracked() {
                        return;
                    }
                    let trigger_node = trigger_ref.get().map(|element| {
                        element
                            .unchecked_ref::<web_sys::HtmlElement>()
                            .clone()
                            .into()
                    });
                    let panel_node = panel_ref.get().map(|element| {
                        element
                            .unchecked_ref::<web_sys::HtmlElement>()
                            .clone()
                            .into()
                    });
                    if !contains_node(trigger_node, event.target())
                        && !contains_node(panel_node, event.target())
                    {
                        focus_cancel_close();
                        open.set(false);
                    }
                })
            {
                guards.borrow_mut().push(guard);
            }

            let pointer_cancel_close = cancel_close.clone();
            // Oracle `useDismissOnOutsidePointer` listens in the bubble phase:
            // an inner target that stops propagation also stops the dismissal.
            if let Some(guard) = EventGuard::new(
                document_target.clone(),
                "pointerdown",
                false,
                move |event| {
                    if !open.get_untracked() {
                        return;
                    }
                    let trigger_node = trigger_ref.get().map(|element| {
                        element
                            .unchecked_ref::<web_sys::HtmlElement>()
                            .clone()
                            .into()
                    });
                    let panel_node = panel_ref.get().map(|element| {
                        element
                            .unchecked_ref::<web_sys::HtmlElement>()
                            .clone()
                            .into()
                    });
                    if !contains_node(trigger_node, event.target())
                        && !contains_node(panel_node, event.target())
                    {
                        pointer_cancel_close();
                        open.set(false);
                    }
                },
            ) {
                guards.borrow_mut().push(guard);
            }

            let visibility_cancel_close = cancel_close.clone();
            if let Some(guard) =
                EventGuard::new(document_target, "visibilitychange", false, move |_| {
                    if document().hidden() {
                        visibility_cancel_close();
                        open.set(false);
                    }
                })
            {
                guards.borrow_mut().push(guard);
            }
        });
    }

    let paragraphs = warning
        .detail
        .split("\n\n")
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let trigger_style = format!("anchor-name:{anchor_name}");
    let popover_style = format!("position-anchor:{anchor_name};--dsh-menu-anchor:{menu_anchor}");
    let backing_style = format!("--dsh-menu-anchor:{menu_anchor}");
    let blur_cancel_close = cancel_close.clone();
    let blur = move |event: web_sys::FocusEvent| {
        let next = event
            .related_target()
            .and_then(|target| target.dyn_into::<web_sys::Node>().ok());
        let inside_trigger = trigger_ref.get().is_some_and(|trigger| {
            let trigger: &web_sys::HtmlElement = trigger.unchecked_ref();
            next.as_ref()
                .is_some_and(|node| trigger.contains(Some(node)))
        });
        let inside_panel = panel_ref.get().is_some_and(|panel| {
            let panel: &web_sys::HtmlElement = panel.unchecked_ref();
            next.as_ref().is_some_and(|node| panel.contains(Some(node)))
        });
        if inside_trigger || inside_panel {
            return;
        }
        blur_cancel_close();
        open.set(false);
    };

    let click_show = show.clone();
    let trigger_enter_show = show.clone();
    let focus_show = show.clone();
    let panel_enter_show = show.clone();
    let trigger_arm_close = arm_close.clone();
    let panel_arm_close = arm_close.clone();
    let trigger_blur = blur.clone();
    let panel_blur = blur;
    let focus_cancel = cancel_close.clone();
    let warning_label = warning.label.clone();
    let warning_title = warning.title.clone();

    view! {
        <button
            node_ref=trigger_ref
            type="button"
            class="dsh-approval-button dsh-approval-button-sm dsh-approval-warning-trigger"
            style=trigger_style
            aria-haspopup="dialog"
            aria-expanded=move || open.get().to_string()
            aria-controls={
                let dialog_id = dialog_id.clone();
                move || open.get().then_some(dialog_id.clone())
            }
            on:click=move |_| click_show()
            on:pointerenter=move |event: web_sys::PointerEvent| {
                if event.pointer_type() != "touch" && any_hover() {
                    trigger_enter_show();
                }
            }
            on:pointerleave=move |event: web_sys::PointerEvent| {
                if event.pointer_type() != "touch" {
                    trigger_arm_close();
                }
            }
            on:focus=move |_| {
                if trigger_ref.get().is_some_and(|element| focus_visible(element.unchecked_ref())) {
                    focus_show();
                }
            }
            on:blur=trigger_blur
        >
            <span class="dsh-approval-tag dsh-approval-warning-tag" data-tone="warning">{warning_icon()}{warning_label}</span>
        </button>
        {move || {
            if !open.get() {
                return None;
            }
            let dialog_id = dialog_id.clone();
            let title_id = title_id.clone();
            let popover_style = popover_style.clone();
            let backing_style = backing_style.clone();
            let panel_enter_show = panel_enter_show.clone();
            let panel_arm_close = panel_arm_close.clone();
            let focus_cancel = focus_cancel.clone();
            let panel_blur = panel_blur.clone();
            let warning_title = warning_title.clone();
            let paragraphs = paragraphs.clone();
            Some(view! {
                <Portal>
                    <div
                        node_ref=panel_ref
                        id=dialog_id.clone()
                        role="dialog"
                        aria-labelledby=title_id.clone()
                        tabindex="-1"
                        class="dsh-approval-menu-surface dsh-approval-warning-popover"
                        style=popover_style.clone()
                        on:pointerenter={
                            let panel_enter_show = panel_enter_show.clone();
                            move |event: web_sys::PointerEvent| {
                                if event.pointer_type() != "touch" && any_hover() {
                                    panel_enter_show();
                                }
                            }
                        }
                        on:pointerleave={
                            let panel_arm_close = panel_arm_close.clone();
                            move |event: web_sys::PointerEvent| {
                                if event.pointer_type() != "touch" {
                                    panel_arm_close();
                                }
                            }
                        }
                        on:focus={
                            let focus_cancel = focus_cancel.clone();
                            move |_| focus_cancel()
                        }
                        on:blur=panel_blur.clone()
                    >
                        <div aria-hidden="true" class="dsh-approval-menu-material"></div>
                        <h3 id=title_id.clone() class="dsh-approval-warning-title">{warning_title.clone()}</h3>
                        {paragraphs.iter().map(|paragraph| view! { <p>{paragraph.clone()}</p> }).collect_view()}
                    </div>
                    <div aria-hidden="true" data-menu-backing="" class="dsh-approval-menu-backing" style=backing_style.clone()></div>
                </Portal>
            })
        }}
    }
}

/// Shared decision card. Callbacks stay caller-owned exactly as in the React
/// factory: `on_allow`/`on_reject`/`on_always` return the settlement attempt's
/// completion, while this component owns synchronous locking and failure reopen.
#[component]
pub fn ApprovalCard(
    request_key: String,
    title: String,
    #[prop(optional)] description: Option<String>,
    #[prop(optional)] warning: Option<BrowserApprovalWarningCopy>,
    #[prop(optional)] subject: Option<BrowserApprovalSubject>,
    #[prop(optional)] detail: Option<AnyView>,
    #[prop(optional)] allow_label: Option<String>,
    can_answer: UnsyncCallback<(), bool>,
    on_allow: ApprovalAnswer,
    on_reject: ApprovalAnswer,
    #[prop(optional)] on_always: Option<ApprovalAnswer>,
    copy: ApprovalCopy,
) -> impl IntoView {
    let answered = RwSignal::new(false);
    let waiting = Arc::new(AtomicBool::new(false));
    let active = Arc::new(AtomicBool::new(true));
    let answer = {
        let active = active.clone();
        let waiting = waiting.clone();
        move |decision: BrowserDecision| {
            if waiting.load(Ordering::Relaxed) || !can_answer.run(()) {
                return;
            }
            waiting.store(true, Ordering::Relaxed);
            answered.set(true);
            let callback = match decision {
                BrowserDecision::Allow => on_allow,
                BrowserDecision::Reject => on_reject,
                BrowserDecision::Always => on_always.unwrap_or(on_allow),
            };
            let active = active.clone();
            let waiting = waiting.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let result = callback.run(()).await;
                if result.is_err() && active.load(Ordering::Relaxed) && can_answer.run(()) {
                    waiting.store(false, Ordering::Relaxed);
                    answered.set(false);
                }
            });
        }
    };

    let root_ref = NodeRef::<leptos::html::Div>::new();
    let composition = CompositionState::default();
    let composition_guards = Rc::new(RefCell::new(Vec::<EventGuard>::new()));
    {
        let composition_guards = composition_guards.clone();
        let listener_composition = composition.clone();
        Effect::new(move |_| {
            if !composition_guards.borrow().is_empty() {
                return;
            }
            let Some(root) = root_ref.get() else {
                return;
            };
            let target: web_sys::EventTarget = root
                .unchecked_ref::<web_sys::HtmlElement>()
                .clone()
                .unchecked_into();
            let start = listener_composition.clone();
            if let Some(guard) =
                EventGuard::new(target.clone(), "compositionstart", true, move |_| {
                    start.composing.store(true, Ordering::Relaxed);
                })
            {
                composition_guards.borrow_mut().push(guard);
            }
            let end = listener_composition.clone();
            if let Some(guard) =
                EventGuard::new(target.clone(), "compositionend", true, move |_| {
                    end.composing.store(false, Ordering::Relaxed);
                    end.ended.store(true, Ordering::Relaxed);
                })
            {
                composition_guards.borrow_mut().push(guard);
            }
            let release = listener_composition.clone();
            if let Some(guard) = EventGuard::new(target, "keyup", true, move |_| {
                release.ended.store(false, Ordering::Relaxed);
            }) {
                composition_guards.borrow_mut().push(guard);
            }
        });
    }

    let key_answer = answer.clone();
    let keydown = move |event: web_sys::KeyboardEvent| {
        let target_element = event
            .target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok());
        let active_element = document().active_element();
        let focus_within = root_ref.get().is_some_and(|root| {
            let root: &web_sys::HtmlElement = root.unchecked_ref();
            active_element
                .as_ref()
                .is_some_and(|active| root.contains(Some(active)))
        });
        let editable = target_element
            .as_ref()
            .and_then(|target| {
                target
                    .closest(
                        "input, textarea, select, [contenteditable='true'], [contenteditable='']",
                    )
                    .ok()
                    .flatten()
            })
            .is_some();
        let activation = target_element
            .as_ref()
            .and_then(|target| {
                target
                    .closest("button, a[href], [role='button']")
                    .ok()
                    .flatten()
            })
            .is_some();
        if event.default_prevented() || !focus_within || editable {
            return;
        }
        let enter = event.key() == "Enter";
        let escape = event.key() == "Escape";
        if !enter && !escape {
            return;
        }
        if enter && activation {
            return;
        }
        if event.ctrl_key() || event.meta_key() || event.alt_key() || event.shift_key() {
            return;
        }
        event.prevent_default();
        event.stop_propagation();
        if event.repeat() || composition.guards(&event) {
            return;
        }
        key_answer(if enter {
            BrowserDecision::Allow
        } else {
            BrowserDecision::Reject
        });
    };

    let reject_answer = answer.clone();
    let allow_answer = answer.clone();
    let always_answer = answer.clone();
    let allow_text = allow_label.unwrap_or_else(|| copy.allow_once.to_owned());
    let has_always = on_always.is_some();
    let card_class = if subject.is_some() {
        "dsh-approval-card dsh-approval-with-subject"
    } else {
        "dsh-approval-card"
    };
    view! {
        <div
            node_ref=root_ref
            class="dsh-approval-root"
            data-approval-key=request_key.clone()
            aria-busy=move || answered.get().to_string()
            on:keydown=keydown
        >
            <div class=card_class>
                <div class="dsh-approval-strip">{move || state_dot(answered.get())}{copy.waiting}</div>
                <div class="dsh-approval-body" data-approval-scroll="" tabindex="0" role="group" aria-label=copy.detail_aria>
                    {subject.map(|subject| view! {
                        <div class="dsh-approval-subject">
                            {subject.icon.map(|icon| view! { <img src=icon alt="" width="40" height="40" draggable="false"/> })}
                            <strong>{subject.name}</strong>
                        </div>
                    })}
                    <div class="dsh-approval-heading">
                        <div class="dsh-approval-headline">{title}</div>
                        {warning.map(|warning| view! { <ApprovalWarning warning=warning/> })}
                    </div>
                    {description.map(|description| view! { <p class="dsh-approval-description">{description}</p> })}
                    {detail.map(|detail| view! { <div class="dsh-approval-command">{detail}</div> })}
                </div>
                <div class="dsh-approval-action-row">
                    <button type="button" class="dsh-approval-button dsh-approval-button-outline dsh-approval-reject" disabled=move || answered.get() on:click=move |_| reject_answer(BrowserDecision::Reject)>{copy.reject}</button>
                    <button type="button" class=if has_always { "dsh-approval-button dsh-approval-button-outline" } else { "dsh-approval-button dsh-approval-button-primary" } disabled=move || answered.get() on:click=move |_| allow_answer(BrowserDecision::Allow)>{allow_text}</button>
                    {on_always.map(|_| view! {
                        <button type="button" class="dsh-approval-button dsh-approval-button-primary" disabled=move || answered.get() on:click=move |_| always_answer(BrowserDecision::Always)>{copy.allow_always}</button>
                    })}
                </div>
            </div>
        </div>
    }
}
