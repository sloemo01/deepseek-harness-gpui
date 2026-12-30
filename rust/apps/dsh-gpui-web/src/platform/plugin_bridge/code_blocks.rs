//! Code blocks of the open chat that plugins replace or add to.
//!
//! Such plugins look for a reply's code blocks in the page. The page gets the
//! code blocks of the replies near the visible area (`plugin_code_blocks.js`)
//! and reports what plugins made of each. The window draws its own code block
//! until a plugin took it over, then leaves the room the plugin's content needs.
//!
//! Plugins do not declare this; the install-time scan finds those whose client
//! names the Web client's code blocks. A block none of them took over within
//! [`PLAIN_AFTER_MS`] no longer asks for the page.
//!
//! A block a plugin took over keeps that look while no page has it, as when the
//! chat opens again or the page starts anew: its room stays, empty, until the
//! page reports it, so its source does not show for the moment the page needs.
//! A page that does not take it over again in [`PLAIN_AFTER_MS`] gives it back.
//!
//! A tool call whose view a plugin draws (`tool.call.toolview`) is a row too,
//! with one block that starts as the window's own row. The page gets the last
//! [`KEPT_ROWS`] such calls of the chat even where the window shows none of
//! them: in the Web client a hidden view is mounted all the same, and some fill
//! a panel elsewhere.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::atomic::Ordering;

use gpui::{
    AnyElement, Bounds, InteractiveElement, IntoElement, ParentElement, Pixels, Styled, div, px,
};

use super::{BOOTSTRAP_READY, EvalKind, FULL_CLIENT, MODAL, MOUNT_WANTED, MOUNTS, Runtime, SESSION_VALUE, holes, outline};

/// Rows the page keeps, those near the visible area included.
const KEPT_ROWS: usize = 40;
/// Least time between two sends of a block that still comes in.
const GROWTH_EVERY_MS: f64 = 100.0;
/// Time a loaded page has to show that a plugin takes a block over.
const PLAIN_AFTER_MS: f64 = 10_000.0;

/// Blocks whose plugin look is kept for when they are drawn again; see [`TAKEN`].
const TAKEN_KEPT: usize = 256;

/// Most JSON text of one call the page gets; the window draws a larger one.
const CALL_BYTES: usize = 4 << 20;

type Rect = (f64, f64, f64, f64);

/// What a plugin made of a block, as the page reported it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Look {
    /// The plugin's content stands in the place of the block.
    replaced: bool,
    /// Heights of the content above and below the block; all of it is above a
    /// replaced one.
    above: f32,
    below: f32,
    /// The content's own scroll areas, from its top left corner, and whether
    /// each scrolls across and down.
    areas: Vec<(Rect, bool, bool)>,
    /// Since when it is a look plugins gave the block before, which the page
    /// has not reported yet.
    held: Option<f64>,
}

impl Look {
    fn touched(&self) -> bool {
        self.replaced || self.above >= 1.0 || self.below >= 1.0
    }

    /// This look kept until the page reports the block again.
    fn kept(&self, now: f64) -> Self {
        Self { areas: Vec::new(), held: Some(now), ..self.clone() }
    }

    /// Whether it was kept so long that the page gave the block up.
    fn given_up(&self, now: f64) -> bool {
        self.held.is_some_and(|since| now - since >= PLAIN_AFTER_MS)
    }
}

struct Block {
    start: usize,
    language: String,
    text: String,
    /// Tells its language and text from any other's.
    content: u64,
    look: Look,
}

impl Block {
    fn new(start: usize, language: String, text: String, look: Look) -> Self {
        let mut hasher = std::hash::DefaultHasher::new();
        (&language, &text).hash(&mut hasher);
        Self { start, language, text, content: hasher.finish(), look }
    }
}

struct Row {
    blocks: Vec<Block>,
    /// The call of a tool row, by [`ToolCallRow::version`].
    call: Option<u64>,
    live: bool,
    /// The frame it was last drawn in.
    drawn: u64,
    /// The row of the same reply while it came in, which the page has.
    was: Option<String>,
    /// When the page got its present text; `None` while it has not.
    sent: Option<f64>,
    /// When the page last got any of it.
    written: f64,
}

/// A tool call of the open chat that a plugin may draw.
#[derive(Clone)]
pub(crate) struct ToolCallRow {
    /// The chat row it has from its first argument to its result.
    pub(crate) key: String,
    /// Wire name of its tool.
    pub(crate) name: String,
    pub(crate) live: bool,
    /// Another number for every change of the call.
    pub(crate) version: u64,
    /// Full call as `plugin_tool_views.js` takes it, or not resident yet.
    pub(crate) read: std::rc::Rc<dyn Fn() -> Option<String>>,
}

/// Where a block was drawn in this frame.
#[derive(Clone, Debug, PartialEq)]
struct Seat {
    key: String,
    start: usize,
    bounds: Bounds<Pixels>,
    clip: Bounds<Pixels>,
    /// What the window draws over it, with corner radii.
    covers: Vec<(Bounds<Pixels>, f32)>,
}

