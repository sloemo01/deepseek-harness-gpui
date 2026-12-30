//! Image files in the sidebar's file preview: fit to the pane, zoom controls
//! at its bottom edge, pinch zoom around the pointer, and panning. PDF files
//! share the zoom.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use dsh_client_ui_core::layout::metrics::motion::cubic_bezier;
use dsh_client_ui_primitives::units::u131b::{StateDotAppearance, StateDotState, state_dot};
use dsh_ui_prelude::components::hairline;
use dsh_ui_prelude::{ActiveTheme, Localize, hint::Side, hint::hint, icon, metrics::radius};
use gpui::{
    Animation, AnimationExt, AnyElement, App, Context, CursorStyle, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, RenderImage, ScrollHandle, SharedString, Window, div, point,
    prelude::*, px,
};

use super::object_menu::{self, ImageObject, Object};
use super::file_read::Kept;
use super::{Hero, file_pdf, menu, motion, photo, press};
use crate::transport;

/// `DOCUMENT_ZOOM`.
const ZOOM_MIN: f32 = 0.25;
const ZOOM_MAX: f32 = 4.0;
const ZOOM_STEP: f32 = 0.25;
const PRESETS: [f32; 5] = [0.25, 0.5, 1.0, 1.5, 2.0];
/// `.frame` padding.
pub(super) const INSET: f32 = 12.0;
/// Band above the bottom edge in which the pointer shows the controls.
const REVEAL: f32 = 72.0;
const HIDE_DELAY: Duration = Duration::from_millis(420);
/// The same after a tap, which has no pointer that stays.
const FINGER_HIDE_DELAY: Duration = Duration::from_millis(3000);
const ZOOM_MENU: &str = "file-zoom";

/// Media type of a file the image viewer shows.
pub(super) fn media_type(path: &str) -> Option<&'static str> {
    super::picture_kinds::of_name(path)
}

pub(super) enum Content {
    Loading,
    Failed,
    Ready {
        blob: crate::platform::Blob,
        natural: (f32, f32),
    },
    /// The pages of a PDF.
    Pages(Vec<file_pdf::Page>),
    /// A PDF that does not open.
    Unreadable(file_pdf::Failure),
}

/// Where to scroll once the pane is measured.
#[derive(Clone, Copy)]
pub(super) enum Anchor {
    Offset(Point<Pixels>),
    Place(file_pdf::Place),
}

/// One open image or PDF file.
pub(super) struct ImageFile {
    pub(super) path: String,
    pub(super) content: Content,
    pub(super) pdf_revision: Option<Rc<()>>,
    /// Chosen scale; `None` fits the pane's width.
    pub(super) scale: Option<f32>,
    picture: Option<Arc<RenderImage>>,
    pub(super) scroll: ScrollHandle,
    pan: Rc<Cell<Option<Point<Pixels>>>>,
    controls: Controls,
    /// Families an Office file asks for that the Host does not have.
    pub(super) missing_fonts: Vec<SharedString>,
    pub(super) fonts_open: bool,
    /// Whether the list of pages that could not be drawn is open.
    pub(super) pages_open: bool,
    /// Pane width and device scale of the last layout.
    pub(super) laid: Cell<(f32, f32)>,
    pub(super) anchor: Cell<Option<Anchor>>,
    /// The scale of a pinch before it was rounded to whole percent.
    pinched: Option<f32>,
    /// Sharp parts over the pages of a PDF zoomed in far.
    pub(super) details: Vec<file_pdf::Detail>,
}

#[derive(Default)]
struct Controls {
    shown: bool,
    /// Whether the controls were ever shown; until then they don't animate.
    used: bool,
    menu: bool,
    over: bool,
    /// Drops a pending hide when the pointer comes back.
    generation: u64,
}

impl ImageFile {
    pub(super) fn new(path: String) -> Self {
        Self {
            path,
            content: Content::Loading,
            pdf_revision: None,
            scale: None,
            picture: None,
            scroll: ScrollHandle::new(),
            pan: Rc::default(),
            controls: Controls::default(),
            missing_fonts: Vec::new(),
            fonts_open: false,
            pages_open: false,
            laid: Cell::new((0.0, 1.0)),
            anchor: Cell::new(None),
            pinched: None,
            details: Vec::new(),
        }
    }

