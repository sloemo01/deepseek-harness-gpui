//! Spreadsheet files in the sidebar preview: a read-only grid with a formula
//! bar, sheet tabs and zoom, after the FortuneSheet workbook of the original.

use std::cell::Cell as Slot;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use dsh_client_ui_sidebar_documentpreview::units::u164a::model::ExcelLimits;
use dsh_client_ui_sidebar_documentpreview::units::u164b::excel::{
    self, BorderValue, Cell, ExcelFailureCode, ExcelPreview, Sheet,
};
use dsh_client_ui_sidebar_documentpreview::units::u164b::excel_view::column_name;
use dsh_ui_prelude::{ActiveTheme, Localize, hint::Side, hint::hint, icon};
use gpui::{
    AnyElement, App, Bounds, ClipboardItem, ContentMask, Context, CursorStyle, FocusHandle, Font,
    FontStyle, FontWeight, Hsla, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels,
    Point, ScrollWheelEvent, SharedString, TextAlign, TextRun, Window, bounds, div, fill, point,
    prelude::*, px, rgb, rgba, size,
};
use serde_json::Value;

use super::file_image::{loading, status};
use super::{Hero, file_read, press};
use crate::transport;

/// Where the first cell starts: `rowHeaderWidth` and `columnHeaderHeight` less
/// the line they share with it.
const ROW_HEADER: f32 = 45.0;
const COLUMN_HEADER: f32 = 19.0;
/// `defaultcollen` and `defaultrowlen`; a line of one pixel follows each.
const COLUMN: f64 = 73.0;
const ROW: f64 = 19.0;
/// Text size in points where a cell names none.
const POINTS: f64 = 10.0;
/// Room below and after the last cell.
const MARGIN: f32 = 20.0;
const ZOOM_MIN: f32 = 0.1;
const ZOOM_MAX: f32 = 4.0;
const RATIOS: [f32; 9] = [4.0, 3.0, 2.0, 1.5, 1.0, 0.7, 0.5, 0.3, 0.1];
const ZOOM_MENU: &str = "sheet-zoom";
const LINE: u32 = 0xdfdfdf;
const EDGE: u32 = 0xd4d4d4;
const ACCENT: u32 = 0x0188fb;

/// Where a workbook was left: its sheet, zoom and each sheet's scroll.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Kept {
    active: usize,
    zoom: f32,
    scrolls: Vec<(f32, f32)>,
}

pub(super) struct SheetFile {
    pub(super) path: String,
    content: Content,
}

enum Content {
    Loading,
    Failed(ExcelFailureCode),
    Ready(Workbook),
}

struct Workbook {
    sheets: Vec<SheetView>,
    active: usize,
    zoom: f32,
    zoom_menu: bool,
    formulas: bool,
    /// Names of the content kinds the grid leaves out.
    unsupported: Vec<&'static str>,
    focus: FocusHandle,
    /// Sideways position of the sheet names.
    tabs: gpui::ScrollHandle,
    /// Where the grid was painted.
    area: Rc<Slot<Bounds<Pixels>>>,
    drag: Option<Drag>,
}

/// What a pressed pointer extends.
#[derive(Clone, Copy, PartialEq)]
enum Drag {
    Cells,
    Rows,
    Columns,
}

struct SheetView {
    grid: Rc<Grid>,
    scroll: (f32, f32),
    selection: Selection,
}

/// `anchor` is the cell the selection started from and `head` the other corner.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Selection {
    anchor: (usize, usize),
    head: (usize, usize),
}

impl Selection {
    fn cell(at: (usize, usize)) -> Self {
        Self {
            anchor: at,
            head: at,
        }
    }
}

/// Positions along one axis at 100%.
struct Axis {
    /// End of every row or column, after its line.
    ends: Vec<f32>,
    frozen: usize,
}

impl Axis {
    fn new(count: usize, frozen: i32, length: impl Fn(usize) -> Option<f64>) -> Self {
        let mut end = 0.0;
        let ends: Vec<f32> = (0..count)
            .map(|index| {
                end += length(index).map_or(0.0, |length| length as f32 + 1.0);
                end
            })
            .collect();
        let frozen = usize::try_from(frozen + 1).unwrap_or(0).min(count);
        Self { ends, frozen }
    }

    fn start(&self, index: usize) -> f32 {
        index.checked_sub(1).map_or(0.0, |last| self.ends[last])
    }

    fn total(&self) -> f32 {
        self.ends.last().copied().unwrap_or(0.0)
    }

    fn frozen_end(&self) -> f32 {
        self.start(self.frozen)
    }

    /// The index at `at`, or the nearest one.
    fn index(&self, at: f32) -> usize {
        self.ends
            .partition_point(|&end| end <= at)
            .min(self.ends.len().saturating_sub(1))
    }

    /// The index shown at `at`, a position in the view.
    fn index_in_view(&self, at: f32, scroll: f32) -> usize {
        let frozen = self.frozen_end();
        self.index(if at < frozen { at } else { at + scroll }.max(0.0))
    }

    /// Largest scroll of a view `view` long.
    fn limit(&self, view: f32) -> f32 {
        (self.total() + MARGIN - view).max(0.0)
    }

    /// Scroll closest to `scroll` that shows `index` whole.
    fn revealed(&self, index: usize, scroll: f32, view: f32) -> f32 {
        if index < self.frozen {
            return scroll;
        }
        let (start, end) = (self.start(index), self.ends[index]);
        scroll
            .max(end - view)
            .min(start - self.frozen_end())
            .max(0.0)
    }

    /// The nearest index after `from` in steps of `by` that has a size.
    fn step(&self, from: usize, by: isize) -> usize {
        let mut at = from;
        while let Some(next) = at.checked_add_signed(by).filter(|at| *at < self.ends.len()) {
            at = next;
            if self.ends[at] > self.start(at) {
                return at;
            }
        }
        from
    }

    /// Frozen and scrolled parts: their indices, and how far they are moved.
    fn bands(&self, scroll: f32, view: f32) -> [(Range<usize>, f32, Range<f32>); 2] {
        let frozen = self.frozen_end().min(view);
        let first = self.index(frozen + scroll).max(self.frozen);
        let last = (self.index(view + scroll) + 1).max(first);
        [
            (0..self.frozen, 0.0, 0.0..frozen),
            (first..last, -scroll, frozen..view),
        ]
    }
}

