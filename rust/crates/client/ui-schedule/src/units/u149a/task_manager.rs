//! Task-manager catalog filtering, empty-state selection, clear-ended state,
//! and the native list-pane render adapter.

use std::rc::Rc;

use dsh_ui_prelude::{
    ActiveTheme, FocusRing,
    gpui::{App, ClickEvent, Div, ElementId, SharedString, Window, prelude::*},
    icon,
    metrics::radius,
    px,
};

use dsh_util_text_search::units::u078a::{SearchKeys, TextSearchIndex};

use crate::units::u148a::cron::parse_instant_ms_lenient;
use crate::units::u148a::model::{CatalogStatus, ScheduleCatalogEntry, ScheduleId};
use crate::units::u148a::schedule_format::{
    FrequencyZone, format_schedule_frequency, next_run_parts,
};
use crate::units::u148a::task_record::{TaskView, task_session_id};
use crate::units::u148a::text::Translate;
use crate::units::u148b::style::{empty as empty_style, heading as heading_style};
use crate::units::u160b::views::{
    TextCallback, render_schedule_empty_illustration, render_schedule_recommendations,
};

/// One status tab; the oracle's first tab is the untranslated discriminant
/// `active`, so serialization uses the wire spelling.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StatusFilter {
    Active,
    Paused,
    Ended,
    #[default]
    All,
}

impl StatusFilter {
    pub const ALL: [Self; 4] = [Self::Active, Self::Paused, Self::Ended, Self::All];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Paused => "paused",
            Self::Ended => "ended",
            Self::All => "all",
        }
    }

    pub fn matches(self, status: CatalogStatus) -> bool {
        self == Self::All
            || matches!(
                (self, status),
                (Self::Active, CatalogStatus::Active)
                    | (Self::Paused, CatalogStatus::Paused)
                    | (Self::Ended, CatalogStatus::Ended)
            )
    }
}

fn next_run_sort_key(entry: &ScheduleCatalogEntry) -> i64 {
    parse_instant_ms_lenient(&TaskView { entry }.next_run_at())
}

fn ordered_task_rows(
    records: &[ScheduleCatalogEntry],
    status_filter: StatusFilter,
) -> Vec<&ScheduleCatalogEntry> {
    let mut rows: Vec<_> = records
        .iter()
        .filter(|record| status_filter.matches(record.status))
        .collect();
    // Keep catalog order for equal timestamps, including missing/invalid dates.
    rows.sort_by_key(|entry| next_run_sort_key(entry));
    rows
}

/// Displayed search fields: fuzzy task name, substring reusable target id and
/// prompt. Preparation, Unicode folding, term conjunction, tiering, and stable
/// ordering are delegated to the migrated `util/text-search` implementation.
pub struct TaskSearchIndex {
    inner: TextSearchIndex<ScheduleCatalogEntry>,
}

impl TaskSearchIndex {
    /// Build in display order: selected status, ascending parsed next target.
    /// Keys exactly mirror the oracle: fuzzy task name; substring target
    /// Session id and prompt.
    pub fn build(records: &[ScheduleCatalogEntry], status_filter: StatusFilter) -> Self {
        let mut filtered: Vec<ScheduleCatalogEntry> = records
            .iter()
            .filter(|record| status_filter.matches(record.status))
            .cloned()
            .collect();
        filtered.sort_by_key(next_run_sort_key);
        Self {
            inner: TextSearchIndex::new(filtered, |entry| SearchKeys {
                fuzzy: vec![Some(task_name(entry))],
                substring: vec![
                    task_session_id(&entry.target, entry.last_delivery.as_ref()).map(str::to_owned),
                    Some(record_prompt(entry)),
                ],
            }),
        }
    }

    /// Search the prepared rows. An empty query returns the full display order;
    /// ranking and normalization are the shared `util/text-search` migration.
    pub fn search(&self, query: &str) -> Vec<ScheduleCatalogEntry> {
        self.inner.search(query).into_iter().cloned().collect()
    }
}

