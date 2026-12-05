//! Composer model control: the trigger, its two-level menu (model, reasoning
//! effort, Agent teamwork) and the dialog that confirms leaving a Team.
//!
//! The menu keeps one keyboard row. [`View::acts`] lists the rows of a pane in
//! display order, and both the keys and the painted rows take their action from it.

use std::rc::Rc;

use dsh_client_ui_core::workspace::text_search::{SearchKeys, TextSearchIndex};
use dsh_client_ui_primitives::units::{
    u129a::{ButtonKind, ButtonSize, button},
    u131a::render::{ModalProps, ModalTone, modal},
    u146c::text_input::{TextInput, TextInputEvent, text_input_mouse_handlers},
};
use dsh_ui_prelude::{
    ActiveTheme, Catalog, Elevation, Localize,
    components::{switch_visual, truncated},
    icon,
    metrics::radius,
    scrollbar::Scrollbar,
};
use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, FocusHandle, FontWeight, Keystroke, ScrollHandle,
    SharedString, Stateful, Subscription, WeakEntity, Window, div, point, prelude::*, px,
};
use serde::Deserialize;
use serde_json::json;

use super::{
    Hero,
    chat::{ModelRef, ProjectionValues},
    menu, motion, press, transport,
};

/// Press-guard id of the model menu.
const MODEL_MENU: &str = "model-menu";
const TEAM: &str = "agent-team";
/// The list gains a search field above this many models.
const SEARCH_AFTER: usize = 4;
const ROW: f32 = 34.0;
const HEADING: f32 = 22.0;
const GROUP_GAP: f32 = 3.0;
/// Search field with its margins.
const SEARCH_ROW: f32 = 29.0;
/// Card height without its 4px padding.
const MAX_BODY: f32 = 352.0;

#[derive(Deserialize)]
pub(super) struct ModelCatalog {
    pub(super) default: ModelRef,
    groups: Vec<ModelProvider>,
    #[serde(default)]
    failures: Vec<ProviderFailure>,
}

#[derive(Clone, Deserialize)]
struct ModelProvider {
    id: String,
    name: String,
    models: Vec<ModelOption>,
}

#[derive(Deserialize)]
struct ProviderFailure {
    id: String,
    name: String,
    message: String,
}

#[derive(Clone, Deserialize)]
struct ModelOption {
    id: String,
    name: String,
    #[serde(default)]
    description: Option<String>,
    reasoning: Option<ModelReasoning>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModelReasoning {
    default_effort: Option<String>,
    efforts: Vec<ModelEffort>,
}

#[derive(Clone, Deserialize)]
struct ModelEffort {
    id: String,
    name: String,
}

impl ModelCatalog {
    /// Put the account and official providers first.
    pub(super) fn ordered(mut self) -> Self {
        self.groups.sort_by_key(|group| match group.id.as_str() {
            "deepseek-account" => 0,
            "deepseek-official" => 1,
            _ => 2,
        });
        self
    }
}

fn copy(key: &str, cx: &App) -> SharedString {
    use dsh_client_ui_model_selection::units::u142b::{model_locale_copy, model_locale_dictionary};
    let locale = cx.global::<Catalog>().locale().code();
    model_locale_dictionary(locale)
        .and_then(|dictionary| model_locale_copy(dictionary, key))
        .or_else(|| {
            model_locale_dictionary("en").and_then(|dictionary| model_locale_copy(dictionary, key))
        })
        .unwrap_or_default()
        .into()
}

fn provider_name(id: &str, name: &str, cx: &App) -> SharedString {
    if id == "deepseek-account" {
        copy("provider.account", cx)
    } else {
        name.to_owned().into()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Pane {
    Root,
    Models,
    Effort,
    Team,
}

/// What a row does.
#[derive(Clone, PartialEq, Debug)]
enum Act {
    Open(Pane),
    Pick(String, String),
    Level(Option<String>),
    Team(bool),
}

#[derive(Clone)]
struct Search {
    input: Entity<TextInput>,
    _events: Rc<Subscription>,
}

/// The dialog that confirms leaving a Team during a conversation.
#[derive(Clone)]
struct Disable {
    session: String,
    saving: bool,
    error: Option<String>,
}

/// State of the menu. Clones share the scroll position and the search field.
#[derive(Clone, Default)]
pub(super) struct ModelMenu {
    pane: Option<Pane>,
    /// The keyboard row; `None` before the keyboard entered the pane.
    active: Option<usize>,
    query: String,
    search: Option<Search>,
    /// Focus to give back when the menu closes.
    before: Option<FocusHandle>,
    scroll: ScrollHandle,
    bar: Scrollbar,
    /// Width of the models and effort cards, which fit their labels.
    width: f32,
    /// Why the last catalog load failed.
    error: Option<String>,
    /// Agent teamwork of the shown Session; `None` hides its row.
    team: Option<bool>,
    team_saving: bool,
    disable: Option<Disable>,
}

impl ModelMenu {
    pub(super) fn open(&self) -> bool {
        self.pane.is_some() || self.disable.is_some()
    }
}

/// The current model, resolved against the catalog.
struct View<'a> {
    model: &'a ModelRef,
    catalog: Option<&'a ModelCatalog>,
    option: Option<&'a ModelOption>,
    /// Models matching the query, by provider.
    groups: Vec<ModelProvider>,
    searchable: bool,
    team: Option<bool>,
}

impl<'a> View<'a> {
    fn new(
        values: &'a ProjectionValues,
        catalog: Option<&'a ModelCatalog>,
        menu: &ModelMenu,
    ) -> Option<Self> {
        let model = values
            .model()
            .or_else(|| catalog.map(|catalog| &catalog.default))?;
        let all = catalog.map_or(&[][..], |catalog| catalog.groups.as_slice());
        let option = all
            .iter()
            .find(|group| group.id == model.provider)
            .and_then(|group| group.models.iter().find(|option| option.id == model.model));
        let searchable = all.iter().map(|group| group.models.len()).sum::<usize>() > SEARCH_AFTER;
        let groups = if menu.pane == Some(Pane::Models) {
            filter(all, if searchable { &menu.query } else { "" })
        } else {
            Vec::new()
        };
        Some(Self {
            model,
            catalog,
            option,
            groups,
            searchable,
            team: menu.team,
        })
    }

    fn reasoning(&self) -> Option<&'a ModelReasoning> {
        self.option?.reasoning.as_ref()
    }

    fn effort(&self) -> Option<&'a str> {
        self.model.reasoning_effort.as_deref().or_else(|| {
            self.reasoning()
                .and_then(|info| info.default_effort.as_deref())
        })
    }