/// One sheet prepared for painting.
struct Grid {
    name: SharedString,
    rows: Axis,
    columns: Axis,
    cells: HashMap<(usize, usize), Cell>,
    /// Last cell of the merged range that starts at the key.
    merges: HashMap<(usize, usize), (usize, usize)>,
    /// First cell of the merged range that covers the key.
    merged: HashMap<(usize, usize), (usize, usize)>,
    borders: HashMap<(usize, usize), BorderValue>,
    lines: bool,
}

impl Grid {
    fn new(sheet: Sheet) -> Self {
        let config = sheet.config;
        let frozen = sheet.frozen.map_or((-1, -1), |frozen| {
            (frozen.range.row_focus, frozen.range.column_focus)
        });
        let length = |sizes: &std::collections::BTreeMap<usize, f64>, index: usize, standard| {
            sizes.get(&index).copied().unwrap_or(standard)
        };
        let row = sheet.default_row_height.unwrap_or(ROW);
        let column = sheet.default_col_width.unwrap_or(COLUMN);
        let rows = Axis::new(sheet.row.max(1), frozen.0, |index| {
            (!config.rowhidden.contains_key(&index)).then(|| length(&config.rowlen, index, row))
        });
        let columns = Axis::new(sheet.column.max(1), frozen.1, |index| {
            (!config.colhidden.contains_key(&index))
                .then(|| length(&config.columnlen, index, column))
        });
        let mut merges = HashMap::new();
        let mut merged = HashMap::new();
        for range in config.merge.values() {
            let last = (
                (range.r + range.rs.max(1) - 1).min(rows.ends.len() - 1),
                (range.c + range.cs.max(1) - 1).min(columns.ends.len() - 1),
            );
            merges.insert((range.r, range.c), last);
            for r in range.r..=last.0 {
                for c in range.c..=last.1 {
                    merged.insert((r, c), (range.r, range.c));
                }
            }
        }
        Self {
            name: sheet.name.into(),
            rows,
            columns,
            cells: sheet
                .celldata
                .into_iter()
                .map(|cell| ((cell.r, cell.c), cell.v))
                .collect(),
            merges,
            merged,
            borders: config
                .border_info
                .into_iter()
                .map(|border| {
                    let value = border.value;
                    ((value.row_index, value.col_index), value)
                })
                .collect(),
            lines: sheet.show_grid_lines,
        }
    }

    /// First and last cell of what is selected, with merged ranges whole.
    fn range(&self, selection: Selection) -> ((usize, usize), (usize, usize)) {
        let (a, b) = (selection.anchor, selection.head);
        let mut first = (a.0.min(b.0), a.1.min(b.1));
        let mut last = (a.0.max(b.0), a.1.max(b.1));
        loop {
            let before = (first, last);
            for (&start, &end) in &self.merges {
                let apart =
                    start.0 > last.0 || end.0 < first.0 || start.1 > last.1 || end.1 < first.1;
                if !apart {
                    first = (first.0.min(start.0), first.1.min(start.1));
                    last = (last.0.max(end.0), last.1.max(end.1));
                }
            }
            if (first, last) == before {
                return before;
            }
        }
    }

    /// `A1`, or `A1:B2` for more than one cell.
    fn range_name(&self, selection: Selection) -> String {
        let (first, last) = self.range(selection);
        let name = |(r, c): (usize, usize)| format!("{}{}", column_name(c), r + 1);
        if first == last || self.merges.get(&first) == Some(&last) {
            name(first)
        } else {
            format!("{}:{}", name(first), name(last))
        }
    }

