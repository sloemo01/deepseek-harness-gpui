//! The full-size image preview's viewer: zoom and pan, the bottom toolbar,
//! and numbered annotations whose notes go to the composer with a marked copy
//! of the image.

use std::{cell::Cell, io::Cursor, rc::Rc};

use dsh_ui_prelude::{
    ActiveTheme, Localize,
    components::hairline,
    composer::{ComposerInput, Draft},
    icon,
    metrics::radius,
};
use gpui::{
    AnyElement, App, Context, Entity, Focusable, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, ScrollWheelEvent, SharedString, Window, div, prelude::*, px,
};

use super::{Hero, attachments, message_images::Loaded};

const NS: &str = "conversation";
/// Room kept clear around the image.
const MARGIN: f32 = 40.0;
/// Height the toolbar and its hint take at the bottom.
const BAR_SPACE: f32 = 104.0;
/// Width of the notes panel while marks exist.
const PANEL: f32 = 320.0;
/// Most an image is magnified, relative to its actual size.
const MAX_SCALE: f32 = 4.0;
/// Pointer travel, in pixels, past which a press is a drag rather than a click.
const DRAG_SLOP: f32 = 3.0;
/// Long edge of the marked copy sent to the composer.
const MARKED_EDGE: f64 = 2048.0;
/// Diameter of a mark on screen.
const MARK: f32 = 24.0;
/// Fill of a mark, on screen and on the marked copy.
const MARK_FILL: u32 = 0x4d6bfe;
/// Space kept above the notes panel for the preview's close button.
const PANEL_TOP: f32 = 72.0;

/// One numbered mark: where it sits on the image, as fractions of its width
/// and height, and the note saying what to change there.
pub(super) struct Mark {
    at: (f32, f32),
    note: Entity<ComposerInput>,
}

struct Drag {
    from: Point<Pixels>,
    pan: (f32, f32),
    moved: bool,
}

/// Zoom, pan and annotation state of the open preview.
#[derive(Default)]
pub(super) struct Viewer {
    /// Magnification over the fitted size; 1 fits the image to the window.
    zoom: f32,
    /// Offset of the image centre from the centre of its area.
    pan: (f32, f32),
    drag: Option<Drag>,
    annotating: bool,
    marks: Vec<Mark>,
    /// The composer draft the image came from, if it is one.
    pub(super) draft: Option<uuid::Uuid>,
    adding: bool,
}

/// Where the image is drawn this frame.
#[derive(Clone, Copy)]
pub(super) struct Frame {
    /// Scale that fits the whole image in its area.
    pub(super) fit: f32,
    /// Scale it is drawn at.
    pub(super) scale: f32,
    pub(super) left: f32,
    pub(super) top: f32,
    pub(super) width: f32,
    pub(super) height: f32,
    area_center: (f32, f32),
}

impl Frame {
    fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.left && x <= self.left + self.width && y >= self.top && y <= self.top + self.height
    }
}

impl Viewer {
    pub(super) fn new(draft: Option<uuid::Uuid>) -> Self {
        Self {
            zoom: 1.0,
            draft,
            ..Self::default()
        }
    }

    fn panel(&self) -> bool {
        self.annotating || !self.marks.is_empty()
    }

    /// Lay the image out in a `viewport` with its `natural` size.
    pub(super) fn frame(&self, viewport: (f32, f32), natural: (f32, f32), device: f32) -> Frame {
        let right = if self.panel() { PANEL + MARGIN } else { 0.0 };
        let area = (
            (viewport.0 - 2.0 * MARGIN - right).max(1.0),
            (viewport.1 - MARGIN - BAR_SPACE).max(1.0),
        );
        let fit = (area.0 / natural.0).min(area.1 / natural.1).clamp(0.0, 1.0);
        let scale = fit * self.zoom.max(1.0);
        // Whole device pixels keep the pieces' edges meeting without seams.
        let snap = |length: f32| (length * device).round().max(1.0) / device;
        let (width, height) = (snap(natural.0 * scale), snap(natural.1 * scale));
        let area_center = (MARGIN + area.0 / 2.0, MARGIN + area.1 / 2.0);
        Frame {
            fit,
            scale,
            left: snap(area_center.0 + self.pan.0 - width / 2.0),
            top: snap(area_center.1 + self.pan.1 - height / 2.0),
            width,
            height,
            area_center,
        }
    }

