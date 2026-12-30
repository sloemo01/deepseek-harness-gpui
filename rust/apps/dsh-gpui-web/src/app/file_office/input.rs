//! Selecting and copying in the live preview, moving with the keys, and the row
//! and column headers of a sheet. The engine keeps the selection; here are the
//! requests to it and what it reports.

use std::cell::RefCell;
use std::rc::Rc;

use dsh_ui_prelude::ActiveTheme;
use dsh_ui_prelude::components::hairline;
use gpui::{
    AnyElement, App, ClipboardItem, Context, CursorStyle, FocusHandle, KeyDownEvent, Modifiers,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, SharedString, div,
    point, prelude::*, px,
};
use serde_json::{Value, json};

use super::plan::Area;
use super::{Doc, Hero, Kind, Placed, Sent, rectangles, with_doc};

/// The column names above a sheet.
pub(super) const HEADER_HEIGHT: f32 = 20.0;
/// The row numbers beside a sheet.
pub(super) const HEADER_WIDTH: f32 = 40.0;

thread_local! {
    static FOCUS: RefCell<Option<FocusHandle>> = const { RefCell::new(None) };
}

/// Where a page is in the scrolled content.
#[derive(Clone, Copy)]
pub(super) struct Place {
    page: usize,
    left: f32,
    top: f32,
    height: f32,
    /// CSS pixels per twip.
    scale: f32,
}

impl Place {
    pub(super) fn new(placed: &Placed, page: &Area) -> Self {
        Self {
            page: placed.page,
            left: placed.left,
            top: placed.top,
            height: placed.height,
            scale: placed.width / page.width,
        }
    }
}

/// A row or column: its name and its edges in CSS pixels at 100%.
#[derive(Debug, PartialEq)]
struct Header {
    text: String,
    start: f32,
    end: f32,
}

#[derive(Default)]
struct Headers {
    /// The part of the sheet they were asked for, in twips.
    area: Area,
    rows: Vec<Header>,
    columns: Vec<Header>,
}

/// The selection and the headers of the open document.
#[derive(Default)]
pub(super) struct Input {
    /// Selected text or cells, in twips of the document.
    selected: Vec<Area>,
    cell: Option<Area>,
    picture: Option<Area>,
    text_pointer: bool,
    /// The button of a press that has no release yet.
    pressed: bool,
    pub(super) places: Vec<Place>,
    headers: Headers,
    /// What of the sheet is in sight and what headers to ask for, in twips.
    seen: Option<(Area, Area)>,
    /// The next cell cursor is scrolled into view.
    follow: bool,
}

impl Input {
    /// Forget what belongs to one sheet.
    pub(super) fn forget(&mut self) {
        *self = Self::default();
    }

    pub(super) fn clear_selection(&mut self) {
        self.selected.clear();
        self.picture = None;
    }

    /// The page at height `y` of the content, or the nearest one.
    pub(super) fn page_at(&self, y: f32) -> Option<usize> {
        let gap = |place: &Place| (place.top - y).max(y - place.top - place.height).max(0.0);
        let nearest = self
            .places
            .iter()
            .min_by(|a, b| gap(a).total_cmp(&gap(b)))?;
        Some(nearest.page)
    }

    pub(super) fn page_top(&self, page: usize) -> Option<f32> {
        self.places.get(page).map(|place| place.top)
    }

    /// `view` is the pane in CSS pixels from the sheet's corner.
    pub(super) fn see(&mut self, view: Area, twips: f32) {
        let scaled = |area: Area| Area {
            x: (area.x * twips).max(0.0),
            y: (area.y * twips).max(0.0),
            width: area.width * twips,
            height: area.height * twips,
        };
        let around = Area {
            x: view.x - view.width / 2.0,
            y: view.y - view.height / 2.0,
            width: view.width * 2.0,
            height: view.height * 2.0,
        };
        self.seen = Some((scaled(view), scaled(around)));
    }

