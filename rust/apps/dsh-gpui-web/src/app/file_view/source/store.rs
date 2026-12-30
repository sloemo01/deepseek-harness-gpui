//! What a previewed file needs to be drawn: the index of its rows, their
//! heights and colors. Large files are read and colored beside the drawing
//! thread, and a frame takes only the rows it shows.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ops::Range;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use gpui::{AnyElement, Context, IntoElement, ScrollHandle, SharedString, Styled, point, px};

use super::index::{Heights, Index};
use crate::app::Hero;
use crate::app::highlight::{self, Colorer, Span};
use crate::app::panels::LineMark;

/// Rows built beyond each side of the view.
const OVERSCAN: usize = 12;
/// The most rows one frame builds.
pub(in crate::app) const MAX_ROWS: usize = 400;
/// The view's height before it has been laid out.
const FIRST_VIEW: f32 = 1200.0;
/// Character cells per line assumed before the width is known. Narrow on
/// purpose: rows come out too tall, so a kept place is not cut short.
const GUESSED_CELLS: usize = 16;
/// Character cells and view height assumed for a file shown twice.
const SHARED_CELLS: usize = 80;
const SHARED_VIEW: f32 = 2000.0;
/// Files up to these sizes are done in the frame that shows them.
const INDEX_AT_ONCE: usize = 256 * 1024;
const COLOR_AT_ONCE: usize = highlight::MAX_HIGHLIGHT_BYTES;
/// Larger files are shown without colors.
const MAX_COLORED_BYTES: usize = 32 * 1024 * 1024;
/// Rows colored in one step, and how many steps are held.
const CHUNK: usize = 256;
pub(in crate::app) const CHUNKS_KEPT: usize = 16;

/// What the frame has to know.
pub(in crate::app) struct Ask<'a> {
    pub(in crate::app) text: &'a SharedString,
    pub(in crate::app) scroll: &'a ScrollHandle,
    /// Whether the lines are those of a `.diff` file.
    pub(in crate::app) diff: bool,
    pub(in crate::app) language: Option<&'static str>,
    pub(in crate::app) wrapped: bool,
    pub(in crate::app) line_height: f32,
    pub(in crate::app) padding: f32,
    /// Width of one character of the code font.
    pub(in crate::app) advance: f32,
    /// Number of the first line, and the width of one digit; zero without
    /// line numbers.
    pub(in crate::app) first: u64,
    pub(in crate::app) digit: f32,
    /// Width the rows do not have for text and digits.
    pub(in crate::app) chrome: f32,
    /// A line to bring to the top once.
    pub(in crate::app) mark: Option<&'a Rc<LineMark>>,
    /// A byte to bring into view, and whether it only has to be in it.
    pub(in crate::app) reveal: Option<(usize, bool)>,
    /// Two views of different sizes show the file.
    pub(in crate::app) shared: bool,
}

/// The rows one frame shows.
#[derive(Default)]
pub(in crate::app) struct Frame {
    /// `None` while the file is first read.
    pub(in crate::app) index: Option<Arc<Index>>,
    pub(in crate::app) rows: Range<usize>,
    /// Heights of what is left out above and below them.
    pub(in crate::app) above: f32,
    pub(in crate::app) below: f32,
    /// The tokens of each row, in the order of `rows`.
    pub(in crate::app) colors: Vec<Vec<Span>>,
    pub(in crate::app) gutter: f32,
    /// Whether the grammar failed on this file.
    pub(in crate::app) failed: bool,
    /// Whether drawn rows have to tell their height.
    pub(in crate::app) measures: bool,
    /// The size of the view this was built for.
    pub(in crate::app) used: gpui::Size<gpui::Pixels>,
}

struct Chunk {
    number: usize,
    rows: Vec<Vec<Span>>,
}

#[derive(Default)]
struct Colors {
    language: Option<&'static str>,
    /// The state before each step reached so far.
    states: Vec<Colorer>,
    chunks: VecDeque<Chunk>,
    wanted: Vec<usize>,
    working: bool,
    failed: bool,
    /// There is no grammar for this language.
    plain: bool,
}

impl Colors {
    /// Forget what depends on rows from `row` on.
    fn keep_before(&mut self, row: usize) {
        self.states.truncate(row / CHUNK + 1);
        self.chunks
            .retain(|chunk| (chunk.number + 1) * CHUNK <= row);
        self.failed = false;
    }

    fn row(&self, row: usize) -> Option<&Vec<Span>> {
        let chunk = self
            .chunks
            .iter()
            .find(|chunk| chunk.number == row / CHUNK)?;
        chunk.rows.get(row % CHUNK)
    }
}