#[derive(Default)]
struct Sent {
    mount: u64,
    /// When the mounted page first took blocks.
    since: f64,
    seats: Vec<Seat>,
}

thread_local! {
    static FRAME: Cell<u64> = const { Cell::new(0) };
    static ROWS: RefCell<HashMap<String, Row>> = RefCell::default();
    static DROPPED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static SEATS: RefCell<Vec<Seat>> = const { RefCell::new(Vec::new()) };
    static SENT: RefCell<Sent> = RefCell::default();
    /// Blocks that no plugin took over.
    static PLAIN: RefCell<HashSet<u64>> = RefCell::default();
    /// The last look plugins gave each block, by content, the latest last.
    static TAKEN: RefCell<Vec<(u64, Look)>> = const { RefCell::new(Vec::new()) };
    /// The chat the last calls are of, and those calls.
    static CALLS: RefCell<(Option<String>, Vec<ToolCallRow>)> = const { RefCell::new((None, Vec::new())) };
    /// The page has to hear of [`CALLS`] again.
    static CALLS_CHANGED: Cell<bool> = const { Cell::new(false) };
    /// Rows of the last [`KEPT_ROWS`] of them, which stay without being drawn.
    static LAST_CALLS: RefCell<HashSet<String>> = RefCell::default();
    /// Calls too large for the page, by the version that was.
    static TOO_LARGE: RefCell<HashMap<String, u64>> = RefCell::default();
    /// Tools whose view an enabled plugin draws; `None` until a page said so.
    static VIEWED: RefCell<Option<HashSet<String>>> = const { RefCell::new(None) };
    /// The last frame showed something a plugin put at a block.
    static ON_SCREEN: Cell<bool> = const { Cell::new(false) };
}

/// Whether plugins may take over code blocks of `session`'s chat.
pub(crate) fn takes_code_blocks(session: Option<&str>) -> bool {
    session.is_some()
        && !FULL_CLIENT.load(Ordering::Relaxed)
        && crate::platform::plugin_index::code_blocks_wanted()
        && SESSION_VALUE.with_borrow(|shown| shown.as_deref() == session)
}

/// Whether a plugin draws the calls of tool `name`, or may before a page has
/// said which it does.
pub(crate) fn may_draw_tool(name: &str) -> bool {
    may_draw_tool_calls() && viewed(name)
}

/// Whether the plugin page may consume the whole ordered tool inventory.
pub(crate) fn may_draw_tool_calls() -> bool {
    !FULL_CLIENT.load(Ordering::Relaxed)
        && crate::platform::plugin_index::slot_may_have_packages("tool.call.toolview")
}

/// The same in `session`'s chat, which the page has to have open.
pub(crate) fn takes_tool_call(session: Option<&str>, name: &str) -> bool {
    session.is_some()
        && may_draw_tool(name)
        && SESSION_VALUE.with_borrow(|shown| shown.as_deref() == session)
}

fn viewed(name: &str) -> bool {
    VIEWED.with_borrow(|viewed| match viewed {
        Some(viewed) => viewed.contains(name),
        None => !STOCK_TOOLS.contains(&name),
    })
}

/// The calls of `session`'s chat that a plugin may draw, oldest first.
pub(crate) fn tool_calls(session: Option<&str>, calls: Vec<ToolCallRow>) {
    if session.is_some() && !calls.is_empty() {
        want_page();
    }
    CALLS.with_borrow_mut(|known| *known = (session.map(str::to_owned), calls));
    CALLS_CHANGED.set(true);
}

fn note_call(rows: &mut HashMap<String, Row>, call: &ToolCallRow, drawn: u64) {
    if TOO_LARGE.with_borrow(|calls| calls.get(&call.key) == Some(&call.version)) {
        return;
    }
    let too_large = || TOO_LARGE.with_borrow_mut(|calls| calls.insert(call.key.clone(), call.version));
    if let Some(row) = rows.get_mut(&call.key) {
        row.drawn = row.drawn.max(drawn);
        if row.call == Some(call.version) {
            return;
        }
        let Some(text) = (call.read)() else { return };
        if text.len() > CALL_BYTES {
            rows.remove(&call.key);
            DROPPED.with_borrow_mut(|dropped| dropped.push(call.key.clone()));
            too_large();
            return;
        }
        (row.call, row.live, row.sent) = (Some(call.version), call.live, None);
        let look = std::mem::take(&mut row.blocks[0].look);
        row.blocks[0] = Block::new(0, call.name.clone(), text, look);
        return;
    }
    let Some(text) = (call.read)() else { return };
    if text.len() > CALL_BYTES {
        too_large();
        return;
    }
    let block = Block::new(0, call.name.clone(), text, Look::default());
    DROPPED.with_borrow_mut(|dropped| dropped.retain(|dropped| *dropped != call.key));
    rows.insert(
        call.key.clone(),
        Row {
            blocks: vec![block],
            call: Some(call.version),
            live: call.live,
            drawn,
            was: None,
            sent: None,
            written: f64::NEG_INFINITY,
        },
    );
}

