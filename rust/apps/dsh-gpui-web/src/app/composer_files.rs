//! Files on their way into the composer: the strip of draft attachments, pasted
//! files, and files dragged over the page.

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::{Arc, LazyLock},
    time::Duration,
};

use dsh_client_ui_primitives::units::u129a::{FileTypeIcon, file_extension, file_size_text};
use dsh_client_ui_subagent::units::u156a::SubagentMode;
use dsh_ui_prelude::{
    ActiveTheme, IconWeight, Localize,
    components::{hairline, truncated},
    hint::{Side, hint},
    icon,
    metrics::radius,
};
use futures::{StreamExt, channel::mpsc};
use gpui::{
    Animation, AnimationExt, AnyElement, App, Context, Div, FontWeight, Image, ImageFormat, Pixels,
    ScrollHandle, SharedString, WeakEntity, Window, canvas, div, img, point, prelude::*, px,
};
use wasm_bindgen::{JsCast, closure::Closure};

use super::{
    Hero,
    attachments::{Attachment, Upload, is_image, upload_progress, upload_spinner},
    image_limits::{ImageLimits, attachment_error_text},
    message_images::Picture,
    motion,
};

const NS: &str = "conversation";
const CARD: f32 = 64.0;
/// Share of the remaining distance a paging step covers per frame.
const GLIDE: f32 = 0.22;

thread_local! {
    /// A Finder drag seen while the current frame is laid out.
    static NATIVE_DRAG_SEEN: Cell<bool> = const { Cell::new(false) };
    /// Whether the full-page drop invitation is active for a native drag.
    static NATIVE_DRAG_ACTIVE: Cell<bool> = const { Cell::new(false) };
}

/// Start a frame's native drag evidence collection. The OS drag is re-proved
/// by the root target's `drag_over` style during layout, so one frame without
/// proof hides the invitation again.
pub(super) fn begin_native_drag_frame() {
    let seen = NATIVE_DRAG_SEEN.with(Cell::get);
    NATIVE_DRAG_SEEN.with(|seen| seen.set(false));
    if !seen {
        NATIVE_DRAG_ACTIVE.with(|active| active.set(false));
    }
}

/// Called when the root target's `drag_over` style proves a Finder drag.
pub(super) fn note_native_drag(window: &mut Window) {
    NATIVE_DRAG_SEEN.with(|seen| seen.set(true));
    let was = NATIVE_DRAG_ACTIVE.with(Cell::get);
    NATIVE_DRAG_ACTIVE.with(|active| active.set(true));
    if !was {
        window.refresh();
    }
}

fn native_dragging() -> bool {
    NATIVE_DRAG_ACTIVE.with(Cell::get)
}

fn end_native_drag() {
    NATIVE_DRAG_SEEN.with(|seen| seen.set(false));
    NATIVE_DRAG_ACTIVE.with(|active| active.set(false));
}

// --- Strip -----------------------------------------------------------------

#[derive(Default)]
struct Strip {
    handle: ScrollHandle,
    /// Attachments last drawn, `None` before the first draw.
    count: Option<usize>,
    /// Offset a paging arrow is moving to.
    target: Option<f32>,
}

thread_local! {
    static STRIP: RefCell<Strip> = RefCell::default();
}

/// Whether content lies beyond the left and the right edge.
fn edges(handle: &ScrollHandle) -> (bool, bool) {
    let x = f32::from(handle.offset().x);
    (x < -1.0, x > 1.0 - f32::from(handle.max_offset().width))
}