    /// Displayed values of the selection, as tab separated lines.
    fn copied(&self, selection: Selection) -> String {
        let (first, last) = self.range(selection);
        (first.0..=last.0)
            .filter(|&r| self.rows.ends[r] > self.rows.start(r))
            .map(|r| {
                (first.1..=last.1)
                    .filter(|&c| self.columns.ends[c] > self.columns.start(c))
                    .map(|c| self.cells.get(&(r, c)).map(shown).unwrap_or_default())
                    .collect::<Vec<_>>()
                    .join("\t")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn scalar(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Bool(true) => "TRUE".into(),
        Value::Bool(false) => "FALSE".into(),
        Value::Null => String::new(),
        // Whole numbers without a fraction.
        Value::Number(number) => number
            .as_f64()
            .map_or_else(|| number.to_string(), |number| number.to_string()),
        value => value.to_string(),
    }
}

fn rich(cell: &Cell) -> Option<String> {
    let segments = cell.ct.as_ref()?.s.as_ref()?;
    Some(segments.iter().map(|segment| segment.v.as_str()).collect())
}

/// Text of a cell in the grid.
fn shown(cell: &Cell) -> String {
    rich(cell)
        .or_else(|| cell.m.clone())
        .or_else(|| cell.v.as_ref().map(scalar))
        .unwrap_or_default()
}

/// Text of a cell in the formula bar.
fn source(cell: &Cell) -> String {
    cell.f
        .clone()
        .or_else(|| rich(cell))
        .or_else(|| cell.v.as_ref().map(scalar))
        .unwrap_or_default()
}

/// `#rgb`, `#rrggbb` and `rgb(r, g, b)`.
fn color(css: &str) -> Option<Hsla> {
    let css = css.trim();
    if let Some(hex) = css.strip_prefix('#') {
        let value = u32::from_str_radix(hex, 16).ok()?;
        return match hex.len() {
            3 => {
                let wide = |shift: u32| ((value >> shift) & 0xf) * 0x11;
                Some(rgb(wide(8) << 16 | wide(4) << 8 | wide(0)).into())
            }
            6 => Some(rgb(value).into()),
            _ => None,
        };
    }
    let mut parts = css
        .strip_prefix("rgb(")?
        .strip_suffix(')')?
        .split(',')
        .map(|part| part.trim().parse::<u8>().ok());
    let mut next = || parts.next().flatten().map(u32::from);
    Some(rgb(next()? << 16 | next()? << 8 | next()?).into())
}

fn font(family: &SharedString, bold: Option<u8>, italic: Option<u8>) -> Font {
    Font {
        weight: if bold == Some(1) {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        },
        style: if italic == Some(1) {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        },
        ..gpui::font(family.clone())
    }
}

fn run(len: usize, font: Font, color: Hsla, under: Option<u8>, struck: Option<u8>) -> TextRun {
    TextRun {
        len,
        font,
        color,
        background_color: None,
        underline: under
            .filter(|under| *under != 0)
            .map(|_| gpui::UnderlineStyle {
                thickness: px(1.0),
                color: Some(color),
                wavy: false,
            }),
        strikethrough: struck
            .filter(|struck| *struck != 0)
            .map(|_| gpui::StrikethroughStyle {
                thickness: px(1.0),
                color: Some(color),
            }),
    }
}

/// Paints one sheet. Lengths in `grid` and `scroll` are at 100%.
struct Painter<'a> {
    grid: &'a Grid,
    family: &'a SharedString,
    zoom: f32,
    scroll: (f32, f32),
    selection: Selection,
    /// Whole grid with its headers.
    area: Bounds<Pixels>,
}

impl Painter<'_> {
    /// View length available to cells at 100%.
    fn view(&self) -> (f32, f32) {
        (
            (f32::from(self.area.size.width) - ROW_HEADER).max(0.0) / self.zoom,
            (f32::from(self.area.size.height) - COLUMN_HEADER).max(0.0) / self.zoom,
        )
    }

    fn x(&self, at: f32) -> Pixels {
        self.area.left() + px(ROW_HEADER + (at * self.zoom).round())
    }

    fn y(&self, at: f32) -> Pixels {
        self.area.top() + px(COLUMN_HEADER + (at * self.zoom).round())
    }

    /// Area of a range of cells moved by `by`, with its lines.
    fn cells(&self, first: (usize, usize), last: (usize, usize), by: (f32, f32)) -> Bounds<Pixels> {
        let (rows, columns) = (&self.grid.rows, &self.grid.columns);
        Bounds::from_corners(
            point(
                self.x(columns.start(first.1) + by.0),
                self.y(rows.start(first.0) + by.1),
            ),
            point(
                self.x(columns.ends[last.1] + by.0),
                self.y(rows.ends[last.0] + by.1),
            ),
        )
    }

    fn paint(&self, window: &mut Window, cx: &mut App) {
        window.paint_quad(fill(self.area, gpui::white()));
        let view = self.view();
        let rows = self.grid.rows.bands(self.scroll.1, view.1);
        let columns = self.grid.columns.bands(self.scroll.0, view.0);
        for (row_range, down, tall) in &rows {
            for (column_range, across, wide) in &columns {
                let mask = Bounds::from_corners(
                    point(self.x(wide.start), self.y(tall.start)),
                    point(self.x(wide.end), self.y(tall.end)),
                );
                if row_range.is_empty() || column_range.is_empty() || mask.is_empty() {
                    continue;
                }
                window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
                    self.pane(row_range, column_range, (*across, *down), window, cx);
                });
            }
        }
        self.headers(&rows, &columns, window, cx);
    }

    fn pane(
        &self,
        rows: &Range<usize>,
        columns: &Range<usize>,
        by: (f32, f32),
        window: &mut Window,
        cx: &mut App,
    ) {
        let grid = self.grid;
        // Cells in view, merged ranges once and whole.
        let mut shown_cells = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for r in rows.clone() {
            for c in columns.clone() {
                let first = grid.merged.get(&(r, c)).copied().unwrap_or((r, c));
                let last = grid.merges.get(&first).copied().unwrap_or(first);
                if first != last && !seen.insert(first) {
                    continue;
                }
                let area = self.cells(first, last, by);
                if !area.is_empty() {
                    shown_cells.push((first, last, area));
                }
            }
        }
        for (first, _, area) in &shown_cells {
            let paint = grid
                .cells
                .get(first)
                .and_then(|cell| color(cell.bg.as_deref()?));
            if let Some(paint) = paint {
                window.paint_quad(fill(*area, paint));
            }
            if grid.lines && paint.is_none() {
                let line = Hsla::from(rgb(LINE));
                for edge in [right(*area, 1.0), bottom(*area, 1.0)] {
                    window.paint_quad(fill(edge, line));
                }
            }
        }
        for (first, last, area) in &shown_cells {
            if let Some(cell) = grid.cells.get(first) {
                self.text(cell, *first, *last, *area, window, cx);
            }
        }
        for r in rows.clone() {
            for c in columns.clone() {
                let Some(border) = grid.borders.get(&(r, c)) else {
                    continue;
                };
                let area = self.cells((r, c), (r, c), by);
                // A border lies on the line between two cells.
                let up = bounds(area.origin - point(px(1.0), px(1.0)), area.size);
                let edges: [(_, _, fn(_, _) -> _); 4] = [
                    (&border.t, up, top),
                    (&border.l, up, left),
                    (&border.b, area, bottom),
                    (&border.r, area, right),
                ];
                for (edge, along, place) in edges {
                    let Some(edge) = edge else { continue };
                    // FortuneSheet numbers medium lines 8 to 12 and thick ones 13.
                    let wide = match edge.style {
                        0 => continue,
                        8..=12 => 2.0,
                        13 => 3.0,
                        _ => 1.0,
                    };
                    let on = place(along, wide);
                    let ink = color(&edge.color).unwrap_or_else(gpui::black);
                    window.paint_quad(fill(on, ink));
                }
            }
        }
        self.selected(by, window);
    }

    fn selected(&self, by: (f32, f32), window: &mut Window) {
        let (first, last) = self.grid.range(self.selection);
        let mut area = self.cells(first, last, by);
        area.origin -= point(px(1.0), px(1.0));
        area.size = area.size + size(px(1.0), px(1.0));
        let focus = self.selection.anchor;
        let start = self.grid.merged.get(&focus).copied().unwrap_or(focus);
        let end = self.grid.merges.get(&start).copied().unwrap_or(start);
        let mut focused = self.cells(start, end, by);
        focused.size = focused.size - size(px(1.0), px(1.0));
        window.paint_quad(fill(focused, rgba(0x0050d026)));
        let accent = Hsla::from(rgb(ACCENT));
        window.paint_quad(gpui::quad(
            area,
            px(0.0),
            rgba(0x0188fb26),
            px(1.0),
            accent,
            gpui::BorderStyle::Solid,
        ));
        let corner = area.bottom_right() - point(px(3.0), px(3.0));
        window.paint_quad(gpui::quad(
            bounds(corner, size(px(8.0), px(8.0))),
            px(0.0),
            accent,
            px(1.0),
            gpui::white(),
            gpui::BorderStyle::Solid,
        ));
    }

    /// Text of a cell inside `area`.
    fn text(
        &self,
        cell: &Cell,
        first: (usize, usize),
        last: (usize, usize),
        area: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let text = shown(cell);
        if text.is_empty() {
            return;
        }
        let points = cell.fs.unwrap_or(POINTS);
        let letters = px(points as f32 * 4.0 / 3.0 * self.zoom);
        let ink = |css: &Option<String>| css.as_deref().and_then(color);
        let base = ink(&cell.fc).unwrap_or_else(gpui::black);
        let runs = match cell.ct.as_ref().and_then(|kind| kind.s.as_ref()) {
            Some(segments) => segments
                .iter()
                .filter(|segment| !segment.v.is_empty())
                .map(|segment| {
                    run(
                        segment.v.len(),
                        font(self.family, segment.bl.or(cell.bl), segment.it.or(cell.it)),
                        ink(&segment.fc).unwrap_or(base),
                        segment.un.or(cell.un),
                        segment.cl.or(cell.cl),
                    )
                })
                .collect(),
            None => vec![run(
                text.len(),
                font(self.family, cell.bl, cell.it),
                base,
                cell.un,
                cell.cl,
            )],
        };
        let wraps = cell.tb.as_deref() == Some("2");
        let room = (area.size.width - px(5.0)).max(px(1.0));
        let Ok(lines) = window.text_system().shape_text(
            text.into(),
            letters,
            &runs,
            wraps.then_some(room),
            None,
        ) else {
            return;
        };
        let line = (letters * 1.2).round();
        let tall = lines
            .iter()
            .fold(px(0.0), |tall, text| tall + text.size(line).height);
        let number = cell.ct.as_ref().is_some_and(|kind| kind.t == "n");
        let side = match cell.ht {
            Some(0) => TextAlign::Center,
            Some(2) => TextAlign::Right,
            None if number => TextAlign::Right,
            _ => TextAlign::Left,
        };
        let spare = area.size.height - px(1.0) - tall;
        let mut y = area.top()
            + match cell.vt {
                Some(1) => px(1.0),
                Some(2) => spare - px(1.0),
                _ => (spare / 2.0).round(),
            };
        let clip = if cell.tb.as_deref() == Some("1") && side == TextAlign::Left && first == last {
            self.overflow(first, area)
        } else {
            area
        };
        window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
            for shaped in lines {
                let spare = room - shaped.width();
                let x = area.left()
                    + px(2.0)
                    + match side {
                        TextAlign::Left => px(0.0),
                        TextAlign::Center => spare / 2.0,
                        TextAlign::Right => spare,
                    };
                let origin = point(x, y);
                let _ = shaped.paint(origin, line, TextAlign::Left, None, window, cx);
                y += shaped.size(line).height;
            }
        });
    }

    /// `area` grown over the empty cells after it.
    fn overflow(&self, (row, column): (usize, usize), area: Bounds<Pixels>) -> Bounds<Pixels> {
        let grid = self.grid;
        let empty = |column: &usize| {
            let at = (row, *column);
            !grid.merged.contains_key(&at)
                && grid
                    .cells
                    .get(&at)
                    .is_none_or(|cell| shown(cell).is_empty())
        };
        let end = (column + 1..grid.columns.ends.len())
            .take_while(empty)
            .last()
            .unwrap_or(column);
        let more = grid.columns.ends[end] - grid.columns.ends[column];
        Bounds {
            size: size(area.size.width + px(more * self.zoom), area.size.height),
            ..area
        }
    }

    fn headers(
        &self,
        rows: &[(Range<usize>, f32, Range<f32>); 2],
        columns: &[(Range<usize>, f32, Range<f32>); 2],
        window: &mut Window,
        cx: &mut App,
    ) {
        let line = Hsla::from(rgb(LINE));
        let (first, last) = self.grid.range(self.selection);
        let (left_edge, top_edge) = (self.area.left(), self.area.top());
        let letters = px(POINTS as f32 * 4.0 / 3.0);
        let label = |text: String, area: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
            let text = SharedString::from(text);
            let runs = [run(
                text.len(),
                font(self.family, None, None),
                gpui::black(),
                None,
                None,
            )];
            let shaped = window.text_system().shape_line(text, letters, &runs, None);
            let x = area.left() + ((area.size.width - shaped.width) / 2.0).round();
            let y = area.top() + ((area.size.height - px(16.0)) / 2.0).round();
            let _ = shaped.paint(point(x, y), px(16.0), window, cx);
        };
        let mut header =
            |area: Bounds<Pixels>, text: String, chosen: bool, along: bool, cx: &mut App| {
                if area.is_empty() {
                    return;
                }
                if chosen {
                    window.paint_quad(fill(area, rgba(0x4c4c4c1a)));
                }
                for edge in [right(area, 1.0), bottom(area, 1.0)] {
                    window.paint_quad(fill(edge, line));
                }
                if chosen {
                    let inner = if along {
                        bottom(area, 1.0)
                    } else {
                        right(area, 1.0)
                    };
                    window.paint_quad(fill(inner, rgb(0x5e5e5e)));
                }
                label(text, area, window, cx);
            };
        for (range, by, shown) in columns {
            for c in range.clone() {
                let start = (self.grid.columns.start(c) + by).max(shown.start);
                let end = self.grid.columns.ends[c] + by;
                let area = Bounds::from_corners(
                    point(self.x(start), top_edge),
                    point(self.x(end), top_edge + px(COLUMN_HEADER)),
                );
                header(
                    area,
                    column_name(c),
                    (first.1..=last.1).contains(&c),
                    true,
                    cx,
                );
            }
        }
        for (range, by, shown) in rows {
            for r in range.clone() {
                let start = (self.grid.rows.start(r) + by).max(shown.start);
                let end = self.grid.rows.ends[r] + by;
                let area = Bounds::from_corners(
                    point(left_edge, self.y(start)),
                    point(left_edge + px(ROW_HEADER), self.y(end)),
                );
                header(
                    area,
                    (r + 1).to_string(),
                    (first.0..=last.0).contains(&r),
                    false,
                    cx,
                );
            }
        }
        let corner = bounds(self.area.origin, size(px(ROW_HEADER), px(COLUMN_HEADER)));
        window.paint_quad(fill(corner, gpui::white()));
        for edge in [right(corner, 1.0), bottom(corner, 1.0)] {
            window.paint_quad(fill(edge, line));
        }
    }
}