    fn effort_label(&self, cx: &App) -> Option<SharedString> {
        let reasoning = self.reasoning()?;
        Some(match self.effort() {
            None => copy("effort.providerDefault", cx),
            Some(id) => reasoning
                .efforts
                .iter()
                .find(|effort| effort.id == id)
                .map_or(id, |effort| effort.name.as_str())
                .to_owned()
                .into(),
        })
    }

    fn levels(&self, cx: &App) -> Vec<(Option<String>, SharedString)> {
        let Some(reasoning) = self.reasoning() else {
            return Vec::new();
        };
        reasoning
            .default_effort
            .is_none()
            .then(|| (None, copy("effort.providerDefault", cx)))
            .into_iter()
            .chain(
                reasoning
                    .efforts
                    .iter()
                    .map(|level| (Some(level.id.clone()), level.name.clone().into())),
            )
            .collect()
    }

    /// Row actions of `pane` in display order.
    fn acts(&self, pane: Pane) -> Vec<Act> {
        match pane {
            Pane::Root => [
                Some(Pane::Models),
                self.reasoning().map(|_| Pane::Effort),
                self.team.map(|_| Pane::Team),
            ]
            .into_iter()
            .flatten()
            .map(Act::Open)
            .collect(),
            Pane::Models => self
                .groups
                .iter()
                .flat_map(|group| {
                    group
                        .models
                        .iter()
                        .map(|model| Act::Pick(group.id.clone(), model.id.clone()))
                })
                .collect(),
            Pane::Effort => self.reasoning().map_or_else(Vec::new, |reasoning| {
                reasoning
                    .default_effort
                    .is_none()
                    .then_some(Act::Level(None))
                    .into_iter()
                    .chain(
                        reasoning
                            .efforts
                            .iter()
                            .map(|level| Act::Level(Some(level.id.clone()))),
                    )
                    .collect()
            }),
            Pane::Team => self
                .team
                .map(|enabled| Act::Team(!enabled))
                .into_iter()
                .collect(),
        }
    }

    /// Whether `act` names the value in use.
    fn in_use(&self, act: &Act) -> bool {
        match act {
            Act::Pick(provider, id) => *provider == self.model.provider && *id == self.model.model,
            Act::Level(id) => self.effort() == id.as_deref(),
            Act::Open(_) | Act::Team(_) => false,
        }
    }

    /// The highlighted row of the model list.
    fn highlighted(&self, acts: &[Act], active: Option<usize>) -> Option<usize> {
        let fallback = || acts.iter().position(|act| self.in_use(act)).unwrap_or(0);
        (!acts.is_empty()).then(|| active.unwrap_or_else(fallback).min(acts.len() - 1))
    }
}

fn filter(groups: &[ModelProvider], query: &str) -> Vec<ModelProvider> {
    groups
        .iter()
        .map(|group| ModelProvider {
            models: TextSearchIndex::new(group.models.clone(), |model| SearchKeys {
                fuzzy: vec![model.name.clone(), model.id.clone()],
                substring: model.description.clone().into_iter().collect(),
            })
            .search(query),
            ..group.clone()
        })
        .filter(|group| !group.models.is_empty())
        .collect()
}

/// Top of every group in the list, and the list's full height.
fn group_tops(sizes: &[usize]) -> (Vec<f32>, f32) {
    let mut top = 0.0;
    let mut tops = Vec::with_capacity(sizes.len());
    for (at, size) in sizes.iter().enumerate() {
        if at > 0 {
            top += GROUP_GAP;
        }
        tops.push(top);
        top += HEADING + ROW * *size as f32;
    }
    (tops, top)
}

/// Top of the row at `index`.
fn row_top(sizes: &[usize], mut index: usize) -> f32 {
    let (tops, _) = group_tops(sizes);
    for (size, top) in sizes.iter().zip(tops) {
        if index < *size {
            return top + HEADING + ROW * index as f32;
        }
        index -= size;
    }
    0.0
}

/// The scroll offset that shows the row at `top` with the least movement.
fn revealed(offset: f32, top: f32, viewport: f32) -> f32 {
    if top < offset {
        top
    } else if top + ROW > offset + viewport {
        top + ROW - viewport
    } else {
        offset
    }
}