/// Oracle `ComposerAttachments`: the draft's files in one row that scrolls
/// sideways, `None` without any.
pub(super) fn rail(
    rows: &[Attachment],
    limits: Option<&ImageLimits>,
    locked: bool,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> Option<AnyElement> {
    let (handle, grew) = STRIP.with_borrow_mut(|strip| {
        if rows.is_empty() {
            *strip = Strip::default();
        }
        let grew = strip.count.is_some_and(|count| rows.len() > count);
        strip.count = (!rows.is_empty()).then_some(rows.len());
        (strip.handle.clone(), grew)
    });
    if rows.is_empty() {
        return None;
    }
    let drawn = edges(&handle);
    let (wheeled, settled) = (handle.clone(), handle.clone());
    Some(
        div()
            .relative()
            .min_w_0()
            .pt(px(2.0))
            .px(px(10.0))
            .mb(px(-6.0))
            .child(
                div()
                    .id("draft-attachments")
                    .flex()
                    .gap(px(10.0))
                    .overflow_hidden()
                    .track_scroll(&handle)
                    .on_scroll_wheel(move |event, window, cx| {
                        let delta = event.delta.pixel_delta(window.line_height());
                        if delta.x == px(0.0) && delta.y == px(0.0) {
                            return;
                        }
                        let step = if delta.x == px(0.0) {
                            delta.y.clamp(px(-60.0), px(60.0))
                        } else {
                            delta.x
                        };
                        scroll_to(&wheeled, f32::from(wheeled.offset().x + step));
                        STRIP.with_borrow_mut(|strip| strip.target = None);
                        window.refresh();
                        cx.stop_propagation();
                    })
                    .children(rows.iter().map(|row| match Picture::local(row) {
                        Some(picture) => image_tile(row, &picture, limits, locked, hero, cx),
                        None => file_card(row, locked, hero, cx),
                    })),
            )
            .child(
                canvas(
                    move |_, window, _| {
                        if grew {
                            scroll_to(&settled, f32::MIN);
                        }
                        glide(&settled);
                        let gliding = STRIP.with_borrow(|strip| strip.target.is_some());
                        if grew || gliding || edges(&settled) != drawn {
                            window.on_next_frame(|window, _| window.refresh());
                        }
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .size_0(),
            )
            .when(drawn.0, |rail| {
                rail.child(arrow("left", &handle, 1.0, cx).left(px(14.0)))
            })
            .when(drawn.1, |rail| {
                rail.child(arrow("right", &handle, -1.0, cx).right(px(14.0)))
            })
            .into_any_element(),
    )
}

fn scroll_to(handle: &ScrollHandle, x: f32) {
    let x = x.clamp(-f32::from(handle.max_offset().width), 0.0);
    handle.set_offset(point(px(x), px(0.0)));
}

/// Move one frame toward the paging target.
fn glide(handle: &ScrollHandle) {
    STRIP.with_borrow_mut(|strip| {
        let Some(target) = strip.target else {
            return;
        };
        let x = f32::from(handle.offset().x);
        if (target - x).abs() < 1.0 {
            scroll_to(handle, target);
            strip.target = None;
        } else {
            scroll_to(handle, x + (target - x) * GLIDE);
        }
    });
}

fn arrow(
    side: &'static str,
    handle: &ScrollHandle,
    direction: f32,
    cx: &App,
) -> gpui::Stateful<Div> {
    let theme = cx.theme();
    let p = theme.palette;
    let handle = handle.clone();
    div()
        .id(side)
        .absolute()
        .top(px(2.0 + (CARD - 24.0) / 2.0))
        .flex()
        .items_center()
        .justify_center()
        .size(px(24.0))
        .rounded_full()
        .bg(p.specific_input_major)
        .shadow(theme.elevation_panel(p.alias_border_l2_darkmode_thin))
        .cursor_pointer()
        .occlude()
        .hover(|arrow| arrow.bg(p.alias_interactive_bg_hover_solid))
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let page = (f32::from(handle.bounds().size.width) - CARD).max(200.0);
            let target = (f32::from(handle.offset().x) + direction * page)
                .clamp(-f32::from(handle.max_offset().width), 0.0);
            if motion::reduced() {
                scroll_to(&handle, target);
            } else {
                STRIP.with_borrow_mut(|strip| strip.target = Some(target));
            }
            window.refresh();
        })
        .child(
            icon(if side == "left" {
                "chevron-left-outline"
            } else {
                "chevron-right-outline"
            })
            .size(14.0)
            .color(p.alias_label_secondary),
        )
}

fn change(
    row: &Attachment,
    retry: bool,
    hero: &WeakEntity<Hero>,
) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static {
    let (id, hero) = (row.id, hero.clone());
    move |_, window, cx| {
        cx.stop_propagation();
        let _ = hero.update(cx, |hero, cx| hero.change_attachment(id, retry, window, cx));
    }
}

/// The round button in a card's corner, shown while the card is hovered.
fn remove(
    row: &Attachment,
    inset: f32,
    failed: bool,
    group: &SharedString,
    locked: bool,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let (fill, glyph) = if failed {
        (p.alias_state_error_primary, p.alias_label_on_color)
    } else {
        (p.alias_button_contrast_fill, p.alias_label_primary_inverted)
    };
    let button = div()
        .id(SharedString::from(format!("remove-{}", row.id)))
        .absolute()
        .top(px(inset))
        .right(px(inset))
        .flex()
        .items_center()
        .justify_center()
        .size(px(18.0))
        .rounded_full()
        .bg(fill)
        .occlude()
        .when(!locked, |button| {
            button.cursor_pointer().on_click(change(row, false, hero))
        })
        .child(
            icon("close-fill")
                .weight(IconWeight::Regular)
                .size(12.0)
                .color(glyph),
        );
    motion::fading(
        &format!("remove-{}", row.id),
        failed || motion::over_area(group),
        200,
        motion::EASE_IN_OUT,
        button,
    )
}

fn progress(row: &Attachment, image: bool, cx: &App) -> Option<AnyElement> {
    let p = cx.theme().palette;
    let Upload::Uploading(progress) = row.state else {
        return None;
    };
    Some(
        upload_progress(
            row.id,
            progress,
            image,
            p.alias_brand_primary.into(),
            p.specific_file_upload_track.into(),
        )
        .into_any_element(),
    )
}

fn image_tile(
    row: &Attachment,
    picture: &Picture,
    limits: Option<&ImageLimits>,
    locked: bool,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let group = SharedString::from(format!("draft-image-{}", row.id));
    let failed = matches!(row.state, Upload::Failed(_));
    let refusal = match &row.state {
        Upload::Failed(reason) => reason
            .as_deref()
            .map(|reason| attachment_error_text(reason, limits, cx)),
        _ => None,
    };
    let loaded = picture.loaded(None, cx).ok().flatten();
    let tile = div()
        .id(SharedString::from(format!("{group}-open")))
        .size_full()
        .rounded(px(radius::XL))
        .bg(p.alias_interactive_bg_hover)
        .cursor_pointer()
        .children(loaded.clone().map(|loaded| {
            img(loaded.square())
                .size_full()
                .rounded(px(radius::XL))
                .when(failed, |image| image.opacity(0.4))
        }));
    let tile = if failed {
        tile.when(refusal.is_some(), |tile| tile.cursor_default())
            .when(refusal.is_none() && !locked, |tile| {
                tile.on_click(change(row, true, hero))
            })
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        icon(if refusal.is_some() {
                            "warning-outline"
                        } else {
                            "refresh-outline"
                        })
                        .size(16.0)
                        .color(p.alias_state_error_primary),
                    ),
            )
    } else {
        let (hero, id) = (hero.clone(), row.id);
        tile.when_some(loaded, |tile, loaded| {
            tile.on_click(move |_, window, cx| {
                let _ = hero.update(cx, |hero, cx| {
                    hero.open_draft_lightbox(&loaded, Some(id), window, cx)
                });
            })
        })
    };
    div()
        .id(group.clone())
        .group(group.clone())
        .on_hover(motion::track_area(group.clone()))
        .relative()
        .flex_none()
        .size(px(CARD))
        .child(tile)
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(radius::XL))
                .border(hairline())
                .border_color(if failed {
                    p.alias_state_error_primary
                } else {
                    p.alias_border_l2_darkmode_thin
                }),
        )
        .when(failed, |tile| {
            tile.child(
                hint(
                    format!("{group}-failed"),
                    refusal
                        .clone()
                        .unwrap_or_else(|| cx.t(NS, "file.uploadFailed").into()),
                    Side::Top,
                )
                .delay(300)
                .when(refusal.is_some(), |hint| hint.live()),
            )
        })
        .children(progress(row, true, cx))
        .child(remove(row, 4.0, false, &group, locked, hero, cx))
        .into_any_element()
}