    /// The headers to ask for, once those there do not reach over what is seen.
    pub(super) fn headers_wanted(&self) -> Option<Area> {
        let (seen, around) = self.seen?;
        let had = &self.headers.area;
        let covered = had.x <= seen.x
            && had.y <= seen.y
            && had.x + had.width >= seen.x + seen.width
            && had.y + had.height >= seen.y + seen.height;
        (!covered).then_some(around)
    }

    /// Take in the callbacks of an answer.
    fn hear(&mut self, events: &Value) {
        let payload = |kind: &str| events.get(kind).and_then(Value::as_str);
        let first = |text: &str| rectangles(text).first().copied();
        if let Some(text) = payload("2") {
            self.selected = rectangles(text);
        }
        if let Some(text) = payload("17") {
            self.cell = first(text);
        }
        if let Some(text) = payload("6") {
            self.picture = first(text);
        }
        if let Some(pointer) = payload("18") {
            self.text_pointer = pointer == "text";
        }
    }
}

pub(super) fn headers_request(area: &Area) -> Value {
    json!({
        "op": "values",
        "command": ".uno:ViewRowColumnHeaders",
        "x": area.x.round() as u64,
        "y": area.y.round() as u64,
        "width": area.width.round().max(1.0) as u64,
        "height": area.height.round().max(1.0) as u64,
    })
}

