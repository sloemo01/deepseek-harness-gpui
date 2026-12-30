//! Docked right sidebar from the oracle `SidebarRight` tab host: the Start
//! launcher, the session-scoped Workspace files tree, and one tab per opened
//! text file.

use dsh_ui_prelude::menu_style::MenuStyle;
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    rc::Rc,
};

use dsh_api_terminal_controller::units::u004b::types::{
    TerminalParty, TerminalProcessState, WebTerminalInfo,
};
use dsh_client_ui_core::conversation::browser::SessionWireEvent;
use dsh_client_ui_core::interaction::markdown_plain_text;
use dsh_client_ui_core::layout::metrics::motion;
use dsh_client_ui_core::layout::shell::{RIGHTBAR_DEFAULT_RATIO, compute_columns};
use dsh_client_ui_deliverables::units::u167a::{
    diff::{DiffRow, DiffRowKind, hunk_header, hunk_rows, rendered_hunks},
    wire::{ChangesDiff, changes_diff_from_json},
};
use dsh_client_ui_primitives::units::u129a::{FileTypeIcon, FileTypeKind};
use dsh_client_ui_primitives::units::u146c::code_highlighting::language_for_path;
use dsh_client_ui_primitives::units::u146c::text_input::text_input_mouse_handlers;
use dsh_client_ui_sidebar_documentpreview::units::u164a::locales::DocumentCopy;
use dsh_client_ui_sidebar_terminal::units::u168c::{
    LaunchShell, ShellMenuState, TerminalLaunchShells, shell_menu_items,
};
use dsh_ui_prelude::scrollbar::Scrollbar;
use dsh_ui_prelude::{
    ActiveTheme, Catalog, Localize,
    components::truncated,
    hint::{Side, hint, shortcut_keys},
    icon,
    metrics::radius,
    panel::PanelState,
};
use gpui::{
    AnyElement, App, Context, Entity, FontWeight, IntoElement, MouseButton, ParentElement,
    ScrollHandle, SharedString, Styled, TextRun, Window, div, prelude::*, px,
};
use serde::Deserialize;
use serde_json::{Value, json};

mod placement;
pub(super) mod store;
mod strip;
#[cfg(test)]
mod drag_tests;

use super::Hero;
use super::browser::BrowserPane;
use super::file_view::Viewer;
use super::files_panel::{FilesEvent, FilesPanel};
use super::forge_panel;
use super::object_menu::Object;
use super::plugin_bridge::SidebarCall;
use super::terminal::{PaneEvent, TerminalPane};
use crate::transport::{self, Mux};

/// Pause before following the terminal list again after a failure.
const WATCH_RETRY: std::time::Duration = std::time::Duration::from_secs(2);
const FLASH_MS: f64 = (motion::SLOW.as_millis() * 2) as f64;

#[derive(Clone, Copy, PartialEq)]
enum FlashTarget {
    Dock(usize),
    Floating,
}

fn flash_shadows(color: gpui::Rgba, opacity: f32) -> Vec<gpui::BoxShadow> {
    [(0.48, 0., 0., 1.), (0.16, 2., 4., 0.), (0.10, 0., 10., 0.)]
        .into_iter()
        .map(|(alpha, offset, blur, spread)| gpui::BoxShadow {
            color: gpui::Hsla::from(color).opacity(alpha * opacity),
            offset: gpui::point(px(0.0), px(offset)),
            blur_radius: px(blur / 2.0),
            spread_radius: px(spread),
        })
        .collect()
}
pub(super) const PREVIEW_LINES: usize = 400;
const LINE_MARK_MS: f64 = 2000.0;

fn line_mark_opacity(elapsed: f64) -> f32 {
    let fade = ((elapsed / LINE_MARK_MS - 0.3) / 0.7).clamp(0.0, 1.0) as f32;
    1.0 - motion::cubic_bezier((0.42, 0.0, 1.0, 1.0), fade)
}
pub(super) const DIFF_PREVIEW_MAX_HEIGHT: f32 = 420.0;
/// Oracle tab host and tool header rows.
const HEADER_ROW: f32 = 38.0;
/// Height of a dock pane's tab strip: a 28px chip with 8px above and below.
const TAB_STRIP: f32 = 44.0;
/// Oracle file tree indentation per depth.
const TREE_INDENT: f32 = 16.0;

pub(super) struct Preview {
    pub(super) source: super::file_view::source::Slot,
    pub(super) path: String,
    pub(super) text: SharedString,
    /// Number of the first loaded line.
    pub(super) first: u64,
    /// Number of the line after the last loaded one.
    pub(super) next: u64,
    pub(super) eof: bool,
    pub(super) mark: Option<Rc<LineMark>>,
    pub(super) scroll: ScrollHandle,
    pub(super) bar: Scrollbar,
    pub(super) selection: gpui::TextSelection,
    /// Where the text is, for what a finger has at a selection.
    pub(super) text_bounds: Rc<std::cell::RefCell<gpui::Bounds<gpui::Pixels>>>,
}

pub(super) struct LineMark {
    pub(super) index: usize,
    started: Cell<Option<(f64, gpui::Size<gpui::Pixels>)>>,
}

impl LineMark {
    pub(super) fn at(index: usize) -> Self {
        Self {
            index,
            started: Cell::new(None),
        }
    }

    /// Put `row` at the top of `scroll`'s viewport once.
    fn reveal(&self, row: gpui::Bounds<gpui::Pixels>, scroll: &ScrollHandle, window: &Window) {
        if self.started.get().is_some() {
            return;
        }
        let viewport = scroll.bounds();
        let offset = scroll.offset();
        scroll.set_offset(gpui::point(
            offset.x,
            (offset.y + viewport.top() - row.top()).clamp(-scroll.max_offset().height, px(0.0)),
        ));
        self.started.set(Some((crate::platform::date_now(), viewport.size)));
        window.request_frame_here();
    }

    fn opacity(&self, scroll: &ScrollHandle, window: &Window) -> f32 {
        let Some((start, size)) = self.started.get() else {
            return 0.0;
        };
        if scroll.bounds().size != size {
            self.started.set(Some((f64::NEG_INFINITY, size)));
            return 0.0;
        }
        let opacity = line_mark_opacity(crate::platform::date_now() - start);
        if opacity > 0.0 {
            window.request_frame_here();
        }
        opacity
    }
}

#[derive(Clone, PartialEq)]
pub(super) enum Tab {
    Start,
    Files,
    File {
        path: String,
        name: SharedString,
    },
    /// A plan under review, shown in full.
    Plan {
        text: SharedString,
        title: SharedString,
    },
    Compaction {
        seq: u64,
        text: SharedString,
    },
    /// One turn's changes behind a file selector, each file's diff from
    /// `workspaceChanges/diff`.
    Diff {
        /// The session that made the change; `None` for the open one.
        session: Option<String>,
        seq: i64,
        turn: u64,
        /// The selected file of `files`.
        index: usize,
        files: Rc<Vec<super::activity::ChangedFile>>,
        /// Side by side; a one-sided comparison stays unified.
        split: bool,
        wrap: bool,
    },
    Terminal(Entity<TerminalPane>),
    Browser(Entity<BrowserPane>),
    /// The one Live View screen, docked. Closing the tab closes the viewer.
    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    Live(Entity<super::live_view::Screen>),
    /// Another session's chat.
    Chat(Entity<Hero>),
    /// The files one change request or a Session's own checkout changes.
    Changes {
        /// What the tab was opened for, which its own choices leave as it is.
        key: String,
        view: Entity<super::changes_view::ChangesView>,
    },
    /// The Timeline tab of `@deepseek-ai/dsh-timeline`.
    Timeline(Entity<dsh_experimental_timeline::units::u057b::panel::TimelinePanelView>),
    /// A third-party plugin's `sidebar.right.pane.tab` entry.
    Plugin {
        key: String,
        title: SharedString,
        /// Tab kind the opener requested; the implementation key can differ.
        kind: Option<String>,
    },
}

/// Sidebar navigation a mirrored plugin surface asked GPUI to perform.
#[derive(Clone, Debug)]
pub(super) enum PluginSidebarAction {
    OpenTab {
        kind: String,
        provider_id: Option<String>,
        options: Value,
    },
    OpenResource {
        address: String,
        kind: Option<String>,
        provider_id: Option<String>,
        options: Value,
    },
    Close {
        id: Option<String>,
    },
    Focus {
        id: String,
        reveal: bool,
    },
    Expand {
        expanded: bool,
    },
    OpenFile {
        path: String,
        line: Option<u64>,
    },
    OpenPlugins(super::plugin_bridge::PluginsTarget),
    OpenSettings(String),
    AddWorkspace(String),
    Page {
        id: Option<String>,
    },
    ToggleSidebar,
    Chat(super::plugin_bridge::ChatCall),
}

fn plugin_sidebar_action(name: &str, args: &[Value], surface_key: Option<&str>) -> Option<PluginSidebarAction> {
    let payload = args.first().cloned().unwrap_or(Value::Null);
    let text = |name: &str| payload.get(name).and_then(Value::as_str).map(str::to_owned);
    let options = placement::name_replaced(payload.get("options").cloned().unwrap_or(Value::Null), surface_key);
    match name {
        "sidebar.openTab" => Some(PluginSidebarAction::OpenTab {
            kind: text("kind")?,
            provider_id: text("providerId"),
            options,
        }),
        "sidebar.openResource" => Some(PluginSidebarAction::OpenResource {
            address: text("address")?,
            kind: text("kind"),
            provider_id: text("providerId"),
            options,
        }),
        "sidebar.close" => Some(PluginSidebarAction::Close {
            id: surface_key.map(plugin_tab_id),
        }),
        _ => None,
    }
}

/// Whether a plugin asked for a tab beside the shown one, which stays.
fn in_background(options: &Value) -> bool {
    options.get("openMode").and_then(Value::as_str).is_some_and(|mode| mode.starts_with("background-"))
}

/// What plugins know a tab with the entry `key` as, in its own hooks as well.
fn plugin_tab_id(key: &str) -> String {
    format!("gpui:{key}")
}

/// A tab of the pane `pane` as `ctx.sidebarRight` lists it: its id, its type
/// and its title. A plugin's tab opened from the Start page names no type.
fn tab_for_plugins(pane: usize, tab: &Tab, cx: &App) -> Value {
    let (id, kind, title) = match tab {
        Tab::Plugin { key, title, kind } => {
            return json!({ "id": plugin_tab_id(key), "plugin": key, "kind": kind, "title": title.as_ref() });
        }
        Tab::Start => (format!("start:{pane}"), "guide", cx.t("sidebarRight", "tab.guide.title")),
        Tab::Files => (format!("files:{pane}"), "files", cx.t("sidebarFiles", "type.label")),
        Tab::File { path, name } => (format!("file:{pane}:{path}"), "text", name.clone()),
        Tab::Plan { title, .. } => (format!("plan:{pane}:{title}"), "plan", title.clone()),
        Tab::Compaction { seq, .. } => (format!("compaction:{pane}:{seq}"), "compaction-summary", SharedString::default()),
        Tab::Diff { seq, turn, .. } => (
            format!("review:{pane}:{seq}"),
            "changes-review",
            cx.t_with("deliverables", "review.title", &[("turn", &turn.to_string())]),
        ),
        Tab::Terminal(terminal) => (
            format!("terminal:{}", terminal.entity_id()),
            "terminal",
            terminal.read(cx).title().unwrap_or_else(|| cx.t("sidebarTerminal", "title")),
        ),
        Tab::Browser(browser) => (
            format!("browser:{}", browser.entity_id()),
            "browser",
            browser.read(cx).title().unwrap_or_else(|| cx.t("sidebarBrowser", "type.label")),
        ),
        #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
        Tab::Live(screen) => (format!("live:{}", screen.entity_id()), "live-view", screen.read(cx).app().to_owned().into()),
        Tab::Chat(chat) => (format!("chat:{}", chat.entity_id()), "subagentchat", chat.read(cx).side_title(cx)),
        Tab::Changes { key, view } => (
            format!("changes:{key}"),
            "forge-changes",
            forge_panel::model::changes_title(view.read(cx).source(), forge_panel::copy(cx)),
        ),
        Tab::Timeline(panel) => (format!("timeline:{}", panel.entity_id()), "timeline", super::timeline_ui::tab_title(cx)),
    };
    json!({ "id": id, "kind": kind, "title": title.as_ref() })
}

fn plugin_sidebar_handler(
    hero: gpui::WeakEntity<Hero>,
    surface_key: Option<String>,
) -> super::plugin_bridge::CallbackHandler {
    Rc::new(move |name, args, cx| {
        let Some(action) = plugin_sidebar_action(name, args, surface_key.as_deref()) else {
            return;
        };
        let _ = hero.update(cx, |hero, cx| {
            hero.plugin_sidebar_actions.push(action);
            cx.notify();
        });
    })
}

fn plugin_sidebar_content(content: Value) -> String {
    let mut content = content;
    if let Some(map) = content.as_object_mut() {
        map.insert(
            "owner".to_owned(),
            json!({
                "openTab": { "$callback": "sidebar.openTab" },
                "openResource": { "$callback": "sidebar.openResource" },
                "close": { "$callback": "sidebar.close" },
            }),
        );
    }
    content.to_string()
}

fn mirrored_tab_entry(provider_id: Option<&str>, kind: &str) -> Option<super::plugin_bridge::SlotEntry> {
    let key = provider_id.unwrap_or(kind);
    super::plugin_bridge::catalog().into_iter().find(|entry| {
        entry.slot == "sidebar.right.pane.tab" && entry.key.as_deref() == Some(key)
    })
}

/// A card of the Start page.
fn guide_card(id: impl Into<gpui::ElementId>, p: dsh_ui_prelude::Palette) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(14.0))
        .w(px(380.0))
        .max_w_full()
        .min_h(px(56.0))
        .px(px(20.0))
        .py(px(14.0))
        .rounded(px(radius::XL))
        .border(dsh_ui_prelude::components::hairline())
        .border_color(p.alias_border_l3)
        .bg(p.alias_bg_layer_1)
        .cursor_pointer()
        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
}

/// The Start page menu that is open.
#[derive(Clone, PartialEq)]
enum GuideMenu {
    Shells(ShellMenuState),
    More,
}

/// Press-guard ids of the Start page menus.
const SHELL_MENU: &str = "guide-shells";
/// Press-guard id of the review tab's file selector.
const REVIEW_MENU: &str = "review-files";
pub(super) const TOOLS_MENU: &str = "guide-tools";

struct DiffView {
    session: Option<String>,
    seq: i64,
    index: usize,
    hunks: Vec<DiffHunk>,
    /// Replaces the comparison.
    status: Option<&'static str>,
    /// Whether the file was created, deleted or left unchanged.
    origin: Option<&'static str>,
    coarse: bool,
    truncated: bool,
}

impl DiffView {
    fn belongs_to(&self, tab: &Tab) -> bool {
        matches!(tab, Tab::Diff { session, seq, index, .. }
            if *session == self.session && *seq == self.seq && *index == self.index)
    }
}

struct DiffHunk {
    header: String,
    rows: Vec<DiffRow>,
    highlights: Vec<Vec<super::highlight::Span>>,
}

fn diff_highlights(rows: &[DiffRow], language: Option<&str>) -> Vec<Vec<super::highlight::Span>> {
    let Some(language) = language else {
        return vec![Vec::new(); rows.len()];
    };
    let mut highlights = vec![Vec::new(); rows.len()];
    for new_side in [false, true] {
        let mut source = String::new();
        let mut line_ranges = Vec::new();
        for (index, row) in rows.iter().enumerate() {
            if if new_side {
                row.new.is_none()
            } else {
                row.old.is_none()
            } {
                continue;
            }
            let start = source.len();
            source.push_str(&row.text);
            if !new_side || row.kind == DiffRowKind::Add {
                line_ranges.push((index, start..source.len()));
            }
            source.push('\n');
        }
        let Some(spans) = super::highlight::spans(&source, language) else {
            continue;
        };
        for (index, range) in line_ranges {
            let start = spans.partition_point(|span| span.range.end <= range.start);
            highlights[index].extend(
                spans[start..]
                    .iter()
                    .take_while(|span| span.range.start < range.end)
                    .map(|span| {
                        let mut span = span.clone();
                        span.range = span.range.start.max(range.start) - range.start
                            ..span.range.end.min(range.end) - range.start;
                        span
                    }),
            );
        }
    }
    highlights
}

async fn fetch_diff(session_id: String, seq: i64, index: usize) -> Result<DiffView, String> {
    let reply = transport::unary::<serde_json::Value>(
        "workspaceChanges/diff",
        json!({"sessionId": session_id, "seq": seq, "index": index}),
    )
    .await
    .map_err(|error| error.to_string())?;
    let mut view = DiffView {
        session: None,
        seq,
        index,
        hunks: Vec::new(),
        status: None,
        origin: None,
        coarse: false,
        truncated: false,
    };
    if reply.is_null() {
        view.status = Some("diff.missing");
        return Ok(view);
    }
    match changes_diff_from_json(&reply).ok_or("invalid workspace diff")? {
        ChangesDiff::Binary { .. } => view.status = Some("diff.binary"),
        ChangesDiff::Oversized { .. } => view.status = Some("diff.oversized"),
        ChangesDiff::Text {
            hunks,
            path,
            before,
            after,
            coarse,
            ..
        } => {
            view.origin = if !before {
                Some("diff.created")
            } else if !after {
                Some("diff.deleted")
            } else if hunks.is_empty() {
                Some("diff.unchanged")
            } else {
                None
            };
            view.coarse = coarse;
            let (hunks, truncated) = rendered_hunks(&hunks);
            view.truncated = truncated;
            let language = language_for_path(&path);
            view.hunks = hunks
                .iter()
                .map(|hunk| {
                    let rows = hunk_rows(hunk);
                    let highlights = diff_highlights(&rows, language);
                    DiffHunk {
                        header: hunk_header(hunk),
                        rows,
                        highlights,
                    }
                })
                .collect();
        }
    }
    Ok(view)
}

pub(super) struct DiffHover {
    path: SharedString,
    width: f32,
    result: Option<Result<DiffView, String>>,
    _load: gpui::Task<()>,
}

impl DiffHover {
    pub(super) fn new(
        session_id: String,
        seq: i64,
        index: usize,
        path: SharedString,
        width: f32,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            path,
            width,
            result: None,
            _load: cx.spawn(async move |view, cx| {
                let result = fetch_diff(session_id, seq, index).await;
                let _ = view.update(cx, |view, cx| {
                    view.result = Some(result);
                    cx.notify();
                });
            }),
        }
    }
}

fn diff_status(text: SharedString, cx: &App) -> gpui::Stateful<gpui::Div> {
    div()
        .id("diff-status")
        .p(px(16.0))
        .text_size(px(13.0))
        .line_height(px(20.0))
        .text_color(cx.theme().palette.alias_label_secondary)
        .child(text)
}

/// The fill, gutter fill and marker of an added or deleted line.
fn diff_tint(kind: DiffRowKind, cx: &App) -> Option<(gpui::Rgba, gpui::Rgba, gpui::Rgba)> {
    let p = cx.theme().palette;
    match kind {
        DiffRowKind::Add => Some((
            p.alias_file_diff_added_bg,
            p.alias_file_diff_added_gutter,
            p.alias_file_diff_added_marker,
        )),
        DiffRowKind::Del => Some((
            p.alias_file_diff_deleted_bg,
            p.alias_file_diff_deleted_gutter,
            p.alias_file_diff_deleted_marker,
        )),
        DiffRowKind::Context => None,
    }
}

/// A line's code, wrapped anywhere or kept on one line.
fn diff_text(
    text: &str,
    spans: &[super::highlight::Span],
    context: bool,
    wrap: bool,
    cx: &App,
) -> gpui::Div {
    let p = cx.theme().palette;
    div()
        .pr(px(16.0))
        .map(|cell| {
            if wrap {
                cell.flex_1().min_w_0()
            } else {
                cell.flex_none().whitespace_nowrap()
            }
        })
        .when(context, |cell| cell.text_color(p.alias_label_secondary))
        .child(
            gpui::StyledText::new(text.to_owned()).with_highlights(
                spans
                    .iter()
                    .filter_map(|span| Some((span.range.clone(), span.style(cx.theme().appearance)?)))
                    .collect::<Vec<_>>(),
            ),
        )
}

/// One side of a side-by-side line: its number and code, or the empty fill.
fn diff_cell(
    cell: Option<(&DiffRow, &[super::highlight::Span])>,
    old_side: bool,
    wrap: bool,
    cx: &App,
) -> gpui::Div {
    let p = cx.theme().palette;
    let Some((line, spans)) = cell else {
        let empty = gpui::Rgba {
            a: p.alias_interactive_bg_hover.a * 0.5,
            ..p.alias_interactive_bg_hover
        };
        return div().flex().min_h(px(22.0)).bg(empty);
    };
    let tint = diff_tint(line.kind, cx);
    let marker = tint.map_or(p.alias_label_tertiary, |(_, _, marker)| marker);
    let number = if old_side { line.old } else { line.new };
    div()
        .relative()
        .flex()
        .min_h(px(22.0))
        .when_some(tint, |row, (fill, _, _)| row.bg(fill))
        .child(
            div()
                .w(px(38.5))
                .flex_none()
                .pr(px(8.0))
                .text_right()
                .text_color(marker)
                .when_some(tint, |cell, (_, gutter, _)| cell.bg(gutter))
                .child(number.map(|n| n.to_string()).unwrap_or_default()),
        )
        .when_some(tint, |row, (_, _, marker)| {
            row.child(div().absolute().left_0().top_0().bottom_0().w(px(3.0)).bg(marker))
        })
        .child(diff_text(&line.text, spans, tint.is_none(), wrap, cx))
}

/// Each side-by-side line as the unified rows on its left and right: deletions
/// pair with the additions that follow them, context sits on both sides.
fn split_pairs(rows: &[DiffRow]) -> Vec<(Option<usize>, Option<usize>)> {
    let mut pairs = Vec::new();
    let (mut dels, mut adds) = (Vec::new(), Vec::new());
    let flush = |pairs: &mut Vec<_>, dels: &mut Vec<usize>, adds: &mut Vec<usize>| {
        for at in 0..dels.len().max(adds.len()) {
            pairs.push((dels.get(at).copied(), adds.get(at).copied()));
        }
        dels.clear();
        adds.clear();
    };
    for (ix, row) in rows.iter().enumerate() {
        match row.kind {
            DiffRowKind::Del => dels.push(ix),
            DiffRowKind::Add => adds.push(ix),
            DiffRowKind::Context => {
                flush(&mut pairs, &mut dels, &mut adds);
                pairs.push((Some(ix), Some(ix)));
            }
        }
    }
    flush(&mut pairs, &mut dels, &mut adds);
    pairs
}

fn diff_row(line: &DiffRow, spans: &[super::highlight::Span], wrap: bool, cx: &App) -> gpui::Div {
    let p = cx.theme().palette;
    let (sign, tint) = match line.kind {
        DiffRowKind::Add => (
            "+",
            Some((
                p.alias_file_diff_added_bg,
                p.alias_file_diff_added_gutter,
                p.alias_file_diff_added_marker,
            )),
        ),
        DiffRowKind::Del => (
            "-",
            Some((
                p.alias_file_diff_deleted_bg,
                p.alias_file_diff_deleted_gutter,
                p.alias_file_diff_deleted_marker,
            )),
        ),
        DiffRowKind::Context => ("", None),
    };
    let marker = tint.map_or(p.alias_label_tertiary, |(_, _, marker)| marker);
    let number = |value: Option<i64>| {
        div()
            .w(px(38.5))
            .flex_none()
            .pr(px(8.0))
            .text_right()
            .text_color(marker)
            .when_some(tint, |cell, (_, gutter, _)| cell.bg(gutter))
            .child(value.map(|n| n.to_string()).unwrap_or_default())
    };
    div()
        .relative()
        .flex()
        .min_h(px(22.0))
        .when_some(tint, |row, (fill, _, _)| row.bg(fill))
        .child(number(line.old))
        .child(number(line.new))
        .when_some(tint, |row, (_, _, marker)| {
            row.child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(3.0))
                    .bg(marker),
            )
        })
        .child(
            div()
                .w(px(13.2))
                .flex_none()
                .text_center()
                .text_color(marker)
                .child(sign),
        )
        .child(diff_text(&line.text, spans, tint.is_none(), wrap, cx))
}