fn file_card(row: &Attachment, locked: bool, hero: &WeakEntity<Hero>, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let group = SharedString::from(format!("draft-file-{}", row.id));
    let name = row.file.name();
    let failed = matches!(row.state, Upload::Failed(_));
    let uploading = matches!(row.state, Upload::Queued | Upload::Uploading(_));
    let meta: SharedString = match row.state {
        Upload::Queued | Upload::Uploading(_) => cx.t(NS, "file.uploading").into(),
        Upload::Failed(_) => cx.t(NS, "file.uploadFailed").into(),
        Upload::Ready(_) | Upload::Inline(_) => file_meta(&name, row.file.size() as u64),
    };
    div()
        .id(group.clone())
        .group(group.clone())
        .on_hover(motion::track_area(group.clone()))
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(10.0))
        .w(px(240.0))
        .h(px(CARD))
        .px(px(12.0))
        .rounded(px(radius::LG))
        .border(hairline())
        .border_color(if failed {
            p.alias_state_error_primary
        } else {
            p.alias_border_l2
        })
        .bg(p.specific_input_major)
        .when(failed && !locked, |card| {
            card.cursor_pointer().on_click(change(row, true, hero))
        })
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(28.0))
                .child(if uploading {
                    upload_spinner(row.id, p.alias_label_primary.into())
                } else {
                    FileTypeIcon::path(name.clone())
                        .size(28.0)
                        .render(cx)
                        .into_any_element()
                }),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .min_w_0()
                        .group_hover(group.clone(), |name| name.pr(px(18.0)))
                        .child(
                            truncated(name)
                                .text_size(px(14.0))
                                .line_height(px(22.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.alias_label_primary),
                        ),
                )
                .child(
                    truncated(meta)
                        .text_size(px(12.0))
                        .line_height(px(15.0))
                        .text_color(if failed {
                            p.alias_state_error_primary
                        } else {
                            p.alias_label_tertiary
                        }),
                ),
        )
        .child(remove(row, 6.0, failed, &group, locked, hero, cx))
        .children(progress(row, false, cx))
        .into_any_element()
}