fn left(area: Bounds<Pixels>, wide: f32) -> Bounds<Pixels> {
    bounds(area.origin, size(px(wide), area.size.height))
}

fn top(area: Bounds<Pixels>, wide: f32) -> Bounds<Pixels> {
    bounds(area.origin, size(area.size.width, px(wide)))
}

fn right(area: Bounds<Pixels>, wide: f32) -> Bounds<Pixels> {
    let origin = point(area.right() - px(wide), area.top());
    bounds(origin, size(px(wide), area.size.height))
}

fn bottom(area: Bounds<Pixels>, wide: f32) -> Bounds<Pixels> {
    let origin = point(area.left(), area.bottom() - px(wide));
    bounds(origin, size(area.size.width, px(wide)))
}

impl SheetFile {
    pub(super) fn kept(&self) -> Option<Kept> {
        let Content::Ready(book) = &self.content else {
            return None;
        };
        Some(Kept {
            active: book.active,
            zoom: book.zoom,
            scrolls: book.sheets.iter().map(|sheet| sheet.scroll).collect(),
        })
    }
}

impl Workbook {
    /// Go back to where `kept` was taken, as far as the file still reaches.
    fn restore(&mut self, kept: &Kept) {
        self.zoom = kept.zoom;
        self.active = kept.active.min(self.sheets.len() - 1);
        for (sheet, &(x, y)) in self.sheets.iter_mut().zip(&kept.scrolls) {
            sheet.scroll = (x.min(sheet.grid.columns.limit(1.0)), y.min(sheet.grid.rows.limit(1.0)));
        }
    }