/// Composer `Model` slot. A chip wider than `space` shows its glyph instead of
/// the model's name.
pub(super) fn chip(
    values: &ProjectionValues,
    catalog: Option<&ModelCatalog>,
    menu: &ModelMenu,
    space: f32,
    hero: WeakEntity<Hero>,
    cx: &App,
) -> Option<AnyElement> {
    let p = cx.theme().palette;
    let open = menu.pane.is_some();
    let view = View::new(values, catalog, menu)?;
    let name: SharedString = match view.option {
        Some(option) => option.name.clone().into(),
        None if catalog.is_none() => copy("trigger.loading", cx),
        None => copy("trigger.fallback", cx),
    };
    let effort = view.effort_label(cx);
    let width = |text: &str| super::md::line_width(text, 13.0, gpui::FontWeight::NORMAL, cx);
    // The side padding, the chevron and a gap before each item but the first.
    let wanted = 12.0
        + (width(&name) + 4.0)
        + effort.as_ref().map_or(0.0, |effort| width(effort) + 4.0)
        + 14.0;
    let compact = wanted.min(360.0) > space;
    let toggle = hero.clone();
    let mut chip = div()
        .id("composer-model")
        .relative()
        .flex()
        .items_center()
        .gap(px(4.0))
        .h(px(28.0))
        .max_w(px(360.0))
        .pl(px(8.0))
        .pr(px(4.0))
        .rounded(px(radius::SM))
        .cursor_pointer()
        .text_size(px(13.0))
        .line_height(px(20.0))
        .text_color(p.alias_label_secondary)
        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
        .when(open, |chip| chip.bg(p.alias_interactive_bg_hover))
        .on_click(move |event, window, cx| {
            if press::closed_by(MODEL_MENU, event) {
                return;
            }
            let _ = toggle.update(cx, |hero, cx| {
                if open {
                    hero.close_model_menu(window, cx);
                } else {
                    hero.open_model_menu(window, cx);
                }
            });
        })
        .map(|chip| {
            if compact {
                chip.child(icon("data-outline").size(16.0))
            } else {
                chip.child(truncated(name.clone()))
            }
        })
        .when_some(effort.filter(|_| !compact), |chip, label| {
            let mut effort = truncated(label).text_color(p.alias_label_caption);
            // The effort gives way before the model name does.
            effort.style().flex_shrink = Some(1000.0);
            chip.child(effort)
        })
        .child(motion::turning_chevron(
            "composer-model",
            open,
            120,
            14.0,
            p.alias_label_caption,
        ));
    if let Some(pane) = menu.pane {
        chip = chip.child(
            div().absolute().top(px(0.0)).right(px(0.0)).child(
                gpui::deferred(
                    gpui::anchored()
                        .anchor(gpui::Corner::BottomRight)
                        .snap_to_window_with_margin(px(12.0))
                        .child(div().pb(px(8.0)).child(motion::menu_enter(
                            "model-menu-motion",
                            div().child(card(pane, &view, name, menu, hero, cx)),
                        ))),
                )
                .with_priority(2),
            ),
        );
    }
    Some(chip.into_any_element())
}

fn card(
    pane: Pane,
    view: &View,
    name: SharedString,
    state: &ModelMenu,
    hero: WeakEntity<Hero>,
    cx: &App,
) -> impl IntoElement {
    let outside = hero.clone();
    let acts = view.acts(pane);
    let body = match pane {
        Pane::Root => root_pane(view, name, &acts, state, &hero, cx),
        Pane::Models => models_pane(view, &acts, state, &hero, cx),
        Pane::Effort => effort_pane(view, &acts, state, &hero, cx),
        Pane::Team => team_pane(view, &acts, state, &hero, cx),
    };
    menu::card(cx)
        .id("composer-model-menu")
        .map(|card| match pane {
            Pane::Root | Pane::Team => card.w(px(240.0)),
            Pane::Models | Pane::Effort => card.w(px(state.width)),
        })
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down_out(move |event, window, cx| {
            press::dismissed(MODEL_MENU, event.position);
            let _ = outside.update(cx, |hero, cx| hero.close_model_menu(window, cx));
        })
        .children(body)
}

fn run(
    act: &Act,
    hero: &WeakEntity<Hero>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let (act, hero) = (act.clone(), hero.clone());
    move |_, window, cx| {
        cx.stop_propagation();
        let _ = hero.update(cx, |hero, cx| hero.run_model_act(&act, window, cx));
    }
}