    fn max_zoom(frame: &Frame) -> f32 {
        (MAX_SCALE.max(frame.fit) / frame.fit.max(f32::EPSILON)).max(1.0)
    }

    /// Zoom to `zoom`, keeping the image point under `at` in place.
    fn zoom_to(&mut self, zoom: f32, at: (f32, f32), frame: &Frame) {
        let zoom = zoom.clamp(1.0, Self::max_zoom(frame));
        if zoom <= 1.0 {
            self.zoom = 1.0;
            self.pan = (0.0, 0.0);
            return;
        }
        let center = (frame.left + frame.width / 2.0, frame.top + frame.height / 2.0);
        let ratio = zoom * frame.fit / frame.scale;
        let new_center = (
            at.0 - (at.0 - center.0) * ratio,
            at.1 - (at.1 - center.1) * ratio,
        );
        self.zoom = zoom;
        self.pan = (
            new_center.0 - frame.area_center.0,
            new_center.1 - frame.area_center.1,
        );
    }
}

fn point(position: Point<Pixels>) -> (f32, f32) {
    (f32::from(position.x), f32::from(position.y))
}

impl Hero {
    fn viewer_frame(&self, window: &Window) -> Option<(Frame, (f32, f32))> {
        let open = self.lightbox.as_ref()?;
        let viewport = window.viewport_size();
        let natural = open.loaded.natural;
        Some((
            open.viewer.frame(
                (f32::from(viewport.width), f32::from(viewport.height)),
                natural,
                window.scale_factor(),
            ),
            natural,
        ))
    }

    fn viewer_zoom(&mut self, zoom: impl FnOnce(&Frame, f32) -> f32, at: Option<(f32, f32)>, window: &Window, cx: &mut Context<Self>) {
        let Some((frame, _)) = self.viewer_frame(window) else {
            return;
        };
        let Some(open) = self.lightbox.as_mut() else {
            return;
        };
        let at = at.unwrap_or((
            frame.left + frame.width / 2.0,
            frame.top + frame.height / 2.0,
        ));
        let target = zoom(&frame, open.viewer.zoom);
        open.viewer.zoom_to(target, at, &frame);
        cx.notify();
    }

    fn viewer_scroll(&mut self, event: &ScrollWheelEvent, window: &mut Window, cx: &mut Context<Self>) {
        let delta = f32::from(event.delta.pixel_delta(px(16.0)).y);
        let at = point(event.position);
        self.viewer_zoom(|_, zoom| zoom * 1.0025_f32.powf(delta), Some(at), window, cx);
    }