/// `row`, the window's own row of `call`, or the plugin's view once it shows.
pub(crate) fn tool_call(call: &ToolCallRow, row: AnyElement) -> AnyElement {
    ROWS.with_borrow_mut(|rows| note_call(rows, call, FRAME.get()));
    code_block(&call.key, 0, row)
}

/// Take the page's list of the tools that plugins draw.
pub(super) fn read_tools(names: Vec<String>) {
    log::info!("plugin bridge: plugins draw the calls of {names:?}");
    VIEWED.with_borrow_mut(|viewed| *viewed = Some(names.into_iter().collect()));
    CALLS_CHANGED.set(true);
}

fn want_page() {
    MOUNT_WANTED.store(true, Ordering::Relaxed);
    if BOOTSTRAP_READY.load(Ordering::Relaxed) {
        super::ensure_mounted();
    }
}

/// The code blocks of reply `key`, in order: where each starts in the source,
/// its language and its text. `live` while more may arrive.
pub(crate) fn reply_code_blocks<'a>(key: &str, live: bool, blocks: impl Iterator<Item = (usize, &'a str, &'a str)>) {
    let frame = FRAME.get();
    ROWS.with_borrow_mut(|rows| {
        let Some(row) = rows.get_mut(key) else {
            let blocks: Vec<(usize, &str, &str)> = blocks.collect();
            let Some(first) = blocks.first() else { return };
            // A reply has another key once it is complete.
            let was = rows.iter().find(|(_, row)| {
                row.live
                    && row.call.is_none()
                    && row.drawn < frame
                    && row.blocks.first().is_some_and(|known| {
                        known.start == first.0 && known.language == first.1 && first.2.starts_with(&known.text)
                    })
            });
            let (was, looks) = was.map_or((None, Vec::new()), |(key, row)| {
                let looks = row.blocks.iter().map(|block| (block.start, block.look.clone())).collect();
                (row.written.is_finite().then(|| key.clone()), looks)
            });
            let blocks = blocks.into_iter().map(|block| made(block, looks.clone())).collect();
            DROPPED.with_borrow_mut(|dropped| dropped.retain(|dropped| dropped != key));
            rows.insert(key.to_owned(), Row { blocks, call: None, live, drawn: frame, was, sent: None, written: f64::NEG_INFINITY });
            return;
        };
        row.drawn = frame;
        let mut same = 0;
        let mut changed = row.live != live;
        let mut rest = Vec::new();
        for block in blocks {
            if rest.is_empty()
                && row.blocks.get(same).is_some_and(|known| (known.start, &*known.language, &*known.text) == block)
            {
                same += 1;
            } else {
                rest.push(block);
            }
        }
        changed |= !rest.is_empty() || same < row.blocks.len();
        if !changed {
            return;
        }
        row.live = live;
        row.sent = None;
        let old = row.blocks.split_off(same);
        let looks: Vec<(usize, Look)> = old.into_iter().map(|block| (block.start, block.look)).collect();
        row.blocks.extend(rest.into_iter().map(|block| made(block, looks.clone())));
        if row.blocks.is_empty() {
            rows.remove(key);
            DROPPED.with_borrow_mut(|dropped| dropped.push(key.to_owned()));
        }
    });
}

fn made((start, language, text): (usize, &str, &str), looks: Vec<(usize, Look)>) -> Block {
    let look = looks.into_iter().find(|(known, _)| *known == start).map(|(_, look)| look);
    let known = look.is_some();
    let mut block = Block::new(start, language.to_owned(), text.to_owned(), look.unwrap_or_default());
    if !known && let Some(look) = taken(block.content) {
        block.look = look.kept(crate::platform::date_now());
    }
    block
}

/// The look plugins last gave a block with this content.
fn taken(content: u64) -> Option<Look> {
    TAKEN.with_borrow(|taken| taken.iter().find(|(known, _)| *known == content).map(|(_, look)| look.clone()))
}

fn remember(content: u64, look: &Look) {
    TAKEN.with_borrow_mut(|taken| {
        taken.retain(|(known, _)| *known != content);
        taken.push((content, Look { areas: Vec::new(), held: None, ..look.clone() }));
        if taken.len() > TAKEN_KEPT {
            taken.remove(0);
        }
    });
}

fn forget(content: u64) {
    TAKEN.with_borrow_mut(|taken| taken.retain(|(known, _)| *known != content));
}

/// Changes with the height plugins give the code blocks of reply `key` that
/// start in `range`.
pub(crate) fn code_block_heights(key: &str, range: &std::ops::Range<usize>) -> u64 {
    ROWS.with_borrow(|rows| {
        let mut hasher = std::hash::DefaultHasher::new();
        let mut touched = false;
        for block in rows.get(key).into_iter().flat_map(|row| &row.blocks) {
            if range.contains(&block.start) && block.look.touched() {
                touched = true;
                let Look { replaced, above, below, .. } = &block.look;
                (block.start, replaced, above.to_bits(), below.to_bits()).hash(&mut hasher);
            }
        }
        if touched { hasher.finish() } else { 0 }
    })
}