struct ColorStep {
    index: Arc<Index>,
    number: usize,
    language: &'static str,
    state: Option<Colorer>,
}

struct Colored {
    index: Arc<Index>,
    number: usize,
    language: &'static str,
    before: Colorer,
    /// `None` when the grammar failed.
    after: Option<Colorer>,
    rows: Vec<Vec<Span>>,
}

impl ColorStep {
    fn run(self) -> Option<Colored> {
        let before = match self.state {
            Some(state) => state,
            None => Colorer::new(self.language)?,
        };
        let mut state = Some(before.clone());
        let end = self.index.count().min((self.number + 1) * CHUNK);
        let rows = (self.number * CHUNK..end)
            .map(|row| {
                // A line in parts is longer than any that is colored.
                if !self.index.whole(row) {
                    return Vec::new();
                }
                let spans = state
                    .as_mut()
                    .and_then(|state| state.line(self.index.with_break(row)));
                spans.unwrap_or_else(|| {
                    state = None;
                    Vec::new()
                })
            })
            .collect();
        Some(Colored {
            number: self.number,
            language: self.language,
            index: self.index,
            before,
            after: state,
            rows,
        })
    }
}

#[derive(Default)]
pub(in crate::app) struct Store {
    index: Option<Arc<Index>>,
    asked: SharedString,
    asked_diff: bool,
    building: bool,
    heights: Heights,
    /// Whether the width behind the heights is only assumed.
    guessed: bool,
    colors: Colors,
    /// Heights of drawn rows that differ from the counted ones.
    measured: Vec<(usize, usize)>,
    marked: Weak<LineMark>,
    padding: f32,
    line_height: f32,
    /// Whether a frame has placed the rows, so that the offset means a row.
    framed: bool,
}

fn same(a: &SharedString, b: &SharedString) -> bool {
    a.as_ptr() == b.as_ptr() && a.len() == b.len()
}

impl Store {
    fn current(&self) -> bool {
        self.index
            .as_ref()
            .is_some_and(|index| same(&index.text, &self.asked) && index.marked == self.asked_diff)
    }

    fn previous(&self) -> Option<(u64, SharedString)> {
        self.index
            .as_ref()
            .map(|index| (index.id, index.text.clone()))
    }

    /// The row at the top of the view and how far it is above it.
    fn top(&self, scroll: &ScrollHandle) -> Option<(usize, f32)> {
        let index = self.index.as_ref()?;
        let y = -f32::from(scroll.offset().y) - self.padding;
        if y <= 0.0 || self.line_height <= 0.0 || self.guessed || !self.framed {
            return None;
        }
        let row = self.heights.row_at(index, (y / self.line_height) as usize);
        Some((
            row,
            y - self.heights.before(index, row) as f32 * self.line_height,
        ))
    }

    fn hold(&self, scroll: &ScrollHandle, top: Option<(usize, f32)>) {
        let (Some(index), Some((row, within))) = (self.index.as_ref(), top) else {
            return;
        };
        let y = self.padding + self.heights.before(index, row) as f32 * self.line_height + within;
        scroll.set_offset(point(scroll.offset().x, px(-y)));
    }

    fn install(&mut self, index: Index, scroll: Option<&ScrollHandle>) {
        let old = self.index.as_ref().map(|old| (old.id, old.count()));
        match old {
            Some((id, count)) if index.extends == Some(id) => {
                self.colors.keep_before(count.saturating_sub(1))
            }
            _ => self.colors.keep_before(0),
        }
        let top = scroll.and_then(|scroll| self.top(scroll));
        let cells = self.heights.cells;
        self.heights.reset(&index, cells);
        self.measured.clear();
        self.index = Some(Arc::new(index));
        if let Some(scroll) = scroll {
            self.hold(scroll, top);
        }
    }

    /// The next step of coloring that the rows in view still need.
    fn color_step(&mut self) -> Option<ColorStep> {
        let colors = &mut self.colors;
        let (Some(index), Some(language), false) =
            (&self.index, colors.language, colors.failed || colors.plain)
        else {
            colors.working = false;
            return None;
        };
        let missing = colors
            .wanted
            .iter()
            .copied()
            .find(|number| !colors.chunks.iter().any(|chunk| chunk.number == *number));
        let Some(missing) = missing else {
            colors.working = false;
            return None;
        };
        let number = missing.min(colors.states.len().saturating_sub(1));
        Some(ColorStep {
            index: index.clone(),
            number,
            language,
            state: colors.states.get(number).cloned(),
        })
    }