/// The comparison of one file: unified, or side by side when `split` and the
/// change has both sides; long lines wrap when `wrap`.
thread_local! {
    /// Horizontal scroll offset of each comparison's two split-diff columns,
    /// shared by the pair so they scroll together as in the oracle
    /// `FileDiff`, and kept per comparison so each tab keeps its own offset.
    static SPLIT_SCROLL: std::cell::RefCell<std::collections::HashMap<String, gpui::ScrollHandle>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn diff_lines(
    diff: Option<&DiffView>,
    hover: bool,
    split: bool,
    wrap: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let p = cx.theme().palette;
    let Some(diff) = diff else {
        return diff_status(cx.t("deliverables", "diff.loading"), cx);
    };
    if let Some(key) = diff.status {
        return diff_status(cx.t("deliverables", key), cx);
    }
    let note = |text: SharedString| {
        div()
            .pt(px(4.0))
            .px(px(16.0))
            .pb(px(8.0))
            .font_family(cx.theme().typography.text_family.clone())
            .text_size(px(13.0))
            .line_height(px(20.0))
            .text_color(p.alias_label_tertiary)
            .child(text)
    };
    let two_sided = {
        let rows = || diff.hunks.iter().flat_map(|hunk| hunk.rows.iter());
        rows().any(|row| row.kind == DiffRowKind::Add) && rows().any(|row| row.kind == DiffRowKind::Del)
    };
    let split = split && two_sided;
    let hunk_header = |header: &str| {
        div()
            .px(px(16.0))
            .py(px(4.0))
            .line_height(px(19.0))
            .whitespace_nowrap()
            .text_color(p.alias_label_tertiary)
            .child(header.to_owned())
    };
    // Side by side without wrapping: each side is a column of its own.
    let columns = (split && !wrap).then(|| {
        let key = format!("{:?}/{}/{}", diff.session, diff.seq, diff.index);
        let shared = SPLIT_SCROLL.with_borrow_mut(|handles| handles.entry(key).or_default().clone());
        let column = |old_side: bool| {
            div()
                .id(if old_side { "diff-left" } else { "diff-right" })
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .items_start()
                .overflow_x_scroll()
                .track_scroll(&shared)
                .when(!old_side, |column| {
                    column
                        .border_l(dsh_ui_prelude::components::hairline())
                        .border_color(p.alias_border_l3)
                })
                .child(
                    div().flex().flex_col().min_w_full().children(diff.hunks.iter().map(|hunk| {
                        div()
                            .flex()
                            .flex_col()
                            .mb(px(8.0))
                            .child(hunk_header(&hunk.header))
                            .children(split_pairs(&hunk.rows).into_iter().map(|(left, right)| {
                                let at = if old_side { left } else { right };
                                diff_cell(
                                    at.map(|ix| (&hunk.rows[ix], hunk.highlights[ix].as_slice())),
                                    old_side,
                                    false,
                                    cx,
                                )
                            }))
                    })),
                )
        };
        // The pair fills the pane so the centre rule runs its full height.
        div().flex().flex_1().w_full().child(column(true)).child(column(false))
    });
    div()
        .id("diff-preview")
        .flex()
        .items_start()
        .map(|body| {
            if hover {
                body.flex_initial()
            } else {
                body.flex_1()
            }
        })
        .min_h_0()
        .map(|body| {
            if wrap || columns.is_some() {
                body.overflow_y_scroll()
            } else {
                body.overflow_scroll()
            }
        })
        .font_family(cx.theme().typography.code_family.clone())
        .text_size(px(11.0))
        .line_height(px(22.0))
        .text_color(p.alias_label_primary)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .min_w_full()
                .pt(px(8.0))
                .pb(px(16.0))
                .children(
                    diff.origin
                        .filter(|_| !hover || diff.hunks.is_empty())
                        .map(|key| note(cx.t("deliverables", key))),
                )
                .when(diff.coarse, |body| {
                    body.child(note(cx.t("deliverables", "diff.coarse")))
                })
                .when(diff.truncated, |body| {
                    body.child(note(
                        cx.t_with(
                            "deliverables",
                            "diff.truncated",
                            &[(
                                "count",
                                &dsh_client_ui_deliverables::units::u167a::diff::MAX_RENDERED_LINES
                                    .to_string(),
                            )],
                        ),
                    ))
                })
                .when(wrap || columns.is_some(), |body| body.w_full())
                .when(columns.is_some(), |body| body.min_h_full())
                .children(columns)
                .when(!(split && !wrap), |body| {
                    body.children(diff.hunks.iter().map(|hunk| {
                        div()
                            .flex()
                            .flex_col()
                            .mb(px(8.0))
                            .when(!hover, |section| section.child(hunk_header(&hunk.header)))
                            .map(|section| {
                                if split {
                                    section.children(split_pairs(&hunk.rows).into_iter().map(
                                        |(left, right)| {
                                            let cell = |at: Option<usize>, old_side| {
                                                diff_cell(
                                                    at.map(|ix| {
                                                        (&hunk.rows[ix], hunk.highlights[ix].as_slice())
                                                    }),
                                                    old_side,
                                                    true,
                                                    cx,
                                                )
                                                .flex_1()
                                                .min_w_0()
                                            };
                                            div()
                                                .flex()
                                                .child(cell(left, true))
                                                .child(
                                                    cell(right, false)
                                                        .border_l(dsh_ui_prelude::components::hairline())
                                                        .border_color(p.alias_border_l3),
                                                )
                                        },
                                    ))
                                } else {
                                    section.children(
                                        hunk.rows
                                            .iter()
                                            .zip(&hunk.highlights)
                                            .map(|(line, spans)| diff_row(line, spans, wrap, cx)),
                                    )
                                }
                            })
                    }))
                }),
        )
}

impl gpui::Render for DiffHover {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let appearance = cx.theme().appearance;
        let colored_spans = self
            .result
            .as_ref()
            .and_then(|result| result.as_ref().ok())
            .map_or(0, |diff| {
                diff.hunks
                    .iter()
                    .flat_map(|hunk| hunk.highlights.iter().flatten())
                    .filter(|span| {
                        span.style(appearance)
                            .is_some_and(|style| style.color.is_some())
                    })
                    .count()
            });
        let card = div()
            .relative()
            .flex()
            .flex_col()
            .w(px(self.width))
            .max_h(px(DIFF_PREVIEW_MAX_HEIGHT))
            .overflow_hidden()
            .rounded(px(radius::LG))
            .bg(p.alias_bg_layer_1)
            .shadow(cx.theme().elevation_panel(p.alias_border_l4))
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |bounds, (), _, _| {
                        crate::diagnostics::set_changes_preview_bounds(bounds);
                        crate::diagnostics::set_card_count(
                            "changesPreviewColorSpans",
                            colored_spans,
                        );
                    },
                )
                .absolute()
                .inset_0(),
            )
            .child(
                div()
                    .id("diff-preview-path")
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(38.0))
                    .pl(px(8.0))
                    .pr(px(6.0))
                    .border_b(dsh_ui_prelude::components::hairline())
                    .border_color(p.alias_border_l3)
                    .overflow_x_scroll()
                    .whitespace_nowrap()
                    .text_size(px(12.0))
                    .line_height(px(20.0))
                    .font_family(cx.theme().typography.code_family.clone())
                    .text_color(p.alias_label_tertiary)
                    .child(self.path.clone()),
            )
            .child(match &self.result {
                Some(Err(_)) => diff_status(cx.t("deliverables", "diff.error"), cx),
                result => diff_lines(
                    result.as_ref().and_then(|result| result.as_ref().ok()),
                    true,
                    false,
                    false,
                    cx,
                ),
            });
        super::motion::menu("diff-preview", card)
    }
}

#[derive(Default)]
pub(super) struct Pane {
    tabs: Vec<Tab>,
    active: usize,
    strip: strip::Strip,
    navigator: Navigator,
}

/// The file tree beside a pane's previews.
#[derive(Default)]
struct Navigator {
    open: bool,
    width: Option<f32>,
    files: Option<Entity<FilesPanel>>,
}

/// How the tree shares a row with the preview.
#[derive(Clone, Copy, PartialEq)]
enum NavigatorSeat {
    /// Takes its width from the preview.
    Push,
    /// Floats over the preview's right part.
    Overlay,
    /// Covers the preview.
    Fill,
}

impl Navigator {
    const WIDTH: f32 = 260.0;
    const MINIMUM: f32 = 180.0;
    const PUSH_FROM: f32 = 560.0;
    const FILL_BELOW: f32 = 400.0;

    fn seat(row: f32) -> NavigatorSeat {
        if row >= Self::PUSH_FROM {
            NavigatorSeat::Push
        } else if row >= Self::FILL_BELOW {
            NavigatorSeat::Overlay
        } else {
            NavigatorSeat::Fill
        }
    }

    /// The width drawn in a row, for the width asked for.
    fn fit(row: f32, width: f32) -> f32 {
        // Beside the preview: the card's margins and 320px of preview stay.
        let kept = if row >= Self::PUSH_FROM { 336.0 } else { 120.0 };
        let maximum = (row - kept).max(0.0);
        width.clamp(Self::MINIMUM.min(maximum), maximum)
    }
}

pub(super) struct MenuTabs {
    pub(super) close: bool,
    /// Tabs in the pane.
    pub(super) count: usize,
}

#[derive(Clone, Copy)]
struct DraggedTab {
    pane: usize,
    index: usize,
}

struct TabGhost(SharedString);

impl gpui::Render for TabGhost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .w(px(100.0))
            .h(px(28.0))
            .px(px(10.0))
            .flex()
            .items_center()
            .rounded(px(radius::SM))
            .text_size(px(13.0))
            .bg(p.alias_interactive_bg_hover_solid)
            .text_color(p.alias_label_primary)
            .child(truncated(self.0.clone()))
    }
}

impl Pane {
    fn start() -> Self {
        Self {
            tabs: vec![Tab::Start],
            ..Self::default()
        }
    }

    fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    fn remove(&mut self, ix: usize) -> Tab {
        let tab = self.tabs.remove(ix);
        self.active = self
            .active
            .saturating_sub(usize::from(ix < self.active))
            .min(self.tabs.len().saturating_sub(1));
        tab
    }

    fn open(&mut self, tab: Tab, replace_start: bool) {
        if let Some(ix) = self.tabs.iter().position(|existing| *existing == tab) {
            self.active = ix;
        } else if replace_start && self.active_tab() == Some(&Tab::Start) {
            self.tabs[self.active] = tab;
        } else {
            self.tabs.push(tab);
            self.active = self.tabs.len() - 1;
        }
    }
}

#[derive(Default)]
pub(super) struct CompactionInteraction {
    pub(super) opening: bool,
    pub(super) failure: Option<SharedString>,
    pub(super) text: Option<SharedString>,
}

fn compaction_summary(event: &SessionWireEvent) -> Option<String> {
    if event.event_type != "compaction/summary" {
        return None;
    }
    let mut text = String::new();
    for block in event.data.get("summary")?.as_array()? {
        if block.get("type")?.as_str()? == "text" {
            text.push_str(block.get("text").and_then(Value::as_str)?);
        }
    }
    (!text.trim().is_empty()).then_some(text)
}

async fn read_compaction_summary(address: Value, summary_seq: u64) -> Result<Option<String>, String> {
    #[derive(Deserialize)]
    struct Record {
        event: SessionWireEvent,
    }
    #[derive(Deserialize)]
    struct Page {
        records: Vec<Record>,
    }
    let page = transport::unary::<Page>(
        "session/events",
        json!({"request": {"address": address, "throughSeq": summary_seq, "maxMessages": 1}}),
    ).await?;
    Ok(page.records.into_iter().map(|record| record.event)
        .find(|event| event.seq >= 0 && event.seq as u64 == summary_seq)
        .and_then(|event| compaction_summary(&event)))
}

#[derive(Default)]
pub(super) struct Panels {
    compactions: HashMap<u64, CompactionInteraction>,
    /// The summary the reader last asked to show as a tab, while its text loads.
    compaction_reveal: Option<u64>,
    open: bool,
    slide: Option<(f64, f32)>,
    /// The share of the dock that a finger holds in sight.
    pub(super) held: Option<f32>,
    fullscreen: bool,
    panes: [Pane; 2],
    selected: usize,
    split: bool,
    split_fraction: Option<f32>,
    split_drag: Option<(f32, f32)>,
    /// The tab types of the plugins' page.
    plugin_types: super::plugin_bridge::SidebarTabTypes,
    /// Pointer position and dock width where a drag of the dock's edge started.
    width_drag: Option<(f32, f32)>,
    /// Pane, pointer position and tree width where a resize started.
    navigator_drag: Option<(usize, f32, f32)>,
    tab_drop_hint: Option<(usize, f64)>,
    flash: Option<(FlashTarget, f64)>,
    files: Option<Entity<FilesPanel>>,
    pub(super) previews: Vec<Preview>,
    /// Files whose last read failed.
    pub(super) failures: HashMap<String, super::file_read::ReadFailure>,
    /// Files that went away while their content is still shown.
    pub(super) stale: HashMap<String, super::file_read::ReadFailure>,
    /// Change streams of the files on screen.
    pub(super) watches: Vec<(String, Mux)>,
    pub(super) images: Vec<super::file_image::ImageFile>,
    pub(super) pages: Vec<super::file_html::HtmlFile>,
    pub(super) sheets: Vec<super::file_sheet::SheetFile>,
    /// Reading places of files whose tab is behind another.
    pub(super) places: HashMap<String, super::file_read::Kept>,
    /// File shown in the floating panel (`Open in floating panel`).
    float: Option<String>,
    /// Top-left of the floating panel; `None` uses the default seat.
    float_pos: Option<gpui::Point<gpui::Pixels>>,
    /// Pointer offset inside the panel while its title bar is dragged.
    float_drag: Option<gpui::Point<gpui::Pixels>>,
    diffs: Vec<DiffView>,
    /// Pane and menu of the open Start page menu.
    guide_menu: Option<(usize, GuideMenu)>,
    /// Files whose lines do not wrap.
    pub(super) unwrapped: HashSet<String>,
    /// Chosen viewers that are not their file's default.
    pub(super) viewers: HashMap<String, super::file_view::Viewer>,
    /// File whose viewer menu is open.
    pub(super) viewer_menu: Option<String>,
    /// Whether the review tab's file selector is open.
    review_menu: bool,
    pub(super) pending: bool,
    /// Review diffs that could not be read, by session, sequence and file.
    failed_diffs: Vec<(Option<String>, i64, usize)>,
    pub(super) generation: u64,
    /// Live list of the Session's terminals; opens a tab for each an agent starts.
    roster: Option<Mux>,
    /// Terminals the latest list showed under agent control.
    agent_terminals: HashSet<String>,
    /// The layout as last written to or read from storage.
    stored: String,
    /// Terminals of the saved layout that wait for the Host's list.
    saved_terminals: Vec<store::SavedTerminal>,
}

impl std::ops::Deref for Panels {
    type Target = Pane;

    fn deref(&self) -> &Pane {
        &self.panes[self.selected]
    }
}

impl std::ops::DerefMut for Panels {
    fn deref_mut(&mut self) -> &mut Pane {
        &mut self.panes[self.selected]
    }
}

impl Panels {
    #[cfg(test)]
    pub(super) fn show_redraw_fixture(&mut self) {
        self.open = true;
        self.panes[0].open(Tab::Plan { text: "A steady plan in the right panel.".into(), title: "Plan".into() }, true);
    }

    #[cfg(test)]
    pub(super) fn split_redraw_fixture(&mut self) {
        self.split = true;
        self.panes[1].open(Tab::Plan { text: "A second steady plan.".into(), title: "Second plan".into() }, true);
    }

    /// The open sidebar shows the Timeline tab in its selected pane.
    pub(super) fn timeline_active(&self) -> bool {
        self.open && matches!(self.panes[self.selected].active_tab(), Some(Tab::Timeline(_)))
    }

    /// Make a docked pane the one that new tabs open in.
    pub(super) fn select_pane(&mut self, pane: usize) {
        if pane < self.panes.len() {
            self.selected = pane;
        }
    }

    /// The side chats on screen.
    pub(super) fn side_chats(&self) -> impl Iterator<Item = Entity<Hero>> + '_ {
        self.panes
            .iter()
            .filter_map(|pane| match pane.active_tab() {
                Some(Tab::Chat(chat)) if self.open => Some(chat.clone()),
                _ => None,
            })
    }

    fn reveal(&mut self, tab: Tab, replace_start: bool, already_open: bool) {
        self.compaction_reveal = None;
        if already_open && self.active_tab() == Some(&tab) {
            self.flash = Some((FlashTarget::Dock(self.selected), crate::platform::date_now()));
        }
        self.open(tab, replace_start);
    }

    fn flash_opacity(&self, target: FlashTarget) -> Option<f32> {
        let (flashing, start) = self.flash?;
        let progress = ((crate::platform::date_now() - start) / FLASH_MS) as f32;
        (flashing == target && progress < 1.0).then(|| {
            if super::motion::reduced() {
                1.0
            } else {
                1.0 - motion::ease_in_out(progress.max(0.0))
            }
        })
    }

    pub(super) fn compaction_state(&self, seq: u64) -> Option<&CompactionInteraction> {
        self.compactions.get(&seq)
    }

    pub(super) fn is_open(&self) -> bool {
        self.open
    }

    /// Show the Live View screen as the active tab of the selected pane.
    #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
    pub(super) fn open_live(&mut self, screen: Entity<super::live_view::Screen>) {
        self.drop_live_tabs();
        self.panes[self.selected].open(Tab::Live(screen), true);
    }

    /// Remove every Live View tab. Returns whether one was removed.
    pub(super) fn drop_live_tabs(&mut self) -> bool {
        let mut removed = false;
        #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
        for pane in &mut self.panes {
            while let Some(ix) = pane.tabs.iter().position(|tab| matches!(tab, Tab::Live(_))) {
                pane.remove(ix);
                removed = true;
            }
        }
        removed
    }

    /// Whether the dock is open with a Live View tab in front of its pane.
    pub(super) fn live_tab_showing(&self) -> bool {
        #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
        if self.open {
            let shown = if self.split {
                &self.panes[..]
            } else {
                &self.panes[self.selected..=self.selected]
            };
            return shown
                .iter()
                .any(|pane| matches!(pane.active_tab(), Some(Tab::Live(_))));
        }
        false
    }

    /// Replace these panels with another Session's and return them for later.
    /// Tabs and terminals stay; gestures, menus and loaded file text do not.
    fn swap(&mut self, next: Option<Self>, mut release: impl FnMut(std::sync::Arc<gpui::RenderImage>)) -> Self {
        let mut next = next.unwrap_or_default();
        next.generation = self.generation + 1;
        next.pending = self.pending;
        let mut parked = std::mem::replace(self, next);
        // A viewer belongs to the chat on screen; it closes on a switch.
        parked.drop_live_tabs();
        parked.slide = None;
        parked.split_drag = None;
        parked.navigator_drag = None;
        parked.float_drag = None;
        parked.tab_drop_hint = None;
        parked.flash = None;
        parked.guide_menu = None;
        parked.roster = None;
        // A parked callback captures a generation that can never be current
        // again. Its path must not suppress registration after a switch.
        parked.watches.clear();
        for image in &mut parked.images {
            image.park_pages(&mut release);
        }
        for preview in std::mem::take(&mut parked.previews) {
            parked.keep_text(&preview);
        }
        parked.diffs.clear();
        parked.failed_diffs.clear();
        parked.compactions.clear();
        parked.compaction_reveal = None;
        parked
    }

    pub(super) fn visible_fraction(&self, now: f64) -> f32 {
        if let Some(held) = self.held {
            return held;
        }
        let target = if self.open { 1.0 } else { 0.0 };
        let Some((start, from)) = self.slide else {
            return target;
        };
        let progress = ((now - start) / motion::SLOW.as_millis() as f64) as f32;
        from + (target - from) * super::shell::slide_ease(progress)
    }

    pub(super) fn stop_slide(&mut self) {
        self.slide = None;
    }

    /// Have the dock slide on to where it belongs.
    pub(super) fn slide_from(&mut self, now: f64) {
        self.slide = (!super::motion::reduced()).then(|| (now, self.visible_fraction(now)));
    }

    /// Files in the floating panel and in front in a pane.
    pub(super) fn shown_files(&self) -> HashSet<String> {
        self.panes
            .iter()
            .filter_map(|pane| match pane.active_tab() {
                Some(Tab::File { path, .. }) => Some(path.clone()),
                _ => None,
            })
            .chain(self.float.clone())
            .collect()
    }

    /// The shown files and the files packed with shown pages.
    pub(super) fn watched_files(&self) -> HashSet<String> {
        let mut files = self.shown_files();
        for page in &self.pages {
            if self.shows_file(&page.path) {
                files.extend(page.related().iter().cloned());
            }
        }
        files
    }

    /// The shown pages that were packed with `path`.
    pub(super) fn pages_using(&self, path: &str) -> Vec<String> {
        self.pages
            .iter()
            .filter(|page| self.shows_file(&page.path))
            .filter(|page| page.related().iter().any(|file| file == path))
            .map(|page| page.path.clone())
            .collect()
    }

    /// Whether `path` is in front in two places at once.
    pub(super) fn shown_twice(&self, path: &str) -> bool {
        let front = |pane: &Pane| matches!(pane.active_tab(), Some(Tab::File { path: open, .. }) if open == path);
        let docked = self.panes.iter().filter(|pane| self.open && front(pane)).count();
        docked + usize::from(self.float.as_deref() == Some(path)) > 1
    }

    /// Whether a tab or the floating panel holds `path`, in front or not.
    pub(super) fn has_file_tab(&self, path: &str) -> bool {
        self.float.as_deref() == Some(path)
            || self.panes.iter().any(|pane| {
                pane.tabs.iter().any(|tab| matches!(tab, Tab::File { path: open, .. } if open == path))
            })
    }

    pub(super) fn shows_file(&self, path: &str) -> bool {
        self.float.as_deref() == Some(path)
            || self.panes.iter().any(|pane| {
                matches!(pane.active_tab(), Some(Tab::File { path: open, .. }) if open == path)
            })
    }

    /// Whether `viewer` has its content of `path`.
    pub(super) fn holds(&self, path: &str, viewer: Viewer) -> bool {
        match viewer {
            Viewer::Image => self.images.iter().any(|image| image.path == path),
            Viewer::Pdf => self.images.iter().any(|image| image.path == path && image.pdf_revision.is_some()),
            Viewer::Sheet => self.sheets.iter().any(|sheet| sheet.path == path),
            Viewer::Html => self.pages.iter().any(|page| page.path == path),
            Viewer::Unsupported => true,
            _ => self.previews.iter().any(|preview| preview.path == path),
        }
    }

    /// Take out the image files that are not shown any more.
    pub(super) fn take_hidden_images(&mut self) -> Vec<super::file_image::ImageFile> {
        let images = std::mem::take(&mut self.images);
        let (shown, hidden): (Vec<_>, Vec<_>) = images
            .into_iter()
            .partition(|image| self.shows_file(&image.path));
        self.images = shown;
        for image in &hidden {
            // A closed tab's image gets here too; its place is not kept.
            if self.has_file_tab(&image.path)
                && let Some(kept) = image.kept()
            {
                self.places.insert(image.path.clone(), kept);
            }
        }
        hidden
    }

    fn keep_text(&mut self, preview: &Preview) {
        let kept = super::file_read::Kept::Text {
            first: preview.first,
            next: preview.next,
            offset: preview.source.kept_offset(&preview.scroll),
        };
        self.places.insert(preview.path.clone(), kept);
    }

    /// A viewer for the image or PDF at `path`, where it was left if its tab
    /// was behind another.
    pub(super) fn open_image(&mut self, path: &str) {
        if self.images.iter().any(|image| image.path == path) {
            return;
        }
        let mut image = super::file_image::ImageFile::new(path.to_owned());
        if let Some(kept) = self.places.get(path) {
            image.restore(kept);
        }
        self.images.push(image);
    }

    fn prune_previews(&mut self) {
        for preview in std::mem::take(&mut self.previews) {
            if self.shows_file(&preview.path) {
                self.previews.push(preview);
            } else {
                self.keep_text(&preview);
            }
        }
        let shown = self.shown_files();
        self.failures.retain(|path, _| shown.contains(path));
        self.stale.retain(|path, _| shown.contains(path));
        self.pages.retain(|page| shown.contains(&page.path));
        for sheet in self.sheets.iter().filter(|sheet| !shown.contains(&sheet.path)) {
            if let Some(kept) = sheet.kept() {
                self.places.insert(sheet.path.clone(), super::file_read::Kept::Sheet(kept));
            }
        }
        self.sheets.retain(|sheet| shown.contains(&sheet.path));
        let mut places = std::mem::take(&mut self.places);
        places.retain(|path, _| self.has_file_tab(path));
        self.places = places;
        let watched = self.watched_files();
        self.watches.retain(|(path, _)| watched.contains(path));
        let panes = &self.panes;
        self.diffs.retain(|diff| {
            panes
                .iter()
                .any(|pane| pane.active_tab().is_some_and(|tab| diff.belongs_to(tab)))
        });
        self.publish();
    }

    pub(super) fn publish(&self) {
        crate::diagnostics::set_panel_data(
            self.previews.iter().map(|preview| preview.text.len()).sum(),
        );
    }
}