/// `card`, the code block of reply `key` at `start`, with what plugins made of it.
pub(crate) fn code_block(key: &str, start: usize, card: AnyElement) -> AnyElement {
    let Some((look, content)) = ROWS.with_borrow(|rows| {
        let block = rows.get(key)?.blocks.iter().find(|block| block.start == start)?;
        Some((block.look.clone(), block.content))
    }) else {
        return card;
    };
    let look = if look.given_up(crate::platform::date_now()) { Look::default() } else { look };
    if !PLAIN.with_borrow(|plain| plain.contains(&content)) {
        want_page();
    }
    let key = key.to_owned();
    let seat = gpui::canvas(
        |bounds, window, _| window.insert_native_hitbox(bounds),
        move |bounds, hitbox, window, _| {
            if MODAL.get() {
                return;
            }
            let clip = bounds.intersect(&hitbox.content_mask.bounds);
            let covers = if clip.is_empty() { Vec::new() } else { window.occlusions_above(&hitbox) };
            let covers: Vec<_> = covers.into_iter().map(|cover| outline(cover, window)).collect();
            let covers = holes(&clip, &covers);
            SEATS.with_borrow_mut(|seats| seats.push(Seat { key, start, bounds, clip, covers }));
        },
    );
    let room = |height: f32| (height > 0.0).then(|| div().flex_none().w_full().h(px(height)));
    div()
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .child(div().absolute().inset_0().child(seat.size_full()))
        .children(room(look.above))
        .children((!look.replaced).then_some(card))
        .children(room(look.below))
        .debug_selector(|| format!("plugin-code-block-{start}"))
        .into_any_element()
}

/// Input of the blocks' areas, in the page's coordinates.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Input {
    /// Each block's visible part, with or without plugin content.
    pub(super) seats: Vec<Rect>,
    /// Where plugin content shows.
    pub(super) content: Vec<Rect>,
    /// Scroll areas in it, and whether each scrolls across and down.
    pub(super) areas: Vec<(Rect, bool, bool)>,
}

fn numbers(bounds: &Bounds<Pixels>) -> Rect {
    let number = |value: Pixels| f64::from(f32::from(value));
    (number(bounds.origin.x), number(bounds.origin.y), number(bounds.size.width), number(bounds.size.height))
}

/// Send the page the blocks drawn in this frame, and say where they take input.
/// With `hold` the page shows something else, and no block is in it.
pub(super) fn place(runtime: &Runtime, hold: bool) -> Input {
    let mut seats = SEATS.with_borrow_mut(std::mem::take);
    if hold {
        seats.clear();
    }
    ON_SCREEN.set(false);
    if !runtime.ready.get() {
        FRAME.set(FRAME.get() + 1);
        return Input::default();
    }
    let now = crate::platform::date_now();
    SENT.with_borrow_mut(|sent| {
        if sent.mount != MOUNTS.get() {
            *sent = Sent { mount: MOUNTS.get(), since: now, seats: Vec::new() };
            unsend();
        }
    });
    let frame = FRAME.get();
    FRAME.set(frame + 1);
    keep_last_calls();
    let mut renamed = Vec::new();
    let mut tools = Vec::new();
    let written = ROWS.with_borrow_mut(|rows| {
        let taken: Vec<(String, String)> =
            rows.iter_mut().filter_map(|(key, row)| Some((row.was.take()?, key.clone()))).collect();
        for (was, key) in taken {
            if rows.remove(&was).is_some() {
                renamed.push((was, key));
            }
        }
        // One that comes in and is not drawn has another key now, or is far away.
        rows.retain(|key, row| {
            let kept = row.call.is_some() || !row.live || row.drawn == frame;
            if !kept {
                DROPPED.with_borrow_mut(|dropped| dropped.push(key.clone()));
            }
            kept
        });
        evict(rows, |_, row| row.call.is_none());
        LAST_CALLS.with_borrow(|last| evict(rows, |key, row| row.call.is_some() && !last.contains(key)));
        let mut written = Vec::new();
        for (key, row) in rows.iter_mut() {
            if row.sent.is_some() || (row.live && now - row.written < GROWTH_EVERY_MS) {
                continue;
            }
            row.sent = Some(now);
            row.written = now;
            if row.call.is_some() {
                tools.push(format!("[{},{}]", serde_json::json!(key), row.blocks[0].text));
                continue;
            }
            let blocks: Vec<_> = row.blocks.iter().map(|block| (block.start, &block.language, &block.text)).collect();
            written.push(serde_json::json!([key, row.live, blocks]));
        }
        written
    });
    let dropped = DROPPED.with_borrow_mut(std::mem::take);
    let moved = SENT.with_borrow(|sent| sent.seats != seats);
    if moved || !renamed.is_empty() || !written.is_empty() || !tools.is_empty() || !dropped.is_empty() {
        let placed: Vec<_> = ROWS.with_borrow(|rows| seats.iter().map(|seat| placed(rows, seat)).collect());
        let update = serde_json::json!({ "renamed": renamed, "dropped": dropped, "written": written, "seats": placed });
        super::evaluate(
            runtime,
            EvalKind::Ignore,
            format!(
                "(function(){{var b=window.__dshCodeBlocks;if(b)b.update({{...{update},tools:[{}]}});return null}})()",
                tools.join(",")
            ),
        );
    }
    let input = ROWS.with_borrow(|rows| input(rows, &seats));
    ON_SCREEN.set(!input.content.is_empty());
    SENT.with_borrow_mut(|sent| sent.seats = seats);
    input
}

