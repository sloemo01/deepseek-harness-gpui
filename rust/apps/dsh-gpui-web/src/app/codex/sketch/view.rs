//! How the board's window looks (sketch-studio.jsx, sketch-controls.jsx,
//! sketch-files.jsx, sketch-layer-panel.jsx, sketch-picture-panel.jsx).
use super::super::t;
use super::studio::{KEYS, Panel, Replay, SELECT, SHAPES, SPEEDS, Slide, Studio, TOOLS, Tool};
use crate::app::shell::overlay_top_inset;
use dsh_experimental_codex_sketch::{LayerAction, RATIOS, RunState, Shape, bounds};
use dsh_ui_prelude::{ActiveTheme, Palette, components::hairline, hint::{Side, hint}, icon};
use gpui::{
    AnyElement, ClickEvent, Context, CursorStyle, Div, Entity, IntoElement, KeyDownEvent, MouseButton, ObjectFit,
    Pixels, Rgba, SharedString, Stateful, Window, div, img, prelude::*, px, rgb, rgba,
};
use std::{cell::Cell, rc::Rc};

const PALETTE: [&str; 7] = ["#18181b", "#929398", "#ff3936", "#ff9500", "#ffcc00", "#34c759", "#0088ff"];
/// What is selected is marked in this blue on the white canvas.
const MARK: u32 = 0x0088ff;
/// Narrower windows drop the heading and some labels.
const NARROW: f32 = 760.;

type Act = fn(&mut Studio, &mut Window, &mut Context<Studio>);