/// The rows or columns of an answer: each entry is the far edge of one, and the
/// first is the edge before the first one named.
fn headers(value: &Value, name: &str) -> Vec<Header> {
    let mut start = 0.0;
    let entries = value
        .get(name)
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    entries
        .enumerate()
        .filter_map(|(index, entry)| {
            let end = entry.get("size")?.as_f64()? as f32;
            let text = match entry.get("text")? {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            let header = Header { text, start, end };
            start = end;
            (index > 0 && header.end > header.start).then_some(header)
        })
        .collect()
}

/// A part of the selection on one page, in twips from the page's corner.
pub(super) enum Mark {
    Selected(Area),
    Outline(Area),
}

impl Mark {
    pub(super) fn element(&self, scale: f32, cx: &App) -> AnyElement {
        let p = cx.theme().palette;
        let (area, outline) = match self {
            Self::Selected(area) => (area, false),
            Self::Outline(area) => (area, true),
        };
        div()
            .absolute()
            .left(px(area.x * scale))
            .top(px(area.y * scale))
            .w(px((area.width * scale).max(1.0)))
            .h(px((area.height * scale).max(1.0)))
            .map(|mark| match outline {
                true => mark.border_2().border_color(p.alias_label_primary),
                false => mark.bg(p.alias_bg_document_selection),
            })
            .into_any_element()
    }
}

impl Doc {
    /// What of the selection shows on `page`.
    pub(super) fn marks(&self, page: usize) -> Vec<Mark> {
        // A slide's places are its own; the engine reports the open one.
        if self.kind == Kind::Slides && page != self.part {
            return Vec::new();
        }
        let corner = match self.kind {
            Kind::Text => self.pages.get(page).copied().unwrap_or_default(),
            Kind::Sheet | Kind::Slides => Area::default(),
        };
        let size = self.pages.get(page).copied().unwrap_or_default();
        let on_page = |area: &Area| {
            let local = area.shifted(-corner.x, -corner.y);
            let whole = Area {
                x: 0.0,
                y: 0.0,
                width: size.width,
                height: size.height,
            };
            // A cell cursor or a caret may be thinner than it is shown.
            (!local.within(&whole).is_empty()).then_some(local.within(&whole))
        };
        let selected = self
            .input
            .selected
            .iter()
            .filter_map(&on_page)
            .map(Mark::Selected);
        let outlined = [self.input.cell, self.input.picture];
        selected
            .chain(
                outlined
                    .iter()
                    .flatten()
                    .filter_map(&on_page)
                    .map(Mark::Outline),
            )
            .collect()
    }

    /// The page under a place of the content and the twips of the document there.
    fn spot(&self, x: f32, y: f32) -> Option<(usize, u64, u64)> {
        let gap = |place: &Place| {
            if y < place.top {
                place.top - y
            } else {
                (y - place.top - place.height).max(0.0)
            }
        };
        let place = self
            .input
            .places
            .iter()
            .min_by(|a, b| gap(a).total_cmp(&gap(b)))?;
        let corner = match self.kind {
            Kind::Text => *self.pages.get(place.page)?,
            Kind::Sheet | Kind::Slides => Area::default(),
        };
        let twips = |at: f32, start: f32, corner: f32| {
            ((at - start) / place.scale + corner).max(0.0) as u64
        };
        Some((
            place.page,
            twips(x, place.left, corner.x),
            twips(y, place.top, corner.y),
        ))
    }

    fn send_mouse(&mut self, kind: u8, x: f32, y: f32, count: usize, modifiers: Modifiers) {
        let Some((page, x, y)) = self.spot(x, y) else {
            return;
        };
        if self.kind == Kind::Slides && page != self.part {
            if kind != 0 {
                return;
            }
            self.part = page;
            self.input.selected.clear();
            self.input.picture = None;
            self.queue.push_back(json!({ "op": "part", "part": page }));
        }
        let asked = json!({
            "op": "mouse",
            "type": kind,
            "x": x,
            "y": y,
            "count": count.clamp(1, 3),
            "buttons": 1,
            "modifiers": held(modifiers),
        });
        // Only the latest place of the pointer matters.
        let moving = |asked: &Value| asked["op"] == "mouse" && asked["type"] == 2;
        if kind == 2 && self.queue.back().is_some_and(&moving) {
            self.queue.pop_back();
        }
        self.queue.push_back(asked);
    }
}

/// The engine's bits for the keys held down.
fn held(modifiers: Modifiers) -> u64 {
    u64::from(modifiers.shift) * 4096
        + u64::from(modifiers.platform || modifiers.control) * 8192
        + u64::from(modifiers.alt) * 16384
}

fn navigation_key(name: &str) -> Option<u64> {
    Some(match name {
        "down" => 1024,
        "up" => 1025,
        "left" => 1026,
        "right" => 1027,
        "home" => 1028,
        "end" => 1029,
        "pageup" => 1030,
        "pagedown" => 1031,
        "escape" => 1281,
        "tab" => 1282,
        _ => return None,
    })
}

fn command(name: &str, arguments: Value) -> Value {
    json!({ "op": "command", "command": name, "arguments": arguments.to_string() })
}

impl Hero {
    /// Where `position` of the window is in the scrolled content.
    fn office_content_point(&self, path: &str, position: Point<Pixels>) -> Option<(f32, f32)> {
        let file = self.shown_image(path)?;
        let at = position - file.scroll.bounds().origin - file.scroll.offset();
        Some((at.x.into(), at.y.into()))
    }

    fn office_mouse(
        &mut self,
        owner: &Rc<()>,
        path: &str,
        kind: u8,
        position: Point<Pixels>,
        count: usize,
        modifiers: Modifiers,
        cx: &mut Context<Self>,
    ) {
        let Some((x, y)) = self.office_content_point(path, position) else {
            return;
        };
        with_doc(owner, |doc| {
            doc.send_mouse(kind, x, y, count, modifiers);
            doc.input.pressed = kind != 1;
        });
        self.office_pump(owner.clone(), cx);
    }

    fn office_ask(
        &mut self,
        owner: &Rc<()>,
        asked: impl IntoIterator<Item = Value>,
        cx: &mut Context<Self>,
    ) {
        with_doc(owner, |doc| {
            doc.input.follow = true;
            doc.queue.extend(asked);
        });
        self.office_pump(owner.clone(), cx);
    }

    /// Whether the preview used the key.
    fn office_key(
        &mut self,
        owner: &Rc<()>,
        path: &str,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let keys = &event.keystroke;
        let command_key = keys.modifiers.platform || keys.modifiers.control;
        let Some((kind, part, selected)) = with_doc(owner, |doc| {
            let selected = !doc.input.selected.is_empty() || doc.input.picture.is_some();
            (doc.kind, doc.part, selected)
        }) else {
            return false;
        };
        if command_key && keys.key == "c" {
            let asked = json!({ "op": "selection", "mime": "text/plain;charset=utf-8" });
            self.office_ask(owner, [asked], cx);
            return true;
        }
        if command_key && keys.key == "a" {
            // A sheet may first select the data around the cell.
            let times = if kind == Kind::Sheet { 2 } else { 1 };
            let asked = std::iter::repeat_with(|| command(".uno:SelectAll", json!({}))).take(times);
            self.office_ask(owner, asked, cx);
            return true;
        }
        let Some(key) = navigation_key(&keys.key) else {
            return false;
        };
        if kind == Kind::Slides && matches!(key, 1026 | 1027) {
            self.office_slide(owner, path, part, key == 1027, cx);
            return true;
        }
        // Elsewhere these keys keep their meaning.
        let extends = keys.modifiers.shift && kind == Kind::Text;
        if !(kind == Kind::Sheet || extends || key == 1281 && selected) {
            return false;
        }
        let key = key + held(keys.modifiers);
        let asked =
            [0, 1].map(|kind| json!({ "op": "key", "type": kind, "character": 0, "key": key }));
        self.office_ask(owner, asked, cx);
        true
    }

    /// Scroll to the slide before or after the open one.
    fn office_slide(
        &mut self,
        owner: &Rc<()>,
        path: &str,
        part: usize,
        forward: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(place) = with_doc(owner, |doc| {
            let next = if forward {
                part + 1
            } else {
                part.saturating_sub(1)
            };
            let next = next.min(doc.pages.len().saturating_sub(1));
            let place = doc.input.places.get(next).copied()?;
            if next != doc.part {
                doc.part = next;
                doc.input.selected.clear();
                doc.input.picture = None;
                doc.queue.push_back(json!({ "op": "part", "part": next }));
            }
            Some(place)
        })
        .flatten() else {
            return;
        };
        if let Some(file) = self.image_file(path) {
            let x = file.scroll.offset().x;
            file.scroll
                .set_offset(point(x, px(super::INSET - place.top)));
        }
        self.office_pump(owner.clone(), cx);
        cx.notify();
    }

    /// The content with the pointer and the keys of the preview.
    pub(super) fn office_input(
        &self,
        owner: &Rc<()>,
        path: &str,
        content: gpui::Div,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let focus =
            FOCUS.with_borrow_mut(|focus| focus.get_or_insert_with(|| cx.focus_handle()).clone());
        let text = with_doc(owner, |doc| {
            doc.kind == Kind::Text || doc.input.text_pointer
        })
        .unwrap_or(false);
        let (keyed, pressed, moved, released) =
            (owner.clone(), owner.clone(), owner.clone(), owner.clone());
        let [keys, down, over, up] = [(); 4].map(|_| path.to_owned());
        content
            .when(text, |content| content.cursor(CursorStyle::IBeam))
            .track_focus(&focus)
            .on_key_down(cx.listener(move |hero, event: &KeyDownEvent, _, cx| {
                if hero.office_key(&keyed, &keys, event, cx) {
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |hero, event: &MouseDownEvent, window, cx| {
                    window.focus(&focus);
                    let (at, count, held) = (event.position, event.click_count, event.modifiers);
                    hero.office_mouse(&pressed, &down, 0, at, count, held, cx);
                }),
            )
            .on_mouse_move(cx.listener(move |hero, event: &MouseMoveEvent, _, cx| {
                if with_doc(&moved, |doc| doc.input.pressed) != Some(true) {
                    return;
                }
                let button = event.pressed_button == Some(MouseButton::Left);
                // A release outside the window arrives as a move without the button.
                let kind = if button { 2 } else { 1 };
                hero.office_mouse(&moved, &over, kind, event.position, 1, event.modifiers, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |hero, event: &MouseUpEvent, _, cx| {
                    if with_doc(&released, |doc| doc.input.pressed) == Some(true) {
                        hero.office_mouse(
                            &released,
                            &up,
                            1,
                            event.position,
                            1,
                            event.modifiers,
                            cx,
                        );
                    }
                }),
            )
    }

    /// The headers, which stay at the pane's edges. `at` is the scrolled
    /// distance, `scale` CSS pixels per pixel of the sheet at 100%.
    pub(super) fn office_headers(
        &self,
        owner: &Rc<()>,
        scale: f32,
        at: (f32, f32),
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let p = cx.theme().palette;
        let cell = |id: SharedString, text: String| {
            div()
                .id(id)
                .absolute()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .bg(p.alias_bg_layer_2)
                .border_r(hairline())
                .border_b(hairline())
                .border_color(p.alias_border_l2)
                .text_size(px(11.0))
                .text_color(p.alias_label_secondary)
                .cursor_pointer()
                .child(text)
        };
        let shown = with_doc(owner, |doc| {
            let named = |headers: &[Header], vertical: bool| {
                headers
                    .iter()
                    .map(|header| {
                        (
                            vertical,
                            header.text.clone(),
                            header.start * scale,
                            header.end * scale,
                        )
                    })
                    .collect::<Vec<_>>()
            };
            let mut all = named(&doc.input.headers.columns, false);
            all.extend(named(&doc.input.headers.rows, true));
            all
        })
        .unwrap_or_default();
        let mut elements: Vec<AnyElement> = shown
            .into_iter()
            .map(|(row, text, start, end)| {
                let owner = owner.clone();
                let kind = if row { "row" } else { "column" };
                let range = format!("{text}:{text}");
                let place = cell(format!("office-{kind}-{text}").into(), text);
                let place = if row {
                    place
                        .left(px(at.0))
                        .top(px(HEADER_HEIGHT + start))
                        .w(px(HEADER_WIDTH))
                        .h(px(end - start))
                } else {
                    place
                        .left(px(HEADER_WIDTH + start))
                        .top(px(at.1))
                        .w(px(end - start))
                        .h(px(HEADER_HEIGHT))
                };
                place
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |hero, _, _, cx| {
                            cx.stop_propagation();
                            let to =
                                json!({ "ToPoint": { "type": "string", "value": range.as_str() } });
                            hero.office_ask(&owner, [command(".uno:GoToCell", to)], cx);
                        }),
                    )
                    .into_any_element()
            })
            .collect();
        let owner = owner.clone();
        let corner = cell("office-corner".into(), String::new())
            .left(px(at.0))
            .top(px(at.1))
            .w(px(HEADER_WIDTH))
            .h(px(HEADER_HEIGHT))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |hero, _, _, cx| {
                    cx.stop_propagation();
                    let all = || command(".uno:SelectAll", json!({}));
                    hero.office_ask(&owner, [all(), all()], cx);
                }),
            );
        elements.push(corner.into_any_element());
        elements
    }

    /// Take in what an answer says besides a picture.
    pub(super) fn office_hear(
        &mut self,
        owner: &Rc<()>,
        head: &Value,
        sent: &Sent,
        cx: &mut Context<Self>,
    ) {
        let copied = (sent.asked["op"] == "selection").then(|| head.get("text"));
        let text = copied.flatten().and_then(Value::as_str);
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
        }
        let follow = with_doc(owner, |doc| {
            // An answer for the sheet that was left says nothing about this one.
            if doc.kind == Kind::Sheet && sent.part != doc.part {
                return None;
            }
            let events = head.get("events").unwrap_or(&Value::Null);
            doc.input.hear(events);
            let value = head.get("value").and_then(Value::as_str);
            if let Some(value) = value.and_then(|value| serde_json::from_str::<Value>(value).ok()) {
                let asked = |name: &str| sent.asked[name].as_f64().unwrap_or_default() as f32;
                doc.input.headers = Headers {
                    area: Area {
                        x: asked("x"),
                        y: asked("y"),
                        width: asked("width"),
                        height: asked("height"),
                    },
                    rows: headers(&value, "rows"),
                    columns: headers(&value, "columns"),
                };
            }
            let moved = events.get("17").is_some() && std::mem::take(&mut doc.input.follow);
            (doc.kind == Kind::Sheet && moved).then_some((doc.path.clone(), doc.input.cell?))
        })
        .flatten();
        if let Some((path, cell)) = follow {
            self.office_show(owner, &path, cell);
        }
    }

    /// Scroll a sheet so that `cell` is in sight.
    fn office_show(&mut self, owner: &Rc<()>, path: &str, cell: Area) {
        let Some(place) = with_doc(owner, |doc| doc.input.places.first().copied()).flatten() else {
            return;
        };
        let Some(file) = self.image_file(path) else {
            return;
        };
        let pane = file.scroll.bounds().size;
        let offset = file.scroll.offset();
        // The least movement that shows the cell beside the headers.
        let along = |offset: f32, start: f32, length: f32, pane: f32, header: f32, edge: f32| {
            let from = edge + start * place.scale;
            let to = from + length * place.scale;
            offset.min(pane - to).max(header - from).min(0.0)
        };
        let x = along(
            offset.x.into(),
            cell.x,
            cell.width,
            pane.width.into(),
            HEADER_WIDTH,
            place.left,
        );
        let y = along(
            offset.y.into(),
            cell.y,
            cell.height,
            pane.height.into(),
            HEADER_HEIGHT,
            place.top,
        );
        file.scroll.set_offset(point(px(x), px(y)));
    }
}