    /// Whether the rows in view got their colors.
    fn colored(&mut self, done: Colored) -> bool {
        let colors = &mut self.colors;
        let current = self
            .index
            .as_ref()
            .is_some_and(|index| Arc::ptr_eq(index, &done.index));
        if !current || colors.language != Some(done.language) {
            return false;
        }
        if colors.states.len() == done.number {
            colors.states.push(done.before);
        }
        match done.after {
            Some(after) if colors.states.len() == done.number + 1 => colors.states.push(after),
            Some(_) => {}
            None => colors.failed = true,
        }
        let wanted = colors.wanted.contains(&done.number);
        if wanted {
            colors.chunks.retain(|chunk| chunk.number != done.number);
            colors.chunks.push_back(Chunk {
                number: done.number,
                rows: done.rows,
            });
            while colors.chunks.len() > CHUNKS_KEPT {
                colors.chunks.pop_front();
            }
        }
        wanted || colors.failed
    }

    /// Where the reader is, for a later reading of the file, which has not
    /// measured any row.
    pub(super) fn kept_offset(&self, scroll: &ScrollHandle) -> gpui::Point<gpui::Pixels> {
        let offset = scroll.offset();
        match (self.index.as_ref(), self.top(scroll)) {
            (Some(index), Some((row, within))) if self.heights.cells > 0 => {
                let before = self.heights.estimated_before(index, row) as f32;
                point(
                    offset.x,
                    px(-(self.padding + before * self.line_height + within)),
                )
            }
            _ => offset,
        }
    }

    pub(super) fn index(&self) -> Option<&Arc<Index>> {
        self.index.as_ref()
    }
}

fn build(store: &Rc<RefCell<Store>>, scroll: ScrollHandle, cx: &mut Context<Hero>) {
    let store = Rc::downgrade(store);
    cx.spawn(async move |hero, cx| {
        loop {
            let Some(held) = store.upgrade() else { return };
            let job = {
                let mut held = held.borrow_mut();
                if held.current() {
                    held.building = false;
                    return;
                }
                (held.asked.clone(), held.asked_diff, held.previous())
            };
            drop(held);
            let (text, diff, previous) = job;
            let index = cx
                .background_executor()
                .spawn(async move { Index::build(text, diff, previous) })
                .await;
            let Some(held) = store.upgrade() else { return };
            held.borrow_mut().install(index, Some(&scroll));
            if hero.update(cx, |_, cx| cx.notify()).is_err() {
                return;
            }
        }
    })
    .detach();
}

fn color(store: &Rc<RefCell<Store>>, cx: &mut Context<Hero>) {
    let store = Rc::downgrade(store);
    cx.spawn(async move |hero, cx| {
        loop {
            let Some(step) = store.upgrade().and_then(|held| {
                let step = held.borrow_mut().color_step();
                step
            }) else {
                return;
            };
            let done = cx
                .background_executor()
                .spawn(async move { step.run() })
                .await;
            let Some(held) = store.upgrade() else { return };
            let Some(done) = done else {
                let mut held = held.borrow_mut();
                held.colors.plain = true;
                held.colors.working = false;
                return;
            };
            let shows = held.borrow_mut().colored(done);
            if shows && hero.update(cx, |_, cx| cx.notify()).is_err() {
                return;
            }
        }
    })
    .detach();
}