/// Make rows for the last calls, shown or not.
fn keep_last_calls() {
    CALLS.with_borrow(|(session, calls)| {
        if !CALLS_CHANGED.get() || !SESSION_VALUE.with_borrow(|shown| shown == session) {
            return;
        }
        // The page gets no call before it said whose it draws.
        let told = VIEWED.with_borrow(Option::is_some);
        let last: Vec<_> = calls.iter().rev().filter(|call| told && viewed(&call.name)).take(KEPT_ROWS).collect();
        ROWS.with_borrow_mut(|rows| last.iter().for_each(|call| note_call(rows, call, 0)));
        LAST_CALLS.with_borrow_mut(|keys| *keys = last.iter().map(|call| call.key.clone()).collect());
        CALLS_CHANGED.set(false);
    });
}

fn placed(rows: &HashMap<String, Row>, seat: &Seat) -> serde_json::Value {
    let look = look(rows, seat);
    let height = f32::from(seat.bounds.size.height) - look.map_or(0.0, |look| look.above + look.below);
    let (x, y, width, _) = numbers(&seat.bounds);
    let covers: Vec<(Rect, f32)> = seat.covers.iter().map(|(cover, radius)| (numbers(cover), *radius)).collect();
    serde_json::json!([seat.key, seat.start, [x, y, width, f64::from(height.max(0.0))], numbers(&seat.clip), covers])
}

fn look<'a>(rows: &'a HashMap<String, Row>, seat: &Seat) -> Option<&'a Look> {
    rows.get(&seat.key)?.blocks.iter().find(|block| block.start == seat.start).map(|block| &block.look)
}

fn input(rows: &HashMap<String, Row>, seats: &[Seat]) -> Input {
    let mut input = Input::default();
    for seat in seats.iter().filter(|seat| !seat.clip.is_empty()) {
        input.seats.push(numbers(&seat.clip));
        let Some(look) = look(rows, seat).filter(|look| look.touched()) else { continue };
        let bounds = seat.bounds;
        let strip = |top: Pixels, height: f32| {
            Bounds::new(gpui::point(bounds.origin.x, top), gpui::size(bounds.size.width, px(height)))
        };
        let shown = if look.replaced {
            vec![bounds]
        } else {
            vec![strip(bounds.origin.y, look.above), strip(bounds.bottom() - px(look.below), look.below)]
        };
        for part in shown {
            let mut open = vec![part.intersect(&seat.clip)];
            for (cover, _) in &seat.covers {
                open = open.iter().flat_map(|rect| without(rect, cover)).collect();
            }
            input.content.extend(open.iter().filter(|rect| !rect.is_empty()).map(numbers));
        }
        let (x, y, _, _) = numbers(&bounds);
        input.areas.extend(look.areas.iter().map(|&((left, top, width, height), across, down)| {
            ((x + left, y + top, width, height), across, down)
        }));
    }
    input
}