/// Extension and size, the second line of a file's card.
pub(super) fn file_meta(name: &str, bytes: u64) -> SharedString {
    let extension: String = file_extension(name)
        .to_uppercase()
        .chars()
        .take(8)
        .collect();
    [extension, file_size_text(bytes)]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .into()
}

// --- Paste and drop --------------------------------------------------------

enum FileEvent {
    Dragging(bool),
    Files(Incoming),
}

#[derive(Default)]
struct Incoming {
    files: Vec<crate::platform::File>,
    directory: bool,
}

fn incoming(transfer: &web_sys::DataTransfer) -> Incoming {
    let mut incoming = Incoming::default();
    let items = transfer.items();
    for item in (0..items.length()).filter_map(|ix| items.get(ix)) {
        if item.kind() != "file" {
            continue;
        }
        incoming.directory |= item
            .webkit_get_as_entry()
            .ok()
            .flatten()
            .is_some_and(|entry| entry.is_directory());
        // Native drops arrive through gpui, not the DOM.
        #[cfg(target_arch = "wasm32")]
        incoming.files.extend(item.get_as_file().ok().flatten());
    }
    incoming
}

struct Listener {
    kind: &'static str,
    callback: Closure<dyn FnMut(web_sys::Event)>,
}

/// The page's paste and drag listeners, removed when dropped.
pub(super) struct FileEvents {
    /// The page's document; absent natively, where gpui delivers drops.
    document: Option<web_sys::Document>,
    listeners: Vec<Listener>,
    /// Whether the composer is on the page and takes files.
    mounted: Rc<Cell<bool>>,
    accepts: Rc<Cell<bool>>,
    dragging: bool,
    center: Rc<Cell<Pixels>>,
}