    fn viewer_press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some((frame, _)) = self.viewer_frame(window) else {
            return;
        };
        let (x, y) = point(event.position);
        if event.click_count == 2 && frame.contains(x, y) {
            let actual = 1.0 / frame.fit.max(f32::EPSILON);
            let fitted = self.lightbox.as_ref().is_some_and(|open| open.viewer.zoom <= 1.0);
            self.viewer_zoom(|_, _| if fitted { actual } else { 1.0 }, Some((x, y)), window, cx);
            return;
        }
        if let Some(open) = self.lightbox.as_mut() {
            open.viewer.drag = Some(Drag {
                from: event.position,
                pan: open.viewer.pan,
                moved: false,
            });
        }
    }

    fn viewer_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.lightbox.as_mut() else {
            return;
        };
        let zoomed = open.viewer.zoom > 1.0;
        let Some(drag) = open.viewer.drag.as_mut() else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            open.viewer.drag = None;
            return;
        }
        let (dx, dy) = (
            f32::from(event.position.x - drag.from.x),
            f32::from(event.position.y - drag.from.y),
        );
        drag.moved |= dx.hypot(dy) > DRAG_SLOP;
        if drag.moved && zoomed {
            open.viewer.pan = (drag.pan.0 + dx, drag.pan.1 + dy);
            cx.notify();
        }
    }

    fn viewer_release(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some((frame, _)) = self.viewer_frame(window) else {
            return;
        };
        let Some(open) = self.lightbox.as_mut() else {
            return;
        };
        let Some(drag) = open.viewer.drag.take() else {
            return;
        };
        if drag.moved || event.click_count > 1 {
            return;
        }
        let (x, y) = point(event.position);
        if open.viewer.annotating && frame.contains(x, y) {
            let at = ((x - frame.left) / frame.width, (y - frame.top) / frame.height);
            let placeholder = cx.t(NS, "native.imageViewer.notePlaceholder");
            let note = cx.new(|cx| ComposerInput::new(Draft::new(""), placeholder, cx));
            let focus = note.read(cx).focus_handle(cx);
            open.viewer.marks.push(Mark { at, note });
            window.focus(&focus);
            cx.notify();
        } else if !frame.contains(x, y) && !open.viewer.panel() {
            self.close_lightbox(window, cx);
        }
    }

    /// Whether another image of the gallery can be shown: there is one, and
    /// no marks would be lost.
    pub(super) fn viewer_can_step(&self) -> bool {
        self.lightbox
            .as_ref()
            .is_some_and(|open| open.gallery.len() > 1 && open.viewer.marks.is_empty())
    }

    /// Round buttons at the sides that step through the gallery.
    pub(super) fn viewer_steps(&self, frame: &Frame, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(open) = self.lightbox.as_ref() else {
            return Vec::new();
        };
        if !self.viewer_can_step() {
            return Vec::new();
        }
        let index = open
            .gallery
            .iter()
            .position(|image| Rc::ptr_eq(image, &open.loaded))
            .unwrap_or(0);
        let p = cx.theme().palette;
        let center_y = frame.area_center.1;
        let right_edge = 2.0 * frame.area_center.0;
        [
            ("image-viewer-previous", "chevron-left-outline", -1_isize, index > 0, MARGIN / 2.0),
            (
                "image-viewer-next",
                "chevron-right-outline",
                1,
                index + 1 < open.gallery.len(),
                right_edge - MARGIN / 2.0 - 36.0,
            ),
        ]
        .into_iter()
        .filter(|(_, _, _, available, _)| *available)
        .map(|(id, glyph, step, _, left)| {
            div()
                .id(id)
                .occlude()
                .absolute()
                .left(px(left))
                .top(px(center_y - 18.0))
                .size(px(36.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .border(hairline())
                .border_color(p.alias_border_l2_darkmode_thin)
                .bg(p.specific_input_major)
                .cursor_pointer()
                .hover(|style| style.bg(p.alias_button_tool_bar_hover))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |hero, _, _, cx| hero.step_gallery(step, cx)))
                .child(icon(glyph).size(18.0).color(p.alias_label_primary))
                .into_any_element()
        })
        .collect()
    }

    /// Whether a mark's note has the keyboard.
    pub(super) fn viewer_note_focused(&self, window: &Window, cx: &App) -> bool {
        self.lightbox.as_ref().is_some_and(|open| {
            open.viewer
                .marks
                .iter()
                .any(|mark| mark.note.read(cx).focus_handle(cx).is_focused(window))
        })
    }

    fn remove_mark(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(open) = self.lightbox.as_mut() {
            if index < open.viewer.marks.len() {
                open.viewer.marks.remove(index);
            }
        }
        cx.notify();
    }

    fn toggle_annotating(&mut self, cx: &mut Context<Self>) {
        if let Some(open) = self.lightbox.as_mut() {
            open.viewer.annotating = !open.viewer.annotating;
        }
        cx.notify();
    }

    fn download_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.lightbox.as_ref() else {
            return;
        };
        let blob = &open.loaded.blob;
        let media_type = blob.type_();
        let extension = media_type
            .strip_prefix("image/")
            .map(|subtype| subtype.trim_end_matches("+xml"))
            .filter(|subtype| !subtype.is_empty())
            .unwrap_or("png");
        if let Err(error) = crate::platform::save_blob(&format!("image.{extension}"), blob) {
            log::warn!("image download: {error}");
            self.show_composer_toast(cx.t(NS, "native.imageViewer.downloadFailed").into(), window, cx);
        }
    }

    /// Put a copy of the image with its marks drawn on, and the notes, in the
    /// composer; without marks, put the image itself there unless it already is.
    fn add_preview_to_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.lightbox.as_mut().filter(|open| !open.viewer.adding) else {
            return;
        };
        let marks: Vec<((f32, f32), String)> = open
            .viewer
            .marks
            .iter()
            .map(|mark| (mark.at, mark.note.read(cx).draft().text().trim().to_owned()))
            .collect();
        let loaded = open.loaded.clone();
        let from_draft = open.viewer.draft.is_some();
        if marks.is_empty() && from_draft {
            self.close_lightbox(window, cx);
            return;
        }
        open.viewer.adding = true;
        cx.notify();
        let intro = cx.t(NS, "native.imageViewer.editIntro");
        cx.spawn_in(window, async move |hero, cx| {
            let file = if marks.is_empty() {
                original_file(&loaded)
            } else {
                let at: Vec<(f32, f32)> = marks.iter().map(|(at, _)| *at).collect();
                match marked_png(&loaded, &at).await {
                    Some(bytes) => crate::platform::file_from_bytes("annotated-image.png", "image/png", bytes),
                    None => None,
                }
            };
            let _ = hero.update_in(cx, |hero, window, cx| {
                if let Some(open) = hero.lightbox.as_mut() {
                    open.viewer.adding = false;
                }
                let Some(file) = file else {
                    hero.show_composer_toast(
                        cx.t(NS, "native.imageViewer.addFailed").into(),
                        window,
                        cx,
                    );
                    cx.notify();
                    return;
                };
                hero.add_files(vec![file], window, cx);
                if !marks.is_empty() {
                    let mut text = intro.to_string();
                    for (index, (_, note)) in marks.iter().enumerate() {
                        text.push_str(&format!("\n{}. {note}", index + 1));
                    }
                    let editor = hero.composer.read(cx).editor();
                    editor.update(cx, |input, cx| {
                        if !input.draft().text().is_empty() {
                            text.insert(0, '\n');
                        }
                        input.insert_text(&text, cx);
                    });
                }
                hero.close_lightbox(window, cx);
            });
        })
        .detach();
    }

    /// The input layer over the whole preview, under the image: zoom, pan,
    /// double-click and annotation clicks.
    pub(super) fn viewer_stage(&self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        div()
            .id("image-viewer-stage")
            .absolute()
            .inset_0()
            .on_scroll_wheel(cx.listener(Self::viewer_scroll))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::viewer_press))
            .on_mouse_move(cx.listener(Self::viewer_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::viewer_release))
    }

    /// The numbered marks over the image as drawn in `frame`.
    pub(super) fn viewer_marks(&self, frame: &Frame) -> Vec<AnyElement> {
        let Some(open) = self.lightbox.as_ref() else {
            return Vec::new();
        };
        open.viewer
            .marks
            .iter()
            .enumerate()
            .map(|(index, mark)| {
                div()
                    .absolute()
                    .left(px(frame.left + mark.at.0 * frame.width - MARK / 2.0))
                    .top(px(frame.top + mark.at.1 * frame.height - MARK / 2.0))
                    .size(px(MARK))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_2()
                    .border_color(gpui::white())
                    .bg(gpui::rgb(MARK_FILL))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui::white())
                    .child(SharedString::from((index + 1).to_string()))
                    .into_any_element()
            })
            .collect()
    }

    /// The bottom toolbar and the hint above it.
    pub(super) fn viewer_bar(&self, frame: &Frame, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.lightbox.as_ref()?;
        let theme = cx.theme();
        let p = theme.palette;
        let shadow = theme.elevation_prominent(p.alias_border_l4);
        let viewer = &open.viewer;
        let fitted = viewer.zoom <= 1.0;
        let actual = (frame.scale - 1.0).abs() < 0.01;
        let can_add = !viewer.adding && (!viewer.marks.is_empty() || viewer.draft.is_none());
        let button = |id: &'static str, label: SharedString, active: bool, enabled: bool| {
            div()
                .id(id)
                .h(px(28.0))
                .px(px(10.0))
                .flex()
                .items_center()
                .rounded(px(radius::MD))
                .text_sm()
                .text_color(if enabled { p.alias_label_primary } else { p.alias_label_tertiary })
                .when(active, |button| button.bg(p.alias_button_tool_bar_hover))
                .when(enabled, |button| {
                    button
                        .cursor_pointer()
                        .hover(|style| style.bg(p.alias_button_tool_bar_hover))
                })
                .child(label)
        };
        let divider = || div().w(hairline()).h(px(16.0)).mx(px(4.0)).bg(p.alias_border_l2_darkmode_thin);
        let hint = if viewer.annotating {
            cx.t(NS, "native.imageViewer.annotateHint")
        } else {
            cx.t(NS, "native.imageViewer.hint")
        };
        let percent = SharedString::from(format!("{}%", (frame.scale * 100.0).round()));
        let max_zoom = Viewer::max_zoom(frame);
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(24.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .text_xs()
                        .text_color(p.alias_label_secondary)
                        .child(SharedString::from(hint)),
                )
                .child(
                    div()
                        .id("image-viewer-bar")
                        .occlude()
                        .flex()
                        .items_center()
                        .gap(px(2.0))
                        .p(px(4.0))
                        .rounded(px(radius::LG))
                        .border(hairline())
                        .border_color(p.alias_border_l2_darkmode_thin)
                        .bg(p.specific_input_major)
                        .shadow(shadow)
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            button("image-viewer-zoom-out", "−".into(), false, !fitted).on_click(
                                cx.listener(|hero, _, window, cx| {
                                    hero.viewer_zoom(|_, zoom| zoom / 1.25, None, window, cx)
                                }),
                            ),
                        )
                        .child(
                            div()
                                .min_w(px(48.0))
                                .flex()
                                .justify_center()
                                .text_sm()
                                .text_color(p.alias_label_secondary)
                                .child(percent),
                        )
                        .child(
                            button("image-viewer-zoom-in", "+".into(), false, viewer.zoom < max_zoom)
                                .on_click(cx.listener(|hero, _, window, cx| {
                                    hero.viewer_zoom(|_, zoom| zoom * 1.25, None, window, cx)
                                })),
                        )
                        .child(divider())
                        .child(
                            button("image-viewer-fit", cx.t(NS, "native.imageViewer.fit").into(), fitted, true)
                                .on_click(cx.listener(|hero, _, window, cx| {
                                    hero.viewer_zoom(|_, _| 1.0, None, window, cx)
                                })),
                        )
                        .child(
                            button("image-viewer-actual", cx.t(NS, "native.imageViewer.actual").into(), actual, true)
                                .on_click(cx.listener(|hero, _, window, cx| {
                                    hero.viewer_zoom(|frame, _| 1.0 / frame.fit.max(f32::EPSILON), None, window, cx)
                                })),
                        )
                        .child(divider())
                        .child(
                            button(
                                "image-viewer-annotate",
                                cx.t(
                                    NS,
                                    if viewer.annotating {
                                        "native.imageViewer.annotateDone"
                                    } else {
                                        "native.imageViewer.annotate"
                                    },
                                )
                                .into(),
                                viewer.annotating,
                                true,
                            )
                            .on_click(cx.listener(|hero, _, _, cx| hero.toggle_annotating(cx))),
                        )
                        .child(
                            button("image-viewer-download", cx.t(NS, "native.imageViewer.download").into(), false, true)
                                .on_click(cx.listener(|hero, _, window, cx| hero.download_preview(window, cx))),
                        )
                        .child(divider())
                        .child(
                            button("image-viewer-add", cx.t(NS, "native.imageViewer.addToComposer").into(), false, can_add)
                                .when(can_add, |button| {
                                    button.text_color(p.alias_brand_text).on_click(cx.listener(
                                        |hero, _, window, cx| hero.add_preview_to_composer(window, cx),
                                    ))
                                }),
                        ),
                )
                .into_any_element(),
        )
    }

    /// The notes panel at the right while marks exist or annotating is on.
    pub(super) fn viewer_panel(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.lightbox.as_ref()?;
        if !open.viewer.panel() {
            return None;
        }
        let theme = cx.theme();
        let p = theme.palette;
        let shadow = theme.elevation_prominent(p.alias_border_l4);
        let height = f32::from(window.viewport_size().height) - PANEL_TOP - BAR_SPACE;
        let rows = open.viewer.marks.iter().enumerate().map(|(index, mark)| {
            div()
                .flex()
                .items_start()
                .gap(px(8.0))
                .child(
                    div()
                        .flex_none()
                        .mt(px(2.0))
                        .size(px(20.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(gpui::rgb(MARK_FILL))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui::white())
                        .child(SharedString::from((index + 1).to_string())),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .px(px(8.0))
                        .py(px(4.0))
                        .rounded(px(radius::MD))
                        .border(hairline())
                        .border_color(p.alias_border_l2_darkmode_thin)
                        .text_sm()
                        .text_color(p.alias_label_primary)
                        .child(mark.note.clone()),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("image-viewer-remove-{index}")))
                        .flex_none()
                        .mt(px(2.0))
                        .size(px(20.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .cursor_pointer()
                        .hover(|style| style.bg(p.alias_button_tool_bar_hover))
                        .on_click(cx.listener(move |hero, _, _, cx| hero.remove_mark(index, cx)))
                        .child(icon("close-outline").size(14.0).color(p.alias_label_secondary)),
                )
        });
        Some(
            div()
                .id("image-viewer-panel")
                .occlude()
                .absolute()
                .top(px(PANEL_TOP))
                .right(px(MARGIN))
                .w(px(PANEL))
                .max_h(px(height.max(120.0)))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .p(px(16.0))
                .rounded(px(radius::LG))
                .border(hairline())
                .border_color(p.alias_border_l2_darkmode_thin)
                .bg(p.specific_input_major)
                .shadow(shadow)
                .overflow_y_scroll()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.alias_label_primary)
                        .child(SharedString::from(cx.t(NS, "native.imageViewer.annotations"))),
                )
                .when(open.viewer.marks.is_empty(), |panel| {
                    panel.child(
                        div()
                            .text_sm()
                            .text_color(p.alias_label_secondary)
                            .child(SharedString::from(cx.t(NS, "native.imageViewer.annotateHint"))),
                    )
                })
                .children(rows)
                .into_any_element(),
        )
    }
}