/// One line of a task row; a dim one is bright while the row is under the pointer.
///
/// A text takes its colour when it is laid out, before the pointer is known, so
/// hovering can't recolour it. Two copies take turns instead.
fn row_line<C: Into<dsh_ui_prelude::gpui::Hsla>>(
    group: &SharedString,
    dim: bool,
    text: String,
    (bright, faint): (C, C),
) -> Div {
    let line = dsh_ui_prelude::div();
    if !dim {
        return line.text_color(bright).child(text);
    }
    line.relative()
        .child(
            dsh_ui_prelude::div()
                .w_full()
                .overflow_hidden()
                .text_color(faint)
                .group_hover(group.clone(), |style| style.invisible())
                .child(text.clone()),
        )
        .child(
            dsh_ui_prelude::div()
                .absolute()
                .top_0()
                .left_0()
                .w_full()
                .overflow_hidden()
                .text_color(bright)
                .invisible()
                .group_hover(group.clone(), |style| style.visible())
                .child(text),
        )
}

/// Title fallback used across rows and confirmations.
pub fn task_name(entry: &ScheduleCatalogEntry) -> String {
    let title = entry.title().trim();
    if title.is_empty() {
        entry.id().to_owned()
    } else {
        entry.title().to_owned()
    }
}

fn record_prompt(entry: &ScheduleCatalogEntry) -> String {
    match &entry.record {
        crate::units::u148a::model::ScheduleRecord::After(record) => record.prompt.clone(),
        crate::units::u148a::model::ScheduleRecord::At(record) => record.prompt.clone(),
        crate::units::u148a::model::ScheduleRecord::Every(record) => record.prompt.clone(),
        crate::units::u148a::model::ScheduleRecord::Daily(record) => record.prompt.clone(),
        crate::units::u148a::model::ScheduleRecord::Weekly(record) => record.prompt.clone(),
        crate::units::u148a::model::ScheduleRecord::Cron(record) => record.prompt.clone(),
        crate::units::u148a::model::ScheduleRecord::RRule(record) => record.prompt.clone(),
    }
}

/// Which empty heading is displayed.
pub fn empty_title(search: &str, filter: StatusFilter) -> &'static str {
    if !search.trim().is_empty() {
        "list.noMatches"
    } else {
        match filter {
            StatusFilter::Paused => "list.emptyPaused",
            StatusFilter::Ended => "list.emptyInactive",
            StatusFilter::Active => "list.emptyActive",
            StatusFilter::All => "list.empty",
        }
    }
}

/// Whether recommendation cards spread below an empty list.
pub fn show_recommendations(
    status_ready: bool,
    row_count: usize,
    search: &str,
    filter: StatusFilter,
) -> bool {
    status_ready
        && row_count == 0
        && search.trim().is_empty()
        && matches!(filter, StatusFilter::Active | StatusFilter::All)
}

pub fn ended_count(records: &[ScheduleCatalogEntry]) -> usize {
    records
        .iter()
        .filter(|record| record.status == CatalogStatus::Ended)
        .count()
}