    fn new(preview: ExcelPreview, cx: &App) -> Option<Self> {
        let formulas = preview
            .sheets
            .iter()
            .any(|sheet| sheet.celldata.iter().any(|cell| cell.v.f.is_some()));
        let unsupported = preview
            .unsupported_features
            .iter()
            .map(|feature| feature.as_str())
            .collect();
        let mut sheets: Vec<Sheet> = preview.sheets;
        sheets.retain(|sheet| sheet.hide == 0);
        sheets.sort_by_key(|sheet| sheet.order);
        let active = sheets.iter().position(|sheet| sheet.status == 1);
        let sheets: Vec<SheetView> = sheets
            .into_iter()
            .map(|sheet| SheetView {
                grid: Rc::new(Grid::new(sheet)),
                scroll: (0.0, 0.0),
                selection: Selection::cell((0, 0)),
            })
            .collect();
        (!sheets.is_empty()).then(|| Self {
            sheets,
            active: active.unwrap_or(0),
            zoom: 1.0,
            zoom_menu: false,
            formulas,
            unsupported,
            focus: cx.focus_handle(),
            tabs: gpui::ScrollHandle::new(),
            area: Rc::default(),
            drag: None,
        })
    }

    /// View length available to cells at 100%.
    fn view(&self) -> (f32, f32) {
        let area = self.area.get().size;
        (
            (f32::from(area.width) - ROW_HEADER).max(1.0) / self.zoom,
            (f32::from(area.height) - COLUMN_HEADER).max(1.0) / self.zoom,
        )
    }

    fn scroll_to(&mut self, to: (f32, f32)) {
        let view = self.view();
        let sheet = &mut self.sheets[self.active];
        sheet.scroll = (
            to.0.clamp(0.0, sheet.grid.columns.limit(view.0)),
            to.1.clamp(0.0, sheet.grid.rows.limit(view.1)),
        );
    }

    fn set_zoom(&mut self, zoom: f32) {
        self.zoom = ((zoom * 100.0).round() / 100.0).clamp(ZOOM_MIN, ZOOM_MAX);
        let scroll = self.sheets[self.active].scroll;
        self.scroll_to(scroll);
    }

    /// The row and column at `at`, and what a press there selects.
    fn hit(&self, at: Point<Pixels>) -> ((usize, usize), Drag) {
        let at = at - self.area.get().origin;
        let (x, y) = (f32::from(at.x), f32::from(at.y));
        let sheet = &self.sheets[self.active];
        let cell = (
            sheet
                .grid
                .rows
                .index_in_view((y - COLUMN_HEADER) / self.zoom, sheet.scroll.1),
            sheet
                .grid
                .columns
                .index_in_view((x - ROW_HEADER) / self.zoom, sheet.scroll.0),
        );
        let kind = if y < COLUMN_HEADER {
            Drag::Columns
        } else if x < ROW_HEADER {
            Drag::Rows
        } else {
            Drag::Cells
        };
        (cell, kind)
    }

    fn press(&mut self, event: &MouseDownEvent) {
        let (at, kind) = self.hit(event.position);
        let corner = self.area.get().origin + point(px(ROW_HEADER), px(COLUMN_HEADER));
        let sheet = &mut self.sheets[self.active];
        let end = (
            sheet.grid.rows.ends.len() - 1,
            sheet.grid.columns.ends.len() - 1,
        );
        if event.position.x < corner.x && event.position.y < corner.y {
            (sheet.selection, self.drag) = (
                Selection {
                    anchor: (0, 0),
                    head: end,
                },
                None,
            );
            return;
        }
        let anchor = if event.modifiers.shift {
            sheet.selection.anchor
        } else {
            at
        };
        self.drag = Some(kind);
        sheet.selection = match kind {
            Drag::Cells => Selection { anchor, head: at },
            Drag::Rows => Selection {
                anchor: (anchor.0, 0),
                head: (at.0, end.1),
            },
            Drag::Columns => Selection {
                anchor: (0, anchor.1),
                head: (end.0, at.1),
            },
        };
    }