/// The image the preview shows, as a file for the composer.
fn original_file(loaded: &Loaded) -> Option<crate::platform::File> {
    let media_type = loaded.blob.type_();
    let extension = media_type.strip_prefix("image/").unwrap_or("png");
    crate::platform::blob_file(&loaded.blob, &format!("image.{extension}"))
}

/// A PNG of the image with each mark drawn on as a numbered disc.
async fn marked_png(loaded: &Loaded, marks: &[(f32, f32)]) -> Option<Vec<u8>> {
    let target = Rc::new(Cell::new((0_u32, 0_u32)));
    let size = target.clone();
    let (images, _) = attachments::decode(&loaded.blob, move |width, height| {
        let scale = (MARKED_EDGE / width.max(height)).min(1.0);
        let (w, h) = ((width * scale).round().max(1.0), (height * scale).round().max(1.0));
        size.set((w as u32, h as u32));
        vec![((0.0, 0.0, width, height), (w, h))]
    })
    .await?;
    let (width, height) = target.get();
    let mut pixels = images.first()?.as_bytes(0)?.to_vec();
    // Render images hold BGRA.
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    let mut canvas = image::RgbaImage::from_raw(width, height, pixels)?;
    let radius = (f64::from(width.max(height)) * 0.022).max(14.0);
    for (index, (x, y)) in marks.iter().enumerate() {
        let center = (f64::from(*x) * f64::from(width), f64::from(*y) * f64::from(height));
        draw_mark(&mut canvas, center, radius, index + 1);
    }
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(canvas)
        .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
        .ok()?;
    Some(out)
}