    /// The page point at the top left of the pane, as last laid out.
    fn top_left(&self) -> Option<file_pdf::Place> {
        let Content::Pages(pages) = &self.content else {
            return None;
        };
        let (width, device) = self.laid.get();
        if width <= 0.0 {
            return None;
        }
        let offset = self.scroll.offset();
        file_pdf::Layout::of(pages, self.scale, width, device).place((offset.x.into(), offset.y.into()), (0.0, 0.0))
    }

    /// What to keep when the file's tab goes behind another; `None` while
    /// there is nothing newer than what was kept before.
    pub(super) fn kept(&self) -> Option<Kept> {
        if self.anchor.get().is_some() || self.laid.get().0 <= 0.0 {
            return None;
        }
        let scale = self.scale;
        match &self.content {
            Content::Ready { .. } => Some(Kept::Picture { scale, offset: self.scroll.offset() }),
            Content::Pages(_) => Some(Kept::Pages { scale, place: self.top_left()? }),
            _ => None,
        }
    }

    pub(super) fn restore(&mut self, kept: &Kept) {
        let (scale, anchor) = match *kept {
            Kept::Picture { scale, offset } => (scale, Anchor::Offset(offset)),
            Kept::Pages { scale, place } => (scale, Anchor::Place(place)),
            _ => return,
        };
        self.scale = scale;
        self.anchor.set(Some(anchor));
    }

    /// Follow the pane's width again, at the same place of a document.
    fn fit_width(&mut self) {
        if let Some(place) = self.top_left() {
            self.anchor.set(Some(Anchor::Place(place)));
        }
        self.scale = None;
    }

    /// The scale that fits the pane's width. Each page of a document fits by
    /// itself; this is the one of the page in the middle of the pane.
    pub(super) fn fitted(&self) -> Option<f32> {
        let pane = self.scroll.bounds().size;
        let natural = match &self.content {
            Content::Ready { natural, .. } => natural.0,
            Content::Pages(pages) => {
                let layout = file_pdf::Layout::of(pages, self.scale, pane.width.into(), self.laid.get().1);
                let middle = f32::from(pane.height / 2.0 - self.scroll.offset().y);
                pages.get(layout.page_at(middle))?.size.0
            }
            _ => return None,
        };
        Some(((f32::from(pane.width) - 2.0 * INSET).max(1.0) / natural).min(1.0))
    }

    /// Scale of the image in a pane `width` pixels wide.
    pub(super) fn zoom(&self, natural: f32, width: f32) -> f32 {
        self.scale
            .unwrap_or_else(|| ((width - 2.0 * INSET).max(1.0) / natural).min(1.0))
    }
}

/// The smallest scale: a very wide page can fit below the smallest step.
fn floor(fitted: f32) -> f32 {
    fitted.min(ZOOM_MIN).max(0.1)
}

fn whole_percent(scale: f32) -> f32 {
    (scale * 100.0).round() / 100.0
}

fn stepped(zoom: f32, up: bool) -> f32 {
    let steps = zoom / ZOOM_STEP;
    let step = if up {
        steps.floor() + 1.0
    } else {
        steps.ceil() - 1.0
    };
    (step * ZOOM_STEP).clamp(ZOOM_MIN, ZOOM_MAX)
}

/// Scroll offset that keeps the image point under `at`, a position in the
/// pane, where it is while the image's side changes from `old` to `new`.
fn anchored(at: f32, offset: f32, pane: f32, old: f32, new: f32) -> f32 {
    let start = |side: f32| ((pane - side) / 2.0).max(INSET);
    let share = (at - offset - start(old)) / old;
    (at - start(new) - share * new).clamp((pane - new - 2.0 * INSET).min(0.0), 0.0)
}

/// The centred column of a file that is not shown yet, or cannot be.
pub(super) fn status(cx: &App) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .items_center()
        .justify_center()
        .gap(px(12.0))
        .p(px(24.0))
        .text_color(cx.theme().palette.alias_label_secondary)
}