    /// Extend the selection to `at`. Returns whether it changed.
    fn drag_to(&mut self, at: Point<Pixels>) -> bool {
        let Some(kind) = self.drag else {
            return false;
        };
        let (at, _) = self.hit(at);
        let view = self.view();
        let sheet = &mut self.sheets[self.active];
        let before = (sheet.selection, sheet.scroll);
        if kind != Drag::Columns {
            sheet.selection.head.0 = at.0;
            sheet.scroll.1 = sheet.grid.rows.revealed(at.0, sheet.scroll.1, view.1);
        }
        if kind != Drag::Rows {
            sheet.selection.head.1 = at.1;
            sheet.scroll.0 = sheet.grid.columns.revealed(at.1, sheet.scroll.0, view.0);
        }
        (sheet.selection, sheet.scroll) != before
    }

    fn arrow(&mut self, rows: isize, columns: isize, extend: bool) {
        let view = self.view();
        let sheet = &mut self.sheets[self.active];
        let grid = &sheet.grid;
        let from = if extend {
            sheet.selection.head
        } else {
            sheet.selection.anchor
        };
        // Leaving a merged range starts from its far side.
        let first = grid.merged.get(&from).copied().unwrap_or(from);
        let last = grid.merges.get(&first).copied().unwrap_or(first);
        let side = |by: isize, first: usize, last: usize| if by > 0 { last } else { first };
        let mut to = from;
        if rows != 0 {
            to.0 = grid.rows.step(side(rows, first.0, last.0), rows);
        }
        if columns != 0 {
            to.1 = grid.columns.step(side(columns, first.1, last.1), columns);
        }
        sheet.scroll = (
            grid.columns.revealed(to.1, sheet.scroll.0, view.0),
            grid.rows.revealed(to.0, sheet.scroll.1, view.1),
        );
        if extend {
            sheet.selection.head = to;
        } else {
            let start = grid.merged.get(&to).copied().unwrap_or(to);
            sheet.selection = Selection::cell(start);
        }
    }
}