/// Find the rows to build, and start the work they still need.
pub(super) fn frame(store: &Rc<RefCell<Store>>, ask: &Ask<'_>, cx: &mut Context<Hero>) -> Frame {
    let mut held = store.borrow_mut();
    held.padding = ask.padding;
    held.line_height = ask.line_height;
    held.asked = ask.text.clone();
    held.asked_diff = ask.diff;
    if !held.current() && !held.building {
        if ask.text.len() <= INDEX_AT_ONCE {
            let index = Index::build(ask.text.clone(), ask.diff, held.previous());
            held.install(index, Some(ask.scroll));
        } else {
            held.building = true;
            build(store, ask.scroll.clone(), cx);
        }
    }
    let view = f32::from(ask.scroll.bounds().size.height);
    let view = if ask.shared {
        SHARED_VIEW
    } else if view > 0.0 {
        view
    } else {
        FIRST_VIEW
    };
    let Some(index) = held.index.clone() else {
        // Tall enough that the layout does not move a kept place.
        let below = -f32::from(ask.scroll.offset().y) + view;
        return Frame {
            below,
            ..Frame::default()
        };
    };

    let lines = index.line_of(index.count().saturating_sub(1)) as u64 + 1;
    let digits = (ask.first + lines).to_string().len().max(2);
    let gutter = digits as f32 * ask.digit;
    let width = f32::from(ask.scroll.bounds().size.width);
    let guessed = ask.wrapped && width <= 0.0 && !ask.shared;
    let cells = if !ask.wrapped {
        0
    } else if ask.shared {
        // Following each view in turn would redraw without end.
        SHARED_CELLS
    } else if guessed {
        GUESSED_CELLS
    } else {
        let text = width - ask.chrome - gutter;
        ((text / ask.advance.max(1.0)) as usize).max(1)
    };
    if cells != held.heights.cells || (!held.measured.is_empty() && !guessed) {
        let top = held.top(ask.scroll);
        let held = &mut *held;
        if cells != held.heights.cells {
            held.heights.reset(&index, cells);
            held.measured.clear();
        }
        for (row, lines) in held.measured.drain(..) {
            held.heights.measure(&index, row, lines);
        }
        held.guessed = guessed;
        held.hold(ask.scroll, top);
    }
    held.guessed = guessed;

    let line_height = ask.line_height;
    let row_top = |held: &Store, row: usize| {
        ask.padding + held.heights.before(&index, row) as f32 * line_height
    };
    let scroll_to = |y: f32| {
        ask.scroll
            .set_offset(point(ask.scroll.offset().x, px(-y.max(0.0))));
    };
    if let Some(mark) = ask.mark
        && held.current()
        && !std::ptr::eq(held.marked.as_ptr(), Rc::as_ptr(mark))
    {
        // Again after the guess, until the width is known.
        if !guessed {
            held.marked = Rc::downgrade(mark);
        }
        scroll_to(row_top(&held, index.row_of_line(mark.index)));
    }
    if let Some((at, nearby)) = ask.reveal {
        let y = row_top(&held, index.row_at(at));
        let top = -f32::from(ask.scroll.offset().y);
        if y < top || y + line_height > top + view {
            let inside = if !nearby {
                view * 0.6
            } else if y < top {
                0.0
            } else {
                view - line_height
            };
            scroll_to(y - inside);
        }
    }

    let top = (-f32::from(ask.scroll.offset().y) - ask.padding).max(0.0);
    let total = held.heights.before(&index, index.count());
    let first_line = ((top / line_height) as usize).min(total.saturating_sub(1));
    let last_line = first_line + (view / line_height).ceil() as usize;
    let first = held
        .heights
        .row_at(&index, first_line)
        .saturating_sub(OVERSCAN);
    let last = (held.heights.row_at(&index, last_line) + 1 + OVERSCAN)
        .min(index.count())
        .min(first + MAX_ROWS);
    let above = held.heights.before(&index, first) as f32 * line_height;
    let below = (total - held.heights.before(&index, last)) as f32 * line_height;

    let language = ask.language.filter(|_| ask.text.len() <= MAX_COLORED_BYTES);
    if held.colors.language != language {
        held.colors = Colors {
            language,
            working: held.colors.working,
            ..Colors::default()
        };
    }
    if language.is_some() && last > first {
        let chunks = index.count().div_ceil(CHUNK);
        held.colors.wanted = (first / CHUNK..=(last - 1) / CHUNK + 1)
            .filter(|&n| n < chunks)
            .collect();
        if index.text.len() <= COLOR_AT_ONCE {
            while let Some(step) = held.color_step() {
                match step.run() {
                    Some(done) => held.colored(done),
                    None => {
                        held.colors.plain = true;
                        break;
                    }
                };
            }
        } else if !held.colors.working {
            held.colors.working = true;
            color(store, cx);
        }
    }
    let colors = (first..last)
        .map(|row| held.colors.row(row).cloned().unwrap_or_default())
        .collect();
    held.framed = true;
    Frame {
        used: ask.scroll.bounds().size,
        measures: cells > 0 && !guessed && !ask.shared,
        failed: held.colors.failed,
        index: Some(index),
        rows: first..last,
        above,
        below,
        colors,
        gutter,
    }
}

/// Goes over a drawn row of a wrapped file and notes how tall it came out.
pub(super) fn measure(store: &Rc<RefCell<Store>>, row: usize) -> AnyElement {
    let store = store.clone();
    gpui::canvas(
        move |bounds, window, _| {
            let mut held = store.borrow_mut();
            let Some(index) = held.index.clone() else {
                return;
            };
            if row >= index.count() || held.line_height <= 0.0 {
                return;
            }
            let lines = (f32::from(bounds.size.height) / held.line_height)
                .round()
                .max(1.0) as usize;
            let counted = held.heights.before(&index, row + 1) - held.heights.before(&index, row);
            if counted != lines {
                held.measured.push((row, lines));
                window.request_animation_frame();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
    .into_any_element()
}
