//! Files on their way into the composer: the strip of draft attachments, pasted
//! files, and files dragged over the page.

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::{Arc, LazyLock},
    time::Duration,
};

use dsh_client_ui_core::spring::{Instant, Spring};
use dsh_client_ui_primitives::units::u129a::{FileTypeIcon, file_extension, file_size_text};
use dsh_client_ui_subagent::units::u156a::SubagentMode;
use dsh_ui_prelude::{
    ActiveTheme, IconWeight, Localize,
    components::{hairline, truncated},
    hint::{Side, hint},
    icon,
    metrics::{composer as composer_metrics, radius},
};
use futures::{StreamExt, channel::mpsc};
use gpui::{
    Animation, AnimationExt, AnyElement, App, Context, Div, FontWeight, Image, ImageFormat, Pixels,
    ScrollHandle, SharedString, WeakEntity, Window, canvas, div, img, point, prelude::*, px,
};

use super::{
    Hero,
    attachments::{Attachment, Upload, is_image, upload_progress, upload_spinner},
    image_limits::{ImageLimits, attachment_error_text},
    message_images::{self, Picture},
    picture_kinds,
    motion, photo, places,
};

const NS: &str = "conversation";
const CARD: f32 = 64.0;
/// Share of the remaining distance a paging step covers in a 60th of a second.
const GLIDE: f32 = 0.22;
/// Space above the files in the message box, and height of their row with the
/// gap below it.
const ABOVE: f32 = 2.0;
const RAIL: f32 = ABOVE + CARD - 6.0 + composer_metrics::CARD_GAP;
/// Seconds the row takes to open and to close.
const OPEN: f32 = 0.34;
#[cfg(not(target_arch = "wasm32"))]
const NATIVE_DROP_LIMIT: Duration = Duration::from_secs(10);

// --- Strip -----------------------------------------------------------------

#[derive(Default)]
struct Strip {
    handle: ScrollHandle,
    /// Attachments last drawn, `None` before the first draw.
    count: Option<usize>,
    /// Offset a paging arrow is moving to, and when it last moved.
    target: Option<f32>,
    moved: Option<Instant>,
    /// How far the row is open, in hundredths.
    open: Option<Spring>,
}

impl Strip {
    /// How far the row is open in this frame, 0 to 1.
    fn opened(&mut self, files: bool) -> f32 {
        let spring = self.open.get_or_insert_with(|| {
            Spring::from_duration(if files { 100.0 } else { 0.0 }, OPEN, 0.0)
        });
        spring.set_target(if files { 100.0 } else { 0.0 });
        if motion::reduced() {
            spring.snap(spring.target());
        }
        spring.tick();
        (spring.value() / 100.0).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Default)]
pub(super) struct AttachmentStrip(Rc<RefCell<Strip>>);

impl AttachmentStrip {
    fn page(&self, direction: f32, reduced: bool) {
        let mut strip = self.0.borrow_mut();
        let handle = &strip.handle;
        let page = (f32::from(handle.bounds().size.width) - CARD).max(200.0);
        let target = (f32::from(handle.offset().x) + direction * page)
            .clamp(-f32::from(handle.max_offset().width), 0.0);
        if reduced {
            scroll_to(handle, target);
        } else {
            strip.target = Some(target);
        }
    }
}

#[cfg(test)]
impl AttachmentStrip {
    pub(super) fn fixture_handle(&self) -> ScrollHandle {
        self.0.borrow().handle.clone()
    }

    pub(super) fn fixture_page_target(&self) -> Option<f32> {
        self.0.borrow().target
    }

    pub(super) fn fixture_start_page(&self) {
        self.page(-1.0, false);
    }
}

/// Whether content lies beyond the left and the right edge.
fn edges(handle: &ScrollHandle) -> (bool, bool) {
    let x = f32::from(handle.offset().x);
    (x < -1.0, x > 1.0 - f32::from(handle.max_offset().width))
}