impl Hero {
    pub(super) fn load_sheet_file(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(session) = self.file_scope() else {
            return;
        };
        let sheets = &mut self.panels.sheets;
        if !sheets.iter().any(|sheet| sheet.path == path) {
            sheets.push(SheetFile {
                path: path.clone(),
                content: Content::Loading,
            });
        }
        cx.notify();
        cx.spawn(async move |hero, cx| {
            let preview = match transport::read_file_bytes(&session, &path).await {
                Ok(data) => excel::excel_format(&path)
                    .and_then(|format| excel::convert_excel(&data, format, ExcelLimits::default()))
                    .map_err(|error| error.code),
                Err(error) => {
                    log::warn!("{error}");
                    Err(ExcelFailureCode::Invalid)
                }
            };
            let _ = hero.update(cx, |hero, cx| {
                let content = match preview {
                    Ok(preview) => Workbook::new(preview, cx)
                        .map_or(Content::Failed(ExcelFailureCode::Invalid), Content::Ready),
                    Err(code) => Content::Failed(code),
                };
                let mut content = content;
                let open = &mut hero.panels.sheets;
                if let Some(file) = open.iter_mut().find(|file| file.path == path) {
                    if let (Content::Loading, Content::Ready(book)) = (&file.content, &mut content)
                        && let Some(super::file_read::Kept::Sheet(kept)) = hero.panels.places.get(&path)
                    {
                        book.restore(kept);
                    }
                    file.content = content;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn workbook(&mut self, path: &str) -> Option<&mut Workbook> {
        let files = &mut self.panels.sheets;
        match &mut files.iter_mut().find(|file| file.path == path)?.content {
            Content::Ready(book) => Some(book),
            _ => None,
        }
    }

    /// Change the open workbook at `path` and draw it again.
    fn with_workbook(
        &mut self,
        path: &str,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Workbook),
    ) {
        if let Some(book) = self.workbook(path) {
            change(book);
            cx.notify();
        }
    }

    fn sheet_key(&mut self, path: &str, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let keys = &event.keystroke;
        let command = keys.modifiers.platform || keys.modifiers.control;
        if command {
            if keys.key == "c"
                && let Some(book) = self.workbook(path)
            {
                let sheet = &book.sheets[book.active];
                let text = sheet.grid.copied(sheet.selection);
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                cx.stop_propagation();
            }
            return;
        }
        let (rows, columns) = match keys.key.as_str() {
            "up" => (-1, 0),
            "down" | "enter" => (1, 0),
            "left" => (0, -1),
            "right" | "tab" => (0, 1),
            _ => return,
        };
        let extend = keys.modifiers.shift && !matches!(keys.key.as_str(), "enter" | "tab");
        self.with_workbook(path, cx, |book| book.arrow(rows, columns, extend));
        cx.stop_propagation();
    }

    pub(super) fn sheet_file_body(&self, path: &str, cx: &mut Context<Self>) -> AnyElement {
        let content = self
            .panels
            .sheets
            .iter()
            .find(|file| file.path == path)
            .map(|file| &file.content);
        let book = match content {
            Some(Content::Ready(book)) => book,
            Some(Content::Failed(code)) => {
                let retry = path.to_owned();
                return status(cx)
                    .flex_row()
                    .gap(px(8.0))
                    .p(px(16.0))
                    .text_size(px(14.0))
                    .child(div().min_w_0().child(cx.t("sidebarExcel", code.as_str())))
                    .child(
                        file_read::action("sheet-retry", cx.t("sidebarExcel", "retry"), cx)
                            .on_click(cx.listener(move |hero, _, _, cx| {
                                hero.panels.sheets.retain(|file| file.path != retry);
                                hero.load_sheet_file(retry.clone(), cx);
                            })),
                    )
                    .into_any_element();
            }
            _ => return loading(cx.t("sidebarExcel", "loading"), cx),
        };
        let sheet = &book.sheets[book.active];
        let (grid, area) = (sheet.grid.clone(), book.area.clone());
        let (zoom, scroll, selection) = (book.zoom, sheet.scroll, sheet.selection);
        let family = cx.theme().typography.text_family.clone();
        let key = path.to_owned();
        let (pressed, moved, released, wheeled, pinched, typed) =
            (key.clone(), key.clone(), key.clone(), key.clone(), key.clone(), key);
        let focus = book.focus.clone();
        let view = div()
            .id("sheet-grid")
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .track_focus(&book.focus)
            .cursor(CursorStyle::Arrow)
            .on_key_down(cx.listener(move |hero, event, _, cx| hero.sheet_key(&typed, event, cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |hero, event: &MouseDownEvent, window, cx| {
                    window.focus(&focus);
                    hero.with_workbook(&pressed, cx, |book| book.press(event));
                }),
            )
            .on_mouse_move(cx.listener(move |hero, event: &MouseMoveEvent, _, cx| {
                let Some(book) = hero.workbook(&moved) else {
                    return;
                };
                if event.pressed_button != Some(MouseButton::Left) {
                    book.drag = None;
                } else if book.drag_to(event.position) {
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |hero, _, _, _| {
                    if let Some(book) = hero.workbook(&released) {
                        book.drag = None;
                    }
                }),
            )
            .on_pinch(cx.listener(move |hero, event: &gpui::PinchEvent, _, cx| {
                hero.with_workbook(&pinched, cx, |book| book.set_zoom(book.zoom * (1.0 + event.delta)));
                cx.stop_propagation();
            }))
            .on_scroll_wheel(
                cx.listener(move |hero, event: &ScrollWheelEvent, window, cx| {
                    let delta = event.delta.pixel_delta(window.line_height());
                    let (x, y) = (f32::from(delta.x), f32::from(delta.y));
                    hero.with_workbook(&wheeled, cx, |book| {
                        if event.modifiers.control || event.modifiers.platform {
                            let step = if y > 0.0 { 0.1 } else { -0.1 };
                            return book.set_zoom(book.zoom + step);
                        }
                        let from = book.sheets[book.active].scroll;
                        book.scroll_to((from.0 - x / book.zoom, from.1 - y / book.zoom));
                    });
                    cx.stop_propagation();
                }),
            )
            .child(
                gpui::canvas(
                    |_, _, _| {},
                    move |place, _, window, cx| {
                        area.set(place);
                        let painter = Painter {
                            grid: &grid,
                            family: &family,
                            zoom,
                            scroll,
                            selection,
                            area: place,
                        };
                        let mask = ContentMask { bounds: place };
                        window.with_content_mask(Some(mask), |window| painter.paint(window, cx));
                    },
                )
                .absolute()
                .inset_0(),
            );
        // The grid is white in both appearances.
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .bg(gpui::white())
            .text_color(gpui::black())
            .children(self.sheet_notice(book, cx))
            .child(self.formula_bar(book, cx))
            .child(view)
            .child(self.sheet_tabs(path, book, cx))
            .into_any_element()
    }

    /// Names the content the grid leaves out.
    fn sheet_notice(&self, book: &Workbook, cx: &App) -> Option<AnyElement> {
        if book.unsupported.is_empty() {
            return None;
        }
        let p = cx.theme().palette;
        let names: Vec<SharedString> = book
            .unsupported
            .iter()
            .map(|feature| cx.t("sidebarExcel", feature))
            .collect();
        let features = names.join(&cx.t("sidebarExcel", "featureSeparator"));
        let notice = cx.t_with(
            "sidebarExcel",
            "unsupportedNotice",
            &[("features", &features)],
        );
        Some(
            div()
                .flex()
                .flex_none()
                .items_start()
                .gap(px(8.0))
                .px(px(12.0))
                .py(px(8.0))
                .text_size(px(13.0))
                .line_height(px(19.5))
                .text_color(p.alias_state_warn_label)
                .bg(p.alias_bg_base)
                .child(
                    div().flex_none().mt(px(2.0)).child(
                        icon("warning-triangle-outline")
                            .size(16.0)
                            .color(p.alias_state_warn_label),
                    ),
                )
                .child(div().flex_1().min_w_0().child(notice))
                .into_any_element(),
        )
    }

    fn formula_bar(&self, book: &Workbook, cx: &App) -> gpui::Div {
        let sheet = &book.sheets[book.active];
        let focus = sheet.selection.anchor;
        let focus = sheet.grid.merged.get(&focus).copied().unwrap_or(focus);
        let text = sheet.grid.cells.get(&focus).map(source).unwrap_or_default();
        let warning = book.formulas.then(|| {
            let p = cx.theme().palette;
            let hover = p.alias_state_warn_tertiary;
            div()
                .id("sheet-formulas")
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(20.0))
                .rounded(px(dsh_ui_prelude::metrics::radius::SM))
                .hover(move |style| style.bg(hover))
                .child(
                    icon("warning-triangle-outline")
                        .size(14.0)
                        .color(p.alias_state_warn_label),
                )
                .child(
                    hint(
                        "sheet-formulas",
                        cx.t("sidebarExcel", "formulaWarning"),
                        Side::Bottom,
                    )
                    .delay(500)
                    .live(),
                )
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(29.0))
            .border_b_1()
            .border_color(rgb(EDGE))
            .text_size(px(14.0))
            .line_height(px(20.0))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .w(px(100.0))
                    .h_full()
                    .border_r_1()
                    .border_color(rgb(EDGE))
                    .child(sheet.grid.range_name(sheet.selection)),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .w(px(42.5))
                    .h_full()
                    .border_r_1()
                    .border_color(rgb(EDGE))
                    .italic()
                    .font_weight(FontWeight::MEDIUM)
                    .child("fx"),
            )
            .children(warning)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pl(px(if book.formulas { 4.0 } else { 2.0 }))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(SharedString::from(text.replace('\n', " "))),
            )
    }

    /// Sheet names and the zoom control.
    fn sheet_tabs(&self, path: &str, book: &Workbook, cx: &mut Context<Self>) -> gpui::Div {
        let bar = dsh_ui_prelude::touch::row(31.0);
        let tabs = book.sheets.iter().enumerate().map(|(index, sheet)| {
            let (chosen, path) = (index == book.active, path.to_owned());
            div()
                .id(("sheet-tab", index))
                .flex()
                .flex_none()
                .items_center()
                .h(px(bar - 2.0))
                .pt(px(2.0))
                .min_w(px(dsh_ui_prelude::touch::pick(30.0, 40.0)))
                .px(px(8.0))
                .border_r_1()
                .border_color(rgb(0xe0e0e0))
                .whitespace_nowrap()
                .text_color(rgb(if chosen { 0x222222 } else { 0x676464 }))
                .when(chosen, |tab| tab.bg(rgb(0xefefef)))
                .when(!chosen, |tab| tab.cursor_pointer())
                .hover(move |style| {
                    style
                        .bg(rgb(if chosen { 0xececec } else { 0xefefef }))
                        .text_color(rgb(if chosen { 0x222222 } else { 0x490500 }))
                })
                .on_click(cx.listener(move |hero, _, _, cx| {
                    hero.with_workbook(&path, cx, |book| {
                        (book.active, book.drag) = (index, None);
                    });
                }))
                .child(sheet.grid.name.clone())
        });
        let tabs: Vec<_> = tabs.collect();
        let button = |id: &'static str, up: bool, cx: &mut Context<Self>| {
            let path = path.to_owned();
            div()
                .id(id)
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(24.0))
                .hit_slop(px(dsh_ui_prelude::touch::pick(0.0, 8.0)), px(dsh_ui_prelude::touch::pick(0.0, 6.0)))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(0xefefef)))
                .child(div().w(px(11.0)).h(px(1.5)).bg(rgb(0x444444)))
                .when(up, |button| {
                    button.child(
                        div()
                            .absolute()
                            .left(px(11.25))
                            .top(px(6.5))
                            .w(px(1.5))
                            .h(px(11.0))
                            .bg(rgb(0x444444)),
                    )
                })
                .on_click(cx.listener(move |hero, _, _, cx| {
                    let step = if up { 0.1 } else { -0.1 };
                    hero.with_workbook(&path, cx, |book| book.set_zoom(book.zoom + step));
                }))
        };
        let percent = |zoom: f32| SharedString::from(format!("{}%", (zoom * 100.0).round()));
        let ratios = book.zoom_menu.then(|| {
            let closed = path.to_owned();
            let rows: Vec<_> = RATIOS
                .iter()
                .enumerate()
                .map(|(index, &ratio)| {
                    let path = path.to_owned();
                    div()
                        .id(("sheet-ratio", index))
                        .px(px(10.0))
                        .py(px(dsh_ui_prelude::touch::pick(0.0, 6.0)))
                        .cursor_pointer()
                        .hover(|style| style.bg(rgb(0xefefef)))
                        .on_click(cx.listener(move |hero, _, _, cx| {
                            hero.with_workbook(&path, cx, |book| {
                                book.set_zoom(ratio);
                                book.zoom_menu = false;
                            });
                        }))
                        .child(percent(ratio))
                })
                .collect();
            gpui::deferred(
                super::motion::menu("sheet-zoom-menu", div()
                    .absolute()
                    .occlude()
                    .bottom(px(bar - 1.0))
                    .left_0()
                    .w(px(56.0))
                    .py(px(10.0))
                    .rounded(px(6.0))
                    .bg(gpui::white())
                    .line_height(px(24.0))
                    .shadow(vec![gpui::BoxShadow {
                        color: gpui::black().opacity(0.2),
                        offset: point(px(2.0), px(2.0)),
                        blur_radius: px(10.0),
                        spread_radius: px(0.0),
                    }])
                    .children(rows)
                    .on_mouse_down_out(cx.listener(move |hero, event: &MouseDownEvent, _, cx| {
                        press::dismissed(ZOOM_MENU, event.position);
                        hero.with_workbook(&closed, cx, |book| book.zoom_menu = false);
                    }))),
            )
            .with_priority(2)
        });
        let toggled = path.to_owned();
        let (out, into) = (
            button("sheet-zoom-out", false, cx),
            button("sheet-zoom-in", true, cx),
        );
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(bar))
            .bg(rgb(0xfafafc))
            .text_size(px(13.0))
            .child(dsh_ui_prelude::edge_fade::strip(
                div().flex().flex_1().min_w_0(),
                div()
                    .id("sheet-tabs")
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .overflow_x_scroll()
                    .children(tabs),
                &book.tabs,
                rgb(0xfafafc),
            ))
            .child(out)
            .child(
                div()
                    .id("sheet-zoom")
                    .relative()
                    .flex()
                    .flex_none()
                    .justify_center()
                    .w(px(48.0))
                    .text_size(px(12.0))
                    .text_color(rgb(0x1e1e1f))
                    .cursor_pointer()
                    .on_click(cx.listener(move |hero, event, _, cx| {
                        if !press::closed_by(ZOOM_MENU, event) {
                            hero.with_workbook(&toggled, cx, |book| book.zoom_menu = true);
                        }
                    }))
                    .child(percent(book.zoom))
                    .children(ratios),
            )
            .child(into)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn axis() -> Axis {
        // 10 rows of 19px, the third hidden and the first frozen.
        Axis::new(10, 0, |index| (index != 2).then_some(19.0))
    }

    #[test]
    fn positions_skip_hidden_rows_and_keep_frozen_ones() {
        let axis = axis();
        assert_eq!(axis.total(), 180.0);
        assert_eq!(axis.index(40.0), 3);
        assert_eq!(axis.index_in_view(5.0, 60.0), 0);
        assert_eq!(axis.index_in_view(25.0, 60.0), 5);
        assert_eq!(axis.step(1, 1), 3);
        assert_eq!(axis.step(9, 1), 9);
    }

    #[test]
    fn a_row_below_the_view_is_scrolled_in() {
        let axis = axis();
        assert_eq!(axis.revealed(9, 0.0, 100.0), 80.0);
        assert_eq!(axis.revealed(1, 80.0, 100.0), 0.0);
        assert_eq!(axis.revealed(0, 80.0, 100.0), 80.0);
    }

    #[test]
    fn whole_numbers_have_no_fraction() {
        assert_eq!(scalar(&serde_json::json!(1500.0)), "1500");
        assert_eq!(scalar(&serde_json::json!(12.25)), "12.25");
    }

    #[test]
    fn colors_come_from_css() {
        assert_eq!(color("#fff"), Some(rgb(0xffffff).into()));
        assert_eq!(color("rgb(1, 2, 3)"), Some(rgb(0x010203).into()));
        assert_eq!(color("none"), None);
    }
}