/// The parts of `rect` outside `cover`.
pub(super) fn without(rect: &Bounds<Pixels>, cover: &Bounds<Pixels>) -> Vec<Bounds<Pixels>> {
    let cover = rect.intersect(cover);
    if cover.is_empty() {
        return vec![*rect];
    }
    let part = |left: Pixels, top: Pixels, right: Pixels, bottom: Pixels| {
        Bounds::new(gpui::point(left, top), gpui::size(right - left, bottom - top))
    };
    [
        part(rect.left(), rect.top(), rect.right(), cover.top()),
        part(rect.left(), cover.bottom(), rect.right(), rect.bottom()),
        part(rect.left(), cover.top(), cover.left(), cover.bottom()),
        part(cover.right(), cover.top(), rect.right(), cover.bottom()),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect()
}

/// Forget the `of` rows drawn longest ago beyond [`KEPT_ROWS`].
fn evict(rows: &mut HashMap<String, Row>, of: impl Fn(&String, &Row) -> bool) {
    let mut ages: Vec<(u64, String)> =
        rows.iter().filter(|(key, row)| of(key, row)).map(|(key, row)| (row.drawn, key.clone())).collect();
    if ages.len() <= KEPT_ROWS {
        return;
    }
    ages.sort();
    ages.truncate(ages.len() - KEPT_ROWS);
    for (_, key) in ages {
        rows.remove(&key);
        DROPPED.with_borrow_mut(|dropped| dropped.push(key));
    }
}

/// One block in the page's report.
#[derive(Debug, serde::Deserialize)]
pub(super) struct Report {
    key: String,
    start: usize,
    replaced: bool,
    above: f32,
    below: f32,
    areas: Vec<(f64, f64, f64, f64, bool, bool)>,
}

/// Take the page's report. Returns whether it changes what the window draws.
pub(super) fn read_report(reports: Vec<Report>) -> bool {
    // Half points, so that a size that only differs in rounding changes nothing.
    let snapped = |height: f32| (height.max(0.0) * 2.0).ceil() / 2.0;
    ROWS.with_borrow_mut(|rows| {
        let mut changed = false;
        for report in reports {
            let Some(row) = rows.get_mut(&report.key) else { continue };
            let Some(block) = row.blocks.iter_mut().find(|block| block.start == report.start) else { continue };
            let mut look = Look {
                replaced: report.replaced,
                above: snapped(report.above),
                below: snapped(report.below),
                areas: report.areas.into_iter().map(|(x, y, w, h, across, down)| ((x, y, w, h), across, down)).collect(),
                held: None,
            };
            if !look.touched() {
                look = Look::default();
            }
            let content = block.content;
            if look.touched() {
                PLAIN.with_borrow_mut(|plain| plain.remove(&content));
                remember(content, &look);
            } else if block.look.held.is_some() {
                // A starting page reports a block before its plugin got to it.
                continue;
            } else if block.look.touched() {
                forget(content);
            }
            if block.look != look {
                block.look = look;
                changed = true;
            }
        }
        changed
    })
}

/// Whether a plugin's content was at a block in the last frame.
pub(super) fn on_screen() -> bool {
    ON_SCREEN.get()
}

/// Note the blocks that a loaded page left alone.
pub(super) fn settle(now: f64) {
    if SENT.with_borrow(|sent| sent.mount != MOUNTS.get() || now - sent.since < PLAIN_AFTER_MS) {
        return;
    }
    ROWS.with_borrow(|rows| {
        // The page says nothing about a call that was never drawn.
        let waited = rows.values().filter(|row| !row.live && row.drawn > 0 && row.sent.is_some_and(|at| now - at >= PLAIN_AFTER_MS));
        PLAIN.with_borrow_mut(|plain| {
            for block in waited.flat_map(|row| &row.blocks).filter(|block| !block.look.touched()) {
                plain.insert(block.content);
            }
        });
    });
}

/// Give the blocks kept for a page that did not take them over again back to
/// the window. Returns whether that changes what the window draws.
pub(super) fn give_up_kept(now: f64) -> bool {
    ROWS.with_borrow_mut(|rows| {
        let mut changed = false;
        for block in rows.values_mut().flat_map(|row| &mut row.blocks) {
            if block.look.given_up(now) {
                forget(block.content);
                block.look = Look::default();
                changed = true;
            }
        }
        changed
    })
}

/// No page has any block: the blocks plugins took over keep their room until
/// a page has them again; the window draws the others.
pub(super) fn unsend() {
    ON_SCREEN.set(false);
    DROPPED.with_borrow_mut(Vec::clear);
    let now = crate::platform::date_now();
    ROWS.with_borrow_mut(|rows| {
        for row in rows.values_mut() {
            row.sent = None;
            row.was = None;
            row.written = f64::NEG_INFINITY;
            for block in &mut row.blocks {
                block.look = if block.look.touched() { block.look.kept(now) } else { Look::default() };
            }
        }
    });
}

/// Other plugins are enabled now; any of them may take a block over.
pub(super) fn plugins_changed() {
    TAKEN.with_borrow_mut(Vec::clear);
    ROWS.with_borrow_mut(|rows| {
        for block in rows.values_mut().flat_map(|row| &mut row.blocks).filter(|block| block.look.held.is_some()) {
            block.look = Look::default();
        }
    });
    PLAIN.with_borrow_mut(HashSet::clear);
    VIEWED.with_borrow_mut(|viewed| *viewed = None);
    CALLS_CHANGED.set(true);
}

/// Another chat is open.
pub(super) fn session_changed() {
    SEATS.with_borrow_mut(Vec::clear);
    TOO_LARGE.with_borrow_mut(HashMap::clear);
    CALLS_CHANGED.set(true);
    let keys: Vec<String> = ROWS.with_borrow_mut(|rows| rows.drain().map(|(key, _)| key).collect());
    DROPPED.with_borrow_mut(|dropped| dropped.extend(keys));
}

/// Every block drawn in the last frame, for diagnostic snapshots.
pub(super) fn report() -> Vec<serde_json::Value> {
    SENT.with_borrow(|sent| {
        ROWS.with_borrow(|rows| {
            sent.seats
                .iter()
                .map(|seat| {
                    let look = look(rows, seat).cloned().unwrap_or_default();
                    serde_json::json!({
                        "id": format!("code-block:{}:{}", seat.key, seat.start),
                        "state": if look.replaced { "replaced" } else if look.touched() { "added" } else { "plain" },
                        "visible": !seat.clip.is_empty(),
                        "bounds": numbers(&seat.bounds),
                        "measured": [look.above, look.below],
                    })
                })
                .collect()
        })
    })
}

/// Tools whose view the Web client's own packages draw. A plugin's view of one
/// needs a lower priority than theirs.
pub(super) const STOCK_TOOLS: &[&str] = &[
    "apply_patch", "ask_user_question", "bash", "cordis_define", "cordis_inspect", "cordis_inspect_list",
    "cordis_inspect_query", "cordis_inspect_self", "cordis_run", "cordis_stop", "cordis_undefine",
    "create_goal", "cua", "cua_run_code", "document_convert", "document_recalculate", "document_render", "edit",
    "get_goal", "glob", "grep", "interrupt_agent", "job_kill", "job_list", "job_output", "list_agents",
    "list_subagent_models", "lsp", "office_convert", "office_recalculate", "office_render", "present", "ralph",
    "read", "read_image", "run_code", "schedule_create", "schedule_delete", "schedule_edit", "schedule_list",
    "schedule_update", "schedule_view", "send_message", "session_event_read", "session_event_search",
    "session_event_trace", "session_search", "session_send_message", "session_trace", "skill", "spawn_teammate",
    "subagent", "subagent_fork", "team_task_create", "team_task_get", "team_task_list", "team_task_update",
    "terminal_close", "terminal_list", "terminal_open", "terminal_read", "terminal_signal", "timeline_tasks",
    "todo_write", "update_goal", "wait_agent", "web_fetch", "web_search", "workflow", "write",
];

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;

    fn rect(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(gpui::point(px(x), px(y)), gpui::size(px(width), px(height)))
    }

    fn report(start: usize, replaced: bool, above: f32) -> Report {
        Report { key: "r".into(), start, replaced, above, below: 0.0, areas: vec![(10.0, 20.0, 30.0, 40.0, false, true)] }
    }

    #[test]
    fn a_block_keeps_its_height_while_text_after_it_comes_in() {
        reply_code_blocks("r", true, [(3, "demo", "a")].into_iter());
        assert_eq!(code_block_heights("r", &(0..10)), 0);
        assert!(read_report(vec![report(3, true, 99.8)]));
        assert!(!read_report(vec![report(3, true, 99.9)]), "the same height in half points");
        let height = code_block_heights("r", &(0..10));
        assert_ne!(height, 0);
        assert_eq!(code_block_heights("r", &(4..10)), 0, "a block outside the range");
        reply_code_blocks("r", true, [(3, "demo", "ab"), (20, "sh", "ls")].into_iter());
        assert_eq!(code_block_heights("r", &(0..10)), height);
        // The complete reply, under its own key.
        FRAME.set(FRAME.get() + 1);
        reply_code_blocks("done", false, [(3, "demo", "ab"), (20, "sh", "ls")].into_iter());
        assert_eq!(code_block_heights("done", &(0..10)), height);
        reply_code_blocks("other", false, [(3, "demo", "b")].into_iter());
        assert_eq!(code_block_heights("other", &(0..10)), 0, "another reply");
        session_changed();
        assert_eq!(code_block_heights("r", &(0..10)), 0);
        let mut dropped = DROPPED.take();
        dropped.sort();
        assert_eq!(dropped, ["done", "other", "r"]);
    }

    #[test]
    fn a_block_taken_over_keeps_its_room_until_the_page_has_it_again() {
        let look = |key: &str| ROWS.with_borrow(|rows| rows[key].blocks[0].look.clone());
        reply_code_blocks("r", false, [(3, "demo", "a")].into_iter());
        read_report(vec![report(3, true, 120.0)]);
        // The chat opens again: no page has the block yet.
        session_changed();
        reply_code_blocks("r", false, [(3, "demo", "a")].into_iter());
        let kept = look("r");
        assert!(kept.replaced && kept.above == 120.0 && kept.held.is_some(), "{kept:?}");
        assert!(kept.areas.is_empty(), "no input before the content shows");
        assert!(!read_report(vec![report(3, false, 0.0)]), "a starting page that has not drawn it yet");
        assert!(read_report(vec![report(3, true, 120.0)]));
        assert_eq!(look("r").held, None);
        // The page goes while the chat stays open.
        unsend();
        assert!(look("r").held.is_some());
        let since = look("r").held.unwrap();
        assert!(!give_up_kept(since + PLAIN_AFTER_MS - 1.0));
        assert!(give_up_kept(since + PLAIN_AFTER_MS), "a page that did not take it over in time");
        assert_eq!(look("r"), Look::default());
        session_changed();
        reply_code_blocks("r", false, [(3, "demo", "a")].into_iter());
        assert_eq!(look("r"), Look::default(), "given up, so not kept again");
        reply_code_blocks("s", false, [(3, "demo", "other")].into_iter());
        assert_eq!(look("s"), Look::default(), "another block");
        session_changed();
    }

    #[test]
    fn a_kept_look_goes_with_the_plugins() {
        reply_code_blocks("r", false, [(3, "demo", "a")].into_iter());
        read_report(vec![report(3, true, 120.0)]);
        unsend();
        plugins_changed();
        assert_eq!(ROWS.with_borrow(|rows| rows["r"].blocks[0].look.clone()), Look::default());
        session_changed();
        reply_code_blocks("r", false, [(3, "demo", "a")].into_iter());
        assert_eq!(ROWS.with_borrow(|rows| rows["r"].blocks[0].look.clone()), Look::default());
        session_changed();
    }

    #[test]
    fn plugin_content_takes_input_only_where_it_is_seen() {
        reply_code_blocks("r", false, [(3, "demo", "a"), (9, "sh", "ls")].into_iter());
        read_report(vec![report(3, true, 100.0)]);
        let seat = |start, top: f32, covers| Seat {
            key: "r".into(),
            start,
            bounds: rect(10.0, top, 200.0, 100.0),
            clip: rect(10.0, top.max(0.0), 200.0, 100.0 - (-top).max(0.0)),
            covers,
        };
        let seats = [seat(3, -40.0, vec![(rect(10.0, 30.0, 200.0, 30.0), 0.0)]), seat(9, 80.0, Vec::new())];
        let input = ROWS.with_borrow(|rows| input(rows, &seats));
        assert_eq!(input.seats.len(), 2);
        assert_eq!(input.content, [(10.0, 0.0, 200.0, 30.0)], "not under the cover, not at the plain block");
        assert_eq!(input.areas, [((20.0, -20.0, 30.0, 40.0), false, true)]);
        session_changed();
    }

    fn call(key: &str, name: &str, version: u64, text: String) -> (ToolCallRow, Rc<Cell<usize>>) {
        let reads = Rc::new(Cell::new(0));
        let counted = reads.clone();
        let read = Rc::new(move || {
            counted.set(counted.get() + 1);
            Some(text.clone())
        });
        (ToolCallRow { key: key.into(), name: name.into(), live: false, version, read }, reads)
    }

    #[test]
    fn a_call_is_read_once_for_each_version_and_keeps_its_height() {
        let mut rows = HashMap::new();
        let (first, reads) = call("t:step:1", "show", 1, "{}".into());
        note_call(&mut rows, &first, 5);
        note_call(&mut rows, &first, 6);
        assert_eq!((reads.get(), rows["t:step:1"].drawn), (1, 6));
        rows.get_mut("t:step:1").unwrap().blocks[0].look = Look { replaced: true, above: 120.0, ..Look::default() };
        let (second, _) = call("t:step:1", "show", 2, "{\"done\":true}".into());
        note_call(&mut rows, &second, 0);
        let row = &rows["t:step:1"];
        assert_eq!((row.call, row.drawn, row.blocks[0].look.above), (Some(2), 6, 120.0));

        let (large, reads) = call("t:step:1", "show", 3, "x".repeat(CALL_BYTES + 1));
        note_call(&mut rows, &large, 7);
        note_call(&mut rows, &large, 8);
        assert!(rows.is_empty(), "the window's own row stays");
        assert_eq!(reads.get(), 1, "not again in each frame");
        assert_eq!(DROPPED.take(), ["t:step:1"]);
        session_changed();
        DROPPED.take();
    }

    #[test]
    fn a_page_says_whose_calls_it_draws() {
        plugins_changed();
        assert!(viewed("render_ui"));
        assert!(!viewed("bash"), "a bundled tool has its own view");
        read_tools(vec!["render_ui".into()]);
        assert!(viewed("render_ui") && !viewed("other"));
        let session = SESSION_VALUE.with_borrow(Clone::clone);
        let calls = (0..KEPT_ROWS + 3).map(|n| call(&format!("c{n}"), "render_ui", 1, "{}".into()).0);
        CALLS.with_borrow_mut(|known| *known = (session, calls.chain([call("o", "other", 1, "{}".into()).0]).collect()));
        CALLS_CHANGED.set(true);
        keep_last_calls();
        let kept = ROWS.with_borrow(|rows| (rows.len(), rows.contains_key("c2"), rows.contains_key("c3"), rows.contains_key("o")));
        assert_eq!(kept, (KEPT_ROWS, false, true, false), "the last ones, without being drawn");
        session_changed();
        plugins_changed();
        DROPPED.take();
    }

    #[test]
    fn a_cover_leaves_the_parts_around_it() {
        let parts = without(&rect(0.0, 0.0, 10.0, 10.0), &rect(2.0, 3.0, 4.0, 5.0));
        let area: f32 = parts.iter().map(|part| f32::from(part.size.width) * f32::from(part.size.height)).sum();
        assert_eq!((parts.len(), area), (4, 80.0));
        assert_eq!(without(&rect(0.0, 0.0, 10.0, 10.0), &rect(20.0, 0.0, 5.0, 5.0)).len(), 1);
    }
}