fn color(value: &str) -> Rgba {
    u32::from_str_radix(value.trim_start_matches('#'), 16).map_or(rgb(0), rgb)
}
/// Measures an element into `cell`; a change draws the window again.
fn measure(cell: &Rc<Cell<gpui::Bounds<Pixels>>>, owner: &Entity<Studio>) -> impl IntoElement {
    let (cell, owner) = (cell.clone(), owner.downgrade());
    gpui::canvas(
        move |bounds, _, cx| {
            if cell.replace(bounds) != bounds {
                cx.defer(move |cx| {
                    let _ = owner.update(cx, |_, cx| cx.notify());
                });
            }
        },
        |_, (), _, _| {},
    )
    .absolute()
    .inset_0()
}
fn clock(time: f64) -> String {
    let seconds = (time / 1000.) as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

impl Studio {
    /// A plain button; `None` for an action that cannot be taken now.
    fn button(
        &self,
        id: impl Into<SharedString>,
        enabled: bool,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let hover = cx.theme().palette.alias_interactive_bg_hover;
        self.bare(id, enabled, cx, act).when(enabled, |button| button.hover(|style| style.bg(hover)))
    }
    /// A button without a look of its own under the pointer.
    fn bare(
        &self,
        id: impl Into<SharedString>,
        enabled: bool,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let id = id.into();
        let name = id.clone();
        div()
            .id(id)
            .debug_selector(move || name.to_string())
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .min_h(px(32.))
            .px(px(8.))
            .rounded(px(8.))
            .whitespace_nowrap()
            .when(!enabled, |button| button.opacity(0.35))
            .when(enabled, |button| {
                button.cursor_pointer().on_click(cx.listener(act))
            })
    }
    fn round(&self, id: &'static str, glyph: &'static str, label: &'static str, enabled: bool, cx: &mut Context<Self>, act: Act) -> Stateful<Div> {
        self.button(id, enabled, cx, move |this, _, window, cx| act(this, window, cx))
            .relative()
            .size(px(36.))
            .px(px(0.))
            .rounded_full()
            .child(icon(glyph).size(19.))
            .child(hint(id, t(cx, label), Side::Bottom))
    }
    /// A panel or a list over the rest. Inside the stage it adds its height limit;
    /// at a button it is drawn after everything with `gpui::deferred`.
    fn floating(&self, id: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let p = theme.palette;
        div()
            .id(id)
            .absolute()
            .occlude()
            .flex()
            .flex_col()
            .p(px(12.))
            .overflow_y_scroll()
            .rounded(px(14.))
            .bg(p.alias_bg_layer_1)
            .shadow(theme.elevation_prominent(p.alias_border_l2))
            .on_mouse_down_out(cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| this.dismiss(event.position, window, cx)))
    }
    fn field(&self, input: impl IntoElement, p: Palette) -> Div {
        div()
            .w_full()
            .min_w_0()
            .px(px(10.))
            .py(px(7.))
            .border(hairline())
            .border_color(p.alias_border_l3)
            .rounded(px(8.))
            .child(input)
    }
    /// A small button that opens a list of choices above or below it.
    fn chooser(
        &self,
        id: &'static str,
        panel: Panel,
        label: String,
        tip: &'static str,
        above: bool,
        rows: Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = cx.theme().palette;
        let open = self.panel == Some(panel);
        let trigger = self
            .button(id, self.free() && self.replay.is_none(), cx, move |this, event, window, cx| {
                this.toggle(panel, event.down_position(), window, cx)
            })
            .relative()
            .border(hairline())
            .border_color(p.alias_border_l2)
            .child(label)
            .child(icon("chevron-down-outline").size(12.))
            .when(!open, |button| button.child(hint(id, t(cx, tip), Side::Top)));
        div().relative().child(trigger).when(open, |seat| {
            let list = self.floating("sketch-choices", cx).p(px(4.)).left_0().children(rows);
            seat.child(gpui::deferred(crate::app::motion::menu(
                format!("sketch-{id}"),
                if above { list.bottom(px(38.)) } else { list.top(px(38.)) },
            )))
        })
    }
    fn choice(
        &self,
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        chosen: bool,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        self.button(id, true, cx, move |this, _, window, cx| act(this, window, cx))
            .min_w(px(96.))
            .justify_start()
            .child(div().w(px(14.)).when(chosen, |seat| seat.child(icon("sketch-check").size(14.))))
            .child(label.into())
            .into_any_element()
    }

    fn top(&self, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let (free, replay) = (self.free(), self.replay.is_some());
        let edits = free && !replay;
        let ratios = RATIOS
            .iter()
            .map(|(name, width, height)| {
                let chosen = (self.doc.width, self.doc.height) == (*width, *height);
                self.choice(*name, *name, chosen, cx, move |this, _, cx| this.resize(name, cx))
            })
            .collect();
        let ratio = RATIOS
            .iter()
            .find(|(_, width, height)| (self.doc.width, self.doc.height) == (*width, *height))
            .map_or_else(|| format!("{}×{}", self.doc.width, self.doc.height), |(name, ..)| (*name).to_owned());
        let files = self.panel == Some(Panel::Files);
        let layers = self.panel == Some(Panel::Layers);
        let edged = |button: Stateful<Div>| button.border(hairline()).border_color(p.alias_border_l2);
        let full = self.doc.has_content() && free;
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .gap(px(if narrow { 4. } else { 8. }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(edged(self.round("sketch-close", "sketch-close", "sketchFileClose", !self.busy, cx, Self::close)))
                    .when(!narrow, |row| {
                        row.child(div().text_size(px(16.)).font_weight(gpui::FontWeight::MEDIUM).child(t(cx, "sketchTitle"))).child(
                            div()
                                .px(px(5.))
                                .py(px(1.))
                                .border(hairline())
                                .border_color(p.alias_border_l2)
                                .rounded(px(6.))
                                .text_size(px(10.))
                                .text_color(p.alias_label_secondary)
                                .child("Beta"),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(if narrow { 2. } else { 8. }))
                    .child(
                        edged(self.button("sketch-files", edits, cx, |this, event, window, cx| {
                            this.toggle(Panel::Files, event.down_position(), window, cx)
                        }))
                        .when(files, |button| button.bg(p.alias_interactive_bg_hover))
                        .child(t(cx, "sketchFiles")),
                    )
                    .child(
                        edged(self.button("sketch-replay", edits && self.doc.has_content(), cx, |this, _, window, cx| {
                            this.open_replay(window, cx)
                        }))
                        .child(icon("sketch-play").size(16.))
                        .when(!narrow, |button| button.child(t(cx, "sketchReplay"))),
                    )
                    .child(
                        div()
                            .flex()
                            .border(hairline())
                            .border_color(p.alias_border_l2)
                            .rounded_full()
                            .child(self.round("sketch-undo", "sketch-undo", "sketchUndo", edits && self.view.undo, cx, |this, _, cx| {
                                this.undo(cx)
                            }))
                            .child(self.round("sketch-redo", "sketch-redo", "sketchRedo", edits && self.view.redo, cx, |this, _, cx| {
                                this.redo(cx)
                            })),
                    )
                    .child(self.chooser("sketch-ratio", Panel::Ratio, ratio, "sketchRatioHint", false, ratios, cx))
                    .child(
                        edged(self.button("sketch-layers", !replay, cx, |this, event, window, cx| {
                            this.toggle(Panel::Layers, event.down_position(), window, cx)
                        }))
                        .when(layers, |button| button.bg(p.alias_interactive_bg_hover))
                        .child(icon("sketch-layers").size(17.))
                        .when(!narrow, |button| button.child(t(cx, "sketchLayers")))
                        .child(div().text_color(p.alias_label_secondary).child(self.doc.layers.len().to_string())),
                    )
                    .child(
                        self.bare("sketch-attach", full && !replay, cx, |this, _, window, cx| this.attach(window, cx))
                            .min_h(px(36.))
                            .px(px(16.))
                            .rounded_full()
                            .bg(p.alias_state_business_primary)
                            .text_color(gpui::white())
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .when(full && !replay, |button| button.hover(|style| style.opacity(0.9)))
                            .child(t(cx, "sketchAttachShort")),
                    ),
            )
            .into_any_element()
    }

    fn notes(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = cx.theme().palette;
        let mut notes = Vec::new();
        let line = || div().flex().flex_none().items_center().justify_center().gap(px(8.)).text_size(px(12.));
        if self.view.run != RunState::Idle {
            let hero = self.hero.clone();
            notes.push(super::run_status(&self.board, self.view.run, false, hero, cx).into_any_element());
        }
        if self.view.recovered {
            notes.push(
                line()
                    .text_color(p.alias_label_secondary)
                    .child(t(cx, "sketchRecovered"))
                    .child(
                        self.button("sketch-recovered", true, cx, |this, _, _, _| this.board.dismiss_recovered())
                            .child(icon("sketch-close").size(13.)),
                    )
                    .into_any_element(),
            );
        }
        if let Some(problem) = &self.problem {
            notes.push(line().text_color(p.alias_state_error_primary).child(problem.clone()).into_any_element());
        }
        notes
    }

    fn stage(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let stage = self.stage.get();
        let canvas = self.canvas();
        let left = canvas.origin.x - stage.origin.x;
        let top = canvas.origin.y - stage.origin.y;
        let scale = canvas.size.width / px(self.doc.width as f32);
        let over = self.pointer.is_some_and(|at| canvas.contains(&at) && stage.contains(&at));
        let moves = self.space || self.tool == SELECT || self.tool.shape == Some(Shape::Text) || !self.free();
        let ring = self.pointer.filter(|_| over && !moves && self.replay.is_none()).map(|at| {
            let size = px((self.width as f32 * scale).max(3.));
            let around = |inset: Pixels, color: Rgba| {
                let size = size + inset * 2.;
                div()
                    .absolute()
                    .left(at.x - stage.origin.x - size / 2.)
                    .top(at.y - stage.origin.y - size / 2.)
                    .size(size)
                    .rounded_full()
                    .border_1()
                    .border_color(color)
            };
            [around(px(1.), rgba(0xffffffcc)), around(px(0.), rgba(0x333333cc))]
        });
        let cursor = match (self.space, self.tool.shape) {
            (true, _) => CursorStyle::OpenHand,
            (_, None) => CursorStyle::Arrow,
            (_, Some(Shape::Text)) => CursorStyle::IBeam,
            _ => CursorStyle::Crosshair,
        };
        let marks = self.selected().filter(|_| self.replay.is_none()).zip(self.grip()).map(|(stroke, grip)| {
            let (x, y, width, height) = bounds(&stroke.points);
            let at = |x: f64, y: f64| (left + canvas.size.width * x as f32, top + canvas.size.height * y as f32);
            let ((x, y), (grip_x, grip_y)) = (at(x, y), at(grip.x, grip.y));
            let outline = div()
                .absolute()
                .left(x - px(3.))
                .top(y - px(3.))
                .w(canvas.size.width * width as f32 + px(6.))
                .h(canvas.size.height * height as f32 + px(6.))
                .border_1()
                .border_dashed()
                .border_color(rgb(MARK));
            let handle = div()
                .absolute()
                .left(grip_x - px(5.))
                .top(grip_y - px(5.))
                .size(px(10.))
                .rounded(px(2.))
                .bg(gpui::white())
                .border_1()
                .border_color(rgb(MARK));
            [outline, handle]
        });
        let text = self.text.as_ref().map(|edit| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .id("sketch-text")
                        .occlude()
                        .w(px(320.))
                        .max_w_full()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .p(px(12.))
                        .rounded(px(12.))
                        .bg(p.alias_bg_layer_1)
                        .shadow(cx.theme().elevation_prominent(p.alias_border_l2))
                        .child(
                            div()
                                .id("sketch-text-field")
                                .max_h(px(220.))
                                .overflow_y_scroll()
                                .child(self.field(edit.input.clone(), p).min_h(px(72.))),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(8.))
                                .child(
                                    self.button("sketch-text-done", true, cx, |this, _, window, cx| this.finish_text(window, cx))
                                    .bg(p.alias_border_l2)
                                    .child(t(cx, "sketchTextDone")),
                                )
                                .child(
                                    self.button("sketch-text-cancel", true, cx, |this, _, window, cx| this.cancel_text(window, cx))
                                        .bg(p.alias_border_l2)
                                        .child(t(cx, "sketchCancel")),
                                ),
                        ),
                )
        });
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .rounded(px(12.))
            .bg(p.alias_bg_module_platform)
            .child(
                div()
                    .id("sketch-stage")
                    .absolute()
                    .inset(px(8.))
                    .overflow_hidden()
                    .cursor(cursor)
                    .child(measure(&self.stage, &cx.entity()))
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
                    .on_mouse_down(MouseButton::Middle, cx.listener(Self::press))
                    .on_scroll_wheel(cx.listener(|this, event, _, cx| this.scroll(event, cx)))
                    .on_pinch(cx.listener(|this, event: &gpui::PinchEvent, _, cx| this.zoom_by(1.0 + event.delta, cx)))
                    .child(
                        div()
                            .absolute()
                            .left(left)
                            .top(top)
                            .w(canvas.size.width)
                            .h(canvas.size.height)
                            .bg(gpui::white())
                            .shadow(cx.theme().elevation_soft(p.alias_border_l2))
                            .children(
                                self.picture
                                    .clone()
                                    .map(|picture| img(picture).size_full().object_fit(ObjectFit::Fill)),
                            ),
                    )
                    .children(marks.into_iter().flatten())
                    .children(ring.into_iter().flatten()),
            )
            .children(text)
            .children(match self.panel {
                Some(Panel::Files) => Some(self.files(cx)),
                Some(Panel::Pictures) => Some(self.pictures(cx)),
                Some(Panel::Layers) => Some(self.layers(cx)),
                Some(Panel::Keys) => Some(self.keys(cx)),
                _ => None,
            })
            .into_any_element()
    }

    fn files(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let free = self.free();
        let fill = p.alias_interactive_bg_hover;
        let note = |key| div().text_size(px(11.)).text_color(p.alias_label_secondary).child(t(cx, key));
        let notes = [note("sketchFormatHint"), note("sketchLocalDrafts")];
        let format = |png: bool| {
            let id = if png { "sketch-format-png" } else { "sketch-format-file" };
            let label = if png { "PNG" } else { t(cx, "sketchEditableFile") };
            (id, label, png)
        };
        let formats = [format(true), format(false)].map(|(id, label, png)| {
            self.button(id, free, cx, move |this, _, _, cx| {
                this.png = png;
                cx.notify();
            })
            .flex_1()
            .when(self.png == png, |button| button.bg(p.alias_bg_layer_1).shadow(cx.theme().elevation_soft(p.alias_border_l2)))
            .child(label)
        });
        let current = self.view.saved.as_ref().map(|saved| saved.id.clone());
        let drafts: Vec<_> = self
            .drafts
            .iter()
            .map(|draft| {
                let (open, gone) = (draft.id.clone(), draft.id.clone());
                let sure = self.remove.as_ref() == Some(&draft.id);
                div()
                    .flex()
                    .gap(px(6.))
                    .child(
                        self.button(format!("sketch-draft-{}", draft.id), free, cx, move |this, _, window, cx| {
                            this.load(open.clone(), window, cx)
                        })
                        .flex_1()
                        .min_w_0()
                        .justify_start()
                        .bg(fill)
                        .when(current.as_ref() == Some(&draft.id), |row| row.border_1().border_color(p.alias_state_business_primary))
                        .child(div().min_w_0().truncate().child(draft.name.clone())),
                    )
                    .child(
                        self.button(format!("sketch-delete-{}", draft.id), free, cx, move |this, _, window, cx| {
                            this.delete(gone.clone(), window, cx)
                        })
                        .bg(fill)
                        .when(sure, |button| button.text_color(p.alias_state_error_primary))
                        .child(t(cx, if sure { "sketchDeleteConfirm" } else { "sketchDeleteDraft" })),
                    )
            })
            .collect();
        let row = || div().flex().gap(px(8.));
        self.floating("sketch-file-panel", cx)
            .max_h_full()
            .top_0()
            .left_0()
            .w(px(330.))
            .gap(px(10.))
            .child(
                row()
                    .child(
                        self.button("sketch-new", free, cx, |this, _, window, cx| this.fresh(window, cx))
                            .flex_1()
                            .bg(fill)
                            .child(t(cx, "sketchNew")),
                    )
                    .child(
                        self.button("sketch-import", free, cx, |this, _, window, cx| this.pick(window, cx))
                            .flex_1()
                            .bg(fill)
                            .child(t(cx, "sketchImport")),
                    ),
            )
            .child(
                row().child(self.field(self.name.clone(), p).flex_1()).child(
                    self.button("sketch-save", free, cx, |this, _, window, cx| this.save(window, cx))
                        .bg(fill)
                        .child(t(cx, "sketchSave")),
                ),
            )
            .child(div().flex().gap(px(2.)).p(px(2.)).rounded(px(10.)).bg(fill).children(formats))
            .child(
                self.button("sketch-download", free && self.doc.has_content(), cx, |this, _, window, cx| this.download(window, cx))
                    .bg(fill)
                    .child(t(cx, "sketchDownload")),
            )
            .children(notes)
            .children(drafts)
            .into_any_element()
    }

    fn pictures(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let free = self.free();
        let rows: Vec<_> = self
            .doc
            .layers
            .iter()
            .rev()
            .filter(|layer| layer.image.is_some())
            .map(|layer| {
                let id = layer.id;
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .p(px(4.))
                    .border_1()
                    .rounded(px(8.))
                    .border_color(if id == self.doc.active { p.alias_state_business_primary } else { gpui::transparent_black().into() })
                    .child(
                        div()
                            .id(("sketch-picture", id))
                            .relative()
                            .w(px(90.))
                            .h(px(65.))
                            .children(
                                self.thumbs
                                    .get(&id)
                                    .map(|(_, small)| img(small.clone()).size_full().object_fit(ObjectFit::Contain)),
                            )
                            .child(hint(format!("sketch-picture-{id}"), t(cx, "sketchPictureSelect"), Side::Right))
                            .when(free, |picture| {
                                picture.cursor_pointer().on_click(
                                    cx.listener(move |this, _, _, cx| this.change_layer(LayerAction::Select, id, cx)),
                                )
                            }),
                    )
                    .child(
                        self.button(format!("sketch-picture-delete-{id}"), free && self.doc.layers.len() > 1, cx, move |this, _, _, cx| {
                            this.change_layer(LayerAction::Delete, id, cx)
                        })
                        .px(px(4.))
                        .child(icon("sketch-close").size(14.)),
                    )
            })
            .collect();
        let empty = rows.is_empty();
        self.floating("sketch-picture-panel", cx)
            .max_h_full()
            .top_0()
            .left_0()
            .w(px(160.))
            .p(px(10.))
            .child(
                div().flex().items_center().justify_between().mb(px(8.)).child(t(cx, "sketchPictures")).child(
                    self.button("sketch-picture-add", free, cx, |this, _, window, cx| this.pick(window, cx))
                        .child(t(cx, "sketchPictureAdd")),
                ),
            )
            .children(rows)
            .when(empty, |panel| {
                panel.child(div().text_size(px(11.)).text_color(p.alias_label_secondary).child(t(cx, "sketchPicturesEmpty")))
            })
            .into_any_element()
    }

    fn layers(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let free = self.free();
        let active = self.doc.active;
        let layer = t(cx, "sketchLayer");
        let name = |name: &str, id: u64| if name.is_empty() { format!("{layer} {id}") } else { name.to_owned() };
        let rows: Vec<_> = self
            .doc
            .layers
            .iter()
            .rev()
            .map(|layer| (layer.id, name(&layer.name, layer.id), layer.visible))
            .map(|(id, name, visible)| {
                div()
                    .flex()
                    .items_center()
                    .rounded(px(12.))
                    .my(px(1.5))
                    .when(id == active, |row| row.bg(p.alias_state_business_tertiary))
                    .child(
                        self.button(format!("sketch-eye-{id}"), free, cx, move |this, _, _, cx| {
                            this.change_layer(LayerAction::Visible, id, cx)
                        })
                        .relative()
                        .child(icon(if visible { "sketch-eye" } else { "sketch-eye-off" }).size(17.))
                        .child(hint(format!("sketch-eye-tip-{id}"), t(cx, "sketchLayerVisible"), Side::Left)),
                    )
                    .child(
                        self.button(format!("sketch-layer-{id}"), free, cx, move |this, _, _, cx| {
                            this.change_layer(LayerAction::Select, id, cx)
                        })
                        .flex_1()
                        .min_w_0()
                        .justify_start()
                        .child(div().min_w_0().truncate().child(name)),
                    )
            })
            .collect();
        let action = |id: &'static str, glyph: &'static str, label: &'static str, action: LayerAction, enabled: bool, cx: &mut Context<Self>| {
            self.button(id, free && enabled, cx, move |this, _, _, cx| this.change_layer(action, this.doc.active, cx))
                .justify_start()
                .text_size(px(12.))
                .child(icon(glyph).size(15.))
                .child(t(cx, label))
        };
        let (count, place) = (self.doc.layers.len(), self.doc.layers.iter().position(|layer| layer.id == active).unwrap_or(0));
        let many = dsh_experimental_codex_sketch::MAX_LAYERS;
        let actions = [
            action("sketch-layer-copy", "sketch-duplicate", "sketchLayer_duplicate", LayerAction::Duplicate, count < many, cx),
            action("sketch-layer-up", "sketch-up", "sketchLayer_up", LayerAction::Up, place + 1 < count, cx),
            action("sketch-layer-down", "sketch-down", "sketchLayer_down", LayerAction::Down, place > 0, cx),
            action("sketch-layer-delete", "sketch-close", "sketchLayer_delete", LayerAction::Delete, count > 1, cx),
        ];
        self.floating("sketch-layer-panel", cx)
            .max_h_full()
            .top_0()
            .right_0()
            .w(px(216.))
            .child(
                div().flex().items_center().justify_between().child(t(cx, "sketchLayers")).child(
                    self.button("sketch-layer-add", free && count < many, cx, |this, _, _, cx| {
                        this.change_layer(LayerAction::Add, this.doc.active, cx)
                    })
                    .relative()
                    .child(icon("plus-outline").size(18.))
                    .child(hint("sketch-layer-add", t(cx, "sketchLayerAdd"), Side::Bottom)),
                ),
            )
            .children(rows)
            .child(
                div()
                    .mt(px(10.))
                    .mb(px(4.))
                    .text_size(px(11.))
                    .text_color(p.alias_label_secondary)
                    .child(t(cx, "sketchLayerName")),
            )
            .child(self.field(self.layer_name.clone(), p))
            .child(div().flex().flex_col().mt(px(8.)).children(actions))
            .child(
                div().mt(px(8.)).pt(px(4.)).border_t(hairline()).border_color(p.alias_border_l2).child(
                    self.button("sketch-layer-clear", free, cx, |this, _, _, cx| {
                        this.change_layer(LayerAction::Clear, this.doc.active, cx)
                    })
                    .text_size(px(12.))
                    .text_color(p.alias_state_error_primary)
                    .child(t(cx, "sketchClearLayer")),
                ),
            )
            .into_any_element()
    }

    fn keys(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let on = self.manner.shortcuts;
        let rows: Vec<_> = KEYS
            .iter()
            .enumerate()
            .map(|(index, (action, _, label))| {
                let key = self.manner.keys[index].clone();
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .min_h(px(34.))
                    .child(t(cx, label))
                    .child(
                        div()
                            .id(*action)
                            .focusable()
                            .w(px(64.))
                            .h(px(28.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(8.))
                            .border(hairline())
                            .border_color(p.alias_border_l3)
                            .focus(|style| style.border_1().border_color(p.alias_state_business_primary))
                            .cursor_pointer()
                            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| this.assign(index, event, cx)))
                            .child(if key == "space" { "Space".to_owned() } else { key.to_uppercase() }),
                    )
            })
            .collect();
        let notes = ["sketchNavigationHint", "sketchKeyHint"]
            .map(|key| div().mt(px(6.)).text_size(px(11.)).text_color(p.alias_label_secondary).child(t(cx, key)));
        self.floating("sketch-key-panel", cx)
            .max_h_full()
            .bottom_0()
            .right_0()
            .w(px(280.))
            .child(
                self.button("sketch-keys-enabled", true, cx, |this, _, _, cx| this.toggle_shortcuts(cx))
                    .justify_between()
                    .child(t(cx, "sketchKeysEnabled"))
                    .child(self.check(on, p)),
            )
            .children(rows)
            .children(notes)
            .into_any_element()
    }
    fn check(&self, on: bool, p: Palette) -> Div {
        div()
            .size(px(16.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .border_1()
            .border_color(if on { p.alias_state_business_primary } else { p.alias_border_l4 })
            .when(on, |seat| {
                seat.bg(p.alias_state_business_primary)
                    .text_color(gpui::white())
                    .child(icon("sketch-check").size(12.))
            })
    }

    fn slider(&self, slide: Slide, width: f32, part: f64, enabled: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = cx.theme().palette;
        let (id, track) = match slide {
            Slide::Size => ("sketch-size-slider", &self.size_track),
            Slide::Replay => ("sketch-replay-slider", &self.replay_track),
        };
        let part = part.clamp(0., 1.) as f32;
        div()
            .id(id)
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(24.))
            .when(enabled, |track| {
                track.cursor_pointer().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| this.grab_slider(slide, event.position, cx)),
                )
            })
            .child(measure(track, &cx.entity()))
            .child(div().absolute().top(px(10.)).w_full().h(px(4.)).rounded_full().bg(p.alias_border_l3))
            .child(
                div()
                    .absolute()
                    .top(px(10.))
                    .w(gpui::relative(part))
                    .h(px(4.))
                    .rounded_full()
                    .bg(p.alias_state_business_primary),
            )
            .child(
                div()
                    .absolute()
                    .top(px(5.))
                    .left(px(part * (width - 14.)))
                    .size(px(14.))
                    .rounded_full()
                    .bg(gpui::white())
                    .shadow(cx.theme().elevation_soft(p.alias_border_l4)),
            )
    }

    fn tools(&self, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let free = self.free();
        let chosen = p.alias_interactive_bg_active;
        let entry = |this: Stateful<Div>, glyph: String, label: &'static str, active: bool| {
            let glyph = [SELECT].iter().chain(&TOOLS).chain(&SHAPES).find(|tool| tool.name == glyph).map_or("sketch-rectangle", icon_of);
            this.relative()
                .flex_col()
                .gap(px(2.))
                .min_w(px(if narrow { 42. } else { 52. }))
                .min_h(px(44.))
                .px(px(5.))
                .rounded(px(10.))
                .text_size(px(11.))
                .when(active, |button| button.bg(chosen))
                .child(icon(glyph).size(22.))
                .child(label)
        };
        let tools = TOOLS.map(|tool: Tool| {
            let tip = match tool.hint {
                Some(hint) => format!("{} · {}", t(cx, tool.label), t(cx, hint)),
                None => t(cx, tool.label).to_owned(),
            };
            let button = self.button(format!("sketch-tool-{}", tool.name), free, cx, move |this, _, _, cx| this.choose(tool, cx));
            entry(button, tool.name.to_owned(), t(cx, tool.label), self.tool == tool).child(hint(
                format!("sketch-tool-tip-{}", tool.name),
                tip,
                Side::Top,
            ))
        });
        let shape = SHAPES.iter().find(|tool| **tool == self.tool).copied();
        let open = self.panel == Some(Panel::Shapes);
        let button = self.button("sketch-shapes", free, cx, |this, event, window, cx| {
            this.toggle(Panel::Shapes, event.down_position(), window, cx)
        });
        let label = t(cx, shape.map_or("sketchShapes", |tool| tool.label));
        let shapes = div()
            .relative()
            .child(entry(button, shape.map_or("rectangle", |tool| tool.name).to_owned(), label, shape.is_some()))
            .when(open, |seat| {
                let rows = SHAPES.map(|tool| {
                    self.button(format!("sketch-shape-{}", tool.name), free, cx, move |this, _, _, cx| {
                        this.panel = None;
                        this.choose(tool, cx);
                    })
                    .justify_start()
                    .px(px(12.))
                    .when(self.tool == tool, |row| row.bg(chosen))
                    .child(icon(icon_of(&tool)).size(16.))
                    .child(t(cx, tool.label))
                });
                let list = self.floating("sketch-shape-menu", cx).p(px(6.)).right_0().bottom(px(54.)).children(rows);
                seat.child(gpui::deferred(crate::app::motion::menu("sketch-shapes", list)))
            });
        div()
            .flex()
            .flex_none()
            .gap(px(4.))
            .px(px(4.))
            .py(px(2.))
            .border(hairline())
            .border_color(p.alias_border_l2)
            .rounded(px(14.))
            .children(tools)
            .child(shapes)
            .into_any_element()
    }

    fn options(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let free = self.free();
        let chosen = p.alias_interactive_bg_active;
        let selected = self.selected().cloned();
        let texts = self.tool.shape == Some(Shape::Text) || selected.as_ref().is_some_and(|stroke| stroke.shape == Shape::Text);
        let (value, (low, high), opacity) = self.size();
        let size_label = if texts { "sketchTextSize" } else { "sketchSizeShort" };
        let modes: Vec<_> = if self.tool.shape == Some(Shape::Eraser) {
            vec![div().child(t(cx, "sketchWidth")).into_any_element()]
        } else {
            [(false, size_label), (true, "sketchFlow")]
                .map(|(mode, label)| {
                    self.button(label, free, cx, move |this, _, _, cx| {
                        this.opacity_mode = mode;
                        cx.notify();
                    })
                    .min_h(px(24.))
                    .px(px(6.))
                    .rounded(px(6.))
                    .when(opacity == mode, |button| button.bg(chosen).text_color(p.alias_label_primary))
                    .child(t(cx, label))
                    .into_any_element()
                })
                .into()
        };
        let sizes = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(11.))
            .text_color(p.alias_label_secondary)
            .child(div().flex().gap(px(4.)).children(modes))
            .child(self.slider(Slide::Size, 96., (value - low) / (high - low), free, cx))
            .child(div().w(px(32.)).child(format!("{}{}", value.round(), if opacity { "%" } else { "" })));
        let mut more: Vec<AnyElement> = Vec::new();
        if matches!(self.tool.shape, Some(Shape::Rectangle | Shape::Circle)) {
            more.push(
                self.button("sketch-fill", free, cx, |this, _, _, cx| {
                    this.fill ^= true;
                    cx.notify();
                })
                .child(self.check(self.fill, p))
                .child(t(cx, "sketchFill"))
                .into_any_element(),
            );
        }
        if let Some(stroke) = &selected {
            for (id, action, label) in [
                ("sketch-object-copy", "duplicate", "sketchObjectDuplicate"),
                ("sketch-object-delete", "delete", "sketchObjectDelete"),
            ] {
                more.push(
                    self.button(id, free, cx, move |this, _, _, cx| this.change_object(action, serde_json::json!({}), cx))
                        .bg(p.alias_interactive_bg_hover)
                        .child(t(cx, label))
                        .into_any_element(),
                );
            }
            if stroke.shape == Shape::Text {
                more.push(
                    self.button("sketch-object-text", free, cx, |this, _, window, cx| this.edit_text(window, cx))
                        .bg(p.alias_interactive_bg_hover)
                        .child(t(cx, "sketchText"))
                        .into_any_element(),
                );
            }
        }
        if self.tool.shape == Some(Shape::Pen) {
            let steps = [(0., "sketchStability0"), (25., "sketchStability25"), (50., "sketchStability50"), (75., "sketchStability75")];
            let label = steps.iter().find(|(value, _)| *value == self.smoothing).map_or("", |(_, key)| t(cx, key));
            let rows = steps
                .map(|(value, key)| {
                    self.choice(key, t(cx, key), value == self.smoothing, cx, move |this, _, cx| {
                        (this.smoothing, this.panel) = (value, None);
                        cx.notify();
                    })
                })
                .into();
            let label = format!("{} · {label}", t(cx, "sketchStability"));
            more.push(self.chooser("sketch-smooth", Panel::Smooth, label, "sketchStability", true, rows, cx).into_any_element());
        }
        if self.tool.shape == Some(Shape::Eraser) {
            let kinds = [(false, "sketchErase_pixel"), (true, "sketchErase_stroke")].map(|(strokes, label)| {
                self.button(label, free, cx, move |this, _, _, cx| {
                    this.erase_strokes = strokes;
                    cx.notify();
                })
                .min_h(px(28.))
                .when(self.erase_strokes == strokes, |button| button.bg(chosen))
                .child(t(cx, label))
            });
            more.push(div().flex().gap(px(2.)).children(kinds).into_any_element());
        }
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .justify_center()
            .gap_x(px(10.))
            .gap_y(px(4.))
            .w_full()
            .pt(px(4.))
            .border_t(hairline())
            .border_color(p.alias_border_l2)
            .child(
                self.button("sketch-pictures", true, cx, |this, event, window, cx| {
                    this.toggle(Panel::Pictures, event.down_position(), window, cx)
                })
                .when(self.panel == Some(Panel::Pictures), |button| button.bg(chosen))
                .child(icon("sketch-image").size(16.))
                .child(t(cx, "sketchPictures")),
            )
            .child(sizes)
            .children(more)
            .child(self.colors(selected.map_or(self.color.clone(), |stroke| stroke.color.clone()), cx))
            .child(self.zooms(cx))
            .into_any_element()
    }

    fn colors(&self, now: String, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let free = self.free();
        let swatches = PALETTE.map(|value| {
            self.button(format!("sketch-color-{value}"), free, cx, move |this, _, _, cx| this.pick_color(value, cx))
                .size(px(30.))
                .min_h(px(30.))
                .px(px(0.))
                .rounded_full()
                .border(px(1.5))
                .border_color(if now == value { p.alias_label_primary.into() } else { gpui::transparent_black() })
                .child(div().size(px(21.)).rounded_full().bg(color(value)).border(hairline()).border_color(p.alias_border_l4))
        });
        let open = self.panel == Some(Panel::Color);
        let custom = !PALETTE.contains(&now.as_str());
        let own = self
            .button("sketch-color-own", free, cx, |this, event, window, cx| {
                this.toggle(Panel::Color, event.down_position(), window, cx)
            })
            .relative()
            .size(px(30.))
            .min_h(px(30.))
            .px(px(0.))
            .rounded_full()
            .border(px(1.5))
            .border_color(if custom { p.alias_label_primary.into() } else { gpui::transparent_black() })
            .child(
                div()
                    .size(px(21.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_1()
                    .border_dashed()
                    .border_color(p.alias_border_l4)
                    .when(custom, |seat| seat.bg(color(&now)))
                    .when(!custom, |seat| seat.child(icon("plus-outline").size(12.))),
            )
            .when(!open, |button| button.child(hint("sketch-color-own", t(cx, "sketchColor"), Side::Top)));
        div()
            .flex()
            .items_center()
            .gap(px(2.))
            .children(swatches)
            .child(div().relative().child(own).when(open, |seat| {
                let list = self.floating("sketch-color-panel", cx).bottom(px(38.)).right_0().w(px(132.)).gap(px(6.));
                let list = list.child(t(cx, "sketchColor")).child(self.field(self.hex.clone(), p));
                seat.child(gpui::deferred(crate::app::motion::menu("sketch-color", list)))
            }))
            .into_any_element()
    }

    fn zooms(&self, cx: &mut Context<Self>) -> AnyElement {
        let steps = |id: &'static str, label: &'static str, sign: &'static str, factor: f32, cx: &mut Context<Self>| {
            self.button(id, true, cx, move |this, _, _, cx| this.zoom_by(factor, cx))
                .relative()
                .child(sign)
                .child(hint(id, t(cx, label), Side::Top))
        };
        let (out, more) =
            (steps("sketch-zoom-out", "sketchZoomOut", "−", 1. / 1.2, cx), steps("sketch-zoom-in", "sketchZoomIn", "+", 1.2, cx));
        div()
            .flex()
            .items_center()
            .gap(px(2.))
            .child(out)
            .child(
                self.button("sketch-zoom-fit", true, cx, |this, _, _, cx| this.reset_view(cx))
                    .relative()
                    .min_w(px(48.))
                    .child(format!("{}%", (self.zoom * 100.).round()))
                    .child(hint("sketch-zoom-fit", t(cx, "sketchFit"), Side::Top)),
            )
            .child(more)
            .child(
                self.button("sketch-keys", true, cx, |this, event, window, cx| {
                    this.toggle(Panel::Keys, event.down_position(), window, cx)
                })
                .child(t(cx, "sketchKeys")),
            )
            .into_any_element()
    }

    fn player(&self, replay: &Replay, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.theme().palette;
        let length = replay.length().max(1.);
        let speeds = std::array::from_fn::<_, { SPEEDS.len() }, _>(|index| {
            self.button(SPEEDS[index].0, true, cx, move |this, _, window, cx| this.play(index, window, cx))
                .min_h(px(28.))
                .when(replay.speed == index, |button| button.bg(p.alias_interactive_bg_active))
                .child(t(cx, SPEEDS[index].0))
        });
        let (glyph, label) =
            if replay.playing { ("sketch-pause", "sketchReplayPause") } else { ("sketch-play", "sketchReplayPlay") };
        let empty = replay.length() <= 0.;
        div()
            .flex()
            .flex_col()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .py(px(6.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_center()
                    .gap(px(12.))
                    .child(
                        self.button("sketch-replay-close", true, cx, |this, _, _, cx| this.close_replay(cx))
                            .child(t(cx, "sketchReplayClose")),
                    )
                    .child(self.round("sketch-replay-play", glyph, label, !empty, cx, Self::toggle_replay))
                    .child(self.slider(Slide::Replay, 260., replay.time / length, !empty, cx))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(p.alias_label_secondary)
                            .child(format!("{} / {}", clock(replay.time), clock(replay.length()))),
                    )
                    .child(div().flex().gap(px(2.)).children(speeds)),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(p.alias_label_secondary)
                    .child(t(cx, if empty { "sketchReplayEmpty" } else { "sketchReplayUnsupported" })),
            )
            .into_any_element()
    }
}