/// A root row: label, value and the chevron into its pane.
fn root_pane(
    view: &View,
    name: SharedString,
    acts: &[Act],
    state: &ModelMenu,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> Vec<AnyElement> {
    let p = cx.theme().palette;
    acts.iter()
        .enumerate()
        .map(|(at, act)| {
            let (label, value): (SharedString, SharedString) = match act {
                Act::Open(Pane::Models) => (copy("menu.model", cx), name.clone()),
                Act::Open(Pane::Effort) => (
                    copy("menu.effort", cx),
                    view.effort_label(cx).unwrap_or_default(),
                ),
                _ => (
                    cx.t(TEAM, "command.title"),
                    cx.t(
                        TEAM,
                        if view.team == Some(true) {
                            "mode.on"
                        } else {
                            "mode.off"
                        },
                    ),
                ),
            };
            div()
                .id(("model-root", at))
                .flex()
                .items_center()
                .gap(px(6.0))
                .h(px(ROW))
                .px(px(8.0))
                .rounded(px(radius::MD))
                .cursor_pointer()
                .text_size(px(13.0))
                .line_height(px(20.0))
                .when(state.active == Some(at), |row| {
                    row.bg(p.alias_interactive_bg_hover)
                })
                .on_mouse_move(follow_pointer(at, state.active == Some(at), hero))
                .on_click(run(act, hero))
                .child(div().flex_none().whitespace_nowrap().child(label))
                .child(
                    truncated(value)
                        .flex_1()
                        .text_right()
                        .text_color(p.alias_label_tertiary),
                )
                .child(
                    icon("chevron-right-outline")
                        .size(12.0)
                        .color(p.alias_label_tertiary),
                )
                .into_any_element()
        })
        .collect()
}

/// A selectable value with its trailing check.
fn option_row(
    id: (&'static str, usize),
    label: SharedString,
    selected: bool,
    cx: &App,
) -> Stateful<gpui::Div> {
    let p = cx.theme().palette;
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .h(px(ROW))
        .px(px(7.0))
        .rounded(px(radius::MD))
        .cursor_pointer()
        .text_size(px(13.0))
        .line_height(px(18.0))
        .child(truncated(label).flex_1())
        .child(div().flex_none().size(px(14.0)).when(selected, |seat| {
            seat.child(
                icon("check-outline")
                    .size(14.0)
                    .color(p.alias_label_primary),
            )
        }))
}

/// Move the menu's one highlight to row `at` when the pointer enters it, so
/// hover and keyboard share a single highlighted row.
fn follow_pointer(
    at: usize,
    active: bool,
    hero: &WeakEntity<Hero>,
) -> impl Fn(&gpui::MouseMoveEvent, &mut Window, &mut App) + 'static {
    let hero = hero.clone();
    move |_, window, cx| {
        if !active {
            let _ = hero.update(cx, |hero, cx| {
                hero.model_menu.active = Some(at);
                hero.refresh_model_menu(window, cx);
            });
        }
    }
}

fn note(text: SharedString, cx: &App) -> AnyElement {
    div()
        .p(px(8.0))
        .text_size(px(12.0))
        .line_height(px(18.0))
        .text_color(cx.theme().palette.alias_label_tertiary)
        .child(text)
        .into_any_element()
}

/// A failed catalog load, or a provider missing from it, with Retry.
fn warning(at: usize, text: String, failed: bool, hero: &WeakEntity<Hero>, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let (fill, color) = if failed {
        (
            p.alias_interactive_bg_hover_danger,
            p.alias_state_error_primary,
        )
    } else {
        (p.alias_bg_module_platform, p.alias_state_warn_label)
    };
    let hero = hero.clone();
    div()
        .flex()
        .items_start()
        .justify_between()
        .gap(px(6.0))
        .mb(px(3.0))
        .px(px(7.0))
        .py(px(6.0))
        .rounded(px(radius::MD))
        .bg(fill)
        .text_color(color)
        .text_size(px(11.0))
        .line_height(px(16.0))
        .child(div().flex_1().min_w_0().child(text))
        .child(
            div()
                .id(("model-retry", at))
                .flex_none()
                .cursor_pointer()
                .font_weight(FontWeight::SEMIBOLD)
                .on_click(move |_, window, cx| {
                    let _ = hero.update(cx, |hero, cx| hero.load_model_names(window, cx));
                })
                .child(cx.t("sidebarTerminal", "retry")),
        )
        .into_any_element()
}

/// The scrolling part of a pane; `height` is that of its rows.
fn scroller(
    state: &ModelMenu,
    max: f32,
    height: f32,
    rows: Vec<AnyElement>,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let scrolled = state.scroll.clone();
    div()
        .relative()
        .child(
            div()
                .id("model-menu-list")
                .flex()
                .flex_col()
                .max_h(px(max))
                // The scrollbar takes its own column.
                .when(height > max, |list| list.pr(px(5.0)))
                .overflow_hidden()
                .track_scroll(&state.scroll)
                .on_scroll_wheel(move |event, window, cx| {
                    super::wheel::scroll(MODEL_MENU, &scrolled, event, window, cx);
                })
                .children(rows),
        )
        .child(
            state
                .bar
                .always(
                    &state.scroll,
                    theme.scrollbar_thumb(Elevation::L2, false),
                    theme.scrollbar_thumb(Elevation::L2, true),
                )
                .right_0(),
        )
        .into_any_element()
}

fn models_pane(
    view: &View,
    acts: &[Act],
    state: &ModelMenu,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> Vec<AnyElement> {
    let p = cx.theme().palette;
    let mut body = Vec::new();
    if let Some(search) = state.search.as_ref().filter(|_| view.searchable) {
        body.push(search_row(search, &state.query, hero, cx));
    }
    if let Some(error) = &state.error {
        let text = copy("error.action", cx).replace("{message}", error);
        body.push(warning(0, text, true, hero, cx));
    }
    let Some(catalog) = view.catalog else {
        if state.error.is_none() {
            body.push(note(copy("status.loading", cx), cx));
        }
        return body;
    };
    for (at, failure) in catalog.failures.iter().enumerate() {
        let text = copy("warning.groupLoad", cx)
            .replace("{name}", &provider_name(&failure.id, &failure.name, cx))
            .replace("{message}", &failure.message);
        body.push(warning(at + 1, text, false, hero, cx));
    }
    if view.groups.is_empty() {
        body.push(note(
            copy(
                if catalog.groups.is_empty() {
                    "empty.models"
                } else {
                    "search.empty"
                },
                cx,
            ),
            cx,
        ));
        return body;
    }
    let highlighted = view.highlighted(acts, state.active);
    let sizes: Vec<_> = view.groups.iter().map(|group| group.models.len()).collect();
    let (tops, height) = group_tops(&sizes);
    let offset = -f32::from(state.scroll.offset().y);
    let mut index = 0;
    let mut groups = Vec::with_capacity(sizes.len());
    for (at, group) in view.groups.iter().enumerate() {
        let top = tops[at];
        let end = top + HEADING + ROW * sizes[at] as f32;
        let stuck = top < offset && end > offset;
        let heading = div()
            .h(px(HEADING))
            .px(px(7.0))
            .pt(px(4.0))
            .text_size(px(11.0))
            .line_height(px(16.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.alias_label_tertiary)
            .when(stuck, |heading| heading.bg(heading_fill(cx)))
            .child(provider_name(&group.id, &group.name, cx));
        let mut rows = div().flex().flex_col();
        for model in &group.models {
            let act = &acts[index];
            let hero = hero.clone();
            let active = highlighted == Some(index);
            rows = rows.child(
                option_row(
                    ("model-option", index),
                    model.name.clone().into(),
                    view.in_use(act),
                    cx,
                )
                .when(active, |row| row.bg(p.alias_interactive_bg_hover))
                .on_mouse_move({
                    let (index, hero) = (index, hero.clone());
                    move |_, window, cx| {
                        if !active {
                            let _ = hero.update(cx, |hero, cx| {
                                hero.model_menu.active = Some(index);
                                hero.refresh_model_menu(window, cx);
                            });
                        }
                    }
                })
                .on_click(run(act, &hero)),
            );
            index += 1;
        }
        groups.push(
            div()
                .flex_none()
                .when(at > 0, |group| group.mt(px(GROUP_GAP)))
                .child(super::sticky::sticky(heading, rows))
                .into_any_element(),
        );
    }
    let taken = if view.searchable { SEARCH_ROW } else { 0.0 };
    body.push(scroller(state, MAX_BODY - taken, height, groups, cx));
    body
}

/// `--dsw-alias-menu-group-header-fill`.
fn heading_fill(cx: &App) -> gpui::Rgba {
    gpui::rgba(if cx.theme().appearance.is_dark() {
        0x3031_36f0
    } else {
        0xf8f9_faf0
    })
}

fn search_row(search: &Search, query: &str, hero: &WeakEntity<Hero>, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let hero = hero.clone();
    text_input_mouse_handlers(div(), search.input.clone())
        .relative()
        .flex_none()
        .flex()
        .items_center()
        .h(px(24.0))
        .mt(px(2.0))
        .mb(px(3.0))
        .pl(px(7.0))
        .pr(px(if query.is_empty() { 7.0 } else { 34.0 }))
        .cursor_text()
        .text_size(px(12.0))
        .line_height(px(14.0))
        .text_color(p.alias_label_primary)
        .child(div().flex_1().min_w_0().child(search.input.clone()))
        .when(!query.is_empty(), |row| {
            row.child(
                div()
                    .id("model-search-clear")
                    .absolute()
                    .top(px(0.0))
                    .right(px(4.0))
                    .size(px(24.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(move |_, window, cx| {
                        let _ = hero.update(cx, |hero, cx| {
                            if let Some(search) = hero.model_menu.search.clone() {
                                search.input.update(cx, |input, cx| {
                                    input.set_value("", cx);
                                    input.focus.focus(window);
                                });
                            }
                            hero.search_models(String::new(), window, cx);
                        });
                    })
                    .child(icon("close-fill").size(14.0).color(p.alias_label_secondary)),
            )
        })
        .into_any_element()
}

fn effort_pane(
    view: &View,
    acts: &[Act],
    state: &ModelMenu,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> Vec<AnyElement> {
    let p = cx.theme().palette;
    if acts.is_empty() {
        return vec![note(copy("empty.efforts", cx), cx)];
    }
    let rows = view
        .levels(cx)
        .into_iter()
        .zip(acts)
        .enumerate()
        .map(|(at, ((_, label), act))| {
            option_row(("model-effort", at), label, view.in_use(act), cx)
                .when(state.active == Some(at), |row| {
                    row.bg(p.alias_interactive_bg_hover)
                })
                .on_mouse_move(follow_pointer(at, state.active == Some(at), hero))
                .on_click(run(act, hero))
                .into_any_element()
        })
        .collect();
    vec![scroller(state, MAX_BODY, ROW * acts.len() as f32, rows, cx)]
}

fn team_pane(
    view: &View,
    acts: &[Act],
    state: &ModelMenu,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> Vec<AnyElement> {
    let p = cx.theme().palette;
    let Some(act) = acts.first() else {
        return Vec::new();
    };
    let idle = !state.team_saving;
    vec![
        div()
            .id("model-team")
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .min_h(px(ROW))
            .px(px(8.0))
            .rounded(px(radius::MD))
            .text_size(px(13.0))
            .line_height(px(20.0))
            // The switch takes presses anywhere on its row.
            .when(idle, |row| {
                row.cursor_pointer()
                    .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                    .on_click(run(act, hero))
            })
            .child(div().min_w_0().child(cx.t(TEAM, "mode.label")))
            .child(
                switch_visual(view.team == Some(true), cx)
                    .flex_none()
                    .when(!idle, |switch| switch.opacity(0.5)),
            )
            .into_any_element(),
        div()
            .w(px(232.0))
            .px(px(8.0))
            .py(px(4.0))
            .text_size(px(12.0))
            .line_height(px(18.0))
            .text_color(p.alias_label_secondary)
            .child(cx.t(TEAM, "mode.description"))
            .into_any_element(),
    ]
}

impl Hero {
    /// The menu state the composer paints.
    pub(super) fn model_menu_view(&self) -> ModelMenu {
        ModelMenu {
            team: self.team_mode(),
            ..self.model_menu.clone()
        }
    }

    /// Agent teamwork of the shown Session, which only root Sessions have. A
    /// Session not created yet shows the choice waiting for it.
    fn team_mode(&self) -> Option<bool> {
        match self.turn.session.as_deref() {
            None => Some(self.turn.pending_team.unwrap_or(false)),
            Some(session) if self.subagents.root_of(session).is_some() => None,
            Some(_) => self
                .turn
                .projections
                .borrow()
                .agent_team
                .as_ref()
                .map(|team| team.enabled),
        }
    }

    fn refresh_model_menu(&self, window: &Window, cx: &mut Context<Self>) {
        cx.defer_in(window, |hero, window, cx| hero.sync_composer(window, cx));
        cx.notify();
    }

    pub(super) fn open_model_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(session) = &self.turn.session
            && self.subagents.address_of(session).is_some()
        {
            return;
        }
        let known = {
            let (values, catalog) = (self.turn.projections.borrow(), self.model_catalog.borrow());
            View::new(&values, catalog.as_ref(), &self.model_menu)
                .is_some_and(|view| view.option.is_some())
        };
        self.model_menu.before = window.focused(cx);
        // Keys belong to the menu; text must not reach the composer under it.
        window.blur();
        self.enter_model_pane(if known { Pane::Root } else { Pane::Models }, window, cx);
        self.load_model_names(window, cx);
    }

    pub(super) fn close_model_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.model_menu.pane = None;
        self.model_menu.active = None;
        self.model_menu.search = None;
        self.model_menu.query.clear();
        if let Some(focus) = self.model_menu.before.take() {
            focus.focus(window);
        }
        self.sync_composer(window, cx);
        cx.notify();
    }

    fn enter_model_pane(&mut self, pane: Pane, window: &mut Window, cx: &mut Context<Self>) {
        let menu = &mut self.model_menu;
        menu.pane = Some(pane);
        menu.active = None;
        menu.query.clear();
        menu.search = None;
        menu.scroll = ScrollHandle::new();
        menu.bar = Scrollbar::default();
        let searchable = self.model_catalog.borrow().as_ref().is_some_and(|catalog| {
            catalog.groups.iter().map(|g| g.models.len()).sum::<usize>() > SEARCH_AFTER
        });
        if pane == Pane::Models && searchable {
            let placeholder = copy("search.placeholder", cx).to_string();
            let input = cx.new(|cx| {
                let mut input = TextInput::new("", 12.0, window, cx);
                input.configure(placeholder, false, cx);
                input.placeholder_color = Some(cx.theme().palette.alias_label_caption);
                input
            });
            let events = cx.subscribe_in(&input, window, |hero, input, event, window, cx| {
                if *event == TextInputEvent::Changed {
                    let query = input.read(cx).value().to_owned();
                    hero.search_models(query, window, cx);
                }
            });
            input.read(cx).focus.focus(window);
            self.model_menu.search = Some(Search {
                input,
                _events: Rc::new(events),
            });
        } else {
            window.blur();
        }
        // A pane opens on the value in use.
        if matches!(pane, Pane::Models | Pane::Effort) {
            let at = self.with_model_view(|view| {
                let acts = view.acts(pane);
                view.highlighted(&acts, None)
            });
            self.model_menu.active = at.flatten().filter(|_| pane == Pane::Effort);
            if pane == Pane::Models {
                self.reveal_model(at.flatten());
            }
        }
        self.fit_model_menu(window, cx);
        self.sync_composer(window, cx);
        cx.notify();
    }

    /// Fit the open pane's card to its labels.
    fn fit_model_menu(&mut self, window: &Window, cx: &App) {
        let Some(pane) = self.model_menu.pane else {
            return;
        };
        let family = cx.theme().typography.text_family.clone();
        let measure = |text: SharedString, size: f32, weight: FontWeight| {
            let run = gpui::TextRun {
                len: text.len(),
                font: gpui::Font {
                    weight,
                    ..gpui::font(family.clone())
                },
                color: gpui::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            f32::from(
                window
                    .text_system()
                    .shape_line(text, px(size), &[run], None)
                    .width,
            )
        };
        // Card padding, row padding, gap and check.
        let row = |text| measure(text, 13.0, FontWeight::NORMAL) + 8.0 + 14.0 + 6.0 + 14.0;
        let widest = self.with_model_view(|view| {
            let labels: Vec<f32> = if pane == Pane::Effort {
                view.levels(cx)
                    .into_iter()
                    .map(|(_, label)| row(label))
                    .collect()
            } else {
                view.groups
                    .iter()
                    .flat_map(|group| {
                        let heading = measure(
                            provider_name(&group.id, &group.name, cx),
                            11.0,
                            FontWeight::MEDIUM,
                        );
                        group
                            .models
                            .iter()
                            .map(|model| row(model.name.clone().into()))
                            .chain([heading + 22.0])
                    })
                    .collect()
            };
            labels.into_iter().fold(0.0, f32::max)
        });
        self.model_menu.width = widest.unwrap_or(0.0).ceil().clamp(240.0, 420.0);
    }

    pub(super) fn load_model_names(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.model_catalog_pending {
            return;
        }
        self.model_catalog_pending = true;
        cx.spawn_in(window, async move |this, cx| {
            let result = transport::unary::<ModelCatalog>("session/modelCatalog", json!({})).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.model_catalog_pending = false;
                match result {
                    Ok(catalog) => {
                        let first = this
                            .model_catalog
                            .replace(Some(catalog.ordered()))
                            .is_none();
                        this.model_menu.error = None;
                        // The pane opened without rows or a search field.
                        if first && this.model_menu.pane == Some(Pane::Models) {
                            this.enter_model_pane(Pane::Models, window, cx);
                        }
                    }
                    Err(error) => {
                        log::warn!("{error}");
                        this.model_menu.error = Some(error);
                    }
                }
                this.fit_model_menu(window, cx);
                this.sync_composer(window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn with_model_view<T>(&self, read: impl FnOnce(&View) -> T) -> Option<T> {
        let menu = self.model_menu_view();
        let (values, catalog) = (self.turn.projections.borrow(), self.model_catalog.borrow());
        View::new(&values, catalog.as_ref(), &menu).map(|view| read(&view))
    }

    fn search_models(&mut self, query: String, window: &Window, cx: &mut Context<Self>) {
        self.model_menu.query = query;
        self.model_menu.active = Some(0);
        self.fit_model_menu(window, cx);
        self.model_menu.scroll.set_offset(point(px(0.0), px(0.0)));
        self.refresh_model_menu(window, cx);
    }

    fn reveal_model(&self, index: Option<usize>) {
        let Some(index) = index else { return };
        let Some((top, height, viewport)) = self.with_model_view(|view| {
            let sizes: Vec<_> = view.groups.iter().map(|group| group.models.len()).collect();
            let taken = if view.searchable { SEARCH_ROW } else { 0.0 };
            let (_, height) = group_tops(&sizes);
            (row_top(&sizes, index), height, MAX_BODY - taken)
        }) else {
            return;
        };
        let offset = -f32::from(self.model_menu.scroll.offset().y);
        let next = revealed(offset, top, viewport.min(height));
        self.model_menu.scroll.set_offset(point(px(0.0), px(-next)));
    }

    /// Leave a pane for the root rows, landing on the row that opened it.
    fn leave_model_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let from = self.model_menu.pane;
        self.enter_model_pane(Pane::Root, window, cx);
        self.model_menu.active = self
            .with_model_view(|view| {
                view.acts(Pane::Root)
                    .iter()
                    .position(|act| matches!(act, Act::Open(pane) if Some(*pane) == from))
            })
            .flatten();
        self.sync_composer(window, cx);
    }

    /// Keys of the open menu and its dialog. Returns whether the key was used.
    pub(super) fn model_menu_key(
        &mut self,
        keystroke: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let modifiers = keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform {
            return false;
        }
        let key = keystroke.key.as_str();
        if let Some(dialog) = &self.model_menu.disable {
            // Cancel holds the focus while the dialog is open.
            if matches!(key, "escape" | "enter" | "space") && !dialog.saving {
                self.model_menu.disable = None;
                cx.notify();
            }
            return true;
        }
        let Some(pane) = self.model_menu.pane else {
            return false;
        };
        let searching = self.model_menu.search.is_some();
        let (acts, known, highlighted) = self
            .with_model_view(|view| {
                let acts = view.acts(pane);
                let at = if pane == Pane::Models {
                    view.highlighted(&acts, self.model_menu.active)
                } else {
                    self.model_menu.active
                };
                (acts, view.option.is_some(), at)
            })
            .unwrap_or_default();
        match key {
            "escape" | "tab" if key == "escape" || modifiers.shift => {
                if pane == Pane::Team && key == "tab" || pane == Pane::Root || !known {
                    self.close_model_menu(window, cx);
                } else {
                    self.leave_model_pane(window, cx);
                }
            }
            "tab" if pane == Pane::Team => self.close_model_menu(window, cx),
            "up" | "down" if !acts.is_empty() => {
                let count = acts.len();
                let next = match (highlighted, key) {
                    (None, "down") => 0,
                    (None, _) => count - 1,
                    (Some(at), "down") => (at + 1) % count,
                    (Some(at), _) => (at + count - 1) % count,
                };
                self.model_menu.active = Some(next);
                if pane == Pane::Models {
                    self.reveal_model(Some(next));
                }
                self.sync_composer(window, cx);
                cx.notify();
            }
            "enter" | "tab" | "space" if key != "space" || !searching => {
                let at = highlighted.or((pane == Pane::Team).then_some(0));
                match at.and_then(|at| acts.get(at)) {
                    Some(act) => self.run_model_act(act, window, cx),
                    // The trigger still has the keyboard.
                    None if key == "tab" => {
                        self.model_menu.active = (!acts.is_empty()).then_some(0);
                        self.sync_composer(window, cx);
                        cx.notify();
                    }
                    None if pane == Pane::Root => self.close_model_menu(window, cx),
                    None => {}
                }
            }
            // Everything else is text for the search field.
            _ => return !searching,
        }
        true
    }

    fn run_model_act(&mut self, act: &Act, window: &mut Window, cx: &mut Context<Self>) {
        let in_use = self
            .with_model_view(|view| view.in_use(act))
            .unwrap_or_default();
        match act {
            Act::Open(pane) => self.enter_model_pane(*pane, window, cx),
            Act::Pick(..) | Act::Level(_) if in_use => self.close_model_menu(window, cx),
            Act::Pick(provider, model) => {
                self.close_model_menu(window, cx);
                self.select_model(provider.clone(), model.clone(), None, window, cx);
            }
            Act::Level(effort) => {
                let current = self.with_model_view(|view| {
                    (view.model.provider.clone(), view.model.model.clone())
                });
                self.close_model_menu(window, cx);
                if let Some((provider, model)) = current {
                    self.select_model(provider, model, effort.clone(), window, cx);
                }
            }
            Act::Team(enabled) => self.choose_team(*enabled, window, cx),
        }
    }

    /// Change Agent teamwork; leaving it once a turn has run asks first.
    fn choose_team(&mut self, enabled: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.model_menu.team_saving {
            return;
        }
        let used = self
            .turn
            .projections
            .borrow()
            .model_selection
            .as_ref()
            .is_some_and(|selection| selection.last_used.is_some());
        match self.turn.session.clone() {
            Some(session) if !enabled && used => {
                self.close_model_menu(window, cx);
                self.model_menu.disable = Some(Disable {
                    session,
                    saving: false,
                    error: None,
                });
                cx.notify();
            }
            Some(session) => self.save_team(session, enabled, window, cx),
            None => {
                self.turn.pending_team = Some(enabled);
                self.ensure_composer_session(window, cx);
                self.sync_composer(window, cx);
                cx.notify();
            }
        }
    }

    pub(super) fn save_team(
        &mut self,
        session: String,
        enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.model_menu.team_saving = true;
        cx.spawn_in(window, async move |this, cx| {
            let result = transport::call(
                "agentTeams/setEnabled",
                json!({ "agentId": &session, "enabled": enabled }),
            )
            .await;
            let _ = this.update_in(cx, |hero, window, cx| {
                hero.model_menu.team_saving = false;
                let dialog = hero
                    .model_menu
                    .disable
                    .as_mut()
                    .filter(|dialog| dialog.session == session);
                match (result, dialog) {
                    (Ok(()), Some(_)) => hero.model_menu.disable = None,
                    (Ok(()), None) => {}
                    (Err(error), Some(dialog)) => {
                        dialog.saving = false;
                        dialog.error = Some(error);
                    }
                    (Err(error), None) => {
                        let text = cx.t_with(TEAM, "mode.failed", &[("message", &error)]);
                        hero.show_composer_toast(text, window, cx);
                    }
                }
                if hero.turn.session.as_ref() == Some(&session) {
                    hero.refresh_projections(window, cx);
                }
                hero.sync_composer(window, cx);
                cx.notify();
            });
        })
        .detach();
        self.sync_composer(window, cx);
        cx.notify();
    }

    pub(super) fn team_confirmation(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let dialog = self.model_menu.disable.as_ref()?;
        let p = cx.theme().palette;
        let owner = cx.weak_entity();
        let cancel = {
            let owner = owner.clone();
            Rc::new(move |_: &mut Window, cx: &mut App| {
                let _ = owner.update(cx, |hero, cx| {
                    if hero
                        .model_menu
                        .disable
                        .as_ref()
                        .is_some_and(|dialog| !dialog.saving)
                    {
                        hero.model_menu.disable = None;
                        cx.notify();
                    }
                });
            })
        };
        let confirm = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let _ = owner.update(cx, |hero, cx| {
                let Some(dialog) = hero.model_menu.disable.as_mut() else {
                    return;
                };
                dialog.saving = true;
                dialog.error = None;
                let session = dialog.session.clone();
                hero.save_team(session, false, window, cx);
            });
        };
        let idle = !dialog.saving;
        let body = div()
            .w(px(392.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .text_size(px(14.0))
            .line_height(px(22.0))
            .text_color(p.alias_label_secondary)
            .child(div().child(cx.t(TEAM, "disable.description")))
            .child(div().child(cx.t(TEAM, "disable.warning")))
            .children(dialog.error.as_ref().map(|error| {
                div()
                    .text_color(p.alias_state_error_primary)
                    .child(cx.t_with(TEAM, "mode.failed", &[("message", error)]))
            }))
            .into_any_element();
        let dismiss = cancel.clone();
        let footer = div()
            .flex()
            .justify_end()
            .gap(px(8.0))
            .child(button(
                "team-cancel",
                ButtonKind::Outline,
                ButtonSize::Medium,
                cx.t(TEAM, "disable.cancel").to_string(),
                idle.then_some(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    dismiss(window, cx);
                }),
                cx,
            ))
            .child(button(
                "team-confirm",
                ButtonKind::Primary,
                ButtonSize::Medium,
                cx.t(TEAM, "disable.confirm").to_string(),
                idle.then_some(confirm),
                cx,
            ))
            .into_any_element();
        Some(
            modal(
                &ModalProps {
                    title: cx.t(TEAM, "disable.title").to_string(),
                    tone: ModalTone::Warning,
                    close_label: Some(cx.t(TEAM, "disable.close").to_string()),
                    width: Some(440.0),
                    backdrop_blur: true,
                    ..ModalProps::default()
                },
                Some(body),
                Some(footer),
                cancel,
                cx,
            )
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_revealed_with_the_least_movement() {
        let sizes = [2, 6];
        assert_eq!(group_tops(&sizes), (vec![0.0, 93.0], 319.0));
        assert_eq!(row_top(&sizes, 0), 22.0);
        assert_eq!(row_top(&sizes, 2), 115.0);
        assert_eq!(revealed(0.0, 115.0, 200.0), 0.0);
        assert_eq!(revealed(0.0, 285.0, 200.0), 119.0);
        assert_eq!(revealed(119.0, 22.0, 200.0), 22.0);
    }
}