thread_local! {
    /// The width the user dragged the dock to, shared by every session.
    static RIGHT_PREFERENCE: std::cell::Cell<Option<f32>> = std::cell::Cell::new(super::layout_widths::Widths::saved().right);
    /// The dock's rounded frame this frame, painted before its pages.
    static DOCK_PILL: std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { std::cell::Cell::new(None) };
}

/// The dock's rounded frame as last painted, for native pages that must
/// round their own corners; `None` when the dock draws no rounded frame.
pub(super) fn dock_pill() -> Option<gpui::Bounds<gpui::Pixels>> {
    DOCK_PILL.get()
}

/// Oracle three-column solve: the right bar takes the dragged width, else 45%
/// of the viewport, while the center keeps its minimum.
pub(super) fn right_width(viewport: f32, sidebar: f32) -> f32 {
    compute_columns(
        viewport,
        // The sidebar's own column, whatever it is, not a width to clamp.
        0.0,
        RIGHT_PREFERENCE
            .get()
            .unwrap_or(viewport * RIGHTBAR_DEFAULT_RATIO),
        sidebar,
        false,
    )
    .rightbar
}

impl Hero {
    /// Keep the widths the person dragged the two sidebars to.
    pub(super) fn save_widths(&self) {
        super::layout_widths::Widths { sidebar: self.sessions.width, right: RIGHT_PREFERENCE.get() }.save();
    }

    /// Show the open session's own panels, keeping those of the one it replaces.
    /// A session that does not exist yet has its own, under an empty id.
    pub(super) fn switch_panels(
        &mut self,
        previous: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let session = self.turn.session.clone();
        if previous.is_none() && session.is_none() {
            return;
        }
        let next = self
            .parked_panels
            .remove(session.as_deref().unwrap_or_default())
            .or_else(|| self.stored_panels(session.as_ref()?, window, cx));
        let parked = self.panels.swap(next, |image| cx.drop_image(image, None));
        for files in parked.files.iter().chain(
            parked
                .panes
                .iter()
                .filter_map(|pane| pane.navigator.files.as_ref()),
        ) {
            files.update(cx, |files, _| files.park());
        }
        for tab in parked.panes.iter().flat_map(|pane| &pane.tabs) {
            if let Tab::Chat(chat) = tab {
                self.leave_side_chat(chat, cx);
            }
        }
        self.parked_panels
            .insert(previous.unwrap_or_default(), parked);
        crate::diagnostics::set_panel_data(0);
        let selected = self.panels.selected;
        for pane in 0..self.panels.panes.len() {
            self.panels.selected = pane;
            if !self.panels.tabs.is_empty() {
                self.activate_tab(self.panels.active, window, cx);
            }
        }
        self.panels.selected = selected;
        if let Some(path) = self.panels.float.clone() {
            self.preview_file(path, window, cx);
        }
        // Restored images and HTML can already be present and skip preview_file.
        self.watch_files(window, cx);
        self.sync_right_width(window);
        if let Some(session) = session {
            self.watch_terminals(session, window, cx);
        }
    }

    /// Follow the terminals of the shown Session.
    pub(super) fn watch_terminals(
        &mut self,
        session: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let generation = self.panels.generation;
        let owner = cx.weak_entity();
        let failed = owner.clone();
        let target = window.to_async(cx);
        let failed_target = target.clone();
        let watched = session.clone();
        let mux = Mux::open(
            &[("terminal/watch", json!({"sessionId": session}))],
            move |_, value| {
                let Ok(terminals) = serde_json::from_value::<Vec<WebTerminalInfo>>(value) else {
                    return;
                };
                let _ = target.clone().update(|window, cx| {
                    let _ = owner.update(cx, |hero, cx| {
                        if hero.panels.generation == generation {
                            hero.adopt_terminals(&watched, terminals, window, cx);
                        }
                    });
                });
            },
            move |_| {
                let session = session.clone();
                let _ = failed_target.clone().update(|window, cx| {
                    let _ = failed.update(cx, |_, cx| {
                        cx.spawn_in(window, async move |hero, cx| {
                            cx.background_executor().timer(WATCH_RETRY).await;
                            let _ = hero.update_in(cx, |hero, window, cx| {
                                if hero.panels.generation == generation {
                                    hero.watch_terminals(session, window, cx);
                                }
                            });
                        })
                        .detach();
                    });
                });
            },
        );
        self.panels.roster = mux.ok();
    }

    /// Open a tab for each running agent terminal without one, and close those
    /// whose terminal ended while the agent controlled it.
    fn adopt_terminals(
        &mut self,
        session: &str,
        terminals: Vec<WebTerminalInfo>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.restore_terminals(session, &terminals, window, cx);
        let agent = |info: &WebTerminalInfo| info.origin == TerminalParty::Agent;
        let controlled = terminals
            .iter()
            .filter(|info| agent(info) && info.control == TerminalParty::Agent)
            .map(|info| info.id.clone())
            .collect();
        let before = std::mem::replace(&mut self.panels.agent_terminals, controlled);
        let shown = |hero: &Self, id: &str, cx: &App| {
            hero.panels
                .panes
                .iter()
                .enumerate()
                .find_map(|(pane, seat)| {
                    let tab = seat.tabs.iter().position(|tab| {
                    matches!(tab, Tab::Terminal(view) if view.read(cx).terminal_id() == id)
                })?;
                    Some((pane, tab))
                })
        };
        for id in before {
            if terminals.iter().all(|info| info.id != id)
                && let Some((pane, tab)) = shown(self, &id, cx)
            {
                let selected = self.panels.selected;
                self.panels.selected = pane;
                self.close_tab(tab, window, cx);
                if self.panels.split {
                    self.panels.selected = selected;
                }
            }
        }
        for info in terminals {
            if agent(&info)
                && info.state == TerminalProcessState::Running
                && shown(self, &info.id, cx).is_none()
            {
                let session = session.to_owned();
                self.open_right();
                let pane = cx.new(|cx| TerminalPane::attach(session, info, cx));
                self.add_terminal(pane, window, cx);
                self.sync_right_width(window);
                self.sync_composer(window, cx);
            }
        }
    }

    pub(super) fn right_panel_shortcut(
        &mut self,
        command: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(path) = self.panels.float.clone()
            && self.floating_focus.contains_focused(window, cx)
        {
            return match command {
                "page.close" => {
                    self.close_floating_panel(window, cx);
                    true
                }
                "page.refresh" => {
                    self.preview_file(path, window, cx);
                    true
                }
                _ => false,
            };
        }
        if !self.panels.open
            || self.pages.active.is_some()
            || !self
                .panel_focus
                .iter()
                .any(|focus| focus.contains_focused(window, cx))
        {
            return false;
        }
        match (command, self.panels.active_tab()) {
            ("pane.split", _) => return self.split_right(window, cx),
            ("pane.fullscreen.toggle", _) => self.toggle_right_fullscreen(window, cx),
            ("page.close", Some(tab))
                if *tab != Tab::Start || self.panels.tabs.len() > 1 || self.panels.split =>
            {
                self.close_tab(self.panels.active, window, cx);
            }
            ("page.refresh", Some(Tab::Files)) => {
                if let Some(files) = self.panels.files.clone() {
                    files.update(cx, |files, cx| files.refresh(window, cx));
                }
            }
            ("page.refresh", Some(Tab::File { path, .. })) => {
                self.preview_file(path.clone(), window, cx);
            }
            ("page.refresh", Some(Tab::Browser(pane))) => {
                pane.clone().update(cx, |pane, cx| pane.reload(cx));
            }
            _ => return false,
        }
        true
    }

    /// Whether the docked column takes the main column's whole width.
    pub(super) fn dock_covers_main(&self) -> bool {
        (self.panels.fullscreen || self.auto_fullscreen())
            && (self.panels.open || self.panels.slide.is_some())
    }

    /// Whether the dock comes in over the main column, which keeps its width.
    pub(super) fn dock_overlays(&self) -> bool {
        self.drawer() && dsh_ui_prelude::touch::is()
    }

    /// Whether the dock hides all of the main column.
    pub(super) fn dock_hides_main(&self) -> bool {
        self.dock_overlays() && self.panels.open && self.panels.slide.is_none() && self.panels.held.is_none()
    }