impl Drop for FileEvents {
    fn drop(&mut self) {
        let Some(document) = &self.document else {
            return;
        };
        for Listener { kind, callback } in &self.listeners {
            let _ = document
                .remove_event_listener_with_callback(kind, callback.as_ref().unchecked_ref());
        }
    }
}

impl FileEvents {
    /// Files pasted into or dropped on the page. Only the window's own chat
    /// listens; it passes them on to a side chat that has the focus.
    pub(super) fn install(listen: bool, window: &Window, cx: &mut Context<Hero>) -> Self {
        let document = web_sys::window().and_then(|window| window.document());
        let (send, mut receive) = mpsc::unbounded();
        cx.spawn_in(window, async move |hero, cx| {
            while let Some(event) = receive.next().await {
                let alive = hero.update_in(cx, |hero, window, cx| match event {
                    FileEvent::Dragging(dragging) => {
                        hero.file_events.dragging = dragging;
                        if dragging && hero.accepts_files() {
                            hero.ensure_composer_session(window, cx);
                        }
                        cx.notify();
                    }
                    FileEvent::Files(incoming) if incoming.directory => hero.show_composer_toast(
                        cx.t(NS, "attachment.directoryDesktopOnly").into(),
                        window,
                        cx,
                    ),
                    FileEvent::Files(incoming) => match hero.focused_side_chat(window, cx) {
                        Some(chat) => {
                            chat.update(cx, |chat, cx| chat.add_files(incoming.files, window, cx))
                        }
                        None => hero.add_files(incoming.files, window, cx),
                    },
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();

        let mut events = Self {
            document,
            listeners: Vec::new(),
            mounted: Rc::default(),
            accepts: Rc::default(),
            dragging: false,
            center: Rc::default(),
        };
        if !listen || events.document.is_none() {
            return events;
        }
        let (mounted, pasted) = (events.mounted.clone(), send.clone());
        events.listen("paste", move |event| {
            let event = event.unchecked_into::<web_sys::ClipboardEvent>();
            let Some(transfer) = event.clipboard_data().filter(|_| mounted.get()) else {
                return;
            };
            let incoming = incoming(&transfer);
            if !incoming.files.is_empty() {
                let _ = pasted.unbounded_send(FileEvent::Files(incoming));
            }
        });
        let depth = Rc::new(Cell::new(0_u32));
        for kind in ["dragenter", "dragover", "dragleave", "drop"] {
            let (mounted, accepts) = (events.mounted.clone(), events.accepts.clone());
            let (depth, send) = (depth.clone(), send.clone());
            events.listen(kind, move |event| {
                let event = event.unchecked_into::<web_sys::DragEvent>();
                let Some(transfer) = event.data_transfer().filter(|transfer| {
                    mounted.get() && transfer.types().includes(&"Files".into(), 0)
                }) else {
                    return;
                };
                if kind != "dragleave" {
                    event.prevent_default();
                }
                let before = depth.get();
                match kind {
                    "dragenter" => depth.set(before + 1),
                    "dragover" => {
                        transfer.set_drop_effect(if accepts.get() { "copy" } else { "none" });
                    }
                    "dragleave" => depth.set(before.saturating_sub(1)),
                    _ => {
                        depth.set(0);
                        let incoming = incoming(&transfer);
                        if accepts.get() && !incoming.files.is_empty() {
                            let _ = send.unbounded_send(FileEvent::Files(incoming));
                        }
                    }
                }
                if (before > 0) != (depth.get() > 0) {
                    let _ = send.unbounded_send(FileEvent::Dragging(depth.get() > 0));
                }
            });
        }
        events
    }

    fn listen(&mut self, kind: &'static str, handler: impl FnMut(web_sys::Event) + 'static) {
        let callback = Closure::<dyn FnMut(web_sys::Event)>::new(handler);
        self.document
            .as_ref()
            .expect("listen runs only with a document")
            .add_event_listener_with_callback(kind, callback.as_ref().unchecked_ref())
            .expect("document events take listeners");
        self.listeners.push(Listener { kind, callback });
    }
}

impl Hero {
    /// Whether the composer takes another file now.
    pub(super) fn accepts_files(&self) -> bool {
        !self.turn.busy()
            && self
                .turn
                .session
                .as_deref()
                .and_then(|id| self.subagents.address_of(id))
                .is_none_or(|address| address.mode == SubagentMode::Continuable)
    }

    /// The composer, taking pasted and dropped files while it is drawn.
    pub(super) fn file_target(&self) -> Div {
        self.file_events.mounted.set(true);
        self.file_events.accepts.set(self.accepts_files());
        let center = self.file_events.center.clone();
        div()
            .relative()
            .w_full()
            .child(
                canvas(
                    move |bounds, _, _| center.set(bounds.center().x),
                    |_, (), _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .child(self.composer.clone())
    }

    /// Horizontal centre of the composer as last drawn.
    pub(super) fn composer_center(&self) -> Pixels {
        self.file_events.center.get()
    }

    /// Called before each draw of the page.
    pub(super) fn reset_file_target(&self) {
        self.file_events.mounted.set(false);
    }

    /// What Enter explains while a file keeps the draft from being sent.
    pub(super) fn uploads_held_text(&self, cx: &App) -> SharedString {
        let failed = self
            .turn
            .attachments
            .iter()
            .find_map(|row| match &row.state {
                Upload::Failed(reason) => Some(reason.as_deref()),
                _ => None,
            });
        match failed {
            None => cx.t(NS, "file.stillUploading").into(),
            Some(None) => cx.t(NS, "file.uploadFailed").into(),
            Some(Some(reason)) => attachment_error_text(
                reason,
                self.turn.projections.borrow().image_limits.as_ref(),
                cx,
            ),
        }
    }

    /// Files and folders dropped from Finder. Desktop behavior mirrors the
    /// oracle: images upload, while other paths become completed `@` mentions
    /// because the Host can read the same filesystem.
    pub(super) fn drop_external_paths(
        &mut self,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        end_native_drag();
        if paths.is_empty() {
            return;
        }
        if !self.accepts_files() {
            self.show_composer_toast(cx.t(NS, "attachment.dropBlocked").into(), window, cx);
            return;
        }
        self.ensure_composer_session(window, cx);

        let mut uploads = Vec::new();
        let mut mentions = Vec::new();
        for path in paths {
            let Ok(metadata) = std::fs::metadata(&path) else {
                continue;
            };
            let directory = metadata.is_dir();
            if !directory && !metadata.is_file() {
                continue;
            }
            #[cfg(not(target_arch = "wasm32"))]
            if !directory {
                let Some(file) = crate::platform::File::from_path(path.clone()) else {
                    continue;
                };
                if is_image(&file.type_()) {
                    uploads.push(file);
                    continue;
                }
            }
            #[cfg(target_arch = "wasm32")]
            if !directory {
                continue;
            }
            let mut text = path.to_string_lossy().into_owned();
            if directory && !text.ends_with('/') {
                text.push('/');
            }
            if text
                .chars()
                .any(|ch| matches!(ch, '\u{0}'..='\u{1f}' | '\u{7f}'..='\u{9f}' | '"'))
            {
                self.show_composer_toast(cx.t(NS, "attachment.pathUnsupported").into(), window, cx);
                return;
            }
            let mention = if text.chars().any(char::is_whitespace) {
                format!("@\"{text}\"")
            } else {
                format!("@{text}")
            };
            mentions.push(mention);
        }

        if !mentions.is_empty() {
            let mut draft = self.turn.draft.clone();
            for mention in mentions {
                if !draft.is_empty() && !draft.ends_with(char::is_whitespace) {
                    draft.push(' ');
                }
                draft.push_str(&mention);
                draft.push(' ');
            }
            self.turn.draft = draft;
            self.turn.draft_revision += 1;
            self.track_trigger(window, cx);
        }
        self.add_files(uploads, window, cx);
        self.sync_composer(window, cx);
        cx.notify();
    }

    pub(super) fn add_files(
        &mut self,
        files: Vec<crate::platform::File>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if files.is_empty() {
            return;
        }
        if !self.accepts_files() {
            self.show_composer_toast(cx.t(NS, "attachment.dropBlocked").into(), window, cx);
            return;
        }
        if !self.turn.limits_settled() {
            self.turn.unchecked_files.extend(files);
            self.ensure_composer_session(window, cx);
            return;
        }
        self.admit_files(files, window, cx);
    }

    /// Add files to the draft unless they break an image limit.
    pub(super) fn admit_files(
        &mut self,
        files: Vec<crate::platform::File>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if files.is_empty() {
            return;
        }
        // The Host takes other files for ordinary sessions only.
        let child = self
            .turn
            .session
            .as_deref()
            .is_some_and(|id| self.subagents.address_of(id).is_some());
        if child && files.iter().any(|file| !is_image(&file.type_())) {
            self.show_composer_toast(cx.t(NS, "image.unsupportedType").into(), window, cx);
            return;
        }
        let refusal = self
            .turn
            .projections
            .borrow()
            .image_limits
            .as_ref()
            .and_then(|limits| {
                let types: Vec<String> = files.iter().map(|file| file.type_()).collect();
                limits.refusal(
                    self.turn
                        .attachments
                        .iter()
                        .filter(|row| is_image(&row.file.type_()))
                        .map(|row| row.file.size() as u64),
                    types
                        .iter()
                        .map(String::as_str)
                        .zip(files.iter().map(|file| file.size() as u64)),
                    cx,
                )
            });
        if let Some(refusal) = refusal {
            self.show_composer_toast(refusal, window, cx);
            return;
        }
        self.turn
            .attachments
            .extend(files.into_iter().map(|file| Attachment {
                id: uuid::Uuid::new_v4(),
                file,
                state: Upload::Queued,
            }));
        self.start_uploads(window, cx);
        self.sync_composer(window, cx);
    }

    /// Oracle `DropOverlay`: the invitation over the whole page during a drag.
    pub(super) fn drop_overlay(&self, cx: &App) -> Option<AnyElement> {
        if (!self.file_events.dragging && !native_dragging()) || !self.file_events.mounted.get() {
            return None;
        }
        static DROP: LazyLock<Arc<Image>> =
            LazyLock::new(|| illustration(include_bytes!("../../assets/illustrations/drop.svg")));
        static BLOCKED: LazyLock<Arc<Image>> = LazyLock::new(|| {
            illustration(include_bytes!(
                "../../assets/illustrations/drop-blocked.svg"
            ))
        });
        let p = cx.theme().palette;
        let accepts = self.file_events.accepts.get() || (native_dragging() && self.accepts_files());
        let (image, title) = if accepts {
            (&DROP, "attachment.dropTitle")
        } else {
            (&BLOCKED, "attachment.dropBlocked")
        };
        let projections = self.turn.projections.borrow();
        let limits = projections.image_limits.as_ref().filter(|_| accepts);
        let mask = div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(p.alias_bg_mask_drop)
            .backdrop_filter(px(10.0), 1.0)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .mt(gpui::relative(-0.03))
                    .px(px(40.0))
                    .child(img((*image).clone()).w(px(115.0)).h(px(84.0)))
                    .child(
                        div()
                            .mt(px(16.0))
                            .text_size(px(20.0))
                            .line_height(px(28.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.alias_label_primary)
                            .child(cx.t(NS, title)),
                    )
                    .children(limits.map(|limits| {
                        div()
                            .mt(px(16.0))
                            .text_size(px(14.0))
                            .line_height(px(22.0))
                            .text_color(p.alias_label_tertiary)
                            .child(limits.invitation(cx))
                    })),
            );
        Some(if motion::reduced() {
            mask.into_any_element()
        } else {
            mask.with_animation(
                "drop-overlay",
                Animation::new(Duration::from_millis(160)).with_easing(|t| {
                    dsh_client_ui_core::layout::metrics::motion::cubic_bezier((0.0, 0.0, 0.58, 1.0), t)
                }),
                |mask, t| mask.opacity(t),
            )
            .into_any_element()
        })
    }
}

fn illustration(svg: &'static [u8]) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Svg, svg.to_vec()))
}