/// Clear-ended confirmation lifecycle, including the ignored second press.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClearEndedState {
    pub open: bool,
    pub clearing: bool,
    pub settled: bool,
    pub focus_pending: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClearEndedEvent {
    Open,
    Cancel,
    Confirm,
    Finished,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClearEndedEffect {
    Run,
}

impl ClearEndedState {
    pub fn reduce(&mut self, event: ClearEndedEvent) -> Vec<ClearEndedEffect> {
        match event {
            ClearEndedEvent::Open => {
                self.open = true;
                self.focus_pending = true;
                Vec::new()
            }
            ClearEndedEvent::Cancel => {
                self.open = false;
                Vec::new()
            }
            ClearEndedEvent::Confirm => {
                if self.clearing {
                    return Vec::new();
                }
                self.clearing = true;
                vec![ClearEndedEffect::Run]
            }
            ClearEndedEvent::Finished => {
                self.settled = true;
                self.clearing = false;
                self.open = false;
                Vec::new()
            }
        }
    }

    /// The confirmation button stays focusable while removal runs; this
    /// predicate mirrors the oracle's `disabled` on the menu item only.
    pub fn menu_disabled(&self, catalog_ready: bool) -> bool {
        self.clearing || !catalog_ready
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum TaskManagerGesture {
    CreateMenu,
    ChatCreate,
    ManualCreate,
    Status(StatusFilter),
    Search(String),
    ClearSearch,
    ClearMenu,
    ConfirmClear,
    RetryCatalog,
    OpenTask(ScheduleId),
    CloseDetails,
    UseRecommendation(String),
}

pub type TaskManagerDispatch = Rc<dyn Fn(TaskManagerGesture, &mut Window, &mut App)>;

/// Opt-in preparation and row counts for the consuming application's visual tests.
#[cfg(feature = "test-support")]
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct TaskRowProbe {
    /// Indexed entries (one prepared key set each) and cloned result entries.
    pub searched: fn(indexed: usize, cloned_results: usize),
    pub built: fn(),
    pub painted: fn(id: &str, in_clip: bool),
}

#[cfg(feature = "test-support")]
impl dsh_ui_prelude::gpui::Global for TaskRowProbe {}

fn filter_tab(
    filter: StatusFilter,
    active: bool,
    label: String,
    dispatch: &TaskManagerDispatch,
    cx: &App,
) -> impl IntoElement {
    let p = cx.theme().palette;
    let click = dispatch.clone();
    let mut tab = dsh_ui_prelude::div()
        .id(ElementId::Name(
            format!("filter-{}", filter.as_str()).into(),
        ))
        .flex()
        .items_center()
        .justify_center()
        .h(px(28.))
        .px(px(10.))
        .rounded(px(radius::SM))
        .cursor_pointer()
        .tab_index(0)
        .focus_ring(cx)
        .text_size(px(14.))
        .line_height(px(22.))
        .text_color(if active {
            p.alias_label_primary
        } else {
            p.alias_label_tertiary
        })
        .child(label)
        .on_click(move |_: &ClickEvent, window, cx| {
            click(TaskManagerGesture::Status(filter), window, cx)
        });
    if active {
        tab = tab.bg(p.alias_interactive_bg_hover);
    } else {
        tab = tab.hover(move |style| style.bg(p.alias_interactive_bg_hover));
    }
    tab
}

/// Render the list pane's exact toolbar/filter/row hierarchy. Detail panels,
/// menus and modals are separate integration layers; row gestures and copy are
/// the complete contract they consume.
pub fn render_task_manager_list(
    records: &[ScheduleCatalogEntry],
    status_filter: StatusFilter,
    search: &str,
    catalog_ready: bool,
    selected_id: Option<&str>,
    clearing: bool,
    now_ms: i64,
    locale: &str,
    system_zone: &str,
    dispatch: &TaskManagerDispatch,
    t: &dyn Translate,
    cx: &App,
) -> Div {
    render_task_manager_list_with_search(
        records,
        status_filter,
        search,
        catalog_ready,
        selected_id,
        clearing,
        now_ms,
        locale,
        system_zone,
        &|zone| zone.to_owned(),
        None,
        page_inline_inset(f32::INFINITY),
        dispatch,
        t,
        cx,
    )
}

/// Oracle `.pageContent` side inset for a window width.
pub fn page_inline_inset(viewport: f32) -> f32 {
    if viewport < 768. {
        20.
    } else {
        (viewport * 0.04).clamp(24., 48.)
    }
}

/// [`render_task_manager_list`] with an integration-owned text control in the
/// search field and whether it has the focus, where `None` draws the static
/// placeholder or query text, and
/// the side inset from [`page_inline_inset`]. `zone_label` names the zone of a
/// rule that is not in `system_zone`.
#[allow(clippy::too_many_arguments)]
pub fn render_task_manager_list_with_search(
    records: &[ScheduleCatalogEntry],
    status_filter: StatusFilter,
    search: &str,
    catalog_ready: bool,
    selected_id: Option<&str>,
    clearing: bool,
    now_ms: i64,
    locale: &str,
    system_zone: &str,
    zone_label: &dyn Fn(&str) -> String,
    search_input: Option<(dsh_ui_prelude::gpui::AnyElement, bool)>,
    inset: f32,
    dispatch: &TaskManagerDispatch,
    t: &dyn Translate,
    cx: &App,
) -> Div {
    let p = cx.theme().palette;
    #[cfg(feature = "test-support")]
    let probe = cx.try_global::<TaskRowProbe>().copied();
    // Blank queries need only display order, not searchable copies of the catalog.
    let (ordered, matches) = if search.trim().is_empty() {
        (ordered_task_rows(records, status_filter), Vec::new())
    } else {
        let index = TaskSearchIndex::build(records, status_filter);
        let matches = index.search(search);
        #[cfg(feature = "test-support")]
        if let Some(probe) = probe {
            (probe.searched)(index.inner.items().len(), matches.len());
        }
        (Vec::new(), matches)
    };
    let row_count = ordered.len() + matches.len();
    let ended = ended_count(records);
    let show_recommendations =
        show_recommendations(catalog_ready, row_count, search, status_filter);

    let mut content = dsh_ui_prelude::div()
        .flex()
        .flex_col()
        .w_full()
        .max_w(px(960. + 2. * inset))
        .mx_auto()
        .px(px(inset))
        .pb(px(48.))
        .child(
            dsh_ui_prelude::div()
                .flex()
                .flex_wrap()
                // The title starts at the height of the Plugins page's title.
                .items_start()
                .justify_between()
                .gap(px(16.))
                .pt(px(28.))
                .mb(px(24.))
                .child(
                    dsh_ui_prelude::div()
                        .text_size(px(20.))
                        .line_height(px(28.))
                        .font_weight(dsh_ui_prelude::gpui::FontWeight::MEDIUM)
                        .child(t.t0("title")),
                )
                .child(
                    dsh_ui_prelude::div()
                        .flex()
                        .child(
                            dsh_ui_prelude::div()
                                .id("task-create")
                                .flex()
                                .items_center()
                                .gap(px(heading_style::CREATE_GAP))
                                .h(px(32.))
                                .px(px(12.))
                                .rounded_tl(px(radius::MD))
                                .rounded_bl(px(radius::MD))
                                .bg(p.alias_button_primary_fill)
                                .text_color(p.alias_label_primary_foreground)
                                .text_size(px(13.))
                                .line_height(px(20.))
                                .hover(move |style| style.bg(p.alias_button_primary_hover))
                                .cursor_pointer()
                                .child(
                                    dsh_ui_prelude::div()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .size(px(heading_style::CREATE_ICON_SEAT))
                                        .child(
                                            icon("plus-outline")
                                                .size(heading_style::CREATE_ICON)
                                                .color(p.alias_label_primary_foreground),
                                        ),
                                )
                                .child(t.t0("new.action"))
                                .on_click({
                                    let click = dispatch.clone();
                                    move |_: &ClickEvent, window, cx| {
                                        click(TaskManagerGesture::ChatCreate, window, cx)
                                    }
                                }),
                        )
                        .child(
                            dsh_ui_prelude::div()
                                .id("task-create-menu")
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(32.))
                                .rounded_tr(px(radius::MD))
                                .rounded_br(px(radius::MD))
                                .bg(p.alias_button_primary_fill)
                                .text_color(p.alias_label_primary_foreground)
                                .border_l(dsh_ui_prelude::components::hairline())
                                .border_color(
                                    dsh_ui_prelude::gpui::Hsla::from(
                                        p.alias_label_primary_foreground,
                                    )
                                    .opacity(0.3),
                                )
                                .hover(move |style| style.bg(p.alias_button_primary_hover))
                                .cursor_pointer()
                                .child(
                                    icon("chevron-down-outline")
                                        .size(12.)
                                        .color(p.alias_label_primary_foreground),
                                )
                                .on_click({
                                    let click = dispatch.clone();
                                    move |_: &ClickEvent, window, cx| {
                                        click(TaskManagerGesture::CreateMenu, window, cx)
                                    }
                                }),
                        ),
                ),
        );

    content = content.child(
        dsh_ui_prelude::div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(12.))
            .gap_y(px(8.))
            .mb(px(14.))
            .children(StatusFilter::ALL.into_iter().map(|filter| {
                let key = if filter == StatusFilter::All {
                    "statusFilter.all".to_owned()
                } else {
                    format!("status.{}", filter.as_str())
                };
                filter_tab(filter, filter == status_filter, t.t0(&key), dispatch, cx)
                    .into_any_element()
            })),
    );

    let mut tools = dsh_ui_prelude::div()
        .flex()
        .items_center()
        .gap(px(8.))
        .mb(px(16.))
        .child(
            dsh_ui_prelude::div()
                .flex()
                .items_center()
                .flex_1()
                .h(px(36.))
                .px(px(10.))
                .gap(px(6.))
                .rounded(px(radius::MD))
                .border(dsh_ui_prelude::components::hairline())
                .map(|field| {
                    if search_input.as_ref().is_some_and(|(_, focused)| *focused) {
                        field.border_color(p.alias_state_business_primary)
                    } else {
                        field
                            .border_color(p.alias_border_l3)
                            .hover(move |style| style.border_color(p.alias_border_l2))
                    }
                })
                .child(
                    dsh_ui_prelude::div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(16.))
                        .child(
                            icon("search-outline")
                                .size(14.)
                                .color(p.alias_label_tertiary),
                        ),
                )
                .child(match search_input {
                    Some((input, _)) => dsh_ui_prelude::div()
                        .flex_1()
                        .pl(px(2.))
                        .min_w_0()
                        .text_size(px(14.))
                        .line_height(px(22.))
                        .text_color(p.alias_label_primary)
                        .child(input),
                    None => dsh_ui_prelude::div()
                        .flex_1()
                        .text_size(px(14.))
                        .line_height(px(22.))
                        .text_color(if search.is_empty() {
                            p.alias_label_tertiary
                        } else {
                            p.alias_label_primary
                        })
                        .child(if search.is_empty() {
                            t.t0("search.placeholder")
                        } else {
                            search.to_owned()
                        }),
                })
                .when(!search.is_empty(), |field| {
                    let click = dispatch.clone();
                    field.child(
                        dsh_ui_prelude::div()
                            .id("task-search-clear")
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(28.))
                            .rounded(px(4.))
                            .mr(px(-6.))
                            .cursor_pointer()
                            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                            .child(icon("close-outline").size(14.))
                            .on_click(move |_: &ClickEvent, window, cx| {
                                click(TaskManagerGesture::ClearSearch, window, cx)
                            }),
                    )
                }),
        );
    if status_filter != StatusFilter::Active && ended > 0 {
        let click = dispatch.clone();
        let mut more = dsh_ui_prelude::div()
            .id("task-clear-more")
            .flex()
            .items_center()
            .justify_center()
            .size(px(36.))
            .rounded(px(radius::MD))
            .border(dsh_ui_prelude::components::hairline())
            .border_color(p.alias_border_l3)
            .child(icon("ellipsis-outline").size(16.));
        if clearing || !catalog_ready {
            more = more.opacity(0.4);
        } else {
            more = more
                .cursor_pointer()
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .on_click(move |_: &ClickEvent, window, cx| {
                    click(TaskManagerGesture::ClearMenu, window, cx)
                });
        }
        tools = tools.child(more);
    }
    content = content.child(tools);

    let mut list = dsh_ui_prelude::div()
        .flex()
        .flex_col()
        .flex_1()
        .flex_shrink_0();
    if catalog_ready && row_count == 0 {
        list = list.child(
            dsh_ui_prelude::div()
                .flex()
                .flex_col()
                .items_center()
                .when(!show_recommendations, |el| {
                    el.flex_1().justify_center().min_h(px(280.))
                })
                .px(px(20.))
                .py(px(48.))
                .text_center()
                .text_size(px(14.))
                .line_height(px(22.4))
                .text_color(p.alias_label_tertiary)
                .child(
                    dsh_ui_prelude::div()
                        .mb(px(12.))
                        .child(render_schedule_empty_illustration(cx)),
                )
                .child(
                    dsh_ui_prelude::div()
                        .mb(px(8.))
                        .child(t.t0(empty_title(search, status_filter))),
                )
                .child({
                    let click = dispatch.clone();
                    dsh_ui_prelude::div()
                        .id("task-empty-create")
                        .h(px(empty_style::ACTION_HEIGHT))
                        .px(px(empty_style::ACTION_PADDING_X))
                        .mt(px(empty_style::ACTION_MARGIN_TOP))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(empty_style::ACTION_RADIUS))
                        .border(dsh_ui_prelude::components::hairline())
                        .border_color(p.alias_border_l3)
                        .cursor_pointer()
                        .text_color(p.alias_label_primary)
                        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                        .child(t.t0("empty.action"))
                        .on_click(move |_: &ClickEvent, window, cx| {
                            click(TaskManagerGesture::ManualCreate, window, cx)
                        })
                }),
        );
    }
    if show_recommendations {
        let use_recommendation: TextCallback = Rc::new({
            let click = dispatch.clone();
            move |prompt, window, cx| {
                click(TaskManagerGesture::UseRecommendation(prompt), window, cx)
            }
        });
        list = list.child(render_schedule_recommendations(use_recommendation, t, cx));
    }
    let render_row = |record: &ScheduleCatalogEntry| {
        let next_run_at = TaskView { entry: record }.next_run_at();
        let (absolute, relative) = next_run_parts(&next_run_at, locale, now_ms, t);
        let selected = selected_id == Some(record.id());
        let click = dispatch.clone();
        let id = record.id().to_owned();
        let group = SharedString::from(format!("task-row-{id}"));
        let dim = record.status != CatalogStatus::Active && !selected;
        let mut row = dsh_ui_prelude::div()
            .id(ElementId::Name(group.clone()))
            .group(group.clone())
            .flex()
            .w_full()
            .items_start()
            .gap(px(12.))
            .p(px(8.))
            .rounded(px(radius::LG))
            .cursor_pointer()
            .hover(move |style| style.bg(p.alias_interactive_bg_hover))
            .on_click(move |_: &ClickEvent, window, cx| {
                click(TaskManagerGesture::OpenTask(id.clone()), window, cx)
            });
        if selected {
            row = row.bg(p.alias_interactive_bg_hover);
        }
        let frequency_zone = FrequencyZone {
            system: system_zone,
            label: zone_label,
        };
        let mut metadata = Vec::new();
        if record.status != CatalogStatus::Active {
            metadata.push(t.t0(match record.status {
                CatalogStatus::Active => "status.active",
                CatalogStatus::Paused => "status.paused",
                CatalogStatus::Ended => "status.ended",
            }));
        }
        metadata.push(format_schedule_frequency(
            &record.record,
            t,
            Some(&frequency_zone),
        ));
        if record.status == CatalogStatus::Active {
            metadata.push(format!(
                "{}{} {}",
                t.t0("list.nextPrefix"),
                absolute,
                relative
            ));
        }
        let summary = row_line(
            &group,
            dim,
            metadata.join(" · "),
            (p.alias_label_tertiary, p.alias_label_caption),
        )
        .mt(px(2.))
        .text_size(px(13.))
        .line_height(px(21.));
        row = row
            .child(
                dsh_ui_prelude::div()
                    .flex_none()
                    .w(px(16.))
                    .h(px(20.))
                    .mt(px(2.))
                    .text_color(p.alias_label_tertiary)
                    .child(icon("clock-outline").size(16.)),
            )
            .child(
                dsh_ui_prelude::div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        row_line(
                            &group,
                            dim,
                            task_name(record),
                            (p.alias_label_primary, p.alias_label_tertiary),
                        )
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(14.))
                        .line_height(px(23.))
                        .font_weight(dsh_ui_prelude::gpui::FontWeight::MEDIUM),
                    )
                    .child(summary),
            );
        row
    };
    let mut rows_el = dsh_ui_prelude::div().flex().flex_col().gap(px(2.));
    let rows = ordered.into_iter().chain(&matches);
    #[cfg(feature = "test-support")]
    let mut rows = rows;
    #[cfg(feature = "test-support")]
    if let Some(probe) = probe {
        for record in rows.by_ref() {
            let id = record.id().to_owned();
            (probe.built)();
            let row = render_row(record).child(
                dsh_ui_prelude::gpui::canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        (probe.painted)(&id, bounds.intersects(&window.content_mask().bounds));
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            );
            rows_el = rows_el.child(row);
        }
    }
    for record in rows {
        rows_el = rows_el.child(render_row(record));
    }
    list = list.child(rows_el);
    content.child(list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u148a::model::{
        AtScheduleRecord, ScheduleRecord, ScheduleSessionCreateSpec, ScheduleTarget,
    };

    fn entry(
        id: &str,
        title: &str,
        prompt: &str,
        at: &str,
        status: CatalogStatus,
    ) -> ScheduleCatalogEntry {
        ScheduleCatalogEntry {
            record: ScheduleRecord::At(AtScheduleRecord {
                id: id.into(),
                title: title.into(),
                prompt: prompt.into(),
                scheduled_at: at.into(),
            }),
            target: ScheduleTarget::New {
                create: ScheduleSessionCreateSpec::default(),
            },
            involved_session_ids: vec![],
            status,
            created_at: None,
            updated_at: None,
            execution_active: None,
            delivery_floor_ends_at: None,
            last_delivery: None,
            ended_reason: None,
        }
    }

    #[test]
    fn blank_rows_match_search_order_with_status_floor_ties_and_missing_dates() {
        use CatalogStatus::{Active, Ended, Paused};

        let row = |id, at, status| entry(id, id, "", at, status);
        let early = "2099-01-02T00:00:00.000Z";
        let mut late = row("late", "2099-01-01T00:00:00.000Z", Active);
        late.delivery_floor_ends_at = Some("2099-01-03T00:00:00.000Z".into());
        let records = [
            late,
            row("tie-z", "2099-01-02T01:00:00.000+01:00", Active),
            row("paused", "2099-01-01T00:00:00.000Z", Paused),
            row("bad-date", "broken", Active),
            row("tie-a", early, Active),
            row("no-date", "", Active),
            row("ended", "", Ended),
        ];
        let cases: &[(StatusFilter, &[&str])] = &[
            (
                StatusFilter::Active,
                &["bad-date", "no-date", "tie-z", "tie-a", "late"],
            ),
            (StatusFilter::Paused, &["paused"]),
            (StatusFilter::Ended, &["ended"]),
            (
                StatusFilter::All,
                &[
                    "bad-date", "no-date", "ended", "paused", "tie-z", "tie-a", "late",
                ],
            ),
        ];
        for &(filter, expected) in cases {
            let borrowed = ordered_task_rows(&records, filter);
            let index = TaskSearchIndex::build(&records, filter);
            assert_eq!(
                borrowed.iter().map(|entry| entry.id()).collect::<Vec<_>>(),
                expected
            );
            for query in ["", " \t\n\u{2003}"] {
                assert!(borrowed.iter().copied().eq(index.search(query).iter()));
            }
        }
    }

    #[test]
    fn nonblank_search_ranks_titles_and_conjoins_title_prompt_and_session_terms() {
        let prompt_match = entry(
            "prompt-match",
            "Refactor build",
            "compact monthly revenue",
            "2099-01-01T00:00:00.000Z",
            CatalogStatus::Active,
        );
        let mut title_match = entry(
            "title-match",
            "Cómpact report",
            "monthly revenue",
            "2099-01-02T00:00:00.000Z",
            CatalogStatus::Active,
        );
        title_match.target = ScheduleTarget::Session {
            session_id: "finance-review".into(),
        };
        let records = [prompt_match, title_match];
        let index = TaskSearchIndex::build(&records, StatusFilter::Active);
        let ranked = index.search("  COMPACT revenue  ");
        assert_eq!(
            ranked.iter().map(|entry| entry.id()).collect::<Vec<_>>(),
            ["title-match", "prompt-match"]
        );
        let conjunction = index.search("cpt revenue finance-review");
        assert_eq!(conjunction.len(), 1);
        assert_eq!(conjunction[0].id(), "title-match");
        assert!(index.search("compact missing-term").is_empty());
    }

    #[test]
    fn empty_copy_and_recommendations_match_filter_matrix() {
        assert_eq!(empty_title("abc", StatusFilter::All), "list.noMatches");
        assert_eq!(empty_title(" ", StatusFilter::Paused), "list.emptyPaused");
        assert_eq!(empty_title("", StatusFilter::Ended), "list.emptyInactive");
        assert!(show_recommendations(true, 0, " ", StatusFilter::Active));
        assert!(!show_recommendations(true, 0, "", StatusFilter::Ended));
    }

    #[test]
    fn clear_confirm_ignores_second_press_and_finishes_closed() {
        let mut state = ClearEndedState::default();
        state.reduce(ClearEndedEvent::Open);
        assert_eq!(
            state.reduce(ClearEndedEvent::Confirm),
            vec![ClearEndedEffect::Run]
        );
        assert!(state.reduce(ClearEndedEvent::Confirm).is_empty());
        state.reduce(ClearEndedEvent::Finished);
        assert!(!state.open);
        assert!(!state.clearing);
        assert!(state.settled);
    }
}