    fn toggle_right_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ease_sidebar(|hero| hero.panels.fullscreen = !hero.panels.fullscreen);
        self.sync_right_width(window);
        self.sync_composer(window, cx);
        cx.notify();
    }

    /// Oracle ui-sidebar-right: below the drawer breakpoint an open dock has
    /// no column track and presents fullscreen automatically, without
    /// changing the manual fullscreen mode.
    fn auto_fullscreen(&self) -> bool {
        self.drawer()
    }

    fn dock_width(&self, window: &Window) -> f32 {
        let viewport = f32::from(window.viewport_size().width);
        if self.panels.fullscreen || self.auto_fullscreen() {
            viewport - self.sidebar_width()
        } else {
            right_width(viewport, self.sidebar_width())
        }
    }

    fn can_split_right(&self, window: &Window) -> bool {
        // Each half needs a 100 px chip. The trailing half also needs the
        // fullscreen and collapse buttons, strip padding, gaps and border.
        // Fingers need a half as wide as the narrowest phone.
        let half = dsh_ui_prelude::touch::pick(100.0 + 56.0 + 16.0 + 12.0 + 1.0, 320.0);
        !self.panels.split && self.dock_width(window) / 2.0 >= half
    }

    fn split_right(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.can_split_right(window) {
            return false;
        }
        self.panels.split = true;
        self.panels.panes[1] = Pane::start();
        self.focus_dock_pane(1, window, cx);
        true
    }

    fn focus_dock_pane(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.panels.selected = ix;
        self.panel_focus[ix].focus(window);
        cx.notify();
    }

    pub(super) fn toggle_right(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.panels.open {
            self.slide_right(false);
        } else {
            self.sessions.narrow_open = false;
            self.open_right();
        }
        self.panels.publish();
        window.only_moves(|window| {
            self.sync_right_width(window);
            self.sync_composer(window, cx);
            cx.notify();
        });
    }

    fn slide_right(&mut self, open: bool) {
        let now = crate::platform::date_now();
        let from = self.panels.visible_fraction(now);
        self.ease_sidebar(|hero| hero.panels.open = open);
        if !open {
            self.panels.compaction_reveal = None;
        }
        if !open && matches!(self.panels.flash, Some((FlashTarget::Dock(_), _))) {
            self.panels.flash = None;
        }
        self.panels.split_drag = None;
        self.panels.width_drag = None;
        if super::motion::reduced() {
            self.panels.slide = None;
        } else {
            self.panels.slide = Some((now, from));
        }
    }

    pub(super) fn open_right(&mut self) {
        if !self.panels.open {
            if self.panels.panes[0].tabs.is_empty() {
                self.panels.panes[0] = Pane::start();
            }
            self.slide_right(true);
        }
    }

    /// Publish the docked column width before the composer measures its row.
    pub(super) fn sync_right_width(&self, window: &Window) {
        super::set_right_width(if self.panels.open && !self.dock_overlays() {
            self.dock_width(window)
        } else {
            0.0
        });
    }

    fn open_files_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panels.reveal(Tab::Files, true, self.panels.open);
        self.panels.prune_previews();
        self.prepare_files(window, cx);
        cx.notify();
    }

    /// Reveal the Workspace files page from anywhere in the session.
    pub(super) fn open_files_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_right();
        self.open_files_tab(window, cx);
        self.sync_right_width(window);
        self.sync_composer(window, cx);
    }

    /// Show the Timeline panel `panel` as the selected sidebar tab.
    pub(super) fn reveal_timeline_tab(
        &mut self,
        panel: Entity<dsh_experimental_timeline::units::u057b::panel::TimelinePanelView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_right();
        let already_open = self.panels.open;
        self.panels.reveal(Tab::Timeline(panel), true, already_open);
        self.panels.prune_previews();
        self.sync_right_width(window);
        self.sync_composer(window, cx);
        cx.notify();
    }

    fn open_mirrored_plugin_tab(
        &mut self,
        entry: super::plugin_bridge::SlotEntry,
        kind: Option<String>,
        background: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = self.plugin_tab_title(&entry);
        let Some(key) = entry.key else {
            return;
        };
        // The Start page opens the same tab without naming its type.
        let known = self.panels.tabs.iter().find(|tab| matches!(tab, Tab::Plugin { key: open, .. } if *open == key)).cloned();
        let tab = known.unwrap_or_else(|| {
            let title = title.unwrap_or_else(|| key.clone().into());
            Tab::Plugin { key, title, kind }
        });
        if background {
            if !self.panels.tabs.contains(&tab) {
                self.panels.tabs.push(tab);
                cx.notify();
            }
            return;
        }
        let already_open = self.panels.open;
        self.open_right();
        self.panels.reveal(tab, true, already_open);
        self.panels.prune_previews();
        self.sync_right_width(window);
        self.sync_composer(window, cx);
        cx.notify();
    }

    /// Open the changes of the shown Session's own checkout.
    pub(super) fn open_changes_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let source = forge_panel::Source::Local(forge_panel::Scope::Branch);
        self.open_changes(source, window, cx);
    }

    /// Open the changes of `source` in the shown Session, or the tab that has
    /// them, when the forge bundle is enabled.
    fn open_changes(&mut self, source: forge_panel::Source, window: &mut Window, cx: &mut Context<Self>) {
        if self.forge_enabled != Some(true) {
            return;
        }
        let Some(session) = self.file_scope() else {
            return;
        };
        let key = source.tab();
        self.open_right();
        if let Some((pane, index)) = self.changes_tab(&key) {
            self.panels.select_pane(pane);
            self.panels.panes[pane].active = index;
            if let Some(Tab::Changes { view, .. }) = self.panels.panes[pane].tabs.get(index) {
                view.update(cx, |view, cx| view.refresh(cx));
            }
            self.sync_right_width(window);
            self.sync_composer(window, cx);
            cx.notify();
            return;
        }
        let already_open = self.panels.open;
        let view = self.changes_of(session, source, window, cx);
        self.panels
            .reveal(Tab::Changes { key, view }, true, already_open);
        self.panels.prune_previews();
        self.sync_right_width(window);
        self.sync_composer(window, cx);
        cx.notify();
    }

    /// A view of the changes of `source`, whose notices and quotes this chat takes.
    fn changes_of(
        &mut self,
        session: String,
        source: forge_panel::Source,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<super::changes_view::ChangesView> {
        use super::changes_view::{ChangesEvent, ChangesView};
        let panel = self.forge_follower(session, window, cx);
        let hero = cx.weak_entity();
        let view = cx.new(|cx| ChangesView::of_session(source, panel, hero, window, cx));
        cx.subscribe_in(&view, window, |hero, view, event: &ChangesEvent, window, cx| match event {
            ChangesEvent::Notice { text, success: true } => hero.show_success_toast(text.clone(), window, cx),
            ChangesEvent::Notice { text, success: false } => hero.show_warning_toast(text.clone(), window, cx),
            ChangesEvent::Removed { text, undo } => hero.show_removed_toast(text.clone(), undo.clone(), window, cx),
            ChangesEvent::Quote(quote) => hero.quote_changes(view, quote, window, cx),
            ChangesEvent::OpenFile(path) => hero.open_workspace_path(path.clone(), window, cx),
            ChangesEvent::CreateChangeRequest => hero.prompt_create_change_request(window, cx),
            ChangesEvent::CountsChanged => cx.notify(),
        })
        .detach();
        view
    }

    /// The pane and tab index of one changes tab.
    fn changes_tab(&self, key: &str) -> Option<(usize, usize)> {
        self.panels.panes.iter().enumerate().find_map(|(pane, tabs)| {
            tabs.tabs
                .iter()
                .position(|tab| matches!(tab, Tab::Changes { key: open, .. } if open == key))
                .map(|index| (pane, index))
        })
    }

    /// Show the notices a changes panel reports.
    pub(super) fn follow_changes(
        &mut self,
        panel: &Entity<forge_panel::ForgePanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.subscribe_in(
            panel,
            window,
            |hero, panel, event: &forge_panel::ForgeEvent, window, cx| match event {
                forge_panel::ForgeEvent::Toast(toast) => match toast.undo.clone() {
                    Some(url) if toast.success => hero.show_forge_undo_toast(
                        toast.text.clone(),
                        panel.read(cx).session.clone(),
                        url,
                        window,
                        cx,
                    ),
                    _ if toast.success => {
                        hero.show_success_toast(toast.text.clone(), window, cx)
                    }
                    _ => hero.show_warning_toast(toast.text.clone(), window, cx),
                },
                forge_panel::ForgeEvent::TurnOn => hero.turn_on_forge_parts(window, cx),
                forge_panel::ForgeEvent::Prompt => {
                    if hero.turn.session.as_ref() == Some(&panel.read(cx).session) {
                        hero.prompt_create_change_request(window, cx);
                    }
                }
                forge_panel::ForgeEvent::Show(source) => {
                    if hero.turn.session.as_ref() == Some(&panel.read(cx).session) {
                        hero.close_environment_overlay(cx);
                        hero.open_changes(source.clone(), window, cx);
                    }
                }
            },
        )
        .detach();
    }

    /// Read the forge bundle's enabled state and close its tabs once it is gone.
    pub(super) fn load_forge_bundle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let (bundles, plugins) = futures::join!(
                transport::unary::<Value>("pluginManager/listBundles", json!({})),
                transport::unary::<Value>("pluginManager/listPlugins", json!({})),
            );
            let _ = this.update_in(cx, |hero, window, cx| {
                let locale = cx.global::<dsh_ui_prelude::locale::Catalog>().locale();
                let listed = bundles
                    .ok()
                    .and_then(|bundles| super::forge_parts::read(bundles, plugins.ok(), locale));
                hero.forge_listed(listed, window, cx);
            });
        })
        .detach();
    }

    /// Close every forge changes tab.
    pub(super) fn close_forge_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while let Some((pane, index)) = self.changes_tab_any() {
            self.panels.select_pane(pane);
            self.close_tab(index, window, cx);
        }
        self.sync_right_width(window);
        self.sync_composer(window, cx);
    }

    /// Any open changes tab.
    fn changes_tab_any(&self) -> Option<(usize, usize)> {
        self.panels.panes.iter().enumerate().find_map(|(pane, tabs)| {
            tabs.tabs
                .iter()
                .position(|tab| matches!(tab, Tab::Changes { .. }))
                .map(|index| (pane, index))
        })
    }

    /// A plugin's view of a tool call opens files as the window's own rows do.
    pub(super) fn open_files_for_plugins(&self, cx: &Context<Self>) {
        let hero = cx.weak_entity();
        super::plugin_bridge::on_open_file(Rc::new(move |path, line, cx| {
            let _ = hero.update(cx, |hero, cx| {
                hero.plugin_sidebar_actions.push(PluginSidebarAction::OpenFile { path, line });
                cx.notify();
            });
        }));
        let hero = cx.weak_entity();
        super::plugin_bridge::on_open_plugins(Rc::new(move |target, cx| {
            let _ = hero.update(cx, |hero, cx| {
                hero.plugin_sidebar_actions.push(PluginSidebarAction::OpenPlugins(target));
                cx.notify();
            });
        }));
        let hero = cx.weak_entity();
        super::plugin_bridge::on_open_settings(Rc::new(move |section, cx| {
            let _ = hero.update(cx, |hero, cx| {
                hero.plugin_sidebar_actions.push(PluginSidebarAction::OpenSettings(section));
                cx.notify();
            });
        }));
        let hero = cx.weak_entity();
        super::plugin_bridge::on_add_workspace(Rc::new(move |path, cx| {
            let queued = hero.update(cx, |hero, cx| {
                hero.plugin_sidebar_actions.push(PluginSidebarAction::AddWorkspace(path));
                cx.notify();
            });
            if queued.is_err() {
                super::plugin_bridge::workspace_added(false);
            }
        }));
        let hero = cx.weak_entity();
        super::plugin_bridge::on_sidebar_call(Rc::new(move |call, cx| {
            let _ = hero.update(cx, |hero, cx| {
                cx.notify();
                hero.plugin_sidebar_actions.push(match call {
                    SidebarCall::Types(types) => return hero.name_plugin_tabs(types),
                    SidebarCall::Open { kind, provider_id, options } => PluginSidebarAction::OpenTab { kind, provider_id, options },
                    SidebarCall::OpenResource { address, kind, provider_id, options } => {
                        PluginSidebarAction::OpenResource { address, kind: Some(kind), provider_id, options }
                    }
                    SidebarCall::Close { id } => PluginSidebarAction::Close { id: Some(id) },
                    SidebarCall::Focus { id, reveal } => PluginSidebarAction::Focus { id, reveal },
                    SidebarCall::Expand { expanded } => PluginSidebarAction::Expand { expanded },
                    SidebarCall::Page { id } => PluginSidebarAction::Page { id },
                    SidebarCall::ToggleSidebar => PluginSidebarAction::ToggleSidebar,
                    SidebarCall::Chat(chat) => PluginSidebarAction::Chat(chat),
                });
            });
        }));
    }

    /// The name of a plugin's tab: what the plugin draws as its title, else
    /// what it registered for the type.
    fn plugin_tab_title(&self, entry: &super::plugin_bridge::SlotEntry) -> Option<SharedString> {
        let named = entry.key.as_ref().and_then(|key| self.panels.plugin_types.titles.get(key));
        entry.label.iter().chain(named).find(|title| !title.is_empty()).map(Into::into)
    }

    fn name_plugin_tabs(&mut self, types: super::plugin_bridge::SidebarTabTypes) {
        self.panels.plugin_types = types;
        for entry in super::plugin_bridge::catalog() {
            let Some(name) = self.plugin_tab_title(&entry).filter(|_| entry.slot == "sidebar.right.pane.tab") else { continue };
            for tab in self.panels.panes.iter_mut().flat_map(|pane| &mut pane.tabs) {
                if let Tab::Plugin { key, title, .. } = tab
                    && Some(&*key) == entry.key.as_ref()
                {
                    *title = name.clone();
                }
            }
        }
    }

    /// Open what a `dsh-resource://` address names: a file of the shown Session,
    /// or a chat beside it.
    fn open_address_for_plugins(&mut self, address: &str, line: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        use dsh_client_ui_sidebar_documentpreview::units::u166a::workspace::{FileAddress, parse_file_address};
        use dsh_client_ui_subagent::units::{u156a, u156b::{SessionTarget, parse_subagent_chat_address}};
        match (parse_file_address(address), parse_subagent_chat_address(address)) {
            (Some(FileAddress::Session { session_id, path }), _) if self.turn.session.as_deref() == Some(&session_id) => {
                self.open_workspace_file(path, line, window, cx);
            }
            (_, Some(SessionTarget::Session(session))) => self.open_aside(session.to_string(), None, None, window, cx),
            (_, Some(SessionTarget::Subagent(chat))) => {
                let session = chat.child_session_id.to_string();
                let address = u156a::SubagentAddress {
                    parent_session_id: chat.parent_session_id,
                    child_session_id: chat.child_session_id,
                    mode: super::subagents::mode_of(chat.mode.as_str()),
                };
                self.open_aside(session, Some(address), None, window, cx);
            }
            _ => log::warn!("plugin bridge: nothing here opens the address a plugin asked for"),
        }
    }

    fn go_to_chat_for_plugins(&mut self, chat: super::plugin_bridge::ChatCall, window: &mut Window, cx: &mut Context<Self>) {
        use super::plugin_bridge::ExistingDraft;
        if let Some(address) = chat.address {
            self.subagents.know(&dsh_client_ui_subagent::units::u156a::SubagentAddress {
                mode: super::subagents::mode_of(&address.mode),
                parent_session_id: address.parent_session_id.into(),
                child_session_id: address.child_session_id.into(),
            });
        }
        self.open_session(chat.id.as_deref(), window, cx);
        let Some(draft) = chat.draft else { return };
        let begun = !self.turn.draft.is_empty() || !self.turn.attachments.is_empty();
        match (draft.existing, draft.prompt) {
            (ExistingDraft::Replace, prompt) => self.turn.draft = prompt.unwrap_or_default(),
            (_, None) => return,
            (_, Some(prompt)) if !begun => self.turn.draft = prompt,
            (ExistingDraft::Keep, _) => return,
            (ExistingDraft::Append, Some(prompt)) => {
                if !self.turn.draft.is_empty() {
                    self.turn.draft.push('\n');
                }
                self.turn.draft.push_str(&prompt);
            }
        }
        self.turn.draft_revision += 1;
        self.sync_composer(window, cx);
        cx.notify();
    }

    /// The right sidebar of the shown Session as plugins ask for it.
    fn sidebar_for_plugins(&self, cx: &App) -> Value {
        let panes = &self.panels.panes[..if self.panels.split { 2 } else { 1 }];
        // The Start page a closed sidebar keeps is one the original adds when
        // the sidebar opens.
        let empty = !self.panels.open && panes.iter().flat_map(|pane| &pane.tabs).all(|tab| matches!(tab, Tab::Start));
        let tabs: Vec<Value> = panes
            .iter()
            .enumerate()
            .filter(|_| !empty)
            .flat_map(|(pane, tabs)| tabs.tabs.iter().map(move |tab| tab_for_plugins(pane, tab, cx)))
            .collect();
        let active = self
            .panels
            .active_tab()
            .filter(|_| !empty)
            .map(|tab| tab_for_plugins(self.panels.selected, tab, cx)["id"].clone());
        let mut state = json!({ "expanded": self.panels.open, "tabs": tabs });
        // Absent rather than null, as the page compares with `undefined`.
        if let Some(session) = &self.turn.session {
            state["session"] = json!(session);
        }
        if let Some(active) = active {
            state["active"] = active;
        }
        if let Some(panel) = self.pages.active {
            state["page"] = json!(panel.id());
        }
        state
    }

    pub(super) fn show_plugins_the_sidebar(&mut self, cx: &Context<Self>) {
        let called = std::mem::take(&mut self.plugin_called_sidebar);
        super::plugin_bridge::set_side_panel(called, || self.sidebar_for_plugins(cx));
    }

    /// The pane and place of the tab plugins know as `id`.
    fn tab_of_plugins(&self, id: &str, cx: &App) -> Option<(usize, usize)> {
        self.panels.panes.iter().enumerate().find_map(|(pane, tabs)| {
            let at = tabs.tabs.iter().position(|tab| tab_for_plugins(pane, tab, cx)["id"] == id)?;
            Some((pane, at))
        })
    }

    /// Apply navigation requests queued outside the window event flow.
    pub(super) fn flush_plugin_sidebar_actions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let actions = std::mem::take(&mut self.plugin_sidebar_actions);
        self.plugin_called_sidebar |= !actions.is_empty();
        for action in actions {
            match action {
                // The window keeps its chat while a message is on its way there.
                PluginSidebarAction::Chat(_) if self.startup_submit.is_some() || self.turn.busy() => {
                    self.plugin_sidebar_actions.push(action);
                }
                PluginSidebarAction::Chat(chat) => self.go_to_chat_for_plugins(chat, window, cx),
                PluginSidebarAction::OpenTab { kind, provider_id, options } => {
                    let place = self.plan_placement(&options, cx);
                    let params = options.get("params").cloned().unwrap_or(Value::Null);
                    match kind.as_str() {
                        "terminal" => {
                            let shell_path = params.get("shellPath").and_then(Value::as_str).map(str::to_owned);
                            if place.behind {
                                self.open_terminal_behind(shell_path, window, cx);
                            } else {
                                self.open_terminal(shell_path, window, cx);
                            }
                        }
                        "browser" => {
                            let url = params.get("url").and_then(Value::as_str);
                            if place.behind {
                                self.open_browser_behind(url, window, cx);
                            } else {
                                self.open_browser_at(url, window, cx);
                            }
                        }
                        _ => {
                            if let Some(entry) = mirrored_tab_entry(provider_id.as_deref(), &kind) {
                                self.open_mirrored_plugin_tab(entry, Some(kind.clone()), place.behind, window, cx);
                            } else if kind == "files" && place.behind {
                                self.open_files_behind(window, cx);
                            } else if kind == "files" {
                                self.open_files_command(window, cx);
                            }
                        }
                    }
                    self.settle_placement(place, window, cx);
                }
                PluginSidebarAction::OpenResource { address, kind, provider_id, options } => {
                    let place = self.plan_placement(&options, cx);
                    if let Some(kind) = kind
                        && let Some(entry) = mirrored_tab_entry(provider_id.as_deref(), &kind)
                    {
                        self.open_mirrored_plugin_tab(entry, Some(kind), place.behind, window, cx);
                    } else if !(place.behind && self.open_file_behind(&address, cx)) {
                        let line = options.pointer("/params/line").and_then(Value::as_u64);
                        self.open_address_for_plugins(&address, line, window, cx);
                    }
                    self.settle_placement(place, window, cx);
                }
                PluginSidebarAction::Close { id: Some(id) } => {
                    if let Some((pane, index)) = self.tab_of_plugins(&id, cx) {
                        // The last tab takes the sidebar with it.
                        let last = !self.panels.split && self.panels.panes[pane].tabs.len() == 1;
                        self.panels.select_pane(pane);
                        self.close_tab(index, window, cx);
                        if last && self.panels.open {
                            self.toggle_right(window, cx);
                        }
                        self.sync_right_width(window);
                        self.sync_composer(window, cx);
                    }
                }
                PluginSidebarAction::Close { id: None } => {}
                PluginSidebarAction::Focus { id, reveal } => {
                    if let Some((pane, index)) = self.tab_of_plugins(&id, cx) {
                        if reveal && !self.panels.open {
                            self.toggle_right(window, cx);
                        }
                        self.panels.select_pane(pane);
                        self.activate_tab(index, window, cx);
                        cx.notify();
                    }
                }
                PluginSidebarAction::Expand { expanded } => {
                    if self.panels.open != expanded {
                        self.toggle_right(window, cx);
                    }
                }
                PluginSidebarAction::OpenFile { path, line } => self.open_workspace_file(path, line, window, cx),
                PluginSidebarAction::OpenPlugins(target) => self.open_plugins_at(target, window, cx),
                PluginSidebarAction::OpenSettings(section) => self.open_settings_at(&section, window, cx),
                PluginSidebarAction::AddWorkspace(path) => self.add_workspace_for_plugins(path, window, cx),
                PluginSidebarAction::Page { id: None } => self.close_panel(window, cx),
                PluginSidebarAction::Page { id: Some(id) } => match super::pages::Panel::named(&id) {
                    Some(panel) => self.open_panel(panel, window, cx),
                    None => log::warn!("plugin bridge: nothing here shows the page a plugin asked for"),
                },
                PluginSidebarAction::ToggleSidebar => self.toggle_sidebar(window, cx),
            }
        }
    }

    /// Open a terminal tab, replacing the active Start page.
    pub(super) fn open_terminal(
        &mut self,
        shell_path: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.file_scope() else {
            return;
        };
        self.panels.guide_menu = None;
        self.open_right();
        let pane = cx.new(|cx| TerminalPane::start(session, shell_path, cx));
        self.add_terminal(pane, window, cx);
        self.sync_right_width(window);
        self.sync_composer(window, cx);
    }

    fn add_terminal(
        &mut self,
        pane: Entity<TerminalPane>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.follow_terminal(&pane, window, cx);
        self.panels.open(Tab::Terminal(pane), true);
        self.panels.prune_previews();
        cx.notify();
    }

    fn follow_terminal(
        &self,
        pane: &Entity<TerminalPane>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.subscribe_in(pane, window, |hero, pane, event, window, cx| match event {
            PaneEvent::New => hero.replace_terminal(pane, window, cx),
        })
        .detach();
    }

    /// Open a Browser tab, replacing the active Start page.
    pub(super) fn open_browser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_browser_at(None, window, cx);
    }

    /// Follow a Browser tab: its chip shows the page's host name, and its
    /// page annotations become composer text for the user to edit and send.
    pub(super) fn watch_browser(pane: &Entity<BrowserPane>, cx: &mut Context<Self>) {
        cx.observe(pane, |_, _, cx| cx.notify()).detach();
        cx.subscribe(pane, |hero, _, ready: &super::browser::AnnotationsReady, cx| {
            let mut text = ready.0.clone();
            let editor = hero.composer.read(cx).editor();
            editor.update(cx, |input, cx| {
                if !input.draft().text().is_empty() {
                    text.insert_str(0, "\n\n");
                }
                input.insert_text(&text, cx);
            });
            cx.notify();
        })
        .detach();
    }

    /// Open a Browser tab on `url`, or an empty one.
    pub(super) fn open_browser_at(
        &mut self,
        url: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        {
            let url = url.map(str::to_owned);
            if self.in_host(window, cx, move |hero, window, cx| {
                hero.open_browser_at(url.as_deref(), window, cx);
            }) {
                return;
            }
        }
        self.panels.guide_menu = None;
        self.open_right();
        let pane = cx.new(|cx| BrowserPane::new(window, cx));
        if let Some(url) = url {
            pane.update(cx, |pane, cx| pane.load(url, cx));
        }
        let empty = url.is_none();
        Self::watch_browser(&pane, cx);
        self.panels.open(Tab::Browser(pane.clone()), true);
        self.panels.prune_previews();
        self.sync_right_width(window);
        self.sync_composer(window, cx);
        // An empty tab is waiting for an address, so typing goes there.
        if empty {
            pane.read(cx).focus_address(window, cx);
        }
        cx.notify();
    }

    /// Show the tab of a side chat that is already open in the selected pane.
    pub(super) fn reveal_side_chat(
        &mut self,
        session: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let found = self.panels.tabs.iter().position(|tab| {
            matches!(tab, Tab::Chat(chat)
                if chat.read(cx).side_session().is_some_and(|(id, _)| id == session))
        });
        let Some(index) = found else {
            return false;
        };
        let tab = self.panels.tabs[index].clone();
        self.open_chat_tab(tab, window, cx);
        true
    }

    pub(super) fn open_chat_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.open_chat_tab_in(tab, true, window, cx);
    }

    /// Open `tab`; `replace_start` lets it take the place of a Start page.
    pub(super) fn open_chat_tab_in(
        &mut self,
        tab: Tab,
        replace_start: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let already_open = self.panels.open;
        self.panels.guide_menu = None;
        self.open_right();
        self.panels.reveal(tab, replace_start, already_open);
        self.panels.prune_previews();
        self.sync_right_width(window);
        self.sync_composer(window, cx);
        cx.notify();
    }

    /// The target for a dragged session over the place the closed sidebar opens in.
    pub(super) fn closed_aside_target(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.panels.open || self.dragged_aside(cx).is_none() {
            return None;
        }
        let target = self
            .aside_target(None, false, cx)
            .top_0()
            .right_0()
            .h_full()
            .w(px(self.dock_width(window)));
        Some(gpui::deferred(target).with_priority(2).into_any_element())
    }

    /// Put a fresh terminal where an ended one was.
    fn replace_terminal(
        &mut self,
        ended: &Entity<TerminalPane>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = Tab::Terminal(ended.clone());
        let Some((pane, ix)) = self
            .panels
            .panes
            .iter()
            .enumerate()
            .find_map(|(pane, seat)| {
                let ix = seat.tabs.iter().position(|open| *open == tab)?;
                Some((pane, ix))
            })
        else {
            return;
        };
        ended.update(cx, |pane, cx| pane.close(cx));
        self.panels.selected = pane;
        self.panels.active = ix;
        self.panels.tabs[ix] = Tab::Start;
        self.open_terminal(None, window, cx);
    }

    /// Open the shell menu and ask the Host which shells it has.
    fn load_guide_shells(&mut self, pane: usize, window: &Window, cx: &mut Context<Self>) {
        let Some(session) = self.file_scope() else {
            return;
        };
        self.panels.guide_menu = Some((pane, GuideMenu::Shells(ShellMenuState::Loading)));
        cx.notify();
        cx.spawn_in(window, async move |hero, cx| {
            let state = match super::terminal::shells(&session).await {
                Ok(shells) => {
                    let preferred = super::terminal::preferred_shell();
                    let selected_shell = shells
                        .iter()
                        .find(|shell| Some(&shell.path) == preferred.as_ref())
                        .or_else(|| shells.first())
                        .map(|shell| shell.path.clone());
                    ShellMenuState::Ready(TerminalLaunchShells {
                        shells: shells
                            .into_iter()
                            .map(|shell| LaunchShell {
                                name: shell.name,
                                path: shell.path,
                            })
                            .collect(),
                        selected_shell,
                    })
                }
                Err(message) => ShellMenuState::Failed(message),
            };
            let _ = hero.update(cx, |hero, cx| {
                let current = hero.file_scope().as_deref() == Some(&session);
                if let Some((at, GuideMenu::Shells(menu))) = &mut hero.panels.guide_menu
                    && *at == pane
                    && current
                {
                    *menu = state;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn guide_shell_menu(
        &self,
        pane: usize,
        state: &ShellMenuState,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = cx.theme().palette;
        let mut menu = super::menu::surface(cx)
            .max_w(px(480.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(|hero, event: &gpui::MouseDownEvent, _, cx| {
                super::press::dismissed(SHELL_MENU, event.position);
                hero.close_guide_menu(cx);
            }));
        for row in shell_menu_items(state) {
            let label = match row.id.as_str() {
                "error" => cx.t_with(
                    "sidebarTerminal",
                    "failed",
                    &[("message", &row.label_key_or_text)],
                ),
                "loading" | "empty" | "retry" => cx.t("sidebarTerminal", &row.label_key_or_text),
                _ => row.label_key_or_text.clone().into(),
            };
            let (path, retry) = (row.id.clone(), row.retry);
            menu = menu.child(
                div()
                    .id(SharedString::from(format!("guide-shell-{}", row.id)))
                    .menu_row()
                    .text_color(if row.disabled {
                        p.alias_label_tertiary
                    } else {
                        p.alias_label_primary
                    })
                    .child(div().flex_1().min_w_0().child(truncated(label)))
                    .when(row.selected, |item| {
                        item.child(
                            icon("check-outline")
                                .size(16.0)
                                .color(p.alias_label_primary),
                        )
                    })
                    .when(!row.disabled, |item| {
                        item.cursor_pointer()
                            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                            .on_click(cx.listener(move |hero, _, window, cx| {
                                cx.stop_propagation();
                                if retry {
                                    hero.load_guide_shells(pane, window, cx);
                                } else {
                                    hero.open_terminal(Some(path.clone()), window, cx);
                                }
                            }))
                    }),
            );
        }
        menu
    }

    /// Close the open Start page menu; returns whether one was open.
    pub(super) fn close_guide_menu(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.panels.guide_menu.take().is_some();
        if open {
            cx.notify();
        }
        open
    }

    /// Whether a terminal screen has the keyboard.
    pub(super) fn terminal_focused(&self, window: &Window, cx: &App) -> bool {
        self.panels.panes.iter().any(|pane| {
            matches!(pane.active_tab(), Some(Tab::Terminal(pane)) if pane.read(cx).takes_keys(window))
        })
    }

    /// Open the right sidebar on the turn's review tab at one changed file.
    pub(super) fn open_changes_review(
        &mut self,
        seq: i64,
        turn: u64,
        index: usize,
        files: Rc<Vec<super::activity::ChangedFile>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        let listed = files.clone();
        if !self.in_host(window, cx, move |hero, window, cx| {
            hero.show_diff(Some(session), seq, turn, index, listed, window, cx);
        }) {
            self.show_diff(None, seq, turn, index, files, window, cx);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn show_diff(
        &mut self,
        session: Option<String>,
        seq: i64,
        turn: u64,
        index: usize,
        files: Rc<Vec<super::activity::ChangedFile>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let already_open = self.panels.open;
        self.open_right();
        // A turn has one review tab; another file of it moves that tab.
        let (mut split, mut wrap) = (true, false);
        for pane in &mut self.panels.panes {
            for tab in &mut pane.tabs {
                if let Tab::Diff {
                    session: open,
                    seq: open_seq,
                    index: selected,
                    split: open_split,
                    wrap: open_wrap,
                    ..
                } = tab
                    && *open == session
                    && *open_seq == seq
                {
                    *selected = index;
                    (split, wrap) = (*open_split, *open_wrap);
                }
            }
        }
        self.panels.review_menu = false;
        let tab = Tab::Diff {
            session: session.clone(),
            seq,
            turn,
            index,
            files,
            split,
            wrap,
        };
        self.panels.reveal(tab, true, already_open);
        self.panels.prune_previews();
        self.sync_right_width(window);
        self.sync_composer(window, cx);
        self.load_diff(session, seq, index, window, cx);
    }

    fn load_diff(
        &mut self,
        session: Option<String>,
        seq: i64,
        index: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(source) = session.clone().or_else(|| self.turn.session.clone()) else {
            return;
        };
        let generation = self.panels.generation;
        let key = (session.clone(), seq, index);
        self.panels.failed_diffs.retain(|failed| *failed != key);
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let result = fetch_diff(source, seq, index)
                .await
                .map(|diff| DiffView { session, ..diff });
            let _ =
                owner.update(cx, |hero, cx| {
                    if hero.panels.generation != generation
                        || result.as_ref().is_ok_and(|diff| {
                            !hero.panels.panes.iter().any(|pane| {
                                pane.active_tab().is_some_and(|tab| diff.belongs_to(tab))
                            })
                        })
                    {
                        return;
                    }
                    match result {
                        Ok(diff) => {
                            hero.panels.diffs.retain(|shown| {
                                (&shown.session, shown.seq, shown.index)
                                    != (&diff.session, diff.seq, diff.index)
                            });
                            hero.panels.diffs.push(diff);
                        }
                        Err(error) => {
                            log::warn!("{error}");
                            hero.panels.failed_diffs.retain(|failed| *failed != key);
                            hero.panels.failed_diffs.push(key);
                        }
                    }
                    cx.notify();
                });
        })
        .detach();
    }

    pub(super) fn open_compaction_summary(
        &mut self,
        seq: u64,
        summary_seq: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.load_compaction_summary(seq, summary_seq, true, window, cx);
    }

    pub(super) fn load_compaction_summary(
        &mut self,
        seq: u64,
        summary_seq: u64,
        open_sidebar: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        let address = self.subagents.wire_address(&session);
        self.load_compaction_summary_with(seq, open_sidebar, read_compaction_summary(address, summary_seq), window, cx);
    }

    fn load_compaction_summary_with(
        &mut self,
        seq: u64,
        open_sidebar: bool,
        read: impl std::future::Future<Output = Result<Option<String>, String>> + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.turn.session.clone() else { return };
        let generation = self.panels.generation;
        if open_sidebar {
            self.panels.compaction_reveal = Some(seq);
        }
        if let Some(text) = self
            .panels
            .compactions
            .get(&seq)
            .and_then(|state| state.text.clone())
        {
            if open_sidebar {
                let already_open = self.panels.open;
                self.open_right();
                self.panels
                    .reveal(Tab::Compaction { seq, text }, true, already_open);
                self.sync_right_width(window);
                self.sync_composer(window, cx);
            }
            cx.notify();
            return;
        }
        let state = self.panels.compactions.entry(seq).or_default();
        if state.opening {
            return;
        }
        state.opening = true;
        state.failure = None;
        cx.notify();
        cx.spawn_in(window, async move |owner, cx| {
            let result = read.await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                if hero.panels.generation != generation
                    || hero.turn.session.as_ref() != Some(&session)
                {
                    return;
                }
                let Some(state) = hero.panels.compactions.get_mut(&seq) else {
                    return;
                };
                state.opening = false;
                let reveal = hero.panels.compaction_reveal == Some(seq);
                if reveal {
                    hero.panels.compaction_reveal = None;
                }
                match result {
                    Ok(Some(text)) => {
                        let text = SharedString::from(text);
                        state.text = Some(text.clone());
                        if reveal {
                            let already_open = hero.panels.open;
                            hero.open_right();
                            hero.panels
                                .reveal(Tab::Compaction { seq, text }, true, already_open);
                            hero.sync_right_width(window);
                            hero.sync_composer(window, cx);
                        }
                    }
                    other => {
                        let key = if other.is_err() {
                            "message.compaction.readFailed"
                        } else {
                            "message.compaction.notFound"
                        };
                        state.failure = Some(cx.t("chat", key));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Open the right sidebar on the full text of a plan under review.
    pub(super) fn open_plan_tab(
        &mut self,
        text: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        {
            let text = text.clone();
            if self.in_host(window, cx, move |hero, window, cx| {
                hero.open_plan_tab(text, window, cx);
            }) {
                return;
            }
        }
        let already_open = self.panels.open;
        self.open_right();
        let title = markdown_plain_text(&text, "first-line");
        let title = if title.is_empty() {
            cx.t("plan", "preview.title")
        } else {
            title.into()
        };
        self.panels
            .reveal(Tab::Plan { text, title }, true, already_open);
        self.panels.prune_previews();
        self.sync_right_width(window);
        self.sync_composer(window, cx);
        cx.notify();
    }

    /// A side chat that is no longer shown has no button left to stop a reply
    /// being read aloud, so the reading ends with it.
    fn leave_side_chat(&self, chat: &gpui::Entity<Hero>, cx: &App) {
        let session = &chat.read(cx).turn.session;
        if let Some(id) = session
            && *session != self.turn.session
        {
            super::read_aloud::leave(id, cx);
        }
    }

    fn close_tab(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix >= self.panels.tabs.len() {
            return;
        }
        let closed = self.panels.remove(ix);
        self.release_tab(closed, cx);
        if self.panels.tabs.is_empty() {
            if self.panels.split {
                let remaining = 1 - self.panels.selected;
                self.unsplit_dock(remaining, window, cx);
            } else {
                self.panels.tabs.push(Tab::Start);
            }
        }
        self.activate_tab(self.panels.active, window, cx);
    }

    /// What the menu of a tab can close; `None` when the tab is gone.
    pub(super) fn menu_tabs(&self, pane: usize, index: usize) -> Option<MenuTabs> {
        let tabs = &self.panels.panes[pane].tabs;
        let tab = tabs.get(index)?;
        let close = self.panels.split || *tab != Tab::Start || tabs.len() > 1;
        close.then_some(MenuTabs {
            close,
            count: tabs.len(),
        })
    }

    /// Close a pane's tabs in `range` except `kept`.
    pub(super) fn close_tabs(
        &mut self,
        pane: usize,
        range: std::ops::Range<usize>,
        kept: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_dock_pane(pane, window, cx);
        for index in range.rev().filter(|index| Some(*index) != kept) {
            self.close_tab(index, window, cx);
        }
    }

    fn unsplit_dock(&mut self, remaining: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((FlashTarget::Dock(pane), start)) = self.panels.flash {
            self.panels.flash = (pane == remaining).then_some((FlashTarget::Dock(0), start));
        }
        self.panels.panes[0] = std::mem::take(&mut self.panels.panes[remaining]);
        self.panels.split = false;
        self.panels.split_fraction = None;
        self.panels.split_drag = None;
        self.focus_dock_pane(0, window, cx);
    }

    fn move_dock_tab(
        &mut self,
        drag: DraggedTab,
        destination: usize,
        insertion: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.panels.open || (!self.panels.split && (drag.pane != 0 || destination != 0)) {
            return;
        }
        let source = &mut self.panels.panes[drag.pane];
        if drag.index >= source.tabs.len() {
            return;
        }
        if drag.pane == destination {
            let insertion = insertion.saturating_sub(usize::from(drag.index < insertion));
            let active = source.active;
            let tab = source.remove(drag.index);
            let index = insertion.min(source.tabs.len());
            if active == drag.index {
                source.active = index;
            } else if index <= source.active {
                source.active += 1;
            }
            source.tabs.insert(index, tab);
            cx.notify();
            return;
        }
        let tab = source.remove(drag.index);
        let empty = source.tabs.is_empty();
        let target = &mut self.panels.panes[destination];
        let index = insertion.min(target.tabs.len());
        target.tabs.insert(index, tab);
        target.active = index;
        if empty {
            self.unsplit_dock(destination, window, cx);
        } else {
            self.panels.selected = drag.pane;
            self.activate_tab(self.panels.active, window, cx);
            self.focus_dock_pane(destination, window, cx);
        }
        self.activate_tab(index, window, cx);
    }

    fn activate_tab(&mut self, ix: usize, window: &Window, cx: &mut Context<Self>) {
        self.panels.compaction_reveal = None;
        self.panels.active = ix;
        self.panels.guide_menu = None;
        self.panels.prune_previews();
        if let Some(Tab::Terminal(pane)) = self.panels.active_tab().cloned() {
            pane.update(cx, |pane, _| pane.request_focus());
        }
        if let Some(Tab::File { path, .. }) = self.panels.tabs.get(ix).cloned()
            && !self.panels.holds(&path, self.file_viewer(&path))
        {
            self.preview_file(path, window, cx);
        }
        if let Some(tab) = self.panels.active_tab()
            && let Tab::Diff {
                session,
                seq,
                index,
                ..
            } = tab
            && !self.panels.diffs.iter().any(|diff| diff.belongs_to(tab))
        {
            self.load_diff(session.clone(), *seq, *index, window, cx);
        }
        cx.notify();
    }

    pub(super) fn finish_file_request(
        &mut self,
        generation: u64,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.panels.pending = false;
        self.panels.generation == generation
    }

    fn new_files(
        &self,
        pane: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<FilesPanel> {
        let files = cx.new(|cx| FilesPanel::new(pane.is_some(), window, cx));
        cx.subscribe_in(
            &files,
            window,
            |hero, files, event, window, cx| match event {
                FilesEvent::Open { path, name } => hero.open_file_tab(
                    path.clone(),
                    name.clone(),
                    hero.panels.open,
                    None,
                    window,
                    cx,
                ),
                FilesEvent::Close => {
                    for pane in &mut hero.panels.panes {
                        if pane.navigator.files.as_ref() == Some(files) {
                            pane.navigator.open = false;
                        }
                    }
                    window.blur();
                    cx.notify();
                }
            },
        )
        .detach();
        // The header shows whether the search bar is open.
        cx.observe(&files, |_, _, cx| cx.notify()).detach();
        files
    }

    /// Watch the shown files and directories on a new connection.
    pub(super) fn follow_files_again(&mut self, window: &Window, cx: &mut Context<Self>) {
        let trees = self.panels.panes.iter().filter_map(|pane| pane.navigator.files.clone());
        for files in trees.chain(self.panels.files.clone()).collect::<Vec<_>>() {
            files.update(cx, |files, cx| files.follow_again(window, cx));
        }
        self.panels.watches.clear();
        self.watch_files(window, cx);
    }

    fn show_files(&self, files: &Entity<FilesPanel>, window: &Window, cx: &mut Context<Self>) {
        let session = self.file_scope();
        let root = self.workspace_root().unwrap_or_default();
        if !files.read(cx).shows(session.as_deref(), &root) {
            files.update(cx, |files, cx| files.show(session, root, window, cx));
        }
    }

    /// Point the Files page at this session's workspace.
    fn prepare_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let files = match &self.panels.files {
            Some(files) => files.clone(),
            None => {
                let files = self.new_files(None, window, cx);
                self.panels.files.insert(files).clone()
            }
        };
        self.show_files(&files, window, cx);
    }

    /// Point a pane's tree at this session's workspace and its previewed file.
    fn prepare_navigator(&mut self, pane: usize, window: &mut Window, cx: &mut Context<Self>) {
        let files = match &self.panels.panes[pane].navigator.files {
            Some(files) => files.clone(),
            None => {
                let files = self.new_files(Some(pane), window, cx);
                self.panels.panes[pane]
                    .navigator
                    .files
                    .insert(files)
                    .clone()
            }
        };
        if let Some(Tab::File { path, .. }) = self.panels.panes[pane].active_tab() {
            let path = self.workspace_relative(path.clone());
            files.update(cx, |files, cx| files.set_current(&path, window, cx));
        }
        self.show_files(&files, window, cx);
    }

    pub(super) fn navigator_open(&self, pane: usize) -> bool {
        self.panels.panes[pane].navigator.open
    }

    pub(super) fn toggle_navigator(&mut self, pane: usize, cx: &mut Context<Self>) {
        let navigator = &mut self.panels.panes[pane].navigator;
        navigator.open = !navigator.open;
        cx.notify();
    }

    /// The tree beside the preview of `path` in a row of `row` pixels.
    fn navigator(
        &self,
        pane: usize,
        path: &str,
        row: f32,
        seat: NavigatorSeat,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let navigator = &self.panels.panes[pane].navigator;
        if !navigator.open {
            return None;
        }
        let root = self.workspace_root().unwrap_or_default();
        let shown = self.workspace_relative(path.to_owned());
        let files = navigator.files.clone().filter(|files| {
            let files = files.read(cx);
            files.shows(self.file_scope().as_deref(), &root) && files.current() == Some(&shown)
        });
        if files.is_none() {
            cx.defer_in(window, move |hero, window, cx| {
                hero.prepare_navigator(pane, window, cx);
                cx.notify();
            });
        }
        let p = cx.theme().palette;
        let dark = cx.theme().appearance.is_dark();
        let width = Navigator::fit(row, navigator.width.unwrap_or(Navigator::WIDTH));
        let card = div().flex().flex_col().children(navigator.files.clone());
        if seat == NavigatorSeat::Fill {
            return Some(
                card.flex_1()
                    .min_w_0()
                    .bg(p.alias_bg_base)
                    .into_any_element(),
            );
        }
        let hero = cx.weak_entity();
        let dragging = self
            .panels
            .navigator_drag
            .is_some_and(|(of, ..)| of == pane);
        let edge = div()
            .id(("files-navigator-resize", pane))
            .absolute()
            .left(px(-4.0))
            .top_0()
            .bottom_0()
            .w(px(8.0))
            .cursor_col_resize()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |hero, event: &gpui::MouseDownEvent, _, cx| {
                    hero.panels.navigator_drag = Some((pane, f32::from(event.position.x), width));
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .when(dragging, |edge| {
                edge.child(
                    gpui::canvas(
                        |_, _, _| (),
                        move |_, (), window, _| {
                            let moved = hero.clone();
                            window.on_mouse_event(move |event: &gpui::MouseMoveEvent, _, _, cx| {
                                let x = f32::from(event.position.x);
                                let _ = moved.update(cx, |hero, cx| {
                                    if event.pressed_button != Some(MouseButton::Left) {
                                        if hero.panels.navigator_drag.take().is_some() { cx.notify(); }
                                    } else if let Some((pane, from, width)) = hero.panels.navigator_drag {
                                        hero.panels.panes[pane].navigator.width =
                                            Some(Navigator::fit(row, width + from - x));
                                        cx.notify();
                                    }
                                });
                            });
                            let hero = hero.clone();
                            window.on_mouse_event(move |_: &gpui::MouseUpEvent, _, _, cx| {
                                let _ = hero.update(cx, |hero, cx| {
                                    hero.panels.navigator_drag = None;
                                    cx.notify();
                                });
                            });
                        },
                    )
                    .size_full(),
                )
            });
        Some(
            card.relative()
                .flex_none()
                .w(px(width))
                .my(px(8.0))
                .rounded(px(radius::LG))
                .bg(p.alias_bg_layer_1)
                .shadow(cx.theme().elevation_prominent(if dark {
                    p.alias_border_l3
                } else {
                    p.alias_border_l2
                }))
                .map(|card| match seat {
                    NavigatorSeat::Push => card.mx(px(8.0)),
                    _ => card.absolute().top_0().bottom_0().right(px(8.0)).occlude(),
                })
                .child(edge)
                .into_any_element(),
        )
    }

    /// Open `path` in the docked column's file tab, opening the column first.
    pub(super) fn open_workspace_path(
        &mut self,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_workspace_file(path, None, window, cx);
    }

    pub(super) fn open_workspace_file(
        &mut self,
        path: String,
        line: Option<u64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        {
            let path = path.clone();
            if self.in_host(window, cx, move |hero, window, cx| {
                hero.open_workspace_file(path, line, window, cx);
            }) {
                return;
            }
        }
        let path = self.workspace_relative(path);
        let already_open = self.panels.open;
        if !already_open {
            self.toggle_right(window, cx);
        }
        let name = path.rsplit(['/', '\\']).next().unwrap_or(&path).to_owned();
        self.open_file_tab(path, name.into(), already_open, line, window, cx);
    }

    fn open_file_tab(
        &mut self,
        path: String,
        name: SharedString,
        already_open: bool,
        line: Option<u64>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.panels.reveal(
            Tab::File {
                path: path.clone(),
                name,
            },
            // Opening the sidebar for a file shows only that file.
            !already_open && self.panels.tabs == [Tab::Start],
            already_open,
        );
        self.panels.prune_previews();
        self.preview_file_at(path, line, window, cx);
    }

    /// The file menu's "Open in floating panel": previews `path` in a window
    /// over the chat instead of a sidebar tab.
    pub(super) fn open_floating_panel(
        &mut self,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        {
            let path = path.clone();
            if self.in_host(window, cx, move |hero, window, cx| {
                hero.open_floating_panel(path, window, cx);
            }) {
                return;
            }
        }
        let path = self.workspace_relative(path);
        if self.panels.float.as_ref() == Some(&path) {
            self.panels.flash = Some((FlashTarget::Floating, crate::platform::date_now()));
        } else if matches!(self.panels.flash, Some((FlashTarget::Floating, _))) {
            self.panels.flash = None;
        }
        self.panels.float = Some(path.clone());
        self.panels.prune_previews();
        self.floating_focus.focus(window);
        self.preview_file(path, window, cx);
        cx.notify();
    }

    fn close_floating_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(_) = self.panels.float.take() else {
            return;
        };
        if matches!(self.panels.flash, Some((FlashTarget::Floating, _))) {
            self.panels.flash = None;
        }
        self.panels.float_drag = None;
        self.panels.prune_previews();
        if self.panels.open {
            self.panel_focus[self.panels.selected].focus(window);
        }
        cx.notify();
    }

    /// The floating preview window, when one is open.
    pub(super) fn floating_panel(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let path = self.panels.float.clone()?;
        let theme = cx.theme();
        let p = theme.palette;
        let name: SharedString = path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&path)
            .to_owned()
            .into();
        let dock_path = path.clone();
        let origin = self
            .panels
            .float_pos
            .unwrap_or_else(|| gpui::point(px(160.0), px(120.0)));
        let dragging = self.panels.float_drag.is_some();
        let hero = cx.weak_entity();
        let down_hero = hero.clone();
        let move_hero = hero.clone();
        let up_hero = hero.clone();
        let dock_hero = hero.clone();
        let floating_focus = self.floating_focus.clone();
        let panel = div()
            .id("floating-panel")
            .track_focus(&self.floating_focus)
            .on_mouse_down(gpui::MouseButton::Left, move |_, window, _| {
                floating_focus.focus(window)
            })
            .absolute()
            .left(origin.x)
            .top(origin.y)
            .w(px(380.0))
            .h(px(300.0))
            .flex()
            .flex_col()
            .rounded(px(24.0))
            .bg(p.alias_bg_layer_2)
            .border_1()
            .border_color(p.alias_border_l2)
            .shadow({
                let mut shadows = Vec::new();
                if let Some(opacity) = self.panels.flash_opacity(FlashTarget::Floating) {
                    shadows.extend(
                        flash_shadows(p.specific_sidebar_right_flash, opacity)
                            .into_iter()
                            .rev(),
                    );
                }
                shadows.extend(
                    theme
                        .elevation_prominent(p.alias_border_l2)
                        .into_iter()
                        .rev(),
                );
                shadows
            })
            .occlude()
            .overflow_hidden()
            .text_color(p.alias_label_primary)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(40.0))
                    .px(px(20.0))
                    .text_size(px(13.0))
                    .cursor_grab()
                    .on_mouse_down(gpui::MouseButton::Left, move |event, _, cx| {
                        let position = event.position;
                        let _ = down_hero.update(cx, |hero, _| {
                            let at = hero
                                .panels
                                .float_pos
                                .unwrap_or_else(|| gpui::point(px(160.0), px(120.0)));
                            hero.panels.float_drag = Some(position - at);
                        });
                    })
                    .child(
                        dsh_client_ui_primitives::units::u129a::FileTypeIcon::path(path.clone())
                            .size(16.0)
                            .render(cx),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(name))
                    .child(
                        div()
                            .id("float-dock")
                            .hit_slop(px(dsh_ui_prelude::touch::pick(0.0, 4.0)), dsh_ui_prelude::touch::slop(16.0))
                            .cursor_pointer()
                            .on_click(move |_, window, cx| {
                                let path = dock_path.clone();
                                let _ = dock_hero.update(cx, |hero, cx| {
                                    hero.panels.float = None;
                                    if matches!(hero.panels.flash, Some((FlashTarget::Floating, _)))
                                    {
                                        hero.panels.flash = None;
                                    }
                                    hero.open_workspace_path(path, window, cx);
                                });
                            })
                            .child(
                                icon("panel-left-outline")
                                    .size(16.0)
                                    .color(p.alias_label_secondary),
                            ),
                    )
                    .child(
                        div()
                            .id("float-close")
                            .hit_slop(px(dsh_ui_prelude::touch::pick(0.0, 12.0)), dsh_ui_prelude::touch::slop(16.0))
                            .cursor_pointer()
                            .on_click(move |_, window, cx| {
                                let _ = hero.update(cx, |hero, cx| {
                                    hero.close_floating_panel(window, cx);
                                });
                            })
                            .child(
                                icon("close-outline")
                                    .size(16.0)
                                    .color(p.alias_label_secondary),
                            ),
                    ),
            )
            .child(self.file_body(&path, None, window, cx));
        if !dragging {
            return Some(panel.into_any_element());
        }
        Some(
            div()
                .absolute()
                .inset_0()
                .on_mouse_move(move |event, _, cx| {
                    let position = event.position;
                    let _ = move_hero.update(cx, |hero, cx| {
                        // The release went elsewhere.
                        if event.pressed_button != Some(gpui::MouseButton::Left) {
                            if hero.panels.float_drag.take().is_some() { cx.notify(); }
                        } else if let Some(grab) = hero.panels.float_drag {
                            hero.panels.float_pos = Some(position - grab);
                            cx.notify();
                        }
                    });
                })
                .on_mouse_up(gpui::MouseButton::Left, move |_, _, cx| {
                    let _ = up_hero.update(cx, |hero, _| hero.panels.float_drag = None);
                })
                .child(panel)
                .into_any_element(),
        )
    }

    /// `path` relative to the workspace root when it lies under it.
    fn workspace_relative(&self, path: String) -> String {
        self.workspace_root()
            .and_then(|root| {
                path.strip_prefix(&format!("{}/", root.trim_end_matches('/')))
                    .map(str::to_owned)
            })
            .unwrap_or(path)
    }

    /// `path` on the Host, from the workspace root when it is relative.
    pub(super) fn host_path(&self, path: &str) -> String {
        match self.workspace_root() {
            Some(root) if !path.starts_with('/') => {
                format!("{}/{path}", root.trim_end_matches('/'))
            }
            _ => path.to_owned(),
        }
    }

    fn workspace_root(&self) -> Option<String> {
        match &self.turn.session {
            Some(session) => self.sessions.cwd_of(session),
            None => Some(self.chosen_workspace()?.path.clone()),
        }
    }

    fn chosen_workspace(&self) -> Option<&super::Workspace> {
        let id = self.selected_workspace.as_ref()?;
        self.workspaces
            .iter()
            .find(|workspace| workspace.workspace_id == *id)
    }

    /// What the Host finds the sidebar's files and terminals by: the session,
    /// or the chosen workspace until a new session exists.
    pub(super) fn file_scope(&self) -> Option<String> {
        self.turn.session.clone().or_else(|| {
            Some(format!(
                "workspace:{}",
                self.chosen_workspace()?.workspace_id
            ))
        })
    }

    /// The docked column; `None` while closed or without a session.
    pub(super) fn right_sidebar(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        crate::diagnostics::clear_file_targets();
        let now = crate::platform::date_now();
        if let Some((_, start)) = self.panels.flash {
            if now - start < FLASH_MS {
                window.request_motion_frame();
            } else {
                self.panels.flash = None;
            }
        }
        if !cx.has_active_drag() {
            self.panels.tab_drop_hint = None;
        }
        let hint = self.panels.tab_drop_hint.filter(|_| self.panels.open);
        let hint_opacity = hint.map_or(0.0, |(_, start)| {
            let progress = ((now - start) as f32 / 140.0).clamp(0.0, 1.0);
            if progress < 1.0 {
                window.request_motion_frame();
            }
            motion::cubic_bezier((0.0, 0.0, 0.58, 1.0), progress)
        });
        crate::diagnostics::set_card_count("dockDropHint", hint.map_or(0, |(pane, _)| pane + 1));
        let sliding = self.panels.slide.is_some();
        if let Some((start, _)) = self.panels.slide {
            if now - start >= motion::SLOW.as_millis() as f64 || super::motion::reduced() {
                self.panels.slide = None;
            } else {
                window.request_motion_frame();
            }
        }
        let visible = self.panels.open || self.panels.slide.is_some() || self.panels.held.is_some();
        let overlays = self.dock_overlays();
        let width = self.dock_width(window);
        // Oracle canShow: a docked panel that no longer fits beside the
        // protected center closes instead of holding its track.
        if self.panels.open
            && !self.panels.fullscreen
            && !self.auto_fullscreen()
            && self.panels.slide.is_none()
            && width <= 0.0
        {
            self.slide_right(false);
        }
        let visible_width = (width * self.panels.visible_fraction(now)).max(0.0);
        DOCK_PILL.set(None);
        super::set_right_width(if overlays { 0.0 } else { visible_width });
        if sliding && !overlays {
            self.sync_composer(window, cx);
        }
        crate::diagnostics::set_dock_slide(visible_width, self.panels.slide.is_some());
        let count = if !visible {
            0
        } else if self.panels.split {
            2
        } else {
            1
        };
        crate::diagnostics::set_card_count("dockPanes", count);
        crate::diagnostics::set_card_count("dockTabsLeft", self.panels.panes[0].tabs.len());
        crate::diagnostics::set_card_count("dockTabsRight", self.panels.panes[1].tabs.len());
        crate::diagnostics::clear_dock_tab_bounds();
        crate::diagnostics::set_card_count(
            "planPreview",
            self.panels.panes[..count]
                .iter()
                .filter(|pane| matches!(pane.active_tab(), Some(Tab::Plan { .. })))
                .count(),
        );
        crate::diagnostics::set_card_count(
            "compactionPreview",
            self.panels.panes[..count]
                .iter()
                .filter(|pane| matches!(pane.active_tab(), Some(Tab::Compaction { .. })))
                .count(),
        );
        if !visible {
            return None;
        }
        if width <= 0.0 {
            return None;
        }
        let p = cx.theme().palette;
        let fraction = self.panels.split_fraction.unwrap_or(0.5);
        // Beside a floating sidebar the dock is a rounded pill inside its
        // column, which keeps its width. A dock that reaches the window's left
        // edge slides down below the traffic lights as it comes in.
        let left = f32::from(window.viewport_size().width) - width;
        let shown = visible_width / width;
        let pill = super::shell::pill_frame(window)
            .map(|_| super::shell::dock_top(left, shown, self.drawer(), window.is_fullscreen()));
        let gutter = if pill.is_some() { super::shell::PILL_GUTTER } else { 0.0 };
        let inner_width = (width - 2.0 * gutter).max(0.0);
        let left_width = inner_width * fraction;
        let stamp = super::stamp((
            (count, self.panels.open, self.panels.fullscreen),
            [inner_width, fraction, hint_opacity].map(f32::to_bits),
            pill.map(f32::to_bits),
            self.panels.flash.is_some().then(|| now.to_bits()),
        ));
        let marks = window.fresh_marks();
        let divider_owner = cx.weak_entity();
        let panes = (!window.keeps("dock", stamp)).then(|| div()
            .relative()
            .flex()
            .size_full()
            .children((0..count).map(|ix| {
                let pane_width = if count == 1 {
                    inner_width
                } else if ix == 0 {
                    inner_width * fraction
                } else {
                    inner_width * (1.0 - fraction)
                };
                self.dock_pane(
                    ix,
                    count,
                    pane_width,
                    hint.filter(|(pane, _)| *pane == ix).map(|_| hint_opacity),
                    window,
                    cx,
                )
            }))
            .when(count == 2, |dock| {
                dock.child(
                    div()
                        .id("dock-divider")
                        .absolute()
                        .left(px(left_width - 4.0))
                        .top_0()
                        .bottom_0()
                        .w(px(8.0))
                        .cursor_col_resize()
                        .occlude()
                        .child(
                            gpui::canvas(
                                |bounds, _, _| bounds,
                                move |_, bounds, window, _| {
                                    crate::diagnostics::dock_divider_bounds(bounds);
                                    let moving = divider_owner.clone();
                                    window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, window, cx| {
                                        if !phase.capture() {
                                            return;
                                        }
                                        let _ = moving.update(cx, |hero, cx| {
                                            if event.pressed_button != Some(gpui::MouseButton::Left) {
                                                if hero.panels.split_drag.take().is_some() { cx.notify(); }
                                            } else if let Some((start, fraction)) = hero.panels.split_drag {
                                                let next = (fraction + (f32::from(event.position.x) - start) / inner_width)
                                                    .clamp(0.2, 0.8);
                                                if hero.panels.split_fraction.unwrap_or(0.5) != next {
                                                    hero.panels.split_fraction = Some(next);
                                                    window.only_drags(|_| cx.notify());
                                                }
                                            }
                                        });
                                    });
                                    window.on_mouse_event(move |event: &gpui::MouseUpEvent, phase, _, cx| {
                                        if phase.capture() && event.button == gpui::MouseButton::Left {
                                            let moved = divider_owner.update(cx, |hero, _| hero.panels.split_drag.take().is_some());
                                            if let Ok(true) = moved {
                                                cx.stop_propagation();
                                            }
                                        }
                                    });
                                },
                            )
                            .size_full(),
                        )
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |hero, event: &gpui::MouseDownEvent, window, cx| {
                                hero.panels.split_drag =
                                    Some((f32::from(event.position.x), fraction));
                                window.only_drags(|_| ());
                                cx.stop_propagation();
                            }),
                        ),
                )
            }));
        let content = panes.map(|panes| match pill {
            Some(top) => div()
                .size_full()
                .pt(px(top))
                .px(px(gutter))
                .pb(px(gutter))
                .child(super::shell::window_drag_band(top))
                .child(
                    div()
                        .relative()
                        .size_full()
                        .overflow_hidden()
                        .rounded(px(super::shell::PILL_RADIUS))
                        .bg(p.specific_sidebar_fill)
                        .border(dsh_ui_prelude::components::hairline())
                        .border_color(p.alias_border_l3)
                        .child(panes),
                )
                .into_any_element(),
            None => panes.into_any_element(),
        });
        let fresh = window.fresh_marks() != marks;
        let seat = pill.map(|top| {
            gpui::canvas(|_, _, _| {}, |bounds, _, _, _| DOCK_PILL.set(Some(bounds)))
                .absolute()
                .top(px(top))
                .left(px(gutter))
                .right(px(gutter))
                .bottom(px(gutter))
        });
        Some(
            div()
                .id("right-sidebar")
                .flex()
                .flex_none()
                .h_full()
                .w(px(width))
                .map(|dock| {
                    if !overlays {
                        return dock.relative().mr(px(visible_width - width));
                    }
                    let dock = dock.absolute().top_0().right(px(visible_width - width));
                    dock.occlude().on_scroll_wheel(cx.listener(Self::swipe))
                })
                .bg(p.alias_bg_base)
                .text_color(p.alias_label_primary)
                .font_family(cx.theme().typography.text_family.clone())
                .child(gpui::kept("dock", stamp, content).fresh(fresh))
                .children(seat)
                .when(self.panels.open && !self.panels.fullscreen, |dock| {
                    dock.child(self.dock_edge(width, gutter, window, cx))
                })
                .when(!self.panels.open, |dock| {
                    dock.child(div().absolute().inset_0().occlude())
                })
                .into_any_element(),
        )
    }

    /// Oracle rightbar `DragHandle`: an invisible 8px strip against the
    /// dock's visible leading edge. Dragging tracks the pointer across the whole window.
    fn dock_edge(&self, width: f32, gutter: f32, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let viewport = f32::from(window.viewport_size().width);
        let hero = cx.entity().downgrade();
        div()
            .id("dock-edge")
            .absolute()
            .top_0()
            .bottom_0()
            // Just outside the visible border. A strip over the Browser's page
            // would be cut out of the native page as a cover.
            .left(px(gutter - 8.0))
            .w(px(8.0))
            .cursor_col_resize()
            .occlude()
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |hero, event: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    hero.panels.width_drag = Some((f32::from(event.position.x), width));
                }),
            )
            .child(
                gpui::canvas(
                    |_, _, _| {},
                    // Registered every frame: a drag can end before the
                    // frame after its mouse-down.
                    move |_, _, window, _| {
                        let move_hero = hero.clone();
                        window.on_mouse_event(move |event: &gpui::MouseMoveEvent, _, window, cx| {
                            let _ = move_hero.update(cx, |hero, cx| {
                                let Some((start, base)) = hero.panels.width_drag else {
                                    return;
                                };
                                // The button can come up over the Browser's
                                // web view, which keeps the mouse-up.
                                if event.pressed_button != Some(gpui::MouseButton::Left) {
                                    hero.panels.width_drag = None;
                                    hero.save_widths();
                                    cx.notify();
                                    return;
                                }
                                let wanted = base - (f32::from(event.position.x) - start);
                                RIGHT_PREFERENCE.set(Some(wanted.clamp(
                                    dsh_client_ui_core::layout::shell::RIGHTBAR_MIN,
                                    viewport * dsh_client_ui_core::layout::shell::RIGHTBAR_MAX_RATIO,
                                )));
                                window.only_drags(|window| {
                                    hero.sync_right_width(window);
                                    hero.sync_composer(window, cx);
                                    cx.notify();
                                });
                            });
                        });
                        let up_hero = hero.clone();
                        window.on_mouse_event(move |_: &gpui::MouseUpEvent, _, _, cx| {
                            let _ = up_hero.update(cx, |hero, cx| {
                                if hero.panels.width_drag.take().is_some() {
                                    hero.save_widths();
                                    cx.notify();
                                }
                            });
                        });
                    },
                )
                .size_full(),
            )
            .into_any_element()
    }

    fn dock_pane(
        &self,
        ix: usize,
        count: usize,
        width: f32,
        hint_opacity: Option<f32>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        #[cfg(test)]
        super::redraw_tests::note_dock_pane();
        let pane = &self.panels.panes[ix];
        let p = cx.theme().palette;
        let body = match pane.active_tab().cloned() {
            Some(Tab::Files) => self.files_body(window, cx),
            Some(Tab::File { path, .. }) => self
                .file_body(&path, Some((ix, width)), window, cx)
                .into_any_element(),
            Some(Tab::Plan { text, .. }) => div()
                .id("plan-full")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pt(px(20.0))
                .pb(px(40.0))
                .px(px(24.0))
                .text_size(px(14.0))
                .line_height(px(24.0))
                .child(super::md::render(
                    &text,
                    "plan-tab",
                    &Default::default(),
                    cx,
                ))
                .into_any_element(),
            Some(tab @ Tab::Diff { .. }) => self.diff_body(&tab, cx).into_any_element(),
            Some(Tab::Compaction { seq, text }) => div()
                .id(("compaction-summary", seq))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pt(px(20.0))
                .pb(px(40.0))
                .px(px(24.0))
                .text_size(px(14.0))
                .line_height(px(24.0))
                .child(super::md::render(
                    &text,
                    &format!("compaction-{seq}"),
                    &Default::default(),
                    cx,
                ))
                .into_any_element(),
            Some(Tab::Terminal(pane)) => pane.into_any_element(),
            Some(Tab::Browser(pane)) => pane.into_any_element(),
            Some(Tab::Timeline(panel)) => {
                let pill = super::shell::pill_frame(window).is_some();
                let surface = if pill { p.specific_sidebar_fill } else { p.alias_bg_base };
                panel.update(cx, |panel, _| panel.surface = Some(surface));
                panel.into_any_element()
            }
            #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
            Some(Tab::Live(screen)) => screen.into_any_element(),
            Some(Tab::Chat(chat)) => chat.into_any_element(),
            Some(Tab::Changes { view, .. }) => view.into_any_element(),
            Some(Tab::Plugin { key, kind, .. }) => div()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(super::plugin_bridge::surface_with_callbacks(
                    format!("pane-{ix}-{key}"),
                    plugin_sidebar_content({
                        let mut content = serde_json::json!({ "kind": "slot", "slot": "sidebar.right.pane.tab", "key": key });
                        if let Some(kind) = kind {
                            content["tabKind"] = serde_json::json!(kind);
                        }
                        content
                    }),
                    plugin_sidebar_handler(cx.weak_entity(), Some(key.clone())),
                ))
                .into_any_element(),
            _ => {
                if super::plugin_bridge::booting() {
                    window.request_animation_frame();
                }
                // A plugin guide replaces the shipped Start page, as the
                // original's `sidebar.right.tab.guide` chain does.
                if super::plugin_bridge::has_slot("sidebar.right.tab.guide") {
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .child(super::plugin_bridge::surface_with_callbacks(
                            format!("guide-{ix}"),
                            plugin_sidebar_content(serde_json::json!({ "kind": "slot", "slot": "sidebar.right.tab.guide" })),
                            plugin_sidebar_handler(cx.weak_entity(), None),
                        ))
                        .into_any_element()
                } else {
                    self.start_body(ix, cx).into_any_element()
                }
            }
        };
        div()
            .id(("dock-pane", ix))
            .relative()
            .on_drag_move::<DraggedTab>(cx.listener(
                move |hero, drag: &gpui::DragMoveEvent<DraggedTab>, _, cx| {
                    let point = drag.event.position;
                    let inside = drag.bounds.contains(&point)
                        && point.y >= drag.bounds.top() + px(TAB_STRIP);
                    let previous = hero.panels.tab_drop_hint;
                    if inside && previous.is_none_or(|(pane, _)| pane != ix) {
                        hero.panels.tab_drop_hint = Some((ix, crate::platform::date_now()));
                        cx.notify();
                    } else if !inside && previous.is_some_and(|(pane, _)| pane == ix) {
                        hero.panels.tab_drop_hint = None;
                        cx.notify();
                    }
                },
            ))
            .on_drop(cx.listener(move |hero, drag: &DraggedTab, window, cx| {
                hero.panels.tab_drop_hint = None;
                let end = hero.panels.panes[ix].tabs.len();
                hero.move_dock_tab(*drag, ix, end, window, cx);
            }))
            .track_focus(&self.panel_focus[ix])
            .capture_any_mouse_down(cx.listener(move |hero, _, window, cx| {
                hero.focus_dock_pane(ix, window, cx);
            }))
            .flex()
            .flex_col()
            .flex_none()
            .w(px(width))
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .when(ix > 0 || super::shell::pill_frame(window).is_none(), |pane| {
                pane.border_l_1().border_color(p.alias_border_l3)
            })
            .child(self.tab_strip(ix, count, window, cx))
            .child(body)
            .children(self.dragged_aside(cx).map(|_| {
                gpui::deferred(self.aside_target(Some(ix), count > 1, cx).inset_0())
                    .with_priority(2)
            }))
            .children(
                self.panels
                    .flash_opacity(FlashTarget::Dock(ix))
                    .map(|opacity| {
                        div()
                            .absolute()
                            .inset_0()
                            .inset_shadow(flash_shadows(p.specific_sidebar_right_flash, opacity))
                    }),
            )
            .children(hint_opacity.map(|opacity| {
                let accent = p.alias_brand_primary_new_colorprimary_new_color;
                div()
                    .absolute()
                    .inset_0()
                    .top(px(TAB_STRIP))
                    .p(px(8.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .opacity(opacity)
                            .backdrop_filter(px(6.0), 1.0)
                            .bg(gpui::Hsla::from(p.alias_bg_base).alpha(0.72)),
                    )
                    .child(
                        div()
                            .size_full()
                            .paint_scale(0.98 + 0.02 * opacity)
                            .opacity(opacity)
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(px(8.0))
                            .rounded(px(radius::LG))
                            .border_1()
                            .border_dashed()
                            .border_color(accent)
                            .bg(gpui::Hsla::from(accent).alpha(0.08))
                            .text_size(px(12.0))
                            .text_color(p.alias_label_secondary)
                            .child(
                                icon("compare-split-outline")
                                    .size(16.0)
                                    .color(p.alias_label_secondary),
                            )
                            .child(cx.t("sidebarRight", "dock.drop.center")),
                    )
            }))
            .into_any_element()
    }

    fn tab_strip(
        &self,
        pane_ix: usize,
        count: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let pane = &self.panels.panes[pane_ix];
        let p = cx.theme().palette;
        let secondary = p.alias_label_secondary;
        let hover = p.alias_interactive_bg_hover;
        let tool = |id: &'static str, glyph: &'static str, key: &'static str, command, active: bool| {
            div()
                .id(id)
                .relative()
                .child(
                    hint(
                        format!("{id}-{pane_ix}-hint"),
                        cx.t("sidebarRight", key),
                        Side::Bottom,
                    )
                    .keys(super::shortcuts_web::keys(command))
                    .delay(500),
                )
                .flex()
                .items_center()
                .justify_center()
                .size(px(28.0))
                .hit_slop(px(dsh_ui_prelude::touch::pick(0.0, 6.0)), dsh_ui_prelude::touch::slop(28.0))
                .rounded(px(8.0))
                .when(active, |tool| {
                    tool.cursor_pointer().hover(move |style| style.bg(hover))
                })
                .child(icon(glyph).size(15.0).color(secondary))
        };
        // A finger takes the whole height of the strip, not only the chips.
        let finger = dsh_ui_prelude::touch::is();
        let mut tabs = div()
            .id("dock-tabs")
            .flex()
            .min_w_0()
            .overflow_x_scroll()
            .when(finger, |tabs| tabs.h_full().items_center());
        let strip = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(if finger { 12.0 } else { 4.0 }))
            .h(px(TAB_STRIP))
            .py(px(if finger { 0.0 } else { 8.0 }))
            .pl(px(10.0))
            .pr(px(6.0));
        for (ix, tab) in pane.tabs.iter().enumerate() {
            let active = ix == pane.active;
            if ix > 0 {
                // A hairline between two bare chips; the active chip needs none.
                let rule = !active && ix != pane.active + 1;
                tabs = tabs.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .w(px(10.0))
                        .h(px(28.0))
                        .when(rule, |slot| {
                            slot.child(
                                div()
                                    .w(dsh_ui_prelude::components::hairline())
                                    .h(px(14.0))
                                    .bg(p.alias_border_l4),
                            )
                        }),
                );
            }
            let (badge, rename, terminal) = match tab {
                Tab::Terminal(pane) => {
                    let view = pane.read(cx);
                    (
                        view.badge(cx),
                        view.rename_input().cloned(),
                        Some(pane.clone()),
                    )
                }
                _ => (None, None, None),
            };
            // Measured widths of the two badge labels with their capsule.
            let badge_width = if badge.is_some() { 55.0 } else { 0.0 };
            let changes_mark = match tab {
                Tab::Changes { view, .. } => Some(format!("changes-tab:{:?}", view.entity_id())),
                _ => None,
            };
            let (glyph, label): (AnyElement, SharedString) = match tab {
                Tab::Start => (
                    icon("compass-outline")
                        .size(16.0)
                        .color(p.alias_label_tertiary)
                        .into_any_element(),
                    cx.t("sidebarRight", "tab.guide.title"),
                ),
                Tab::Files => (
                    FileTypeIcon::kind(FileTypeKind::Folder)
                        .size(16.0)
                        .render(cx)
                        .into_any_element(),
                    cx.t("sidebarFiles", "type.label"),
                ),
                Tab::Plan { title, .. } => (
                    FileTypeIcon::kind(FileTypeKind::Other)
                        .size(16.0)
                        .render(cx)
                        .into_any_element(),
                    title.clone(),
                ),
                Tab::Compaction { .. } => (
                    FileTypeIcon::path("summary.md")
                        .size(16.0)
                        .render(cx)
                        .into_any_element(),
                    DocumentCopy::new("documentMarkdown", cx.global::<Catalog>().locale())
                        .t("summary.title"),
                ),
                Tab::Diff { turn, .. } => (
                    div().into_any_element(),
                    cx.t_with("deliverables", "review.title", &[("turn", &turn.to_string())]),
                ),
                Tab::Terminal(pane) => (
                    icon("api-outline").size(16.0).into_any_element(),
                    pane.read(cx)
                        .title()
                        .unwrap_or_else(|| cx.t("sidebarTerminal", "title")),
                ),
                Tab::Browser(pane) => (
                    div()
                        .w(px(18.0))
                        .child(icon("globe-outline").size(14.0))
                        .into_any_element(),
                    pane.read(cx)
                        .title()
                        .unwrap_or_else(|| cx.t("sidebarBrowser", "type.label")),
                ),
                Tab::Chat(chat) => (div().into_any_element(), chat.read(cx).side_title(cx)),
                #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
                Tab::Live(screen) => (
                    icon("eye-outline").size(16.0).into_any_element(),
                    SharedString::from(screen.read(cx).app().to_owned()),
                ),
                Tab::Changes { view, .. } => {
                    let key = changes_mark.as_deref().expect("a changes tab has a mark");
                    let view = view.read(cx);
                    (
                        super::live_mark::live_mark(key, "files-diff-outline", view.tab_moves(key), 16.0,
                            p.alias_label_secondary.into()).into_any_element(),
                        forge_panel::model::changes_title(view.source(), forge_panel::copy(cx)),
                    )
                }
                Tab::Timeline(_) => (super::timeline_ui::tab_icon(cx), super::timeline_ui::tab_title(cx)),
                // Its title says it all, as in the original.
                Tab::Plugin { title, .. } => (div().into_any_element(), title.clone()),
                Tab::File { name, .. } => (
                    FileTypeIcon::path(name.to_string())
                        .size(16.0)
                        .render(cx)
                        .into_any_element(),
                    name.clone(),
                ),
            };
            let closeable = count > 1 || *tab != Tab::Start || pane.tabs.len() > 1;
            let text_style = window.text_style();
            let title_size = px(13.0);
            let title_width = window
                .text_system()
                .shape_line(
                    label.clone(),
                    title_size,
                    &[TextRun {
                        len: label.len(),
                        font: text_style.font(),
                        color: text_style.color,
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    }],
                    None,
                )
                .width;
            // The oracle shows a lone Start tab as a plain label with no chip.
            let lone_start = !closeable;
            let ghost_label = label.clone();
            let bounds = std::rc::Rc::new(std::cell::Cell::new(None));
            let measured = bounds.clone();
            let group = SharedString::from(format!("right-tab-{pane_ix}-{ix}"));
            let glyph_width = match tab {
                Tab::Browser(_) => 23.0,
                Tab::Chat(_) | Tab::Diff { .. } | Tab::Plugin { .. } => 0.0,
                _ => 21.0,
            };
            // A closeable chip keeps a short title clear of its close control and fade.
            let close_room = if closeable { 20.0 } else { 0.0 };
            let content = f32::from(title_width) + glyph_width + badge_width + close_room;
            let width = if rename.is_some() {
                161.0 + badge_width
            } else {
                content.clamp(80.0, 170.0) + 20.0
            };
            // The fades blend into what is behind the strip: the pill's fill when the dock floats.
            let rest = gpui::Hsla::from(if super::shell::pill_frame(window).is_some() {
                p.specific_sidebar_fill
            } else {
                p.alias_bg_base
            });
            let fill = if active && !lone_start {
                rest.blend(p.alias_markdown_tag.into())
            } else {
                rest
            };
            // Hovering replaces the active chip's fill.
            let hovered = rest.blend(hover.into());
            let fade = move |color: gpui::Hsla| {
                gpui::linear_gradient(
                    90.0,
                    gpui::linear_color_stop(color.opacity(0.0), 0.0),
                    gpui::linear_color_stop(color, 1.0),
                )
            };
            // The close control's backing, with a short fade where a long title runs under it.
            let cover = |color: gpui::Hsla| {
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right(px(4.0))
                    .w(px(28.0))
                    .flex()
                    .child(div().w(px(8.0)).h_full().bg(fade(color)))
                    .child(div().w(px(20.0)).h_full().bg(color))
            };
            tabs = tabs.child(
                div()
                    .id(SharedString::from(format!("right-tab-{ix}")))
                    .group(group.clone())
                    .flex()
                    .flex_initial()
                    .items_center()
                    .gap(px(5.0))
                    .w(px(width))
                    .min_w(px(100.0))
                    .h(px(28.0))
                    .px(px(10.0))
                    .rounded(px(radius::SM))
                    .relative()
                    .cursor_pointer()
                    .text_size(title_size)
                    .line_height(px(18.0))
                    .text_color(if active {
                        p.alias_label_primary
                    } else {
                        p.alias_label_secondary
                    })
                    .when(active && !lone_start, |tab| tab.bg(p.alias_markdown_tag))
                    .when(!lone_start, |tab| tab.hover(move |style| style.bg(hovered)))
                    .drag_over::<DraggedTab>(move |style, _, _, _| style.bg(hover))
                    .on_drag(
                        DraggedTab {
                            pane: pane_ix,
                            index: ix,
                        },
                        move |_, _, _, cx| cx.new(|_| TabGhost(ghost_label.clone())),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        super::object_menu::trigger(Object::Tab {
                            pane: pane_ix,
                            index: ix,
                        }),
                    )
                    .on_drop(cx.listener(move |hero, drag: &DraggedTab, window, cx| {
                        let after = bounds
                            .get()
                            .is_some_and(|mid| window.mouse_position().x > mid);
                        hero.move_dock_tab(*drag, pane_ix, ix + usize::from(after), window, cx);
                    }))
                    .child(
                        gpui::canvas(
                            |_, _, _| (),
                            move |rect, (), _, _| {
                                measured.set(Some(rect.center().x));
                                crate::diagnostics::dock_tab_bounds(pane_ix, ix, rect);
                            },
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .on_click(cx.listener({
                        let terminal = terminal.clone();
                        move |hero, event: &gpui::ClickEvent, window, cx| {
                            if let Some(terminal) = &terminal {
                                if terminal.read(cx).rename_input().is_some() {
                                    return;
                                }
                                if event.click_count() == 2 {
                                    terminal.update(cx, |pane, cx| pane.begin_rename(window, cx));
                                    cx.notify();
                                    return;
                                }
                            }
                            if let Some(key) = &changes_mark {
                                super::live_mark::press(key);
                                cx.notify();
                            }
                            hero.activate_tab(ix, window, cx);
                        }
                    }))
                    .children(
                        (!matches!(tab, Tab::Chat(_) | Tab::Diff { .. })).then(|| div().flex_none().child(glyph)),
                    )
                    .children(badge)
                    .child(match rename.clone().zip(terminal) {
                        Some((input, terminal)) => {
                            let stop = |_: &gpui::MouseDownEvent, _: &mut Window, cx: &mut App| {
                                cx.stop_propagation();
                            };
                            text_input_mouse_handlers(div(), input.clone())
                                .flex()
                                .items_center()
                                .flex_none()
                                .w(px(120.0))
                                .h(px(19.0))
                                .px(px(4.0))
                                .overflow_hidden()
                                .rounded(px(radius::SM))
                                .border(dsh_ui_prelude::components::hairline())
                                .border_color(p.alias_border_l3)
                                .bg(p.alias_bg_layer_1)
                                .on_mouse_down(MouseButton::Left, stop)
                                .on_key_down(move |event: &gpui::KeyDownEvent, _, cx| {
                                    if event.keystroke.key == "escape" {
                                        terminal
                                            .update(cx, |pane, cx| pane.finish_rename(false, cx));
                                        cx.stop_propagation();
                                    }
                                })
                                .child(input)
                                .into_any_element()
                        }
                        None => div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(label)
                            .into_any_element(),
                    })
                    .when(rename.is_none() && !lone_start, |tab| {
                        // The title's last 16px fade even when it fits, as the oracle masks it.
                        tab.when(!active, |tab| {
                            tab.child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .right(px(10.0))
                                    .w(px(16.0))
                                    .bg(fade(fill))
                                    .group_hover(group.clone(), |style| style.opacity(0.0)),
                            )
                        })
                        .when(closeable, |tab| {
                            tab.when(active, |tab| {
                                tab.child(
                                    cover(fill)
                                        .group_hover(group.clone(), |style| style.opacity(0.0)),
                                )
                            })
                            .child(
                                cover(hovered)
                                    .opacity(0.0)
                                    .group_hover(group.clone(), |style| style.opacity(1.0)),
                            )
                        })
                    })
                    // A finger sees no button on the other tabs, so a tap there only selects them.
                    .when(closeable && (active || !dsh_ui_prelude::touch::is()), |tab| {
                        tab.child(
                            div()
                                .id(SharedString::from(format!("right-tab-close-{ix}")))
                                .hit_slop(px(0.0), dsh_ui_prelude::touch::slop(20.0))
                                .absolute()
                                .top(px(4.0))
                                .right(px(4.0))
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_center()
                                .size(px(20.0))
                                .rounded(px(radius::SM))
                                .when(!active, |close| {
                                    close
                                        .opacity(0.0)
                                        .group_hover(group.clone(), |style| style.opacity(1.0))
                                })
                                .hover(move |style| style.bg(hover))
                                .on_click(cx.listener(move |hero, _, window, cx| {
                                    cx.stop_propagation();
                                    hero.close_tab(ix, window, cx);
                                }))
                                .child(
                                    hint(
                                        format!("right-tab-close-{pane_ix}-{ix}"),
                                        cx.t("sidebarRight", "dock.closeTab"),
                                        Side::Bottom,
                                    )
                                    .keys(super::shortcuts_web::keys("page.close"))
                                    .delay(500),
                                )
                                .child(icon("close-fill").size(14.0).color(p.alias_label_tertiary)),
                        )
                    }),
            );
        }
        // Oracle `canAddTab`: only a pane without a Start page offers one.
        let has_start = pane.tabs.contains(&Tab::Start);
        strip
            .child(pane.strip.render(tabs, pane.active, pane.tabs.len(), cx))
            .when(!has_start, |strip| {
                strip.child(
                    tool("right-new-tab", "plus-outline", "dock.addTab", "", true).on_click(cx.listener(
                        |hero, _, _, cx| {
                            hero.panels.tabs.push(Tab::Start);
                            hero.panels.active = hero.panels.tabs.len() - 1;
                            hero.panels.prune_previews();
                            cx.notify();
                        },
                    )),
                )
            })
            // Empty strip space moves the window and zooms it on a double click.
            .child(div().flex_1().h_full().window_control_area(gpui::WindowControlArea::Drag))
            .children(if self.can_split_right(window) {
                Some(tool("right-split", "pane-split", "dock.splitPane", "pane.split", true).on_click(
                    cx.listener(|hero, _, window, cx| {
                        hero.split_right(window, cx);
                    }),
                ))
            } else if dsh_ui_prelude::touch::is() {
                None
            } else {
                let reason = if self.panels.split {
                    "dock.splitPaneDisabled"
                } else {
                    "dock.splitPaneNarrow"
                };
                Some(tool("right-split", "pane-split", reason, "pane.split", false).opacity(0.4))
            })
            // In the drawer layout the panel covers the window already.
            .when(pane_ix + 1 == count && !(dsh_ui_prelude::touch::is() && self.auto_fullscreen()), |strip| {
                strip.child(
                    tool(
                        "right-fullscreen",
                        if self.panels.fullscreen {
                            "sidebar-right-exit-fullscreen"
                        } else {
                            "sidebar-right-fullscreen"
                        },
                        if self.panels.fullscreen {
                            "chrome.exitFullscreen"
                        } else {
                            "chrome.toFullscreen"
                        },
                        "pane.fullscreen.toggle",
                        true,
                    )
                    .on_click(cx.listener(|hero, _, window, cx| {
                        hero.toggle_right_fullscreen(window, cx);
                    })),
                )
            })
            .when(pane_ix + 1 == count, |strip| {
                strip.child(
                    tool(
                        "right-collapse",
                        "panel-right-outline",
                        "chrome.collapse",
                        "sidebar.right.toggle",
                        true,
                    )
                    .on_click(cx.listener(|hero, _, window, cx| hero.toggle_right(window, cx))),
                )
            })
    }

    fn start_body(&self, pane: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let card = |id: &'static str| guide_card(id, p);
        let menu = self
            .panels
            .guide_menu
            .as_ref()
            .filter(|(at, _)| *at == pane)
            .map(|(_, menu)| menu.clone());
        let text = |title: SharedString,
                    description: Option<SharedString>,
                    trigger: Option<AnyElement>| {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(3.0))
                .child(
                    // The oracle puts the chevron inline after the title.
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .min_w_0()
                        .text_size(px(14.0))
                        .line_height(px(19.6))
                        .text_color(p.alias_label_primary)
                        .child(truncated(title))
                        .children(trigger),
                )
                .when_some(description, |column, description| {
                    column.child(
                        truncated(description)
                            .text_size(px(11.0))
                            .line_height(px(15.4))
                            .text_color(p.alias_label_tertiary),
                    )
                })
        };
        let seat = |art: AnyElement| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(26.0))
                .child(art)
        };
        let shells = match &menu {
            Some(GuideMenu::Shells(state)) => {
                Some(self.guide_shell_menu(pane, state, cx).into_any_element())
            }
            _ => None,
        };
        let tools_menu = menu == Some(GuideMenu::More);
        let shell_trigger = div()
            .id("guide-shell")
            .occlude()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(20.0))
            .hit_slop(dsh_ui_prelude::touch::slop(20.0), dsh_ui_prelude::touch::slop(20.0))
            .rounded(px(4.0))
            .cursor_pointer()
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .on_click(cx.listener(move |hero, event, window, cx| {
                cx.stop_propagation();
                if !super::press::closed_by(SHELL_MENU, event) {
                    hero.load_guide_shells(pane, window, cx);
                }
            }))
            .child(
                icon("chevron-down-outline")
                    .size(14.0)
                    .color(p.alias_label_tertiary),
            )
            .children(shells.map(|menu| {
                // Right-aligned with the chevron, as the oracle's `align="end"`.
                div().absolute().top(px(24.0)).right_0().child(
                    gpui::deferred(
                        gpui::anchored()
                            .anchor(gpui::Corner::TopRight)
                            .snap_to_window_with_margin(px(8.0))
                            .child(super::motion::menu("guide-shells", menu)),
                    )
                    .with_priority(2),
                )
            }))
            .into_any_element();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .items_center()
            .justify_center()
            .gap(px(14.0))
            .px(px(24.0))
            .py(px(14.0))
            .child(
                div().mb(px(16.0)).child(
                    icon("compass-outline")
                        .size(56.0)
                        .color(p.specific_guide_hero),
                ),
            )
            .child(
                card("guide-files")
                    .relative()
                    .child(
                        gpui::canvas(
                            |_, _, _| (),
                            |bounds, (), _, _| {
                                crate::diagnostics::set_file_target(None, bounds);
                            },
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .on_click(cx.listener(|hero, _, window, cx| hero.open_files_tab(window, cx)))
                    .child(seat(guide_artwork("guide-files", 26.0).into_any_element()))
                    .child(text(
                        cx.t("sidebarFiles", "guide.title"),
                        Some(cx.t("sidebarFiles", "guide.description")),
                        None,
                    ))
                    .child(shortcut_keys(
                        super::shortcuts_web::keys("workspace.files"),
                        cx,
                    )),
            )
            .child(
                card("guide-terminal")
                    .on_click(cx.listener(|hero, _, window, cx| {
                        hero.open_terminal(None, window, cx);
                    }))
                    .child(seat(
                        guide_artwork("guide-terminal", 26.0).into_any_element(),
                    ))
                    .child(text(
                        cx.t("sidebarTerminal", "new"),
                        Some(cx.t("sidebarTerminal", "description")),
                        Some(shell_trigger),
                    ))
                    .child(shortcut_keys(
                        super::shortcuts_web::keys("terminal.new"),
                        cx,
                    )),
            )
            // A web page shows its Browser tabs as iframes. The original's Web
            // profile leaves this plugin off; this client offers it everywhere.
            .child(
                card("guide-browser")
                    .on_click(cx.listener(|hero, _, window, cx| hero.open_browser(window, cx)))
                    .child(seat(
                        guide_artwork("guide-browser", 26.0).into_any_element(),
                    ))
                    .child(text(
                        cx.t("sidebarBrowser", "guide.title"),
                        Some(cx.t("sidebarBrowser", "guide.description")),
                        None,
                    ))
                    .child(shortcut_keys(super::shortcuts_web::keys("browser.new"), cx)),
            )
            .when(self.forge_enabled == Some(true), |column| {
                column.child(
                    card("guide-changes")
                        .on_click(cx.listener(|hero, _, window, cx| {
                            hero.open_changes_tab(window, cx);
                        }))
                        .child(seat(
                            super::pages::Panel::Review.mark(22.0, p.alias_label_secondary),
                        ))
                        .child(text(forge_panel::copy(cx).t("tab.title"), None, None)),
                )
            })
            // Oracle Timeline guide entry (order 50), present while its bundle
            // registers the `timeline` face.
            .when(self.timeline_enabled(), |column| {
                column.child(
                    card("guide-timeline")
                        .on_click(cx.listener(|hero, _, window, cx| hero.open_timeline_tab(window, cx)))
                        .child(seat(super::timeline_ui::guide_icon(cx)))
                        .child(text(
                            super::timeline_ui::tab_title(cx),
                            Some(super::timeline_ui::guide_description(cx)),
                            None,
                        )),
                )
            })
            .children(self.plugin_cards().into_iter().map(|(key, title, description)| {
                let mark = super::plugin_bridge::picture(&format!("card:{key}"))
                    .unwrap_or_else(|| icon("cube-outline").size(22.0).color(p.alias_label_tertiary).into_any_element());
                guide_card(SharedString::from(format!("guide-plugin-{key}")), p)
                    .on_click(cx.listener(move |hero, _, _, cx| hero.open_plugin_card(&key, cx)))
                    .child(seat(mark))
                    .child(text(title, description, None))
            }))
            .child(
                div()
                    .relative()
                    .w(px(380.0))
                    .max_w_full()
                    .child(
                        card("guide-more")
                            .w_full()
                            .when(tools_menu, |card| card.bg(p.alias_interactive_bg_hover))
                            .on_click(cx.listener(move |hero, event, _, cx| {
                                if !super::press::closed_by(TOOLS_MENU, event) {
                                    hero.panels.guide_menu = Some((pane, GuideMenu::More));
                                    cx.notify();
                                }
                            }))
                            .child(seat(guide_artwork("guide-more", 22.0).into_any_element()))
                            .child(text(cx.t("sidebarRight", "tab.guide.more"), None, None)),
                    )
                    .when(tools_menu, |seat| {
                        seat.child(
                            div().absolute().top(px(60.0)).left_0().child(
                                gpui::deferred(
                                    gpui::anchored()
                                        .snap_to_window_with_margin(px(8.0))
                                        .child(super::motion::menu("guide-tools", self.guide_tools_menu(cx))),
                                )
                                .with_priority(2),
                            ),
                        )
                    }),
            )
            // The oracle column rises 5% of the pane above the middle.
            .child(div().h(px(75.0)))
    }

    /// The key, name and description of each Start page card of a plugin's tab type.
    fn plugin_cards(&self) -> Vec<(String, SharedString, Option<SharedString>)> {
        const SLOT: &str = "sidebar.right.pane.tab";
        let entries = super::plugin_bridge::catalog_of(&[SLOT]);
        let drawn = |id: &String| entries.iter().any(|entry| entry.slot == SLOT && entry.key.as_ref() == Some(id));
        let cards = self.panels.plugin_types.cards.iter().filter(|card| drawn(&card.id));
        cards.filter_map(|card| Some((card.id.clone(), card.title.as_ref()?.into(), card.description.as_ref().map(Into::into)))).collect()
    }

    fn open_plugin_card(&mut self, key: &str, cx: &mut Context<Self>) {
        let entry = mirrored_tab_entry(Some(key), key);
        let title = entry.and_then(|entry| self.plugin_tab_title(&entry)).unwrap_or_else(|| key.to_owned().into());
        self.panels.reveal(Tab::Plugin { key: key.to_owned(), title, kind: None }, true, self.panels.open);
        cx.notify();
    }

    fn crumb(&self, path: &str, cx: &App) -> impl IntoElement {
        let p = cx.theme().palette;
        let root = self.workspace_root().unwrap_or_default();
        let full = if path.is_empty() {
            root
        } else {
            format!("{}/{path}", root.trim_end_matches('/'))
        };
        let (directory, name) = match full.rfind('/') {
            Some(ix) => (full[..=ix].to_owned(), full[ix + 1..].to_owned()),
            None => (String::new(), full),
        };
        super::file_view::path_label(directory, name, cx)
    }

    fn tool_header(&self, path: &str, tools: Vec<AnyElement>, cx: &App) -> impl IntoElement {
        let p = cx.theme().palette;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .h(px(HEADER_ROW))
            .pl(px(16.0))
            .pr(px(6.0))
            .border_b_1()
            .border_color(p.alias_border_l3)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .on_mouse_down(
                        MouseButton::Right,
                        super::object_menu::trigger(Object::File(path.to_owned())),
                    )
                    .child(self.crumb(path, cx)),
            )
            .children(tools)
    }

    fn files_body(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let root = self.workspace_root().unwrap_or_default();
        let current = self
            .panels
            .files
            .clone()
            .filter(|files| files.read(cx).shows(self.file_scope().as_deref(), &root));
        let Some(files) = current else {
            cx.defer_in(window, |hero, window, cx| {
                hero.prepare_files(window, cx);
                cx.notify();
            });
            return div().flex_1().into_any_element();
        };
        let searching = files.read(cx).search_open;
        let p = cx.theme().palette;
        let (reload, toggle) = (files.clone(), files.clone());
        let actions = self.preview_open_target("", false, cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(4.0))
                    .h(px(HEADER_ROW))
                    .pl(px(16.0))
                    .pr(px(if actions.is_some() { 13.5 } else { 6.0 }))
                    .border_b_1()
                    .border_color(p.alias_border_l3)
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .on_mouse_down(
                                MouseButton::Right,
                                super::object_menu::trigger(Object::Directory(root)),
                            )
                            .child(self.crumb("", cx)),
                    )
                    .child(
                        super::file_view::tool(
                            "files-reload",
                            "refresh-outline",
                            cx.t("sidebarFiles", "reload"),
                            cx,
                        )
                        .on_click(move |_, window, cx| {
                            reload.update(cx, |files, cx| files.refresh(window, cx));
                        }),
                    )
                    .child(
                        super::file_view::toggle_tool(
                            "files-search-toggle",
                            "search-outline",
                            cx.t("sidebarFiles", "search.placeholder"),
                            searching,
                            cx,
                        )
                        .on_click(move |_, window, cx| {
                            toggle.update(cx, |files, cx| files.toggle_search(window, cx));
                        }),
                    )
                    .when_some(actions, |header, actions| {
                        header.child(div().flex_none().ml(px(4.5)).child(actions))
                    }),
            )
            .child(files)
            .into_any_element()
    }

    fn failed_diff(&self, tab: &Tab) -> Option<(Option<String>, i64, usize)> {
        let Tab::Diff { session, seq, index, .. } = tab else {
            return None;
        };
        let key = (session.clone(), *seq, *index);
        self.panels.failed_diffs.contains(&key).then_some(key)
    }

    fn diff_failure(
        &self,
        (session, seq, index): (Option<String>, i64, usize),
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let retry = super::file_read::retry_button("diff-retry", cx)
            .on_click(cx.listener(move |hero, _, window, cx| {
                hero.load_diff(session.clone(), seq, index, window, cx);
            }));
        diff_status(cx.t("deliverables", "diff.error"), cx)
            .flex()
            .flex_col()
            .items_start()
            .gap(px(12.0))
            .child(retry)
    }

    fn diff_body(&self, tab: &Tab, cx: &mut Context<Self>) -> impl IntoElement {
        let diff = self.panels.diffs.iter().find(|diff| diff.belongs_to(tab));
        let (split, wrap) = match tab {
            Tab::Diff { split, wrap, .. } => (*split, *wrap),
            _ => (false, false),
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(self.review_header(tab, cx))
            .child(match self.failed_diff(tab).filter(|_| diff.is_none()) {
                Some(key) => self.diff_failure(key, cx),
                None => diff_lines(diff, false, split, wrap, cx),
            })
    }

    /// The oracle `ReviewTab` header: the file selector, the file's counts,
    /// and the split, wrap and open-file tools.
    fn review_header(&self, tab: &Tab, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.theme().palette;
        let Tab::Diff {
            session,
            seq,
            index,
            files,
            split,
            wrap,
            ..
        } = tab
        else {
            return div();
        };
        let key = (session.clone(), *seq);
        let code = cx.theme().typography.code_family.clone();
        let counts = |file: &super::activity::ChangedFile, cx: &App| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.0))
                .font_family(code.clone())
                .text_size(px(12.0))
                .line_height(px(20.0))
                .text_color(p.alias_label_tertiary)
                .map(|row| match file.uncounted {
                    Some(label) => row.child(cx.t("deliverables", label)),
                    None => row
                        .child(div().text_color(p.alias_state_success_primary).child(cx.t_with(
                            "deliverables",
                            "changes.added",
                            &[("count", &super::chat::grouped(file.added))],
                        )))
                        .child(div().text_color(p.alias_state_error_primary).child(cx.t_with(
                            "deliverables",
                            "changes.deleted",
                            &[("count", &super::chat::grouped(file.deleted))],
                        ))),
                })
        };
        let file = files.get(*index).or(files.first());
        let open = self.panels.review_menu;
        let hover = p.alias_interactive_bg_hover;
        let selector = file.map(|file| {
            let display = file.display.to_string();
            let (directory, name) = match display.rfind('/') {
                Some(ix) => (display[..=ix].to_owned(), display[ix + 1..].to_owned()),
                None => (String::new(), display.clone()),
            };
            let rows = files.iter().enumerate().map(|(at, entry)| {
                let key = key.clone();
                div()
                    .id(("review-file", at))
                    .menu_row()
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .on_click(cx.listener(move |hero, _, window, cx| {
                        hero.panels.review_menu = false;
                        hero.update_review(&key, |selected, _, _| *selected = at, window, cx);
                    }))
                    .child(div().flex_none().whitespace_nowrap().child(entry.display.clone()))
                    .child(div().flex_1())
                    .child(counts(entry, cx))
                    .when(Some(at) == files.iter().position(|f| f == file), |row| {
                        row.child(icon("check-outline").size(14.0).color(p.alias_label_primary))
                    })
            });
            div()
                .relative()
                .flex()
                .flex_initial()
                .min_w_0()
                .child(
                    div()
                        .id("review-file-selector")
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .max_w_full()
                        .h(px(28.0))
                        .pl(px(8.0))
                        .pr(px(6.0))
                        .rounded(px(radius::SM))
                        .cursor_pointer()
                        .text_size(px(12.0))
                        .line_height(px(20.0))
                        .when(open, |button| button.bg(hover))
                        .hover(move |style| style.bg(hover))
                        .on_click(cx.listener(|hero, event, _, cx| {
                            if !super::press::closed_by(REVIEW_MENU, event) {
                                hero.panels.review_menu = !hero.panels.review_menu;
                                cx.notify();
                            }
                        }))
                        .child(
                            div()
                                .flex()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(div().flex_none().text_color(p.alias_label_tertiary).child(directory))
                                .child(div().flex_none().text_color(p.alias_label_primary).child(name)),
                        )
                        .child(icon("chevron-down-outline").size(12.0).color(p.alias_label_primary)),
                )
                .when(open, |seat| {
                    seat.child(
                        gpui::deferred(
                            super::motion::menu("review-menu", super::menu::surface(cx)
                                .absolute()
                                .top(px(32.0))
                                .left_0()
                                .children(rows)
                                .on_mouse_down_out(cx.listener(
                                    |hero, event: &gpui::MouseDownEvent, _, cx| {
                                        super::press::dismissed(REVIEW_MENU, event.position);
                                        hero.panels.review_menu = false;
                                        cx.notify();
                                    },
                                ))),
                        )
                        .with_priority(2),
                    )
                })
        });
        let tool = |id: &'static str, tip: &'static str, cx: &App| {
            super::file_view::tool_seat(id, hover, false)
                .child(dsh_ui_prelude::hint::hint(id, cx.t("deliverables", tip), dsh_ui_prelude::hint::Side::Bottom).delay(500).live())
        };
        let (split_key, wrap_key, open_key) = (key.clone(), key.clone(), file.map(|f| f.path.to_string()));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .h(px(HEADER_ROW))
            .pl(px(8.0))
            .pr(px(6.0))
            .border_b(dsh_ui_prelude::components::hairline())
            .border_color(p.alias_border_l3)
            .children(selector)
            .children(file.map(|file| counts(file, cx).pl(px(6.0))))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(2.0))
                    .ml_auto()
                    .child(
                        tool("review-split", if *split { "review.unified" } else { "review.split" }, cx)
                            .child(gpui::svg()
                                .path(dsh_ui_prelude::icons::icon_asset_path(
                                    "compare-split-outline",
                                    dsh_ui_prelude::IconWeight::Regular,
                                ))
                                .size(px(15.0))
                                .text_color(p.alias_label_secondary)
                                .when(*split, |glyph| {
                                    glyph.with_transformation(gpui::Transformation::rotate(gpui::radians(
                                        std::f32::consts::FRAC_PI_2,
                                    )))
                                }))
                            .on_click(cx.listener(move |hero, _, window, cx| {
                                hero.update_review(&split_key, |_, split, _| *split = !*split, window, cx);
                            })),
                    )
                    .child(
                        tool("review-wrap", if *wrap { "review.nowrap" } else { "review.wrap" }, cx)
                            .child(
                                icon(if *wrap { "nowrap-fill" } else { "wrap-fill" })
                                    .size(15.0)
                                    .color(p.alias_label_secondary),
                            )
                            .on_click(cx.listener(move |hero, _, window, cx| {
                                hero.update_review(&wrap_key, |_, _, wrap| *wrap = !*wrap, window, cx);
                            })),
                    )
                    .children(open_key.map(|path| {
                        tool("review-open-file", "review.openFile", cx)
                            .child(icon("inspect-outline").size(15.0).color(p.alias_label_secondary))
                            .on_click(cx.listener(move |hero, _, window, cx| {
                                hero.open_workspace_file(path.clone(), None, window, cx);
                            }))
                    }))
                    .children(file.and_then(|file| self.preview_open_target(&file.path, false, cx))),
            )
    }

    /// Change the selected file or layout of the review tab for `key`'s turn.
    fn update_review(
        &mut self,
        key: &(Option<String>, i64),
        change: impl Fn(&mut usize, &mut bool, &mut bool),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut load = None;
        for pane in &mut self.panels.panes {
            for tab in &mut pane.tabs {
                if let Tab::Diff {
                    session,
                    seq,
                    index,
                    split,
                    wrap,
                    ..
                } = tab
                    && (session.clone(), *seq) == *key
                {
                    change(index, split, wrap);
                    load = Some((session.clone(), *seq, *index));
                }
            }
        }
        if let Some((session, seq, index)) = load
            && !self
                .panels
                .diffs
                .iter()
                .any(|diff| (&diff.session, diff.seq, diff.index) == (&session, seq, index))
        {
            self.load_diff(session, seq, index, window, cx);
        }
        cx.notify();
    }

    fn file_body(
        &self,
        path: &str,
        // The pane and its width; `None` in the floating panel.
        docked: Option<(usize, f32)>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        // A browser frame is drawn over the canvas, so the tree never floats
        // over one.
        let seat = docked.map(|(_, row)| match Navigator::seat(row) {
            NavigatorSeat::Overlay if self.file_viewer(path) == Viewer::Html => NavigatorSeat::Push,
            seat => seat,
        });
        let navigator = docked
            .zip(seat)
            .and_then(|((pane, row), seat)| self.navigator(pane, path, row, seat, window, cx));
        let covered = navigator.is_some() && seat == Some(NavigatorSeat::Fill);
        if covered {
            return div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(self.tool_header(
                    path,
                    self.file_tools(path, docked.map(|(pane, _)| pane), cx),
                    cx,
                ))
                .child(div().flex().flex_1().min_h_0().children(navigator));
        }
        let rendered = self.office_body(path, window, cx).or_else(|| match self.file_viewer(path) {
            Viewer::Image => Some(self.image_file_body(path, window, cx)),
            Viewer::Pdf => Some(self.pdf_file_body(path, window, cx)),
            Viewer::Sheet => Some(self.sheet_file_body(path, cx)),
            Viewer::Html => Some(self.html_file_body(path, cx)),
            _ => None,
        });
        let p = cx.theme().palette;
        let source = rendered.is_none();
        let preview = self
            .panels
            .previews
            .iter()
            .find(|preview| preview.path == path && source);
        let empty = (source && preview.is_none())
            .then(|| self.empty_file(path, cx))
            .flatten();
        let loading = preview.is_none() && source && empty.is_none() && self.panels.pending;
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .children(self.stale_bar(path, cx))
            .child(self.tool_header(
                path,
                self.file_tools(path, docked.map(|(pane, _)| pane), cx),
                cx,
            ))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .text_size(px(13.0))
                            .when_some(preview, |body, preview| {
                                body.child(self.file_content(preview, docked.is_some(), cx))
                            })
                            .children(rendered)
                            .children(empty)
                            .when(loading, |body| {
                                body.child(
                                    PanelState::Loading {
                                        message: Some(cx.t("sidebarFiles", "loading")),
                                        rows: 1,
                                    }
                                    .render(None, cx),
                                )
                            }),
                    )
                    .children(navigator),
            )
    }

    /// The band over a navigated line: scrolls it into view, then fades.
    pub(super) fn line_mark(
        &self,
        mark: &Rc<LineMark>,
        scroll: &ScrollHandle,
        cx: &App,
    ) -> AnyElement {
        let color = gpui::Hsla::from(cx.theme().palette.alias_interactive_bg_hover_accent);
        let sliding = self.panels.slide.is_some();
        let (reveal, reveal_in) = (mark.clone(), scroll.clone());
        let (mark, scroll) = (mark.clone(), scroll.clone());
        gpui::canvas(
            move |bounds, window, _| {
                if !sliding {
                    reveal.reveal(bounds, &reveal_in, window);
                }
            },
            move |bounds, (), window, _| {
                let opacity = mark.opacity(&scroll, window);
                if opacity > 0.0 {
                    let view = scroll.bounds();
                    let band = gpui::Bounds::new(
                        gpui::point(view.left(), bounds.top()),
                        gpui::size(view.size.width, bounds.size.height),
                    );
                    window.paint_quad(gpui::fill(band, color.opacity(opacity)));
                }
            },
        )
        .absolute()
        .inset_0()
        .into_any_element()
    }
}