#[cfg(test)]
mod tests {
    use super::super::TWIPS as PIXEL;
    use super::*;

    #[test]
    fn header_entries_are_the_far_edges_and_the_first_is_no_row() {
        let value = json!({"rows": [{"text": 0, "size": 0}, {"text": "1", "size": 120}, {"text": "2", "size": 168}]});
        let rows = headers(&value, "rows");
        assert_eq!(
            rows,
            [
                Header {
                    text: "1".into(),
                    start: 0.0,
                    end: 120.0
                },
                Header {
                    text: "2".into(),
                    start: 120.0,
                    end: 168.0
                },
            ]
        );
        assert!(headers(&value, "columns").is_empty());
    }

    #[test]
    fn the_engine_s_reports_replace_the_selection() {
        let mut input = Input::default();
        input.hear(&json!({"2": "1723, 2204, 9361, 320; 1723, 2525, 6308, 239", "17": "0, 0, 4799, 1799, 0, 0"}));
        assert_eq!(input.selected.len(), 2);
        assert_eq!(
            input.cell,
            Some(Area {
                x: 0.0,
                y: 0.0,
                width: 4799.0,
                height: 1799.0
            })
        );
        input.hear(&json!({"2": "", "6": "EMPTY"}));
        assert!(input.selected.is_empty() && input.picture.is_none() && input.cell.is_some());
    }

    #[test]
    fn headers_are_asked_for_again_only_beyond_those_there() {
        let mut input = Input::default();
        input.see(
            Area {
                x: 0.0,
                y: 0.0,
                width: 400.0,
                height: 300.0,
            },
            PIXEL,
        );
        let asked = input.headers_wanted().unwrap();
        input.headers.area = asked;
        assert!(input.headers_wanted().is_none());
        input.see(
            Area {
                x: 0.0,
                y: 100.0,
                width: 400.0,
                height: 300.0,
            },
            PIXEL,
        );
        assert!(input.headers_wanted().is_none());
        input.see(
            Area {
                x: 0.0,
                y: 2000.0,
                width: 400.0,
                height: 300.0,
            },
            PIXEL,
        );
        assert!(input.headers_wanted().is_some());
    }
}