fn icon_of(tool: &Tool) -> &'static str {
    match tool.name {
        "select" => "sketch-select",
        "pen" => "sketch-pen",
        "pencil" => "sketch-pencil",
        "marker" => "sketch-marker",
        "text" => "sketch-text",
        "eraser" => "sketch-eraser",
        "line" => "sketch-line",
        "arrow" => "sketch-arrow",
        "circle" => "sketch-circle",
        _ => "sketch-rectangle",
    }
}

impl gpui::Render for Studio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.fit_pixels(window, cx);
        let theme = cx.theme();
        let (p, shadow) = (theme.palette, theme.elevation_prominent(theme.palette.alias_border_l2));
        let view = window.viewport_size();
        let narrow = f32::from(view.width) <= NARROW;
        let edge = if narrow { 6. } else { 12. };
        // The window's own buttons stay above the board.
        let inset = overlay_top_inset(window);
        let room = f32::from(view.height) - inset - edge;
        let height = if inset > 0. { room } else { f32::from(view.height) * 0.94 };
        let notes = self.notes(cx);
        div()
            .id("sketch-board")
            .track_focus(&self.focus)
            .key_context(super::CONTEXT)
            .occlude()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .when(inset > 0., |root| root.pt(px(inset)))
            .when(inset <= 0., |root| root.justify_center())
            .bg(p.alias_bg_mask_1)
            .backdrop_filter(px(12.), 1.)
            .text_color(p.alias_label_primary)
            .text_size(px(13.))
            .line_height(px(18.))
            .on_key_down(cx.listener(Self::key_down))
            .on_key_up(cx.listener(|this, event, _, cx| this.key_up(event, cx)))
            .on_mouse_move(cx.listener(Self::drag))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release))
            .map(|board| {
                // Files dropped on a page come through its own events.
                #[cfg(not(target_arch = "wasm32"))]
                let board = board.on_drop::<gpui::ExternalPaths>(cx.listener(|this, paths: &gpui::ExternalPaths, window, cx| {
                    cx.stop_propagation();
                    let files = paths.paths().iter().cloned().filter_map(crate::platform::File::from_path).collect();
                    this.import(files, window, cx);
                }));
                board
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .w(px((f32::from(view.width) - 2. * edge).min(1280.)))
                    .h(px(height.max(0.)))
                    .p(px(if narrow { 6. } else { 10. }))
                    .rounded(px(18.))
                    .bg(p.alias_bg_layer_1)
                    .shadow(shadow)
                    .child(self.top(narrow, cx))
                    .children(notes)
                    .child(self.stage(cx))
                    .map(|card| match &self.replay {
                        Some(replay) => card.child(self.player(replay, cx)),
                        None => card.child(div().flex().flex_none().justify_center().child(self.tools(narrow, cx))).child(self.options(cx)),
                    }),
            )
    }
}

/// Where a click began.
trait DownPosition {
    fn down_position(&self) -> gpui::Point<Pixels>;
}
impl DownPosition for ClickEvent {
    fn down_position(&self) -> gpui::Point<Pixels> {
        match self {
            ClickEvent::Mouse(click) => click.down.position,
            ClickEvent::Keyboard(_) => self.position(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_replay_shows_minutes_and_seconds() {
        assert_eq!((clock(0.), clock(59_999.), clock(60_000.)), ("0:00".into(), "0:59".into(), "1:00".into()));
    }
    #[test]
    fn a_colour_is_read_from_its_hex_name() {
        assert_eq!(color("#0088ff"), rgb(0x0088ff));
        assert_eq!(color("red"), rgb(0));
    }
}