fn guide_artwork(glyph: &'static str, size: f32) -> gpui::Img {
    gpui::img(dsh_ui_prelude::icons::icon_asset_path(
        glyph,
        Default::default(),
    ))
    .size(px(size))
    .flex_none()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_tab_behind_another_keeps_its_place_until_it_is_closed() {
        use super::super::file_read::Kept;
        let tab = |path: &str| super::Tab::File { path: path.into(), name: path.to_owned().into() };
        let mut panels = super::Panels::default();
        panels.panes[0].open(tab("long.rs"), false);
        let scroll = gpui::ScrollHandle::new();
        scroll.set_offset(gpui::point(gpui::px(0.0), gpui::px(-900.0)));
        panels.previews.push(super::Preview {
            source: Default::default(),
            path: "long.rs".into(),
            text: "fn main() {}".into(),
            first: 1,
            next: 2001,
            eof: false,
            mark: None,
            scroll,
            bar: Default::default(),
            selection: Default::default(),
            text_bounds: Default::default(),
        });
        panels.panes[0].open(tab("other.rs"), false);
        panels.prune_previews();
        assert!(panels.previews.is_empty());
        let kept = Kept::Text { first: 1, next: 2001, offset: gpui::point(gpui::px(0.0), gpui::px(-900.0)) };
        assert_eq!(panels.places.get("long.rs"), Some(&kept));
        panels.panes[0].remove(0);
        panels.prune_previews();
        assert!(panels.places.is_empty());
    }

    use super::*;
    use dsh_experimental_client_ui_forge::units::u048a::review::ReviewSelection;
    use gpui::{TestAppContext, px, size};

    fn chat(cx: &mut TestAppContext) -> (Entity<Hero>, &mut gpui::VisualTestContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.simulate_resize(size(px(900.0), px(700.0)));
        cx.run_until_parked();
        (chat, cx)
    }

    fn open_request(chat: &mut Hero, window: &mut Window, cx: &mut Context<Hero>) -> String {
        let url = "https://code.example.com/acme/greeter/pull/1".to_owned();
        chat.forge_enabled = Some(true);
        chat.open_changes(
            super::forge_panel::Source::Change(url.clone()),
            window,
            cx,
        );
        // Finish the opening slide so the next frame lays the tab out.
        chat.panels.slide = None;
        chat.sync_right_width(window);
        chat.sync_composer(window, cx);
        cx.notify();
        url
    }

    fn comment() -> ReviewSelection {
        serde_json::from_value(json!({
            "source": {
                "kind": "local",
                "scope": "branch",
                "base": null,
                "baseRef": null,
                "commits": null,
            },
            "comment": {
                "path": "src/greet.ts",
                "side": "R",
                "startLine": 4,
                "endLine": 5,
                "hunk": "@@ -3,3 +3,4 @@",
                "body": "why",
            },
        }))
        .unwrap()
    }

    #[gpui::test]
    fn a_pending_inline_summary_can_open_in_the_side_panel(cx: &mut TestAppContext) {
        let (chat, cx) = chat(cx);
        chat.update_in(cx, |hero, window, cx| {
            hero.turn.session = Some("chat".into());
            hero.load_compaction_summary_with(3, false, std::future::ready(Ok(Some("summary".into()))), window, cx);
            assert!(hero.panels.compaction_state(3).unwrap().opening);
            hero.open_compaction_summary(3, 5, window, cx);
        });
        cx.run_until_parked();
        chat.update_in(cx, |hero, _, _| {
            assert_eq!(hero.panels.compaction_state(3).unwrap().text.as_ref().map(|text| text.as_str()), Some("summary"));
            assert!(hero.panels.is_open(), "the click while reading should have opened the side panel");
            assert!(matches!(hero.panels.active_tab(), Some(Tab::Compaction { seq: 3, .. })));
        });
        chat.update_in(cx, |hero, window, cx| {
            hero.load_compaction_summary_with(4, false, std::future::ready(Ok(Some("other".into()))), window, cx);
            hero.open_compaction_summary(4, 6, window, cx);
            hero.open_files_tab(window, cx);
        });
        cx.run_until_parked();
        chat.update_in(cx, |hero, _, _| {
            assert!(hero.panels.compaction_state(4).unwrap().text.is_some());
            assert!(matches!(hero.panels.active_tab(), Some(Tab::Files)), "a newer tab takes priority");
        });
    }

    #[gpui::test]
    fn plugins_open_their_page_and_the_chat(cx: &mut TestAppContext) {
        let (chat, cx) = chat(cx);
        super::super::plugin_bridge::list_for_test(vec![super::super::plugin_bridge::SlotEntry {
            slot: "main".into(),
            key: Some("im".into()),
            ..Default::default()
        }]);
        chat.update_in(cx, |hero, window, cx| {
            let page = |hero: &mut Hero, id: Option<&str>, window: &mut Window, cx: &mut Context<Hero>| {
                hero.plugin_sidebar_actions.push(PluginSidebarAction::Page { id: id.map(str::to_owned) });
                hero.flush_plugin_sidebar_actions(window, cx);
                hero.sidebar_for_plugins(cx)["page"].clone()
            };
            assert_eq!(hero.sidebar_for_plugins(cx)["page"], Value::Null);
            // Without a launcher in the sidebar too.
            assert_eq!(page(hero, Some("im"), window, cx), "im");
            assert_eq!(page(hero, Some("nobody"), window, cx), "im");
            assert_eq!(page(hero, None, window, cx), Value::Null);
            assert_eq!(page(hero, Some("trash"), window, cx), "trash");
            let open = hero.sidebar_open();
            hero.plugin_sidebar_actions.push(PluginSidebarAction::ToggleSidebar);
            hero.flush_plugin_sidebar_actions(window, cx);
            assert_ne!(hero.sidebar_open(), open);
        });
    }

    #[gpui::test]
    fn plugins_open_and_start_chats(cx: &mut TestAppContext) {
        use super::super::plugin_bridge::{ChatCall, SidebarCall};
        let (chat, cx) = chat(cx);
        chat.update_in(cx, |hero, window, cx| {
            let ask = |hero: &mut Hero, call: Value, window: &mut Window, cx: &mut Context<Hero>| {
                let Ok(SidebarCall::Chat(chat)) = serde_json::from_value(call) else { panic!() };
                hero.plugin_sidebar_actions.push(PluginSidebarAction::Chat(chat));
                hero.flush_plugin_sidebar_actions(window, cx);
                (hero.turn.session.clone(), hero.turn.draft.clone())
            };
            let chat = |id: &str, draft: &str| (Some(id.to_owned()), draft.to_owned());
            assert_eq!(ask(hero, json!({ "do": "chat", "id": "one" }), window, cx), chat("one", ""));
            let started = |existing: &str, prompt: Option<&str>| json!({ "do": "chat", "id": "two", "draft": { "existing": existing, "prompt": prompt } });
            assert_eq!(ask(hero, started("keep", Some("first")), window, cx), chat("two", "first"));
            assert_eq!(ask(hero, started("keep", Some("second")), window, cx), chat("two", "first"));
            assert_eq!(ask(hero, started("append", Some("second")), window, cx), chat("two", "first\nsecond"));
            assert_eq!(ask(hero, started("append", None), window, cx), chat("two", "first\nsecond"));
            assert_eq!(ask(hero, started("replace", None), window, cx), chat("two", ""));
            assert_eq!(ask(hero, json!({ "do": "chat" }), window, cx).0, None);

            // A message on its way keeps its chat; the plugin's comes after it.
            hero.turn.submitting_files = true;
            hero.plugin_sidebar_actions.push(PluginSidebarAction::Chat(ChatCall { id: Some("one".into()), ..ChatCall::default() }));
            hero.flush_plugin_sidebar_actions(window, cx);
            assert_eq!(hero.turn.session, None);
            hero.turn.submitting_files = false;
            hero.flush_plugin_sidebar_actions(window, cx);
            assert_eq!(hero.turn.session.as_deref(), Some("one"));
        });
    }

    #[gpui::test]
    fn plugins_open_hide_and_close_tabs_of_the_right_sidebar(cx: &mut TestAppContext) {
        let (chat, cx) = chat(cx);
        super::super::plugin_bridge::list_for_test(vec![super::super::plugin_bridge::SlotEntry {
            slot: "sidebar.right.pane.tab".into(),
            key: Some("dsh-board/tab".into()),
            label: Some("Board".into()),
            ..Default::default()
        }]);
        chat.update_in(cx, |hero, window, cx| {
            hero.turn.session = Some("one".into());
            let ask = |hero: &mut Hero, action, window: &mut Window, cx: &mut Context<Hero>| {
                hero.plugin_sidebar_actions.push(action);
                hero.flush_plugin_sidebar_actions(window, cx);
                hero.sidebar_for_plugins(cx)
            };
            let open = || PluginSidebarAction::OpenTab {
                kind: "board".into(),
                provider_id: Some("dsh-board/tab".into()),
                options: json!({}),
            };
            let board = json!({ "id": "gpui:dsh-board/tab", "plugin": "dsh-board/tab", "kind": "board", "title": "Board" });
            let shown = json!({ "session": "one", "expanded": true, "active": "gpui:dsh-board/tab", "tabs": [board] });
            assert_eq!(hero.sidebar_for_plugins(cx)["expanded"], false);
            assert_eq!(ask(hero, open(), window, cx), shown);
            assert!(hero.plugin_called_sidebar);
            // Hidden, it keeps the tab; opened again, there is still one.
            let hidden = ask(hero, PluginSidebarAction::Expand { expanded: false }, window, cx);
            assert_eq!((&hidden["expanded"], &hidden["tabs"]), (&json!(false), &shown["tabs"]));
            assert_eq!(ask(hero, open(), window, cx), shown);
            // Beside another tab it goes alone, and can be brought to the front.
            hero.panels.open(Tab::Files, false);
            assert_eq!(hero.sidebar_for_plugins(cx)["active"], "files:0");
            let id = || "gpui:dsh-board/tab".to_owned();
            assert_eq!(ask(hero, PluginSidebarAction::Focus { id: id(), reveal: false }, window, cx)["active"], id());
            let left = ask(hero, PluginSidebarAction::Close { id: Some(id()) }, window, cx);
            assert_eq!((&left["expanded"], &left["active"]), (&json!(true), &json!("files:0")));
            // In the background it leaves the shown tab and the sidebar as they are.
            let behind = || PluginSidebarAction::OpenTab {
                kind: "board".into(),
                provider_id: Some("dsh-board/tab".into()),
                options: json!({ "openMode": "background-lazy" }),
            };
            ask(hero, PluginSidebarAction::Expand { expanded: false }, window, cx);
            for _ in 0..2 {
                let added = ask(hero, behind(), window, cx);
                assert_eq!((&added["expanded"], &added["active"]), (&json!(false), &json!("files:0")));
                assert_eq!(added["tabs"].as_array().map(Vec::len), Some(2));
            }
            let revealed = ask(hero, PluginSidebarAction::Focus { id: id(), reveal: true }, window, cx);
            assert_eq!((&revealed["expanded"], &revealed["active"]), (&json!(true), &json!(id())));
            ask(hero, PluginSidebarAction::Close { id: Some(id()) }, window, cx);
            // The last tab takes the sidebar with it.
            let none = ask(hero, PluginSidebarAction::Close { id: Some("files:0".into()) }, window, cx);
            assert_eq!(none, json!({ "session": "one", "expanded": false, "tabs": [] }));
            // An address opens the file or the chat it names, whatever the type is called.
            let resource = |address: &str, kind: &str| PluginSidebarAction::OpenResource {
                address: address.into(),
                kind: Some(kind.into()),
                provider_id: None,
                options: json!({}),
            };
            let file = ask(hero, resource("dsh-resource://file/session/one/docs/a%20b.md", "text"), window, cx);
            assert_eq!((&file["expanded"], &file["active"]), (&json!(true), &json!("file:0:docs/a b.md")));
            // The window's own tabs open in the background too.
            let files = PluginSidebarAction::OpenTab {
                kind: "files".into(),
                provider_id: None,
                options: json!({ "openMode": "background-eager" }),
            };
            let behind = ask(hero, files, window, cx);
            assert_eq!(behind["active"], "file:0:docs/a b.md");
            assert_eq!(behind["tabs"].as_array().map(Vec::len), Some(2));
            let quiet = PluginSidebarAction::OpenResource {
                address: "dsh-resource://file/session/one/c.md".into(),
                kind: Some("text".into()),
                provider_id: None,
                options: json!({ "openMode": "background-lazy" }),
            };
            assert_eq!(ask(hero, quiet, window, cx)["active"], "file:0:docs/a b.md");
            // `replaceTab` gives the new tab the place of another, in front.
            let replacing = PluginSidebarAction::OpenTab {
                kind: "board".into(),
                provider_id: Some("dsh-board/tab".into()),
                options: json!({ "replaceTab": "file:0:docs/a b.md", "openMode": "background-lazy" }),
            };
            let replaced = ask(hero, replacing, window, cx);
            assert_eq!(replaced["active"], "gpui:dsh-board/tab");
            assert_eq!(replaced["tabs"][0]["id"], "gpui:dsh-board/tab");
            assert_eq!(replaced["tabs"].as_array().map(Vec::len), Some(3));
            // Back to the file alone, as the rest of this test expects.
            for id in ["gpui:dsh-board/tab", "files:0", "file:0:c.md"] {
                ask(hero, PluginSidebarAction::Close { id: Some(id.into()) }, window, cx);
            }
            ask(hero, resource("dsh-resource://file/session/one/docs/a%20b.md", "text"), window, cx);
            let chat = "dsh-resource://subagentchat/session/kid?parent=one&mode=continuable";
            let beside = ask(hero, resource(chat, "subagentchat"), window, cx);
            assert_eq!(beside["tabs"].as_array().unwrap().last().unwrap()["kind"], "subagentchat");
            // A file of another Session is not looked for in this one.
            let other = ask(hero, resource("dsh-resource://file/session/two/a.md", "text"), window, cx);
            assert_eq!(other["tabs"], beside["tabs"]);
            // The page tells how its tab types are called: on tabs and on cards.
            let card = |id: &str, title: Option<&str>| super::super::plugin_bridge::SidebarCard {
                id: id.into(),
                title: title.map(str::to_owned),
                description: Some("All tasks".into()),
            };
            super::super::plugin_bridge::list_for_test(vec![super::super::plugin_bridge::SlotEntry {
                slot: "sidebar.right.pane.tab".into(),
                key: Some("dsh-board/tab".into()),
                ..Default::default()
            }]);
            hero.panels.panes[0].tabs = vec![Tab::Plugin { key: "dsh-board/tab".into(), title: "dsh-board/tab".into(), kind: None }];
            hero.name_plugin_tabs(super::super::plugin_bridge::SidebarTabTypes {
                titles: [("dsh-board/tab".to_owned(), "Tafel".to_owned())].into(),
                cards: vec![card("dsh-board/tab", Some("Open the board")), card("dsh-board/tab", None), card("browser-builtin", Some("Browser"))],
            });
            assert_eq!(hero.sidebar_for_plugins(cx)["tabs"][0]["title"], "Tafel");
            assert_eq!(hero.plugin_cards(), [("dsh-board/tab".to_owned(), "Open the board".into(), Some("All tasks".into()))]);
            hero.panels.panes[0].tabs.clear();
            hero.open_plugin_card("dsh-board/tab", cx);
            assert_eq!(hero.sidebar_for_plugins(cx)["tabs"][0]["title"], "Tafel");
            // A tab the Start page opened, which names no type, is the same one.
            hero.panels.panes[0].tabs = vec![Tab::Plugin { key: "dsh-board/tab".into(), title: "Board".into(), kind: None }];
            assert_eq!(ask(hero, open(), window, cx)["tabs"].as_array().unwrap().len(), 1);
        });
    }

    #[gpui::test]
    fn code_review_keeps_its_place_until_the_host_answers(cx: &mut TestAppContext) {
        use crate::app::pages::Panel;
        let (chat, cx) = chat(cx);
        chat.update_in(cx, |hero, window, cx| {
            // A first start knows nothing; a later one knows what the last had.
            hero.forge_remembered = false;
            assert!(!hero.panel_offered(Panel::Review));
            hero.forge_remembered = true;
            assert!(hero.panel_offered(Panel::Review));
            // Opened early, the page stays through a failed and a good answer.
            hero.open_panel(Panel::Review, window, cx);
            hero.forge_listed(None, window, cx);
            assert!(hero.panel_offered(Panel::Review) && hero.pages.active == Some(Panel::Review));
            hero.forge_listed(Some((true, Vec::new())), window, cx);
            assert!(hero.pages.active == Some(Panel::Review));
            hero.forge_listed(None, window, cx);
            assert_eq!(hero.forge_enabled, Some(true));
            // The bundle is off: the row and the page go.
            hero.forge_listed(Some((false, Vec::new())), window, cx);
            assert!(!hero.panel_offered(Panel::Review) && hero.pages.active.is_none());
        });
    }

    #[gpui::test]
    fn code_review_opened_after_a_failed_answer_does_not_wait(cx: &mut TestAppContext) {
        use crate::app::pages::Panel;
        let (chat, cx) = chat(cx);
        chat.update_in(cx, |hero, window, cx| {
            hero.forge_remembered = true;
            hero.forge_answered = false;
            hero.open_panel(Panel::Review, window, cx);
            let page = hero.pages.review.clone().unwrap();
            assert!(page.read(cx).waits());
            hero.forge_listed(None, window, cx);
            assert!(!page.read(cx).waits());
            // The page opens only after the answer failed.
            hero.pages.review = None;
            hero.open_panel(Panel::Review, window, cx);
            assert!(!hero.pages.review.as_ref().unwrap().read(cx).waits());
        });
    }

    #[gpui::test]
    fn environment_local_row_opens_the_session_changes_and_dismisses_overlay(cx: &mut TestAppContext) {
        use crate::app::header_menus::HeaderMenu;
        let (chat, cx) = chat(cx);
        chat.update_in(cx, |hero, window, cx| {
            hero.turn.session = Some("s1".into());
            hero.turn.opening = true;
            hero.forge_enabled = Some(true);
            hero.header_menu = Some(HeaderMenu::Panel);
            let panel = hero.forge_follower("s1".into(), window, cx);
            panel.update(cx, |panel, cx| {
                panel.state = Some(serde_json::from_value(json!({
                    "directory":"/repo",
                    "checkout":{"state":"ready","checkout":{"root":"/repo","branch":"main"}},
                    "repository":{"forge":"github","host":"example.org","owner":"o","name":"r"},
                    "local":{"base":"HEAD","files":[]}
                })).unwrap());
                cx.notify();
            });
            cx.notify();
        });
        cx.run_until_parked();
        let more = cx.debug_bounds("forge-local-more").expect("local actions");
        cx.simulate_click(more.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        let create = cx.debug_bounds("forge-create-local").expect("create without an open request");
        cx.simulate_click(create.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        chat.read_with(cx, |hero, cx| {
            assert!(hero.header_menu == Some(HeaderMenu::Panel));
            assert_eq!(hero.turn.draft, super::forge_panel::copy(cx).t("changes.local.prompt").as_ref());
        });
        let row = cx.debug_bounds("forge-local").expect("visible local changes row");
        cx.simulate_click(row.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        chat.read_with(cx, |hero, cx| {
            assert!(hero.header_menu.is_none());
            assert!(hero.panels.open);
            let (pane, index) = hero.changes_tab("local").unwrap();
            let Tab::Changes { view, .. } = &hero.panels.panes[pane].tabs[index] else { panic!() };
            assert_eq!(view.read(cx).session_id(), Some("s1"));
            assert_eq!(view.read(cx).source(), &forge_panel::Source::Local(forge_panel::Scope::Branch));
        });
    }

    /// A change request opens in the chat's sidebar backed by that Session.
    #[gpui::test]
    fn a_change_request_tab_belongs_to_the_chat(cx: &mut TestAppContext) {
        let (chat, cx) = chat(cx);
        chat.update_in(cx, |chat, window, cx| {
            chat.turn.session = Some("s1".into());
            let url = open_request(chat, window, cx);
            let key = format!("change:{url}");
            let (pane, index) = chat.changes_tab(&key).expect("the change request tab");
            let Tab::Changes { key: open, view } = &chat.panels.panes[pane].tabs[index] else {
                panic!("not a changes tab");
            };
            assert_eq!(open, &key);
            assert!(chat.panels.open);
            let view = view.read(cx);
            assert_eq!(view.session_id(), Some("s1"));
            assert_eq!(
                view.source(),
                &super::forge_panel::Source::Change(url.clone())
            );
            assert_eq!(
                super::forge_panel::model::changes_title(
                    view.source(),
                    super::forge_panel::copy(cx)
                ),
                "Changes in #1"
            );
        });
        cx.run_until_parked();
    }

    /// Closing a change request tab drops the comments kept in it.
    #[gpui::test]
    fn closing_a_tab_drops_its_comments(cx: &mut TestAppContext) {
        let (chat, cx) = chat(cx);
        let view = chat.update_in(cx, |chat, window, cx| {
            chat.turn.session = Some("s1".into());
            let url = open_request(chat, window, cx);
            let key = format!("change:{url}");
            let (pane, index) = chat.changes_tab(&key).expect("the change request tab");
            let Tab::Changes { view, .. } = &chat.panels.panes[pane].tabs[index] else {
                panic!("not a changes tab");
            };
            let view = view.clone();
            view.update(cx, |view, _| view.add_comment_for_test(comment()));
            assert_eq!(view.read(cx).comments_for_test(), 1);
            chat.panels.select_pane(pane);
            chat.panels.panes[pane].active = index;
            chat.close_tab(index, window, cx);
            assert!(chat.changes_tab(&key).is_none());
            view
        });
        assert_eq!(view.read_with(cx, |view, _| view.comments_for_test()), 0);
    }
}