/// Oracle `ComposerAttachments`: the draft's files in one row that scrolls
/// sideways, `None` without any.
pub(super) fn rail(
    state: &AttachmentStrip,
    rows: &[Attachment],
    limits: Option<&ImageLimits>,
    locked: bool,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> Option<AnyElement> {
    let (handle, grew, open) = {
        let mut strip = state.0.borrow_mut();
        let open = strip.opened(!rows.is_empty());
        if rows.is_empty() {
            *strip = Strip { open: strip.open.take(), ..Strip::default() };
        }
        let grew = strip.count.is_some_and(|count| rows.len() > count);
        strip.count = (!rows.is_empty()).then_some(rows.len());
        (strip.handle.clone(), grew, open)
    };
    // The next frame after a step of the way.
    let next = || {
        canvas(|_, window, _| window.request_frame_here(), |_, (), _, _| {})
            .absolute()
            .size_0()
    };
    if rows.is_empty() {
        return (open > 0.0).then(|| div().flex_none().h(px(RAIL * open)).child(next()).into_any_element());
    }
    let drawn = edges(&handle);
    let (wheel_state, glide_state) = (state.clone(), state.clone());
    Some(
        div()
            .relative()
            .min_w_0()
            .flex_none()
            .h(px(RAIL * open))
            .when(open < 1.0, |rail| rail.overflow_hidden().child(next()))
            .child(
                div()
                    .id("draft-attachments")
                    // Out of the flow: the width of all files together must
                    // not count when the card is measured.
                    .absolute()
                    .top(px(ABOVE))
                    .left(px(10.0))
                    .right(px(10.0))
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
                        let mut strip = wheel_state.0.borrow_mut();
                        scroll_to(&strip.handle, f32::from(strip.handle.offset().x + step));
                        strip.target = None;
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
                        let mut strip = glide_state.0.borrow_mut();
                        if grew {
                            scroll_to(&strip.handle, f32::MIN);
                        }
                        glide(&mut strip);
                        let gliding = strip.target.is_some();
                        if grew || gliding || edges(&strip.handle) != drawn {
                            window.request_frame_here();
                        }
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .size_0(),
            )
            .when(drawn.0, |rail| {
                rail.child(arrow("left", state, 1.0, cx).left(px(14.0)))
            })
            .when(drawn.1, |rail| {
                rail.child(arrow("right", state, -1.0, cx).right(px(14.0)))
            })
            .into_any_element(),
    )
}

fn scroll_to(handle: &ScrollHandle, x: f32) {
    let x = x.clamp(-f32::from(handle.max_offset().width), 0.0);
    handle.set_offset(point(px(x), px(0.0)));
}

/// Move one frame toward the paging target.
fn glide(strip: &mut Strip) {
    let Some(target) = strip.target else {
        return;
    };
    // The viewport or file list may have changed since the arrow was pressed.
    let target = target.clamp(-f32::from(strip.handle.max_offset().width), 0.0);
    strip.target = Some(target);
    let x = f32::from(strip.handle.offset().x);
    if (target - x).abs() < 1.0 {
        scroll_to(&strip.handle, target);
        strip.target = None;
        strip.moved = None;
    } else {
        let now = gpui::frame_now();
        let since = strip.moved.replace(now).map_or(1.0 / 60.0, |last| now.saturating_duration_since(last).as_secs_f32());
        let share = 1.0 - (1.0 - GLIDE).powf(since.min(0.1) * 60.0);
        scroll_to(&strip.handle, x + (target - x) * share);
    }
}

fn arrow(
    side: &'static str,
    state: &AttachmentStrip,
    direction: f32,
    cx: &App,
) -> gpui::Stateful<Div> {
    let theme = cx.theme();
    let p = theme.palette;
    let state = state.clone();
    div()
        .id(side)
        .debug_selector(move || format!("draft-attachment-{side}"))
        .absolute()
        .top(px(ABOVE + (CARD - 24.0) / 2.0))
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
            state.page(direction, motion::reduced());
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
        .id("draft-attachment-remove")
        .absolute()
        .top(px(inset))
        .right(px(inset))
        .flex()
        .items_center()
        .justify_center()
        .size(px(18.0))
        .hit_slop(px(dsh_ui_prelude::touch::pick(0.0, 11.0)), px(dsh_ui_prelude::touch::pick(0.0, 11.0)))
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

/// The place of the draft attachment `id`.
pub(super) fn place(id: uuid::Uuid) -> SharedString {
    format!("draft:{id}").into()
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
            photo::tile(&place(row.id), loaded.square(), radius::XL)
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
        tile.when(loaded.is_some(), |tile| {
            tile.on_click(move |_, window, cx| {
                let _ = hero.update(cx, |hero, cx| {
                    hero.open_draft(id, window, cx)
                });
            })
        })
    };
    div()
        .id(group.clone())
        .group(group.clone())
        .on_hover_local(motion::track_local_area(group.clone()))
        .relative()
        .flex_none()
        .size(px(CARD))
        .child(places::note(place(row.id), radius::XL))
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
        .on_hover_local(motion::track_local_area(group.clone()))
        .relative()
        .child(places::note(place(row.id), radius::LG))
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
                        // The remove button always shows for a finger.
                        .map(|name| {
                            if dsh_ui_prelude::touch::is() {
                                return name.pr(px(18.0));
                            }
                            name.group_hover(group.clone(), |name| name.pr(px(18.0)))
                        })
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

use crate::platform::{DocumentFileEvents, FileEvent};

/// The page's paste and drag state, with document listeners owned by the platform.
pub(super) struct FileEvents {
    _document: DocumentFileEvents,
    /// Whether the composer is on the page and takes files.
    mounted: Rc<Cell<bool>>,
    accepts: Rc<Cell<bool>>,
    dragging: bool,
    center: Rc<Cell<Pixels>>,
}

impl FileEvents {
    /// Files pasted into or dropped on the page. Only the window's own chat
    /// listens; it passes them on to a side chat that has the focus.
    pub(super) fn install(listen: bool, window: &Window, cx: &mut Context<Hero>) -> Self {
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
                    #[cfg(target_arch = "wasm32")]
                    FileEvent::Files(incoming) if hero.sketching() => hero.sketch_files(incoming.files, window, cx),
                    FileEvent::Files(incoming) if incoming.directory => hero.show_composer_toast(
                        cx.t(NS, "attachment.directoryDesktopOnly").into(),
                        window,
                        cx,
                    ),
                    FileEvent::Files(incoming) => {
                        let add = |chat: &mut Hero, window: &mut Window, cx: &mut Context<Hero>| {
                            chat.add_files(incoming.files, window, cx);
                            if let Some(address) = incoming.address {
                                chat.add_from_page(address, window, cx);
                            }
                        };
                        match hero.focused_side_chat(window, cx) {
                            Some(chat) => chat.update(cx, |chat, cx| add(chat, window, cx)),
                            None => add(hero, window, cx),
                        }
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();

        let document = DocumentFileEvents::install(listen, send);
        let mounted = document.mounted.clone();
        let accepts = document.accepts.clone();
        Self {
            _document: document,
            mounted,
            accepts,
            dragging: false,
            center: Rc::default(),
        }
    }
}

impl Hero {
    /// Whether the composer takes another file now.
    pub(super) fn accepts_files(&self) -> bool {
        !self.startup_composer_waiting()
            && self.startup_submit.is_none()
            && !self.turn.busy()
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
        if self.chat_import.dialog.is_some() || paths.is_empty() || !self.file_events.mounted.get() {
            return;
        }
        if !self.accepts_files() {
            self.show_composer_toast(cx.t(NS, "attachment.dropBlocked").into(), window, cx);
            return;
        }
        self.ensure_composer_session(window, cx);

        #[cfg(not(target_arch = "wasm32"))]
        let mut local = Vec::new();
        for path in paths {
            // A picture dragged out of a web page comes as its address.
            if let Some(address) = path.to_str().filter(|path| {
                ["http://", "https://", "data:"].iter().any(|scheme| path.starts_with(scheme))
            }) {
                self.add_from_page(address.to_owned(), window, cx);
                continue;
            }
            #[cfg(not(target_arch = "wasm32"))]
            local.push(path);
        }

        #[cfg(not(target_arch = "wasm32"))]
        if !local.is_empty() {
            let scan = cx.background_executor().spawn(async move { classify_drop(local) });
            self.read_native_drop(scan, window, cx);
        }
        self.sync_composer(window, cx);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn read_native_drop(
        &mut self,
        scan: impl std::future::Future<Output = Result<ClassifiedDrop, ()>> + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use futures::future::{Either, select};
        let draft = self.draft_address();
        let hold = NativeReadHold::new(&draft.reading);
        cx.spawn_in(window, async move |hero, cx| {
            let result = {
                let limit = Box::pin(cx.background_executor().timer(NATIVE_DROP_LIMIT));
                let read = Box::pin(async {
                    match scan.await {
                        Ok((mentions, files)) if files.iter().any(|file| picture_kinds::foreign(&file.type_())) => {
                            Ok((mentions, picture_kinds::for_model(files, cx).await))
                        }
                        other => other,
                    }
                });
                match select(read, limit).await {
                    Either::Left((result, _)) => Some(result),
                    Either::Right(_) => None,
                }
            };
            // A blocked filesystem call may still finish. Its result cannot reach this draft.
            drop(hold);
            let _ = hero.update_in(cx, |hero, window, cx| {
                match result {
                    Some(Ok((mentions, files))) => hero.deliver_native_drop(&draft, mentions, files, window, cx),
                    other if hero.owns_draft(&draft) => {
                        let key = if other.is_none() { "attachment.dropBlocked" } else { "attachment.pathUnsupported" };
                        hero.show_composer_toast(cx.t(NS, key).into(), window, cx);
                    }
                    _ => {}
                }
                hero.sync_composer(window, cx);
                cx.notify();
            });
        }).detach();
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn deliver_native_drop(
        &mut self,
        draft: &DraftAddress,
        mentions: Vec<String>,
        files: Vec<crate::platform::File>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !mentions.is_empty() {
            if self.owns_draft(draft) {
                let before = self.turn.draft.clone();
                append_mentions(&mut self.turn.draft, mentions);
                super::quotes::reanchor(&mut self.turn.quotes, &before, &self.turn.draft);
                self.turn.draft_revision += 1;
                self.track_trigger(window, cx);
            } else {
                let text = {
                    let saved = self.drafts.entry(draft.session.clone()).or_default();
                    let before = saved.text.clone();
                    append_mentions(&mut saved.text, mentions);
                    super::quotes::reanchor(&mut saved.quotes, &before, &saved.text);
                    saved.text.clone()
                };
                self.persist_draft((!draft.session.is_empty()).then_some(draft.session.as_str()), &text);
            }
        }
        if !files.is_empty() {
            self.deliver_files(draft, files, window, cx);
        }
    }

    /// Read the picture a web page shows at `address`, and add it to the draft.
    pub(super) fn add_from_page(
        &mut self,
        address: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.accepts_files() {
            self.show_composer_toast(cx.t(NS, "attachment.dropBlocked").into(), window, cx);
            return;
        }
        let draft = self.draft_address();
        cx.spawn_in(window, async move |hero, cx| {
            let files = match message_images::from_page(&address).await {
                Some(file) => picture_kinds::for_model(vec![file], cx).await,
                None => Vec::new(),
            };
            let _ = hero.update_in(cx, |hero, window, cx| match files.is_empty() {
                false => hero.deliver_files(&draft, files, window, cx),
                true => {
                    let text = cx.t(NS, "native.imageViewer.addFailed").into();
                    hero.show_composer_toast(text, window, cx);
                }
            });
        })
        .detach();
    }

    /// Whether the draft took them, or will once the image limits are known.
    pub(super) fn add_files(
        &mut self,
        files: Vec<crate::platform::File>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if files.is_empty() {
            return true;
        }
        if !self.accepts_files() {
            self.show_composer_toast(cx.t(NS, "attachment.dropBlocked").into(), window, cx);
            return false;
        }
        if cfg!(target_arch = "wasm32")
            || files.iter().any(|file| picture_kinds::foreign(&file.type_()))
        {
            self.read_files(files, window, cx);
            return true;
        }
        self.take_files(files, window, cx)
    }

    /// Turn the pictures among `files` into ones models take, then add them all
    /// to the draft they were meant for.
    fn read_files(
        &mut self,
        files: Vec<crate::platform::File>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let draft = self.draft_address();
        draft.reading.set(draft.reading.get() + 1);
        self.sync_composer(window, cx);
        cx.spawn_in(window, async move |hero, cx| {
            let files = picture_kinds::for_model(files, cx).await;
            let _ = hero.update_in(cx, |hero, window, cx| {
                draft.reading.set(draft.reading.get() - 1);
                hero.deliver_files(&draft, files, window, cx);
                hero.sync_composer(window, cx);
            });
        })
        .detach();
    }

    fn draft_address(&self) -> DraftAddress {
        DraftAddress {
            reading: self.turn.reading.clone(),
            session: self.draft_session().unwrap_or_default().to_owned(),
        }
    }

    fn owns_draft(&self, draft: &DraftAddress) -> bool {
        Rc::ptr_eq(&draft.reading, &self.turn.reading)
            || self.draft_session().unwrap_or_default() == draft.session
    }

    /// Add files that had to be read first to the draft they were meant for.
    /// It waits in `drafts` while another conversation is open.
    fn deliver_files(
        &mut self,
        draft: &DraftAddress,
        files: Vec<crate::platform::File>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if files.is_empty() {
            return;
        }
        if self.owns_draft(draft) {
            self.take_files(files, window, cx);
        } else {
            self.drafts.entry(draft.session.clone()).or_default().unchecked_files.push(files);
        }
    }

    /// Add files that need no further reading to the draft.
    fn take_files(
        &mut self,
        files: Vec<crate::platform::File>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.turn.limits_settled() {
            self.turn.unchecked_files.push(files);
            self.ensure_composer_session(window, cx);
            return true;
        }
        self.admit_files(files, window, cx)
    }

    pub(super) fn admit_waiting_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let batches = std::mem::take(&mut self.turn.unchecked_files);
        let mut refused = false;
        for files in batches {
            refused |= !self.admit_files(files, window, cx);
        }
        if refused {
            self.sync_composer(window, cx);
        }
    }

    /// Add files to the draft unless they break an image limit.
    pub(super) fn admit_files(
        &mut self,
        files: Vec<crate::platform::File>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if files.is_empty() {
            return true;
        }
        if self.refuses(&files, &[], window, cx) {
            return false;
        }
        let before = self.instruction(cx);
        self.turn
            .attachments
            .extend(files.into_iter().map(Attachment::queued));
        self.renew_instruction(&before, window, cx);
        self.start_uploads(window, cx);
        self.sync_composer(window, cx);
        true
    }

    /// Whether an image limit keeps `files` out of the draft, which then says
    /// why. The attachments `except` are about to leave.
    pub(super) fn refuses(
        &mut self,
        files: &[crate::platform::File],
        except: &[uuid::Uuid],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // The Host takes other files for ordinary sessions only.
        let child = self
            .turn
            .session
            .as_deref()
            .is_some_and(|id| self.subagents.address_of(id).is_some());
        if child && files.iter().any(|file| !is_image(&file.type_())) {
            self.show_composer_toast(cx.t(NS, "image.unsupportedType").into(), window, cx);
            return true;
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
                        .filter(|row| !except.contains(&row.id) && is_image(&row.file.type_()))
                        .map(|row| row.file.size() as u64),
                    types
                        .iter()
                        .map(String::as_str)
                        .zip(files.iter().map(|file| file.size() as u64)),
                    cx,
                )
            });
        let refused = refusal.is_some();
        if let Some(refusal) = refusal {
            self.show_composer_toast(refusal, window, cx);
        }
        refused
    }

    /// Oracle `DropOverlay`: the invitation over the whole page during a drag.
    pub(super) fn drop_overlay(&self, cx: &Context<Self>) -> Option<AnyElement> {
        // The import dialog owns file drops, including rejected replacements.
        if self.chat_import.dialog.is_some() {
            return None;
        }
        // An open sketch board takes dropped pictures itself.
        if self.sketching() {
            return None;
        }
        let native = cx.is_dragging::<gpui::ExternalPaths>();
        if (!self.file_events.dragging && !native) || !self.file_events.mounted.get() {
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
        let accepts = self.file_events.accepts.get() || (native && self.accepts_files());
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
            // It covers what would take the drop itself, such as the sidebar.
            .occlude()
            .on_drop::<gpui::ExternalPaths>(cx.listener(|hero, paths: &gpui::ExternalPaths, window, cx| {
                hero.drop_external_paths(paths.paths().to_vec(), window, cx);
            }))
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

#[cfg(not(target_arch = "wasm32"))]
type ClassifiedDrop = (Vec<String>, Vec<crate::platform::File>);

#[cfg(not(target_arch = "wasm32"))]
fn classify_drop(paths: Vec<PathBuf>) -> Result<ClassifiedDrop, ()> {
    let mut uploads = Vec::new();
    let mut mentions = Vec::new();
    for (path, file) in paths.into_iter().filter_map(crate::platform::inspect_drop) {
        let directory = file.is_none();
        if let Some(file) = file
            && (is_image(&file.type_()) || picture_kinds::foreign(&file.type_()))
        {
            uploads.push(file);
            continue;
        }
        let mut text = path.to_string_lossy().into_owned();
        if directory && !text.ends_with('/') {
            text.push('/');
        }
        if text.chars().any(|ch| matches!(ch, '\u{0}'..='\u{1f}' | '\u{7f}'..='\u{9f}' | '"')) {
            return Err(());
        }
        mentions.push(if text.chars().any(char::is_whitespace) {
            format!("@\"{text}\"")
        } else {
            format!("@{text}")
        });
    }
    Ok((mentions, uploads))
}

#[cfg(not(target_arch = "wasm32"))]
fn append_mentions(draft: &mut String, mentions: Vec<String>) {
    for mention in mentions {
        if !draft.is_empty() && !draft.ends_with(char::is_whitespace) {
            draft.push(' ');
        }
        draft.push_str(&mention);
        draft.push(' ');
    }
}

/// The draft a file was dropped or pasted into.
struct DraftAddress {
    /// The open conversation's count of files being read. It stays the same when
    /// a new conversation gets its first message.
    reading: Rc<std::cell::Cell<usize>>,
    /// The conversation's id, empty for one that has not started.
    session: String,
}

#[cfg(not(target_arch = "wasm32"))]
struct NativeReadHold(Rc<Cell<usize>>);

#[cfg(not(target_arch = "wasm32"))]
impl NativeReadHold {
    fn new(reading: &Rc<Cell<usize>>) -> Self {
        reading.set(reading.get() + 1);
        Self(reading.clone())
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for NativeReadHold {
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use dsh_client_ui_subagent::units::u156a::{SubagentAddress, SubagentMode};
    use gpui::TestAppContext;
    use serde_json::json;

    #[test]
    fn paging_settles_if_the_remaining_attachments_now_fit() {
        let mut strip = Strip { target: Some(-240.0), ..Strip::default() };
        assert_eq!(strip.handle.max_offset().width, px(0.0));
        glide(&mut strip);
        assert_eq!(strip.handle.offset().x, px(0.0));
        assert!(strip.target.is_none(), "request no more frames for an unreachable offset");
    }

    #[gpui::test]
    fn a_populated_attachment_strip_leaves_an_empty_composer_closed(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (main, cx) = cx.add_window_view(Hero::new);
        let side = cx.update(|window, cx| cx.new(|cx| Hero::new(window, cx)));
        let file = crate::platform::file_from_bytes("note.txt", "text/plain", vec![1]).unwrap();
        let rows = [Attachment::queued(file)];
        cx.update(|_, cx| {
            let main_strip = &main.read(cx).attachment_strip;
            let side_strip = &side.read(cx).attachment_strip;
            assert!(rail(main_strip, &rows, None, false, &main.downgrade(), cx).is_some());
            let empty = rail(side_strip, &[], None, false, &side.downgrade(), cx);
            assert!(empty.is_none(), "the empty view has no strip gap");
            assert_eq!(main_strip.0.borrow().count, Some(1));
        });
    }

    #[gpui::test]
    fn a_native_drop_is_read_later_and_updates_its_own_draft(cx: &mut TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let fixture = tempfile::tempdir().unwrap();
        let path = fixture.path().join("a note.txt");
        std::fs::write(&path, "a local test note").unwrap();
        let (chat, cx) = cx.add_window_view(Hero::new);
        chat.update_in(cx, |chat, window, cx| {
            chat.turn.session = Some("first".into());
            chat.receive_session(json!({"type": "snapshot", "cursor": 1, "hasMore": false,
                "records": [{"type": "event", "event": {"type": "turn/start", "seq": 1,
                    "time": 1, "data": {"turn": 1}, "surfaceOp": "append"}}], "projections": {}}), window, cx);
            assert_eq!(chat.draft_session(), Some("first"));
            chat.turn.draft = "check".into();
            chat.file_events.mounted.set(true);
            chat.drop_external_paths(vec![path.clone()], window, cx);
            assert_eq!(chat.turn.draft, "check", "the drop handler should return before classifying the file");
            assert_eq!(chat.turn.reading.get(), 1, "the pending drop holds the draft");
            chat.open_session(None, window, cx);
            assert!(chat.turn.session.is_none());
        });
        cx.run_until_parked();
        chat.update_in(cx, |chat, _, _| {
            assert!(chat.turn.draft.is_empty(), "the new chat did not receive the old drop");
            assert_eq!(chat.drafts["first"].text, format!("check @\"{}\" ", path.display()));
        });
    }

    fn attachment_test_chat(cx: &mut TestAppContext) -> (gpui::Entity<Hero>, &mut gpui::VisualTestContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        cx.add_window_view(Hero::new)
    }

    #[gpui::test]
    fn a_stalled_native_drop_stops_blocking_the_original_draft(cx: &mut TestAppContext) {
        let (chat, cx) = attachment_test_chat(cx);
        chat.update_in(cx, |chat, window, cx| {
            chat.turn.draft = "keep typing".into();
            chat.read_native_drop(std::future::pending(), window, cx);
            assert_eq!(chat.turn.reading.get(), 1);
        });
        cx.run_until_parked();
        cx.executor().advance_clock(NATIVE_DROP_LIMIT);
        cx.run_until_parked();
        chat.update_in(cx, |chat, _, _| {
            assert_eq!(chat.turn.reading.get(), 0);
            assert_eq!(chat.turn.draft, "keep typing");
            assert!(chat.turn.attachments.is_empty());
        });
    }

    fn show_started(chat: &mut Hero, id: &str, window: &mut Window, cx: &mut Context<Hero>) {
        chat.open_session(Some(id), window, cx);
        let started = json!({"type": "event", "seq": 1, "time": 1, "event": {"type": "turn/start",
            "seq": 1, "time": 1, "data": {"turn": 1}, "surfaceOp": "append"}});
        let snapshot = json!({"type": "snapshot", "cursor": 1, "hasMore": false,
            "records": [started], "projections": {}});
        chat.receive_session(snapshot, window, cx);
        assert_eq!(chat.draft_session(), Some(id));
    }

    fn check_limits(chat: &mut Hero, count: usize, window: &mut Window, cx: &mut Context<Hero>) {
        let limits = json!({"maxImageBytes": 5, "maxImagesPerMessage": count, "maxMessageImageBytes": 20,
            "maxImageDimension": 512, "mediaTypes": ["image/png"]});
        chat.turn.projections.borrow_mut().image_limits = Some(serde_json::from_value(limits).unwrap());
        chat.admit_waiting_files(window, cx);
    }

    fn image(name: &str, bytes: usize) -> crate::platform::File {
        crate::platform::file_from_bytes(name, "image/png", vec![1; bytes]).unwrap()
    }

    #[gpui::test]
    fn a_file_reaches_the_draft_it_was_dropped_into(cx: &mut TestAppContext) {
        let (chat, cx) = attachment_test_chat(cx);
        chat.update_in(cx, |chat, window, cx| {
            show_started(chat, "a", window, cx);
            chat.turn.draft = "Please check this".into();
            super::super::quotes::insert(&mut chat.turn.quotes, 0, "Example".into());
            let draft = chat.draft_address();
            show_started(chat, "b", window, cx);
            chat.deliver_files(&draft, vec![image("large.png", 6)], window, cx);
            chat.deliver_files(&draft, vec![image("small.png", 1)], window, cx);
            assert!(chat.turn.attachments.is_empty() && chat.turn.unchecked_files.is_empty());
            assert_eq!(chat.drafts["a"].unchecked_files.iter().flatten().count(), 2);

            show_started(chat, "a", window, cx);
            assert_eq!(chat.turn.draft, "Please check this");
            assert_eq!(chat.turn.quotes.len(), 1);
            assert!(chat.turn.attachments.is_empty(), "unchecked files must not start an upload");
            assert!(chat.turn.uploads_pending(), "do not send until both files were checked");
            let toasts = chat.toast_seq;
            check_limits(chat, 2, window, cx);
            assert_eq!(chat.toast_seq, toasts + 1, "the large image is refused visibly");
            assert_eq!(chat.turn.attachments.len(), 1);
            assert_eq!(chat.turn.attachments[0].file.name(), "small.png");
        });
    }

    #[gpui::test]
    fn a_restored_drop_respects_the_count_of_existing_images(cx: &mut TestAppContext) {
        let (chat, cx) = attachment_test_chat(cx);
        chat.update_in(cx, |chat, window, cx| {
            show_started(chat, "a", window, cx);
            let mut kept = Attachment::queued(image("already.png", 1));
            kept.state = Upload::Ready("already-uploaded".into());
            let kept_id = kept.id;
            chat.turn.attachments.push(kept);
            let draft = chat.draft_address();
            show_started(chat, "b", window, cx);
            chat.deliver_files(&draft, vec![image("extra.png", 1)], window, cx);
            show_started(chat, "a", window, cx);
            let toasts = chat.toast_seq;
            check_limits(chat, 1, window, cx);
            assert_eq!(chat.toast_seq, toasts + 1, "the extra image is refused visibly");
            assert_eq!(chat.turn.attachments.len(), 1);
            assert_eq!(chat.turn.attachments[0].id, kept_id);
            assert!(!chat.turn.uploads_pending());
        });
    }

    #[gpui::test]
    fn a_restored_drop_refuses_a_non_image_in_a_child_chat(cx: &mut TestAppContext) {
        let (chat, cx) = attachment_test_chat(cx);
        chat.update_in(cx, |chat, window, cx| {
            let child = SubagentAddress {
                parent_session_id: "b".into(),
                child_session_id: "a".into(),
                mode: SubagentMode::Continuable,
            };
            chat.subagents.know(&child);
            show_started(chat, "a", window, cx);
            let draft = chat.draft_address();
            show_started(chat, "b", window, cx);
            let file = crate::platform::file_from_bytes("note.txt", "text/plain", vec![1]).unwrap();
            chat.deliver_files(&draft, vec![file], window, cx);
            show_started(chat, "a", window, cx);
            assert!(chat.subagents.address_of("a").is_some(), "the child has its own limits");
            let toasts = chat.toast_seq;
            check_limits(chat, 2, window, cx);
            assert_eq!(chat.toast_seq, toasts + 1, "non-images are refused visibly in a child");
            assert!(chat.turn.attachments.is_empty());
        });
    }

    #[gpui::test]
    fn an_image_waiting_for_limits_keeps_waiting_after_a_switch(cx: &mut TestAppContext) {
        let (chat, cx) = attachment_test_chat(cx);
        chat.update_in(cx, |chat, window, cx| {
            show_started(chat, "a", window, cx);
            chat.take_files(vec![image("large.png", 6)], window, cx);
            assert_eq!(chat.turn.unchecked_files.len(), 1);
            let reading = chat.draft_address().reading;
            reading.set(1);
            show_started(chat, "b", window, cx);
            show_started(chat, "a", window, cx);
            assert_eq!(chat.turn.unchecked_files.len(), 1, "waiting must not become uploading");
            assert!(Rc::ptr_eq(&chat.turn.reading, &reading), "the still-running read belongs to A");
            let toasts = chat.toast_seq;
            check_limits(chat, 2, window, cx);
            assert_eq!(chat.toast_seq, toasts + 1);
            assert!(chat.turn.attachments.is_empty());
            assert!(chat.turn.uploads_pending());
            reading.set(0);
            assert!(!chat.turn.uploads_pending());
        });
    }
}