/// Rows of a 3×5 bitmap for each digit, top row first, high bit at the left.
const DIGITS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b001, 0b001, 0b001],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

/// A white-ringed blue disc at `center` with `number` in white.
fn draw_mark(canvas: &mut image::RgbaImage, center: (f64, f64), radius: f64, number: usize) {
    const FILL: [u8; 4] = [(MARK_FILL >> 16) as u8, (MARK_FILL >> 8) as u8, MARK_FILL as u8, 0xff];
    const WHITE: [u8; 4] = [0xff, 0xff, 0xff, 0xff];
    let ring = (radius * 0.14).max(2.0);
    let (width, height) = (f64::from(canvas.width()), f64::from(canvas.height()));
    let outer = radius + ring;
    let (x0, x1) = ((center.0 - outer).floor().max(0.0), (center.0 + outer).ceil().min(width - 1.0));
    let (y0, y1) = ((center.1 - outer).floor().max(0.0), (center.1 + outer).ceil().min(height - 1.0));
    let mut y = y0;
    while y <= y1 {
        let mut x = x0;
        while x <= x1 {
            let distance = (x + 0.5 - center.0).hypot(y + 0.5 - center.1);
            let color = if distance <= radius {
                Some(FILL)
            } else if distance <= outer {
                Some(WHITE)
            } else {
                None
            };
            if let Some(color) = color {
                canvas.put_pixel(x as u32, y as u32, image::Rgba(color));
            }
            x += 1.0;
        }
        y += 1.0;
    }
    let digits: Vec<usize> = number
        .to_string()
        .bytes()
        .map(|digit| usize::from(digit - b'0'))
        .collect();
    let unit = (radius * 1.1 / 5.0).max(1.0);
    let text_width = unit * (digits.len() as f64 * 4.0 - 1.0);
    let left = center.0 - text_width / 2.0;
    let top = center.1 - unit * 2.5;
    for (slot, digit) in digits.iter().enumerate() {
        for (row, bits) in DIGITS[*digit].iter().enumerate() {
            for column in 0..3 {
                if bits & (0b100 >> column) == 0 {
                    continue;
                }
                let cell_x = left + (slot as f64 * 4.0 + column as f64) * unit;
                let cell_y = top + row as f64 * unit;
                let mut y = cell_y.floor();
                while y < (cell_y + unit).ceil() {
                    let mut x = cell_x.floor();
                    while x < (cell_x + unit).ceil() {
                        if x >= 0.0 && y >= 0.0 && x < width && y < height {
                            canvas.put_pixel(x as u32, y as u32, image::Rgba(WHITE));
                        }
                        x += 1.0;
                    }
                    y += 1.0;
                }
            }
        }
    }
}