pub(super) fn loading(text: SharedString, cx: &App) -> AnyElement {
    let dot = state_dot(
        StateDotState::Ongoing,
        Some(28.0),
        StateDotAppearance::Dot,
        true,
        "file-image-loading",
        cx,
    );
    status(cx)
        .text_size(px(14.0))
        .child(dot)
        .child(text)
        .into_any_element()
}

impl Hero {
    /// Load an image file, keeping an open one's zoom and place.
    pub(super) fn load_image_file(&mut self, path: String, cx: &mut Context<Self>) {
        let (Some(session), Some(media)) = (self.file_scope(), media_type(&path)) else {
            return;
        };
        self.panels.open_image(&path);
        cx.notify();
        cx.spawn(async move |hero, cx| {
            let content = async {
                let data = transport::read_file_bytes(&session, &path)
                    .await
                    .inspect_err(|error| log::warn!("{error}"))
                    .ok()?;
                let blob = crate::platform::blob_from_bytes(data.as_slice(), media)?;
                let (picture, natural) = photo::read(&blob, photo::EDGE).await?;
                Some((Content::Ready { blob, natural }, Some(picture)))
            }
            .await
            .unwrap_or((Content::Failed, None));
            let _ = hero.update(cx, |hero, cx| {
                if let Some(image) = hero.image_file(&path) {
                    let (content, picture) = content;
                    image.content = content;
                    let mut old = std::mem::replace(&mut image.picture, picture);
                    photo::release(&mut old, cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn shown_image(&self, path: &str) -> Option<&ImageFile> {
        self.panels.images.iter().find(|image| image.path == path)
    }

    pub(super) fn image_file(&mut self, path: &str) -> Option<&mut ImageFile> {
        self.panels
            .images
            .iter_mut()
            .find(|image| image.path == path)
    }

    /// Release the images whose file is no longer shown.
    pub(super) fn sweep_image_files(&mut self, cx: &mut Context<Self>) {
        for mut image in self.panels.take_hidden_images() {
            photo::release(&mut image.picture, cx);
            image.release_details(|picture| cx.drop_image(picture, None));
            if let Content::Pages(pages) = &mut image.content {
                for page in pages {
                    photo::release(&mut page.picture, cx);
                }
            }
        }
    }

    /// Zoom around `at`, a window position, or the middle of the pane.
    fn zoom_image_file(
        &mut self,
        path: &str,
        change: impl FnOnce(f32) -> f32,
        at: Option<Point<Pixels>>,
        cx: &mut Context<Self>,
    ) {
        let Some(image) = self.image_file(path) else {
            return;
        };
        let Some(fitted) = image.fitted() else {
            return;
        };
        let pane = image.scroll.bounds();
        let at = at.unwrap_or_else(|| pane.center()) - pane.origin;
        let old = image.scale.unwrap_or(fitted);
        let new = change(old).clamp(floor(fitted), ZOOM_MAX);
        let offset = image.scroll.offset();
        match &image.content {
            Content::Ready { natural, .. } => {
                let moved = |at: Pixels, offset: Pixels, pane: Pixels, side: f32| {
                    px(anchored(at.into(), offset.into(), pane.into(), side * old, side * new))
                };
                image.scroll.set_offset(point(
                    moved(at.x, offset.x, pane.size.width, natural.0),
                    moved(at.y, offset.y, pane.size.height, natural.1),
                ));
            }
            Content::Pages(pages) => {
                let (width, height) = (f32::from(pane.size.width), f32::from(pane.size.height));
                let layout = |scale| file_pdf::Layout::of(pages, scale, width, image.laid.get().1);
                let at = (f32::from(at.x), f32::from(at.y));
                let place = layout(image.scale).place((offset.x.into(), offset.y.into()), at);
                if let Some(place) = place {
                    let (x, y) = layout(Some(new)).offset(place, at, (width, height));
                    image.scroll.set_offset(point(px(x), px(y)));
                }
            }
            _ => return,
        }
        image.scale = Some(new);
        cx.notify();
    }

    /// A pinch adds up unrounded and shows in whole percent.
    fn pinch_image_file(&mut self, path: &str, delta: f32, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(image) = self.image_file(path) else {
            return;
        };
        let Some(fitted) = image.fitted() else {
            return;
        };
        let shown = image.scale.unwrap_or(fitted);
        let from = image.pinched.filter(|&scale| whole_percent(scale) == shown).unwrap_or(shown);
        let scale = (from * (1.0 + delta)).clamp(floor(fitted), ZOOM_MAX);
        image.pinched = Some(scale);
        self.zoom_image_file(path, |_| whole_percent(scale), Some(at), cx);
    }

    /// Show or, after a delay, hide the zoom controls.
    fn reveal_zoom(&mut self, path: &str, show: bool, cx: &mut Context<Self>) {
        let Some(image) = self.image_file(path) else {
            return;
        };
        let controls = &mut image.controls;
        if show {
            controls.generation += 1;
            if !controls.shown {
                (controls.shown, controls.used) = (true, true);
                cx.notify();
            }
            return;
        }
        if !controls.shown || controls.menu || controls.over {
            return;
        }
        controls.generation += 1;
        let generation = controls.generation;
        let path = path.to_owned();
        let delay = if dsh_ui_prelude::touch::is() { FINGER_HIDE_DELAY } else { HIDE_DELAY };
        let timer = cx.background_executor().timer(delay);
        cx.spawn(async move |hero, cx| {
            timer.await;
            let _ = hero.update(cx, |hero, cx| {
                if let Some(image) = hero
                    .image_file(&path)
                    .filter(|image| image.controls.generation == generation)
                {
                    image.controls.shown = false;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The image viewer's body.
    pub(super) fn image_file_body(
        &self,
        path: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ready = match self.shown_image(path).map(|image| &image.content) {
            Some(Content::Ready { natural, .. }) => Some(*natural),
            Some(Content::Failed) => {
                return status(cx)
                    .text_size(px(13.0))
                    .child(cx.t("sidebarImage", "failed"))
                    .into_any_element();
            }
            _ => None,
        };
        let Some(natural) = ready else {
            return loading(cx.t("sidebarImage", "loading"), cx);
        };
        let Some(image) = self.shown_image(path) else {
            return div().into_any_element();
        };
        let pane = image.scroll.bounds();
        if pane.size.width <= px(0.0) {
            // The pane is measured by its first layout.
            window.on_next_frame(|window, _| window.refresh());
        }
        let zoom = image.zoom(natural.0, pane.size.width.into());
        let device = window.scale_factor();
        if pane.size.width > px(0.0) {
            image.laid.set((pane.size.width.into(), device));
            if let Some(Anchor::Offset(offset)) = image.anchor.take() {
                image.scroll.set_offset(offset);
            }
        }
        let snap = |length: f32| (length * device).round().max(1.0) / device;
        let (width, height) = (snap(natural.0 * zoom), snap(natural.1 * zoom));
        let overflows = px(width + 2.0 * INSET) > pane.size.width
            || px(height + 2.0 * INSET) > pane.size.height;
        let panning = image.pan.get().is_some();
        let (pan, scroll) = (image.pan.clone(), image.scroll.clone());
        let picture = image.picture.as_ref().map(|picture| photo::photo(picture, radius::MD).absolute());
        let surface = div()
            .id("file-image")
            .relative()
            .flex_none()
            .m_auto()
            .w(px(width))
            .h(px(height))
            .when(overflows, |surface| {
                surface.cursor(if panning {
                    CursorStyle::ClosedHand
                } else {
                    CursorStyle::OpenHand
                })
            })
            .children(picture)
            .child(
                gpui::canvas(
                    |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
                    move |_, hitbox, window, _| {
                        window.on_mouse_event({
                            let pan = pan.clone();
                            move |event: &MouseDownEvent, phase, window, _| {
                                if phase == gpui::DispatchPhase::Bubble
                                    && overflows
                                    && event.button == MouseButton::Left
                                    && hitbox.is_hovered(window)
                                {
                                    pan.set(Some(event.position));
                                    window.refresh();
                                }
                            }
                        });
                        window.on_mouse_event({
                            let pan = pan.clone();
                            move |event: &MouseMoveEvent, phase, window, _| {
                                let Some(last) = pan.get() else {
                                    return;
                                };
                                if phase != gpui::DispatchPhase::Capture {
                                    return;
                                }
                                if event.pressed_button == Some(MouseButton::Left) {
                                    pan.set(Some(event.position));
                                    let limit = scroll.max_offset();
                                    let next = scroll.offset() + event.position - last;
                                    scroll.set_offset(point(
                                        next.x.clamp(-limit.width, px(0.0)),
                                        next.y.clamp(-limit.height, px(0.0)),
                                    ));
                                } else {
                                    pan.set(None);
                                }
                                window.refresh();
                            }
                        });
                        window.on_mouse_event(move |_: &MouseUpEvent, _, window, _| {
                            if pan.take().is_some() {
                                window.refresh();
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            );
        let object = match &image.content {
            Content::Ready { blob, .. } => Some(Object::Image(ImageObject {
                blob: blob.clone(),
                name: path.rsplit('/').next().unwrap_or(path).to_owned(),
                path: Some(path.to_owned()),
            })),
            _ => None,
        };
        let content = div()
            .flex()
            .flex_none()
            .min_w_full()
            .min_h_full()
            .p(px(INSET))
            .when_some(object, |content, object| {
                content.on_mouse_down(MouseButton::Right, object_menu::trigger(object))
            })
            .child(surface);
        self.zoom_frame(path, zoom, content, cx).into_any_element()
    }

    /// The scrolling pane of an open file with its zoom gesture and controls.
    pub(super) fn zoom_frame(
        &self,
        path: &str,
        zoom: f32,
        content: gpui::Div,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let frame = div().id("file-image-frame").relative().flex_1().min_h_0();
        let Some(image) = self.shown_image(path) else {
            return frame;
        };
        let controls = self.zoom_controls(path, zoom, cx);
        let key = path.to_owned();
        let (moved, left, pinched) = (key.clone(), key.clone(), key.clone());
        let finger = dsh_ui_prelude::touch::is();
        frame
            // A tap shows the controls when it ends, so that it hits none of them.
            .when(finger, |frame| {
                frame.on_mouse_up(gpui::MouseButton::Left, cx.listener(move |hero, _, _, cx| {
                    hero.reveal_zoom(&key, true, cx);
                    hero.reveal_zoom(&key, false, cx);
                }))
            })
            .when(!finger, |frame| frame.on_mouse_move(cx.listener(move |hero, event: &MouseMoveEvent, _, cx| {
                let near = hero.image_file(&moved).is_some_and(|image| {
                    event.position.y >= image.scroll.bounds().bottom() - px(REVEAL)
                });
                hero.reveal_zoom(&moved, near, cx);
            })))
            .on_hover(cx.listener(move |hero, inside, _, cx| {
                if !inside {
                    hero.reveal_zoom(&left, false, cx);
                }
            }))
            .child(
                div()
                    .id("file-image-scroll")
                    .size_full()
                    .flex()
                    .items_start()
                    .overflow_scroll()
                    .track_scroll(&image.scroll)
                    .on_pinch(cx.listener(move |hero, event: &gpui::PinchEvent, _, cx| {
                        hero.pinch_image_file(&pinched, event.delta, event.position, cx);
                        hero.reveal_zoom(&pinched, true, cx);
                        if finger {
                            hero.reveal_zoom(&pinched, false, cx);
                        }
                        cx.stop_propagation();
                    }))
                    .child(content.flex_none()),
            )
            .child(controls)
    }

    /// `ZoomControls`: smaller, the scale with its menu, larger.
    fn zoom_controls(&self, path: &str, zoom: f32, cx: &mut Context<Self>) -> AnyElement {
        let Some(image) = self.shown_image(path) else {
            return div().into_any_element();
        };
        let (shown, used) = (image.controls.shown, image.controls.used);
        let (open, fits) = (image.controls.menu, image.scale.is_none());
        if !used {
            return div().into_any_element();
        }
        let theme = cx.theme();
        let p = theme.palette;
        let dark = theme.appearance == dsh_client_ui_core::theme::Appearance::Dark;
        let shade = |alpha: f32| gpui::black().opacity(alpha);
        let shadow = |y: f32, blur: f32, alpha: f32| gpui::BoxShadow {
            color: shade(alpha),
            offset: point(px(0.0), px(y)),
            blur_radius: px(blur),
            spread_radius: px(0.0),
        };
        let hover = p.alias_interactive_bg_hover;
        let ink = p.alias_label_primary;
        let button = |id: &'static str, tip: &'static str, enabled: bool| {
            div()
                .id(id)
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(28.0))
                .hit_slop(px(dsh_ui_prelude::touch::pick(0.0, 6.0)), dsh_ui_prelude::touch::slop(28.0))
                .rounded(px(radius::SM))
                .map(|button| {
                    if enabled {
                        button.cursor_pointer().hover(move |style| style.bg(hover))
                    } else {
                        button.opacity(0.4).cursor_not_allowed()
                    }
                })
                .child(hint(id, cx.t("sidebarImage", tip), Side::Top))
        };
        let percent = |zoom: f32| -> SharedString {
            let percent = (zoom * 100.0).round().to_string();
            cx.t_with("sidebarImage", "zoomValue", &[("percent", &percent)])
        };
        let (out, into, toggled, over) = (
            path.to_owned(),
            path.to_owned(),
            path.to_owned(),
            path.to_owned(),
        );
        let choice = |id: usize, label: SharedString, selected: bool, scale: Option<f32>| {
            let path = path.to_owned();
            div()
                .id(("file-zoom-choice", id))
                .flex()
                .items_center()
                .gap(px(5.0))
                .h(px(24.0))
                .px(px(6.0))
                .rounded(px(radius::SM))
                .cursor_pointer()
                .text_size(px(11.0))
                .line_height(px(17.0))
                .hover(move |style| style.bg(hover))
                .on_click(cx.listener(move |hero, _, _, cx| {
                    match scale {
                        Some(scale) => hero.zoom_image_file(&path, |_| scale, None, cx),
                        None => {
                            if let Some(image) = hero.image_file(&path) {
                                image.fit_width();
                            }
                        }
                    }
                    if let Some(image) = hero.image_file(&path) {
                        image.controls.menu = false;
                    }
                    cx.notify();
                }))
                .child(div().flex_1().whitespace_nowrap().child(label))
                .when(selected, |row| {
                    row.child(icon("check-outline").size(12.0).color(ink))
                })
        };
        let text_family = theme.typography.text_family.clone();
        let code_family = theme.typography.code_family.clone();
        let list = open.then(|| {
            let closed = path.to_owned();
            let fit = cx.t("sidebarImage", "zoomFitWidth");
            gpui::deferred(
                super::motion::menu("image-zoom-menu", menu::card(cx)
                    .absolute()
                    .bottom(px(31.0))
                    .left_0()
                    .w(px(156.0))
                    .rounded(px(radius::MD))
                    .font_family(text_family)
                    .child(choice(0, fit, fits, None))
                    .child(
                        div()
                            .h(hairline())
                            .mx(px(6.0))
                            .my(px(1.75))
                            .bg(p.alias_border_l2),
                    )
                    .children(PRESETS.iter().enumerate().map(|(ix, &preset)| {
                        let selected = !fits && preset == zoom;
                        choice(ix + 1, percent(preset), selected, Some(preset))
                    }))
                    .on_mouse_down_out(cx.listener(move |hero, event: &MouseDownEvent, _, cx| {
                        press::dismissed(ZOOM_MENU, event.position);
                        if let Some(image) = hero.image_file(&closed) {
                            image.controls.menu = false;
                        }
                        cx.notify();
                    }))),
            )
            .with_priority(2)
        });
        let panel = div()
            .id("file-zoom")
            .when(shown, |panel| panel.occlude())
            .flex()
            .items_center()
            .gap(px(dsh_ui_prelude::touch::pick(2.0, 12.0)))
            .px(px(6.0))
            .py(px(4.0))
            .rounded(px(radius::LG))
            .border(hairline())
            .border_color(p.alias_border_l3)
            .bg(p.alias_bg_layer_1)
            .shadow(vec![
                shadow(8.0, 24.0, if dark { 0.376 } else { 0.102 }),
                shadow(2.0, 5.0, if dark { 0.208 } else { 0.035 }),
            ])
            .font_family(code_family)
            .text_size(px(12.0))
            .line_height(px(18.0))
            .text_color(ink)
            .on_hover(cx.listener(move |hero, inside, _, cx| {
                if let Some(image) = hero.image_file(&over) {
                    image.controls.over = *inside;
                }
                hero.reveal_zoom(&over, *inside, cx);
            }))
            .child(
                button("file-zoom-out", "zoomOut", zoom > ZOOM_MIN)
                    .child(div().w(px(10.5)).h(px(1.0)).bg(ink))
                    .on_click(cx.listener(move |hero, _, _, cx| {
                        hero.zoom_image_file(&out, |zoom| stepped(zoom, false), None, cx);
                    })),
            )
            .child(
                div()
                    .relative()
                    .child(
                        div()
                            .id("file-zoom-value")
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(2.0))
                            .h(px(28.0))
                            .min_w(px(58.0))
                            .px(px(6.0))
                            .rounded(px(radius::SM))
                            .cursor_pointer()
                            .hover(move |style| style.bg(hover))
                            .on_click(cx.listener(move |hero, event, _, cx| {
                                if !press::closed_by(ZOOM_MENU, event)
                                    && let Some(image) = hero.image_file(&toggled)
                                {
                                    image.controls.menu = true;
                                    cx.notify();
                                }
                            }))
                            .child(percent(zoom))
                            .child(icon("chevron-down-outline").size(12.0).color(ink)),
                    )
                    .children(list),
            )
            .child(
                button("file-zoom-in", "zoomIn", zoom < ZOOM_MAX)
                    .child(icon("plus-outline").size(14.0).color(ink))
                    .on_click(cx.listener(move |hero, _, _, cx| {
                        hero.zoom_image_file(&into, |zoom| stepped(zoom, true), None, cx);
                    })),
            );
        let (time, curve) = if shown {
            (180, (0.22, 1.0, 0.36, 1.0))
        } else {
            (160, (0.4, 0.0, 1.0, 1.0))
        };
        let place = move |row: gpui::Div, t: f32| {
            let seen = if shown { t } else { 1.0 - t };
            row.bottom(px(14.0 - 16.0 * (1.0 - seen))).opacity(seen)
        };
        let row = div().absolute().left_0().right_0().flex().justify_center();
        if !shown && motion::reduced() {
            return div().into_any_element();
        }
        // While they fade away, a finger must not hit them.
        let hidden = path.to_owned();
        let gone = (!shown && dsh_ui_prelude::touch::is()).then(|| {
            div().absolute().inset_0().hit_slop(px(8.0), px(8.0)).occlude().on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(move |hero, _, _, cx| {
                    hero.reveal_zoom(&hidden, true, cx);
                    hero.reveal_zoom(&hidden, false, cx);
                }),
            )
        });
        row.child(panel.relative().children(gone))
            .with_animation(
                ("file-zoom-motion", usize::from(shown)),
                Animation::new(Duration::from_millis(if motion::reduced() {
                    1
                } else {
                    time
                }))
                .with_easing(move |t| cubic_bezier(curve, t)),
                place,
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zooming_keeps_the_point_under_the_pointer() {
        // A 400px image in a 200px pane, scrolled by 50px, pointer at 100px.
        let offset = anchored(100.0, -50.0, 200.0, 400.0, 800.0);
        let share = |offset: f32, side: f32| (100.0 - offset - INSET) / side;
        assert!((share(offset, 800.0) - share(-50.0, 400.0)).abs() < 1e-4);
    }

    #[test]
    fn a_page_fitted_below_the_first_step_can_be_pinched_from_there() {
        assert_eq!(floor(0.18), 0.18);
        assert_eq!(floor(0.05), 0.1);
        assert_eq!(floor(0.8), ZOOM_MIN);
    }

    #[test]
    fn steps_land_on_quarters() {
        assert_eq!(stepped(0.6, true), 0.75);
        assert_eq!(stepped(0.6, false), 0.5);
        assert_eq!(stepped(0.25, false), 0.25);
        assert_eq!(stepped(4.0, true), 4.0);
    }
}
