//! Composer model control: the trigger, the picker under it (search, favourite
//! and per-provider model lists, then a toolbar for speed, output detail and
//! Agent teamwork, or ultracode in a chat with Claude, over the effort slider),
//! and the dialog that confirms leaving a Team.
//!
//! The list keeps one keyboard row. [`View::picks`] lists its rows in display
//! order, and both the keys and the painted rows take their model from it.

use std::{collections::HashMap, rc::Rc};

use dsh_client_ui_core::workspace::text_search::{SearchKeys, TextSearchIndex};
use dsh_client_ui_primitives::units::{
    u129a::{ButtonKind, ButtonSize, button},
    u131a::render::{ModalProps, ModalTone, modal},
    u146c::text_input::{TextInput, TextInputEvent, text_input_mouse_handlers},
};
use dsh_ui_prelude::morph::morph;
use dsh_ui_prelude::{
    ActiveTheme, Catalog, Elevation, Localize,
    components::{FocusRing, truncated},
    hint::{Side, hint},
    icon,
    metrics::radius,
    scrollbar::Scrollbar,
};
use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, FocusHandle, FontWeight, Keystroke, ScrollHandle,
    SharedString, Subscription, WeakEntity, Window, div, linear_color_stop, linear_gradient, point,
    prelude::*, px, svg,
};
use serde::Deserialize;
use serde_json::json;

use super::{
    Hero,
    chat::{ModelRef, ProjectionValues},
    menu, motion, press,
    sessions::instant_cache::{CachedCatalog, CachedEffort, CachedModel, CachedProvider},
    shared_preferences,
    transport,
};

/// Press-guard id of the model menu.
const MODEL_MENU: &str = "model-menu";
const TEAM: &str = "agent-team";
/// A model row: its name over its provider's (`Picker/Model Row`).
const ROW: f32 = 44.0;
const HEADING: f32 = 28.0;
const GROUP_GAP: f32 = 4.0;
const LIST_PAD_TOP: f32 = 6.0;
const LIST_PAD_BOTTOM: f32 = 8.0;
/// The list scrolls past this height.
const LIST_MAX: f32 = 300.0;
const SEARCH_ROW: f32 = 46.0;
/// Depth of the fade along a list edge with rows beyond it.
const SHADE: f32 = 16.0;
const CARD_WIDTH: f32 = 360.0;
const CONTROLS_PAD: f32 = 14.0;
/// `ModelSelect.module.css:236` — the card's bottom edge sits 8px above the trigger.
const MENU_GAP: f32 = super::menu::COMPOSER_GAP;
/// `ModelSelect.module.css:192-195` — the card keeps this margin from the window.
const WINDOW_MARGIN: f32 = 12.0;

/// Height of everything in the card but the list: the search row, the
/// toolbar with the slider, and the dividers between them.
const CARD_CHROME: f32 = SEARCH_ROW + 1.0 + 1.0 + 118.0;
/// Padding the toolbar and slider give up when room is short.
const CONTROLS_SLACK: f32 = 12.0;
/// The window header with the traffic lights; the card stays below it.
const HEADER_CLEARANCE: f32 = 40.0;
/// The list stays at least two rows tall, however short the window.
const LIST_MIN: f32 = 2.0 * ROW + LIST_PAD_TOP + LIST_PAD_BOTTOM;
const CARD_MIN_WIDTH: f32 = 240.0;

thread_local! {
    /// Room the open card may fill above the model chip: the width and
    /// height measured from the chip's last paint.
    static ROOM: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((f32::MAX, f32::MAX)) };
    /// Whether that room is under the chip.
    static UNDER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Room above a chip at `top` in a window of `viewport` size.
fn room_above(top: f32, viewport: (f32, f32)) -> (f32, f32) {
    (
        viewport.0 - 2.0 * WINDOW_MARGIN,
        top - MENU_GAP - HEADER_CLEARANCE.max(WINDOW_MARGIN),
    )
}

/// Room at a chip from `top` to `bottom`, and whether it is under the chip. That
/// is so on a phone where the start page's long draft stays up after the keyboard
/// has closed, and leaves little room above.
fn room_at((top, bottom): (f32, f32), viewport: (f32, f32)) -> ((f32, f32), bool) {
    let above = room_above(top, viewport);
    let under = viewport.1 - bottom - MENU_GAP - WINDOW_MARGIN;
    if dsh_ui_prelude::touch::is() && cramped(above.1) && under > above.1 {
        ((above.0, under), true)
    } else {
        (above, false)
    }
}

/// Whether `room` height is too short for the full card, so the controls
/// tighten their padding.
fn cramped(room: f32) -> bool {
    room < CARD_CHROME + LIST_MAX
}

/// Tallest the list may be so the card fits in `room` height.
fn list_max(room: f32) -> f32 {
    let chrome = if cramped(room) { CARD_CHROME - CONTROLS_SLACK } else { CARD_CHROME };
    (room - chrome).clamp(LIST_MIN, LIST_MAX)
}

/// Card width for `room` width.
fn card_width(room: f32) -> f32 {
    CARD_WIDTH.min(room).max(CARD_MIN_WIDTH)
}

/// The favourite star's gold.
fn star() -> gpui::Hsla {
    gpui::rgb(0xf5c451).into()
}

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
    #[serde(default)]
    codex: Option<super::codex::picker::Capabilities>,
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

    /// The entries the picker paints, for the launch snapshot. Provider
    /// failures stay out: they are transient and may quote a failing request.
    pub(super) fn cache(&self) -> CachedCatalog {
        CachedCatalog {
            provider: self.default.provider.clone(),
            model: self.default.model.clone(),
            reasoning_effort: self.default.reasoning_effort.clone(),
            groups: self
                .groups
                .iter()
                .map(|group| CachedProvider {
                    id: group.id.clone(),
                    name: group.name.clone(),
                    models: group
                        .models
                        .iter()
                        .map(|model| CachedModel {
                            id: model.id.clone(),
                            name: model.name.clone(),
                            description: model.description.clone(),
                            default_effort: model
                                .reasoning
                                .as_ref()
                                .and_then(|reasoning| reasoning.default_effort.clone()),
                            efforts: model.reasoning.as_ref().map_or_else(Vec::new, |reasoning| {
                                reasoning
                                    .efforts
                                    .iter()
                                    .map(|effort| CachedEffort {
                                        id: effort.id.clone(),
                                        name: effort.name.clone(),
                                    })
                                    .collect()
                            }),
                            codex: model.codex.clone(),
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    /// Rebuild the picker's catalog from a snapshot, without failures.
    pub(super) fn from_cached(cached: &CachedCatalog) -> Self {
        Self {
            default: ModelRef {
                provider: cached.provider.clone(),
                model: cached.model.clone(),
                reasoning_effort: cached.reasoning_effort.clone(),
            },
            groups: cached
                .groups
                .iter()
                .map(|group| ModelProvider {
                    id: group.id.clone(),
                    name: group.name.clone(),
                    models: group
                        .models
                        .iter()
                        .map(|model| ModelOption {
                            codex: model.codex.clone(),
                            id: model.id.clone(),
                            name: model.name.clone(),
                            description: model.description.clone(),
                            reasoning: (model.default_effort.is_some()
                                || !model.efforts.is_empty())
                            .then(|| ModelReasoning {
                                default_effort: model.default_effort.clone(),
                                efforts: model
                                    .efforts
                                    .iter()
                                    .map(|effort| ModelEffort {
                                        id: effort.id.clone(),
                                        name: effort.name.clone(),
                                    })
                                    .collect(),
                            }),
                        })
                        .collect(),
                })
                .collect(),
            failures: Vec::new(),
        }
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

/// One row of the picker list: a model the catalog lists.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Pick {
    provider: String,
    model: String,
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

/// Optimistic toggle values retained until a read started after their save.
#[derive(Default)]
pub(super) struct ToggleChanges {
    next: u64,
    sessions: HashMap<String, ToggleChange>,
}

struct ToggleChange {
    version: u64,
    enabled: bool,
    saving: bool,
}

impl ToggleChanges {
    pub(super) fn start(&mut self, session: &str, enabled: bool) -> Option<u64> {
        if self.in_flight(session).is_some() {
            return None;
        }
        self.next += 1;
        let version = self.next;
        self.sessions.insert(
            session.to_owned(),
            ToggleChange { version, enabled, saving: true },
        );
        Some(version)
    }

    pub(super) fn in_flight(&self, session: &str) -> Option<u64> {
        let change = self.sessions.get(session)?;
        change.saving.then_some(change.version)
    }

    pub(super) fn target(&self, session: &str) -> Option<bool> {
        Some(self.sessions.get(session)?.enabled)
    }

    /// Finish only the operation this reply belongs to, returning its target.
    pub(super) fn finish(&mut self, session: &str, version: u64, saved: bool) -> Option<bool> {
        let change = self.sessions.get_mut(session)?;
        if !change.saving || change.version != version {
            return None;
        }
        let enabled = change.enabled;
        if saved {
            change.saving = false;
        } else {
            self.sessions.remove(session);
        }
        Some(enabled)
    }

    pub(super) fn read_mark(&self, session: &str) -> Option<u64> {
        let change = self.sessions.get(session)?;
        (!change.saving).then_some(change.version)
    }

    pub(super) fn settle(&mut self, session: &str, read_mark: Option<u64>) {
        if read_mark.is_some() && self.read_mark(session) == read_mark {
            self.sessions.remove(session);
        }
    }
}

/// State of the menu. Clones share the scroll position and the search field.
#[derive(Clone, Default)]
pub(super) struct ModelMenu {
    quota: super::codex::quota::Panel,
    claude_usage: super::claude_code::usage::Usage,
    claude_usage_mode: super::claude_code::usage::DisplayMode,
    codex: super::codex::picker::Picker,
    shown: bool,
    /// The keyboard row; `None` before the keyboard entered the list.
    active: Option<usize>,
    query: String,
    search: Option<Search>,
    /// Focus to give back when the menu closes.
    before: Option<FocusHandle>,
    scroll: ScrollHandle,
    bar: Scrollbar,
    /// Favourite models in the order they were starred.
    favorites: Vec<Pick>,
    /// Why the last catalog load failed.
    error: Option<String>,
    /// Agent teamwork of the shown Session; `None` hides its button.
    team: Option<bool>,
    /// Whether a `modelSelection` projection exists; without it the button is
    /// disabled (`TeamModeToggle.tsx:41,58`).
    team_selectable: bool,
    team_saving: bool,
    /// Ultracode of the shown Session; `None` hides its button.
    ultracode: Option<bool>,
    ultracode_saving: bool,
    disable: Option<Disable>,
    /// How high the page gets, while the keyboard of a phone still closes over the
    /// picker, or zero.
    page: Rc<std::cell::Cell<f32>>,
    /// The trigger's focus while it owns the keyboard (`ModelSelect.tsx:444-474`
    /// renders a real button, whose `:focus-visible` draws the shared ring).
    focus: Option<FocusHandle>,
    /// Only the model the trigger last painted, not the picker's selection.
    last_drawn: Rc<std::cell::RefCell<Option<(Rc<ModelRef>, u64)>>>,
    /// What the trigger row last showed of a model that had it, drawn on while
    /// it goes.
    leaving: Rc<std::cell::RefCell<Leaving>>,
    /// Distance from the trigger's right edge to that of its row while the picker
    /// was closed. The open picker keeps to it, so it stays in place when a pick
    /// changes what stands beside the trigger.
    beside: Rc<std::cell::Cell<f32>>,
    label_scope: u64,
    awaiting_model: bool,
    projection_failed: bool,
}

#[derive(Default)]
struct Leaving {
    codex: Option<(String, super::codex::picker::Capabilities)>,
    effort: SharedString,
}

/// Items of the trigger row that come and go with the model.
const ROW_ITEMS: [&str; 4] = ["composer-effort-seat", "composer-claude-usage", "composer-codex-quota", "composer-codex-speed"];

impl ModelMenu {
    pub(super) fn open(&self) -> bool {
        self.shown || self.disable.is_some()
    }
}

fn load_favorites() -> Vec<Pick> {
    shared_preferences::get(shared_preferences::FAVORITE_MODELS)
        .and_then(|value| serde_json::from_str::<Vec<(String, String)>>(&value).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|(provider, model)| Pick { provider, model })
        .collect()
}

fn save_favorites(favorites: &[Pick]) {
    let pairs: Vec<(&str, &str)> = favorites
        .iter()
        .map(|pick| (pick.provider.as_str(), pick.model.as_str()))
        .collect();
    shared_preferences::set(shared_preferences::FAVORITE_MODELS, serde_json::json!(pairs).to_string());
}

/// Starring a model appends it to the favourites; starring it again removes it.
fn toggle_favorite(favorites: &mut Vec<Pick>, pick: Pick) {
    match favorites.iter().position(|kept| *kept == pick) {
        Some(at) => {
            favorites.remove(at);
        }
        None => favorites.push(pick),
    }
}

/// Copy the picker adds to the original's model-selection dictionary.
/// Why the Host refused a model, in the person's language where that is known.
pub(super) fn refusal(failure: crate::transport::UnaryFailure, cx: &App) -> String {
    if failure.is("session/provider-fixed") {
        return picker_copy("provider-fixed", cx).to_owned();
    }
    failure.message("session/selectModel")
}

fn picker_copy(key: &str, cx: &App) -> &'static str {
    use dsh_ui_prelude::Locale;
    let locale = cx.global::<Catalog>().locale();
    match key {
        "favorites" => match locale {
            Locale::En => "Favorites",
            Locale::Zh => "收藏",
            Locale::Ja => "お気に入り",
            Locale::Es => "Favoritos",
            Locale::Fr => "Favoris",
            Locale::De => "Favoriten",
            Locale::Ru => "Избранное",
            Locale::Pt => "Favoritos",
        },
        "provider-fixed" => match locale {
            Locale::En => "Start a new chat to switch providers",
            Locale::Zh => "要更换提供商，请新建对话",
            Locale::Ja => "プロバイダーを切り替えるには、新しいチャットを開始してください",
            Locale::Es => "Inicia un chat nuevo para cambiar de proveedor",
            Locale::Fr => "Démarrez une nouvelle discussion pour changer de fournisseur",
            Locale::De => "Starte einen neuen Chat, um den Anbieter zu wechseln",
            Locale::Ru => "Чтобы сменить провайдера, начните новый чат",
            Locale::Pt => "Inicie um novo chat para trocar de provedor",
        },
        _ => "",
    }
}

/// The name of the effort level `id` under its stop on the slider, short enough
/// for eight stops to stand side by side. The composer keeps the full one.
fn stop_name(id: &str, locale: dsh_ui_prelude::Locale) -> Option<&'static str> {
    use dsh_ui_prelude::Locale;
    let id = id.to_ascii_lowercase().replace([' ', '-', '_'], "");
    let [en, zh, ja, es, fr, de, ru, pt] = match id.as_str() {
        "auto" | "default" => ["Auto", "自动", "自動", "Auto", "Auto", "Auto", "Авто", "Auto"],
        "off" | "none" | "disabled" => ["Off", "关闭", "オフ", "No", "Arrêt", "Aus", "Выкл", "Não"],
        "minimal" => ["Min", "极低", "最小", "Mín", "Min", "Min", "Мин", "Mín"],
        "low" => ["Low", "低", "低", "Bajo", "Faible", "Niedrig", "Низк", "Baixo"],
        "medium" => ["Med", "中", "中", "Medio", "Moyen", "Mittel", "Сред", "Médio"],
        "high" => ["High", "高", "高", "Alto", "Élevé", "Hoch", "Выс", "Alto"],
        "xhigh" | "extrahigh" => ["XHigh", "超高", "特高", "Alto+", "Élevé+", "Hoch+", "Выс+", "Alto+"],
        "max" | "maximum" => ["Max", "最高", "最大", "Máx", "Max", "Max", "Макс", "Máx"],
        "ultra" => ["Ultra", "Ultra", "ウルトラ", "Ultra", "Ultra", "Ultra", "Ультра", "Ultra"],
        "persistent" => ["Persistent", "持续", "持続", "Persist.", "Persist.", "Dauer", "Постоян.", "Persist."],
        _ => return None,
    };
    Some(match locale {
        Locale::En => en,
        Locale::Zh => zh,
        Locale::Ja => ja,
        Locale::Es => es,
        Locale::Fr => fr,
        Locale::De => de,
        Locale::Ru => ru,
        Locale::Pt => pt,
    })
}

/// The names of `levels` on the slider: the short ones, and the catalog's own
/// where a level has none or shares it with another.
fn stop_names(levels: &[(Option<String>, SharedString)], locale: dsh_ui_prelude::Locale) -> Vec<String> {
    let short: Vec<_> = levels.iter().map(|(id, _)| stop_name(id.as_deref().unwrap_or("auto"), locale)).collect();
    let alone = |name: &str| short.iter().flatten().filter(|other| **other == name).count() == 1;
    levels
        .iter()
        .zip(&short)
        .map(|((_, label), name)| name.filter(|name| alone(name)).map_or_else(|| label.to_string(), str::to_owned))
        .collect()
}

/// The effort the composer caption shows: the Session's saved selection, else
/// the model's provider default (oracle `effortLabel`).
fn caption_effort<'a>(
    saved: Option<&'a str>,
    reasoning: Option<&'a ModelReasoning>,
) -> Option<&'a str> {
    saved.or_else(|| reasoning.and_then(|info| info.default_effort.as_deref()))
}

/// Display name for a caption effort: the catalog's name for that id, or the id
/// itself when the catalog no longer lists it (`retainedEffort`).
fn caption_effort_name(id: &str, reasoning: &ModelReasoning) -> String {
    reasoning
        .efforts
        .iter()
        .find(|effort| effort.id == id)
        .map_or_else(|| id.to_owned(), |effort| effort.name.clone())
}

#[cfg(test)]
mod row_tests;

/// The current model, resolved against the catalog.
struct View<'a> {
    model: &'a ModelRef,
    catalog: Option<&'a ModelCatalog>,
    option: Option<&'a ModelOption>,
    /// The open list: favourites, then one section per provider.
    sections: Vec<Section>,
    /// `None` in a chat with Claude, which has `ultracode` in its place.
    team: Option<bool>,
    ultracode: Option<bool>,
    team_selectable: bool,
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
        Some(Self::for_model(model, catalog, menu, menu.shown))
    }

    fn for_model(model: &'a ModelRef, catalog: Option<&'a ModelCatalog>, menu: &ModelMenu, open: bool) -> Self {
        let all = catalog.map_or(&[][..], |catalog| catalog.groups.as_slice());
        let option = all
            .iter()
            .find(|group| group.id == model.provider)
            .and_then(|group| group.models.iter().find(|option| option.id == model.model));
        // The list is built only while the menu shows it.
        let sections = if open {
            without_hidden(
                sections(all, &menu.query, &menu.favorites),
                all,
                &menu.codex.choices.disabled_models,
                menu.query.trim().is_empty(),
            )
        } else {
            Vec::new()
        };
        let claude = model.provider == super::claude_context::PROVIDER;
        let offered = claude
            && option
                .and_then(|option| option.reasoning.as_ref())
                .is_some_and(|info| super::ultracode::offered(info.efforts.iter().map(|effort| effort.id.as_str())));
        Self {
            model,
            catalog,
            option,
            sections,
            team: menu.team.filter(|_| !claude),
            ultracode: menu.ultracode.filter(|_| offered),
            team_selectable: menu.team_selectable,
        }
    }

    fn all(&self) -> &'a [ModelProvider] {
        self.catalog.map_or(&[][..], |catalog| catalog.groups.as_slice())
    }

    fn reasoning(&self) -> Option<&'a ModelReasoning> {
        self.option?.reasoning.as_ref()
    }

    fn effort(&self) -> Option<&'a str> {
        caption_effort(self.model.reasoning_effort.as_deref(), self.reasoning())
    }

    fn effort_label(&self, cx: &App) -> Option<SharedString> {
        // Oracle `effortLabel`: nothing for a model the catalog lacks; for a
        // listed model without reasoning metadata, the saved effort retained
        // as its id (`retainedEffort`).
        let option = self.option?;
        let Some(reasoning) = option.reasoning.as_ref() else {
            return self.model.reasoning_effort.clone().map(SharedString::from);
        };
        match self.effort() {
            None => Some(copy("effort.providerDefault", cx)),
            Some(id) => self.codex_level(id, cx).or_else(|| Some(caption_effort_name(id, reasoning).into())),
        }
    }

    fn codex(&self) -> Option<&super::codex::picker::Capabilities> {
        if self.model.provider != "openai-codex" { return None; }
        self.option?.codex.as_ref()
    }

    fn codex_level(&self, id: &str, cx: &App) -> Option<SharedString> {
        self.codex()?;
        let key = match id {
            "off" => "defaultReasoningEffort_off",
            "minimal" => "defaultReasoningEffort_minimal",
            "low" => "defaultReasoningEffort_low",
            "medium" => "defaultReasoningEffort_medium",
            "high" => "defaultReasoningEffort_high",
            "xhigh" => "defaultReasoningEffort_xhigh",
            "max" => "defaultReasoningEffort_max",
            "persistent" => "defaultReasoningEffort_persistent",
            // The slider and the composer name the preset without its gloss.
            "ultra" => {
                let name = super::codex::t(cx, "defaultReasoningEffort_ultra");
                return Some(name.split(['(', '（']).next()?.trim_end().into());
            }
            _ => return None,
        };
        Some(super::codex::t(cx, key).into())
    }

    fn levels(&self, cx: &App) -> Vec<(Option<String>, SharedString)> {
        let Some(reasoning) = self.reasoning() else {
            return Vec::new();
        };
        effort_choices(reasoning, &copy("effort.providerDefault", cx))
            .into_iter()
            .map(|(effort, label)| {
                let translated = effort.as_deref().and_then(|id| self.codex_level(id, cx));
                (effort, translated.unwrap_or_else(|| label.into()))
            })
            .collect()
    }

    /// The effort level in use, as an index into [`Self::levels`].
    fn level(&self, levels: &[(Option<String>, SharedString)]) -> usize {
        levels
            .iter()
            .position(|(id, _)| id.as_deref() == self.effort())
            .unwrap_or(0)
    }

    /// List rows in display order; keys and painted rows share these indices.
    fn picks(&self) -> Vec<Pick> {
        let all = self.all();
        self.sections
            .iter()
            .flat_map(|section| section.rows.iter())
            .map(|&(group, model)| Pick {
                provider: all[group].id.clone(),
                model: all[group].models[model].id.clone(),
            })
            .collect()
    }

    /// Whether `pick` names the model in use.
    fn in_use(&self, pick: &Pick) -> bool {
        pick.provider == self.model.provider && pick.model == self.model.model
    }

    /// The highlighted row of the list.
    fn highlighted(&self, picks: &[Pick], active: Option<usize>) -> Option<usize> {
        let fallback = || picks.iter().position(|pick| self.in_use(pick)).unwrap_or(0);
        (!picks.is_empty()).then(|| active.unwrap_or_else(fallback).min(picks.len() - 1))
    }
}

/// The mark of agent teamwork on the model button.
fn teamwork_mark() -> gpui::Svg {
    let mark = svg().flex_none().path("picker/teamwork.svg");
    #[cfg(test)]
    let mark = mark.debug_selector(|| "composer-team-glyph".into());
    mark
}

/// The teamwork row exists only while the Session carries the `agentTeam`
/// projection, and never on a delegated child (`TeamModeToggle.tsx:38-44`).
/// A draft composer always shows it: the original opens a blank Session, which
/// carries the projection, as soon as a new chat opens
/// (`navigation.ts:346-376`), while this app creates the Session on first use.
fn team_row_visible(draft: bool, root_session: bool, has_projection: bool) -> bool {
    draft || (root_session && has_projection)
}

/// The teamwork value to save once a draft's Session exists. The draft row
/// shows `pending`, or the `default` of new chats when untouched; a reused blank
/// may still carry an earlier draft's value, so it gets the shown one too.
pub(super) fn team_on_create(pending: Option<bool>, reused: bool, default: bool) -> Option<bool> {
    pending.or(reused.then_some(default))
}

/// Turning the switch off after the Session used a model asks first
/// (`TeamModeToggle.tsx:49-53`, keyed on `modelSelection.lastUsed`).
fn team_needs_confirmation(enabled: bool, last_used: bool) -> bool {
    !enabled && last_used
}

/// Effort rows: the provider default first only when the model states no
/// `defaultEffort` (`ModelSelect.tsx:138-149`).
fn effort_choices(reasoning: &ModelReasoning, provider_default: &str) -> Vec<(Option<String>, String)> {
    reasoning
        .default_effort
        .is_none()
        .then(|| (None, provider_default.to_owned()))
        .into_iter()
        .chain(
            reasoning
                .efforts
                .iter()
                .map(|level| (Some(level.id.clone()), level.name.clone())),
        )
        .collect()
}

/// A titled run of list rows; each row is `(group, model)` into the catalog.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Section {
    /// `None` titles the favourites; otherwise the provider group it lists.
    group: Option<usize>,
    rows: Vec<(usize, usize)>,
}

/// The list for `query`: without one, the favourites first and every other
/// model under its provider, so no model is listed twice; with one, the
/// matching models under their providers.
fn sections(all: &[ModelProvider], query: &str, favorites: &[Pick]) -> Vec<Section> {
    let query = query.trim();
    if !query.is_empty() {
        return search(all, query);
    }
    let find = |pick: &Pick| {
        let group = all.iter().position(|group| group.id == pick.provider)?;
        let model = all[group].models.iter().position(|model| model.id == pick.model)?;
        Some((group, model))
    };
    let starred: Vec<(usize, usize)> = favorites.iter().filter_map(find).collect();
    let mut out = Vec::with_capacity(all.len() + 1);
    if !starred.is_empty() {
        out.push(Section {
            group: None,
            rows: starred.clone(),
        });
    }
    for (group, provider) in all.iter().enumerate() {
        let rows: Vec<_> = (0..provider.models.len())
            .map(|model| (group, model))
            .filter(|row| !starred.contains(row))
            .collect();
        if !rows.is_empty() {
            out.push(Section {
                group: Some(group),
                rows,
            });
        }
    }
    out
}

/// The list without the subscription models the user hid. A provider whose
/// every model is hidden keeps its title with no rows, which is drawn as a note;
/// a search just leaves it out.
fn without_hidden(
    mut list: Vec<Section>,
    all: &[ModelProvider],
    hidden: &[String],
    browsing: bool,
) -> Vec<Section> {
    if hidden.is_empty() {
        return list;
    }
    let ours = |group: usize| all[group].id == super::codex::PROVIDER;
    let gone = |group: usize, model: usize| ours(group) && hidden.contains(&all[group].models[model].id);
    for section in &mut list {
        section.rows.retain(|&(group, model)| !gone(group, model));
    }
    list.retain(|section| {
        !section.rows.is_empty()
            || browsing
                && section.group.is_some_and(|group| {
                    ours(group) && (0..all[group].models.len()).all(|model| gone(group, model))
                })
    });
    list
}

/// Words a model is found by: its provider's name and id, then its own.
fn haystack(provider: &ModelProvider, model: &ModelOption) -> String {
    let mut words = format!("{} {} {} {}", provider.name, provider.id, model.name, model.id);
    if provider.id == "deepseek-account" {
        words.push_str(" deepseek");
    }
    words.to_lowercase()
}

/// Models whose provider and model words contain every word of `query`, so
/// "anthropic opus" finds Opus under Anthropic; when no model has them all,
/// the closest fuzzy matches of the model names.
fn search(all: &[ModelProvider], query: &str) -> Vec<Section> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut out: Vec<Section> = all
        .iter()
        .enumerate()
        .filter_map(|(group, provider)| {
            let rows: Vec<_> = provider
                .models
                .iter()
                .enumerate()
                .filter(|(_, model)| {
                    let haystack = haystack(provider, model);
                    words.iter().all(|word| haystack.contains(word.as_str()))
                })
                .map(|(model, _)| (group, model))
                .collect();
            (!rows.is_empty()).then_some(Section {
                group: Some(group),
                rows,
            })
        })
        .collect();
    if out.is_empty() {
        for (group, provider) in all.iter().enumerate() {
            let rows: Vec<(usize, usize)> = TextSearchIndex::new(
                (0..provider.models.len()).collect::<Vec<_>>(),
                |&model| SearchKeys {
                    fuzzy: vec![provider.models[model].name.clone(), provider.models[model].id.clone()],
                    substring: provider.models[model].description.clone().into_iter().collect(),
                },
            )
            .search(query)
            .into_iter()
            .map(|model| (group, model))
            .collect();
            if !rows.is_empty() {
                out.push(Section {
                    group: Some(group),
                    rows,
                });
            }
        }
    }
    out
}

/// Top of every section in the list, and the list's full height. A section
/// without rows has a note in their place.
fn group_tops(sizes: &[usize]) -> (Vec<f32>, f32) {
    let mut top = LIST_PAD_TOP;
    let mut tops = Vec::with_capacity(sizes.len());
    for (at, size) in sizes.iter().enumerate() {
        if at > 0 {
            top += GROUP_GAP;
        }
        tops.push(top);
        top += HEADING + ROW * (*size).max(1) as f32;
    }
    (tops, top + LIST_PAD_BOTTOM)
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

/// Those of `count` rows that reach into `from..to`, measured from the first
/// row's top, and two more on either side for a scroll that comes before the
/// next frame is laid out.
fn rows_between(from: f32, to: f32, count: usize) -> std::ops::Range<usize> {
    let first = (from / ROW).floor() - 2.0;
    let end = (to / ROW).ceil() + 2.0;
    let within = |row: f32| row.clamp(0.0, count as f32) as usize;
    within(first)..within(end)
}

/// The scroll offset that shows the row at `top` with the least movement,
/// keeping it clear of the sticky heading above it.
fn revealed(offset: f32, top: f32, viewport: f32) -> f32 {
    if top - HEADING < offset {
        (top - HEADING).max(0.0)
    } else if top + ROW > offset + viewport {
        top + ROW - viewport
    } else {
        offset
    }
}

pub(super) fn chip(
    values: &ProjectionValues,
    catalog: Option<&ModelCatalog>,
    menu: &ModelMenu,
    space: f32,
    locked: bool,
    hero: WeakEntity<Hero>,
    cx: &App,
) -> Option<AnyElement> {
    if menu.projection_failed && values.model().is_none() {
        menu.last_drawn.borrow_mut().take();
        return None;
    }
    let p = cx.theme().palette;
    let carried = menu.awaiting_model && values.model().is_none();
    let open = menu.shown && !carried;
    let drawn = menu.last_drawn.borrow();
    let (model, scope) = if carried {
        drawn.as_ref().cloned()?
    } else {
        let model = values.model().or_else(|| catalog.map(|catalog| &catalog.default))?;
        let model = drawn.as_ref().filter(|(drawn, _)| drawn.as_ref() == model)
            .map_or_else(|| Rc::new(model.clone()), |(model, _)| model.clone());
        (model, menu.label_scope)
    };
    // Another chat shows its row at once.
    if drawn.as_ref().is_some_and(|(_, last)| *last != scope) {
        ROW_ITEMS.into_iter().for_each(motion::forget);
    }
    drop(drawn);
    let view = View::for_model(&model, catalog, menu, open);
    let name: SharedString = match view.option {
        Some(option) => option.name.clone().into(),
        None if catalog.is_none() => copy("trigger.loading", cx),
        None => copy("trigger.fallback", cx),
    };
    // Codex marks the mode that keeps going with an infinity sign.
    let effort = view.effort_label(cx).map(|label| match view.effort() {
        Some("persistent") => format!("∞ {label}").into(),
        _ => label,
    });
    #[cfg(test)]
    row_tests::observe(&name, effort.as_ref().map(AsRef::as_ref), scope);
    let width = |text: &str| super::md::line_width(text, 13.0, gpui::FontWeight::NORMAL, cx);
    let quota = view.codex().and_then(|_| menu.quota.chip(&view.model.model, space, &hero, cx));
    // The quota and the gap before it.
    let space = space - quota.as_ref().map_or(0.0, |(width, _)| width + 2.0);
    let shortcut = view.codex().and_then(|c| c.shortcut(&menu.codex, locked, &hero, cx));
    let mut leaving = menu.leaving.borrow_mut();
    if let Some(codex) = view.codex() {
        leaving.codex = Some((view.model.model.clone(), codex.clone()));
    }
    // A subscription model gives way to another one: its seats close as they were.
    let (old_quota, old_shortcut) = leaving.codex.as_ref().filter(|_| view.codex().is_none()).map_or((None, None), |(model, codex)| (
        (!motion::is_gone("composer-codex-quota")).then(|| menu.quota.chip(model, space, &hero, cx)).flatten(),
        (!motion::is_gone("composer-codex-speed")).then(|| codex.shortcut(&menu.codex, true, &hero, cx)).flatten(),
    ));
    let fast = view.codex().is_some_and(|c| c.fast(&menu.codex));
    // The shortcut beside the chip already shows the speed.
    let fast = fast && shortcut.is_none();
    let team = view.team == Some(true);
    let ultracode = view.ultracode == Some(true);
    // Teamwork and ultracode colour the effort and the chevron, once the model list is there.
    let lit = (team || ultracode) && catalog.is_some();
    let blue = p.alias_brand_primary_new_colorprimary_new_color;
    let space = space
        - if fast { 17.0 } else { 0.0 }
        - if team || ultracode { 18.0 } else { 0.0 }
        - if shortcut.is_some() { 60.0 } else { 0.0 };
    // The side padding, the chevron and a gap before each item but the first.
    let name_room = 12.0 + (width(&name) + 4.0) + 14.0;
    let wanted = name_room + effort.as_ref().map_or(0.0, |effort| width(effort) + 4.0);
    let claude = view.model.provider == super::claude_context::PROVIDER;
    let claude_badge = claude.then(|| menu.claude_usage.chip(
        menu.claude_usage_mode, &view.model.model, &name,
        space - wanted.min(360.0).max(super::codex::quota::MODEL_ROOM) - 2.0,
        &hero, cx,
    )).flatten();
    let model_space = space - claude_badge.as_ref().map_or(0.0, |(width, _)| width + 2.0);
    let compact = (if claude { name_room } else { wanted }).min(360.0) > model_space;
    let show_effort = !compact && (!claude || wanted.min(360.0) <= model_space);
    let toggle = hero.clone();
    let mut chip = div()
        .id("composer-model")
        .relative()
        .when_some(menu.focus.clone(), |chip, focus| {
            chip.track_focus(&focus.tab_stop(true))
                .tab_index(0)
                .focus_ring(cx)
        })
        .flex()
        .when(claude, |chip| chip.flex_none())
        .items_center()
        .gap(px(4.0))
        .h(px(28.0))
        .hit_slop(px(0.0), dsh_ui_prelude::touch::slop(28.0))
        .max_w(px(360.0))
        .pl(px(8.0))
        .pr(px(4.0))
        .rounded(px(radius::SM))
        .text_size(px(13.0))
        .line_height(px(20.0))
        .text_color(if locked {
            p.alias_label_dimmed
        } else {
            p.alias_label_secondary
        })
        .when(!locked && !carried, |chip| {
            chip.cursor_pointer()
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .when(open, |chip| chip.bg(p.alias_interactive_bg_hover))
        })
        .map(|chip| {
            let toggle = move |window: &mut Window, cx: &mut App| {
                if locked || carried {
                    return;
                }
                let _ = toggle.update(cx, |hero, cx| {
                    if open {
                        hero.close_model_menu(window, cx);
                    } else {
                        hero.open_model_menu(window, cx);
                    }
                });
            };
            let pressed = toggle.clone();
            // The picker follows the press, as menus of the system do.
            chip.on_mouse_down(gpui::MouseButton::Left, move |event, window, cx| {
                // The focus is in the search field now, or back where it was.
                window.prevent_default();
                cx.stop_propagation();
                if !press::closed_at(MODEL_MENU, event.position) {
                    pressed(window, cx);
                }
            })
            .on_click(move |event, window, cx| {
                if event.is_keyboard() {
                    toggle(window, cx);
                }
            })
        })
        .map(|chip| {
            if !compact {
                chip.child(truncated(morph("composer-model-name", name.clone())).id(("composer-model-label", scope)))
            } else if lit {
                // In a narrow place the mode's own mark stands for the button.
                let mark = if team { teamwork_mark() } else { super::ultracode::mark() };
                chip.child(mark.size(px(16.0)).text_color(blue))
            } else {
                chip.child(icon("data-outline").size(16.0))
            }
        })
        // What is switched on inside the picker, at a glance.
        .child(motion::row_mark(
            "composer-team-mark",
            team && !(compact && lit),
            14.0,
            4.0,
            teamwork_mark().text_color(blue),
        ))
        .child(motion::row_mark(
            "composer-ultracode-mark",
            ultracode && !(compact && lit),
            14.0,
            4.0,
            super::ultracode::mark().text_color(blue),
        ))
        .map(|chip| {
            let shown = show_effort && effort.is_some();
            if let Some(label) = effort {
                leaving.effort = label;
            }
            let label = leaving.effort.clone();
            let wide = width(&label);
            let mut effort = truncated(morph("composer-effort-name", label));
            // The effort gives way before the model name does.
            effort.style().flex_shrink = Some(1000.0);
            let effort = effort.text_color(if lit { blue } else { p.alias_label_caption });
            #[cfg(test)]
            let effort = effort.debug_selector(|| "composer-effort".into());
            let effort = effort.id(("composer-effort-label", scope)).into_any_element();
            chip.child(motion::row_text(ROW_ITEMS[0].into(), shown, wide, 4.0, effort))
        })
        .child(motion::row_mark(
            "composer-fast-mark",
            fast,
            13.0,
            4.0,
            super::codex::picker::bolt(true, 13.0, cx),
        ))
        .child(motion::turning_chevron(
            "composer-model",
            open,
            120,
            // `ModelSelect.module.css:6-8`: 12px caption chevron.
            12.0,
            if lit { blue } else { p.alias_label_caption },
        ));
    if open {
        // Measure the room at the chip; the card sizes itself from the
        // last measure and the window repaints when it changes.
        let page = menu.page.clone();
        chip = chip.child(
            gpui::canvas(
                move |bounds, window, _| {
                    let viewport = window.viewport_size();
                    let height = f32::from(viewport.height);
                    if height > page.get() - super::touch_keyboard::LEAST_HEIGHT {
                        page.set(0.0);
                    }
                    let (room, under) = room_at(
                        (f32::from(bounds.top()), f32::from(bounds.bottom())),
                        (f32::from(viewport.width), height.max(page.get())),
                    );
                    let last = ROOM.replace(room);
                    let moved = UNDER.replace(under) != under;
                    if moved || (room.0 - last.0).abs() > 0.5 || (room.1 - last.1).abs() > 0.5 {
                        window.refresh();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        );
    }
    let last = menu.last_drawn.clone();
    let model = model.clone();
    let edge = Rc::new(std::cell::Cell::new(px(0.0)));
    let trigger_edge = edge.clone();
    chip = chip.child(gpui::canvas(move |bounds, _, _| trigger_edge.set(bounds.right()), move |_bounds, (), _, _| {
        #[cfg(test)]
        row_tests::observe_bounds(_bounds);
        *last.borrow_mut() = Some((model.clone(), scope));
    }).absolute().inset_0());
    let seat = |key: &'static str, item: Option<AnyElement>, old: Option<AnyElement>| {
        motion::row_item(key.into(), item.is_some(), 2.0, false,
            item.or(old).unwrap_or_else(|| div().into_any_element()))
    };
    let beside = menu.beside.clone();
    let mut row = div()
        .relative()
        .flex()
        .items_center()
        .gap(px(2.0))
        .min_w_0()
        .group("codex-chip")
        .child(chip)
        .child(seat(ROW_ITEMS[1], claude_badge.map(|(_, badge)| badge), None))
        .child(seat(ROW_ITEMS[2], quota.map(|(_, quota)| quota), old_quota.map(|(_, quota)| quota)))
        .child(seat(ROW_ITEMS[3], shortcut, old_shortcut))
        .child(
            gpui::canvas(
                move |bounds, _, _| {
                    if !open {
                        beside.set(f32::from(bounds.right() - edge.get()));
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        );
    if open {
        let under = UNDER.get();
        let corner = div().absolute().right(px(menu.beside.get()));
        let corner = if under { corner.bottom(px(0.0)) } else { corner.top(px(0.0)) };
        let gap = if under { div().pt(px(MENU_GAP)) } else { div().pb(px(MENU_GAP)) };
        row = row.child(
            corner.child(
                gpui::deferred(
                    gpui::anchored()
                        .anchor(if under { gpui::Corner::TopRight } else { gpui::Corner::BottomRight })
                        .snap_to_window_with_margin(px(WINDOW_MARGIN))
                        .child(gap.child(motion::menu(
                            "model-menu",
                            div().child(panel(&view, menu, &hero, cx)),
                        ))),
                )
                .with_priority(2),
            ),
        );
    }
    Some(row.into_any_element())
}

/// The Agent teamwork toggle in the picker's toolbar: its mark is lit while
/// teamwork is on, and hovering it explains the mode
/// (`TeamModeToggle.tsx:63-89`).
fn team_button(
    view: &View,
    state: &ModelMenu,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let enabled = view.team == Some(true);
    let idle = !state.team_saving && view.team_selectable;
    let hero = hero.clone();
    // Only the mark changes: blue while teamwork is on, brighter on hover.
    super::codex::picker::tool("composer-teamwork", !idle)
        .when(idle, |button| {
            button.on_click(move |_, window, cx| {
                cx.stop_propagation();
                let _ = hero.update(cx, |hero, cx| hero.choose_team(!enabled, window, cx));
            })
        })
        .child(
            svg()
                .path("picker/teamwork.svg")
                .size(px(18.0))
                .text_color(if enabled {
                    // The brand colour is monochrome; this is its blue.
                    p.alias_brand_primary_new_colorprimary_new_color
                } else {
                    p.alias_label_secondary
                })
                .when(idle && !enabled, |mark| {
                    mark.group_hover("composer-teamwork", move |style| {
                        style.text_color(p.alias_label_primary)
                    })
                }),
        )
        .child(
            hint("composer-teamwork-tip", cx.t(TEAM, "mode.description"), Side::Top)
                .title(cx.t(TEAM, "mode.label"))
                .delay(300)
                .max_width(300.0)
                .live(),
        )
        .into_any_element()
}

/// The open picker: search, the model list, then the toolbar and slider.
fn panel(view: &View, state: &ModelMenu, hero: &WeakEntity<Hero>, cx: &App) -> impl IntoElement {
    let p = cx.theme().palette;
    let outside = hero.clone();
    let mut body: Vec<AnyElement> = Vec::new();
    // The search row and the list, which the options sheet slides over.
    let mut top: Vec<AnyElement> = Vec::new();
    if let Some(search) = &state.search {
        top.push(search_row(search, &state.query, hero, cx));
        top.push(divider(cx));
    }
    top.extend(list(view, state, hero, cx));
    top.extend(view.codex().and_then(|caps| caps.sheet(&view.model.model, &state.codex, hero, cx)));
    body.push(div().relative().flex_none().flex().flex_col().children(top).into_any_element());
    if let Some(controls) = controls(view, state, hero, cx) {
        body.push(divider(cx));
        body.push(controls);
    }
    menu::card(cx)
        .id("composer-model-menu")
        .debug_selector(|| "composer-model-card".into())
        .w(px(card_width(ROOM.get().0)))
        .p(px(0.0))
        .overflow_hidden()
        .text_color(p.alias_label_primary)
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down_out(move |event, window, cx| {
            press::dismissed(MODEL_MENU, event.position);
            let _ = outside.update(cx, |hero, cx| hero.close_model_menu(window, cx));
        })
        .children(body)
}

fn divider(cx: &App) -> AnyElement {
    div()
        .flex_none()
        .h(px(1.0))
        .bg(cx.theme().palette.alias_border_l1)
        .into_any_element()
}

fn search_row(search: &Search, query: &str, hero: &WeakEntity<Hero>, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let hero = hero.clone();
    text_input_mouse_handlers(div(), search.input.clone())
        .relative()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(10.0))
        .h(px(SEARCH_ROW))
        .pl(px(14.0))
        .pr(px(10.0))
        .cursor_text()
        .text_size(px(13.0))
        .line_height(px(17.0))
        .text_color(p.alias_label_primary)
        .child(
            icon("search-outline")
                .size(15.0)
                .color(p.alias_label_caption),
        )
        .child(div().flex_1().min_w_0().child(search.input.clone()))
        .when(!query.is_empty(), |row| {
            row.child(
                div()
                    .id("model-search-clear")
                    .flex_none()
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
        .mx(px(8.0))
        .mt(px(6.0))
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

/// The warnings and the scrolling model list.
fn list(view: &View, state: &ModelMenu, hero: &WeakEntity<Hero>, cx: &App) -> Vec<AnyElement> {
    let p = cx.theme().palette;
    let mut body = Vec::new();
    if let Some(error) = &state.error {
        let text = copy("error.action", cx).replace("{message}", error);
        body.push(warning(0, text, true, hero, cx));
    }
    let Some(catalog) = view.catalog else {
        if state.error.is_none() {
            body.push(div().px(px(8.0)).child(note(copy("status.loading", cx), cx)).into_any_element());
        }
        return body;
    };
    for (at, failure) in catalog.failures.iter().enumerate() {
        let text = copy("warning.groupLoad", cx)
            .replace("{name}", &provider_name(&failure.id, &failure.name, cx))
            .replace("{message}", &failure.message);
        body.push(warning(at + 1, text, false, hero, cx));
    }
    if view.sections.is_empty() {
        let key = if catalog.groups.is_empty() {
            "empty.models"
        } else {
            "search.empty"
        };
        body.push(div().px(px(8.0)).child(note(copy(key, cx), cx)).into_any_element());
        return body;
    }
    let all = view.all();
    let picks = view.picks();
    let highlighted = view.highlighted(&picks, state.active);
    let sizes: Vec<_> = view.sections.iter().map(|section| section.rows.len()).collect();
    let (tops, height) = group_tops(&sizes);
    let viewport = height.min(list_max(ROOM.get().1));
    let offset = -f32::from(state.scroll.offset().y);
    // Where a list that became shorter will be scrolled to.
    let seen = offset.min(height - viewport);
    let mut index = 0;
    let mut groups = Vec::with_capacity(sizes.len());
    for (at, section) in view.sections.iter().enumerate() {
        let top = tops[at];
        let end = top + HEADING + ROW * sizes[at].max(1) as f32;
        let stuck = top < offset && end > offset;
        let heading = div()
            .h(px(HEADING))
            .flex()
            .items_end()
            .gap(px(6.0))
            .px(px(10.0))
            .pb(px(6.0))
            .text_size(px(11.0))
            .line_height(px(14.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.alias_label_tertiary)
            .when(stuck, |heading| heading.bg(heading_fill(cx)))
            .map(|heading| match section.group {
                None => heading
                    .child(
                        svg()
                            .path("picker/star-filled.svg")
                            .flex_none()
                            .size(px(12.0))
                            .text_color(star()),
                    )
                    .child(picker_copy("favorites", cx)),
                Some(group) => {
                    let provider = &all[group];
                    let name = provider_name(&provider.id, &provider.name, cx);
                    heading
                        .child(super::provider_logo::mark(
                            &provider.id,
                            &name,
                            12.0,
                            p.alias_label_tertiary.into(),
                            cx,
                        ))
                        .child(name)
                }
            });
        // Hundreds of models are common, and a frame has time for the rows in sight.
        let built = rows_between(seen - top - HEADING, seen + viewport - top - HEADING, section.rows.len());
        let mut rows = div()
            .flex()
            .flex_col()
            .pt(px(ROW * built.start as f32))
            .pb(px(ROW * (section.rows.len() - built.end) as f32));
        if section.rows.is_empty() {
            rows = rows.child(
                div()
                    .h(px(ROW))
                    .flex()
                    .items_center()
                    .px(px(10.0))
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(p.alias_label_tertiary)
                    .child(super::codex::t(cx, "modelsHidden")),
            );
        }
        for (at, &(group, model)) in section.rows.iter().enumerate().take(built.end).skip(built.start) {
            let index = index + at;
            let pick = &picks[index];
            rows = rows.child(model_row(
                index,
                &all[group],
                &all[group].models[model],
                view.in_use(pick),
                highlighted == Some(index),
                state.favorites.contains(pick),
                pick,
                hero,
                cx,
            ));
        }
        index += section.rows.len();
        groups.push(
            div()
                .flex_none()
                .when(at > 0, |group| group.mt(px(GROUP_GAP)))
                .child(super::sticky::sticky(heading, rows))
                .into_any_element(),
        );
    }
    body.push(scroller(state, height, groups, cx));
    body
}

/// A model with its provider's mark and name, and its favourite star.
#[allow(clippy::too_many_arguments)]
fn model_row(
    index: usize,
    provider: &ModelProvider,
    model: &ModelOption,
    selected: bool,
    active: bool,
    favorite: bool,
    pick: &Pick,
    hero: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let provider_label = provider_name(&provider.id, &provider.name, cx);
    let choose = {
        let (pick, hero) = (pick.clone(), hero.clone());
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            cx.stop_propagation();
            let _ = hero.update(cx, |hero, cx| hero.pick_model(pick.clone(), false, window, cx));
        }
    };
    let star_click = {
        let (pick, hero) = (pick.clone(), hero.clone());
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            cx.stop_propagation();
            let _ = hero.update(cx, |hero, cx| hero.star_model(pick.clone(), window, cx));
        }
    };
    let follow = {
        let hero = hero.clone();
        move |_: &gpui::MouseMoveEvent, window: &mut Window, cx: &mut App| {
            if !active {
                let _ = hero.update(cx, |hero, cx| {
                    hero.model_menu.active = Some(index);
                    hero.refresh_model_menu(window, cx);
                });
            }
        }
    };
    div()
        .id(("model-option", index))
        .group("model-row")
        .flex()
        .flex_none()
        .items_center()
        .gap(px(10.0))
        .h(px(ROW))
        .pl(px(10.0))
        .pr(px(6.0))
        .rounded(px(10.0))
        .cursor_pointer()
        .when(selected, |row| row.bg(p.alias_interactive_bg_active))
        .when(active && !selected, |row| row.bg(p.alias_interactive_bg_hover))
        .on_mouse_move(follow)
        .on_click(choose)
        .child(super::provider_logo::mark(
            &provider.id,
            &provider_label,
            16.0,
            p.alias_label_secondary.into(),
            cx,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(1.0))
                .child(
                    truncated(model.name.clone())
                        .text_size(px(14.0))
                        .line_height(px(18.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.alias_label_primary),
                )
                .child(
                    truncated(provider_label)
                        .text_size(px(12.0))
                        .line_height(px(15.0))
                        .text_color(p.alias_label_tertiary),
                ),
        )
        .child(
            div()
                .id(("model-star", index))
                .flex_none()
                .size(px(28.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.0))
                .hover(move |style| style.bg(p.alias_interactive_bg_hover))
                .when(!favorite && !active, |button| dsh_ui_prelude::touch::reveal(button, "model-row"))
                .on_click(star_click)
                .child(
                    svg()
                        .path(if favorite {
                            "picker/star-filled.svg"
                        } else {
                            "picker/star.svg"
                        })
                        .size(px(16.0))
                        .text_color(if favorite {
                            star()
                        } else {
                            p.alias_label_caption.into()
                        }),
                ),
        )
        .into_any_element()
}

/// `--dsw-alias-menu-group-header-fill`.
fn heading_fill(cx: &App) -> gpui::Rgba {
    gpui::rgba(if cx.theme().appearance.is_dark() {
        0x3031_36f0
    } else {
        0xf8f9_faf0
    })
}

/// The scrolling list. Along each edge that has rows beyond it, they fade into
/// the picker's own colour.
fn scroller(state: &ModelMenu, height: f32, rows: Vec<AnyElement>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let scrolled = state.scroll.clone();
    let viewport = height.min(list_max(ROOM.get().1));
    let offset = -f32::from(state.scroll.offset().y);
    let shade = gpui::Hsla::from(heading_fill(cx));
    let edge = |top: bool| {
        let (from, to) = (linear_color_stop(shade, 0.0), linear_color_stop(shade.opacity(0.0), 1.0));
        div()
            .absolute()
            .left_0()
            .right_0()
            .h(px(SHADE))
            .map(|edge| if top { edge.top_0() } else { edge.bottom_0() })
            .bg(linear_gradient(if top { 180.0 } else { 0.0 }, from, to))
    };
    div()
        .relative()
        .flex_none()
        .child(
            div()
                .id("model-menu-list")
                .flex()
                .flex_col()
                .h(px(viewport))
                .px(px(8.0))
                .pt(px(LIST_PAD_TOP))
                .pb(px(LIST_PAD_BOTTOM))
                .overflow_hidden()
                .track_scroll(&state.scroll)
                .on_scroll_wheel(move |event, window, cx| {
                    super::wheel::scroll(MODEL_MENU, &scrolled, event, window, cx);
                })
                .children(rows),
        )
        .when(offset > 0.5, |list| list.child(edge(true)))
        .when(offset + viewport < height - 0.5, |list| list.child(edge(false)))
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

/// The toolbar (speed, options, teamwork or ultracode) and the effort
/// slider of a model with reasoning levels.
fn controls(view: &View, state: &ModelMenu, hero: &WeakEntity<Hero>, cx: &App) -> Option<AnyElement> {
    let p = cx.theme().palette;
    let levels = view.levels(cx);
    let mut tools = view
        .codex()
        .map(|caps| caps.tools(&view.model.model, &state.codex, hero, cx))
        .unwrap_or_default();
    if view.team.is_some() {
        tools.push(team_button(view, state, hero, cx));
    }
    if let Some(enabled) = view.ultracode {
        let idle = !state.ultracode_saving && view.team_selectable;
        tools.push(super::ultracode::button(enabled, idle, hero, cx));
    }
    if levels.is_empty() && tools.is_empty() {
        return None;
    }
    let tight = cramped(ROOM.get().1);
    // What the levels that are more than an effort do.
    let gloss = view.codex().and_then(|_| match view.effort()? {
        "ultra" => Some(("codex-ultra", "defaultUltraHint")),
        "persistent" => Some(("codex-persistent", "defaultPersistentHint")),
        _ => None,
    });
    let heading: SharedString = if !levels.is_empty() {
        copy("menu.effort", cx)
    } else if view.team.is_some() {
        cx.t(TEAM, "mode.label").into()
    } else {
        SharedString::default()
    };
    let toolbar = div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(2.0))
        .h(px(super::codex::picker::TOOL))
        .pl(px(CONTROLS_PAD))
        .pr(px(8.0))
        .child(
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .text_size(px(12.0))
                .line_height(px(15.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.alias_label_primary)
                .child(truncated(heading))
                .when_some(gloss, |title, (id, key)| {
                    title.child(
                        hint(id, super::codex::t(cx, key), Side::Top)
                            .delay(300)
                            .max_width(300.0)
                            .live(),
                    )
                }),
        )
        .children(tools);
    let body = div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(if tight { 2.0 } else { 6.0 }))
        .pt(px(if tight { 4.0 } else { 8.0 }))
        .pb(px(if tight { 6.0 } else { 10.0 }))
        .child(toolbar);
    if levels.is_empty() {
        return Some(body.into_any_element());
    }
    let selected = view.level(&levels);
    let tones = levels
        .iter()
        .map(|(id, label)| super::effort_slider::Tone::of(id.as_deref(), label))
        .collect();
    let shown = stop_names(&levels, cx.global::<Catalog>().locale())
        .into_iter()
        .map(|label| super::effort_slider::Level {
            width: super::md::line_width(&label, super::effort_slider::LABEL_SIZE, FontWeight::MEDIUM, cx),
            label,
        })
        .collect();
    let ids: Vec<Option<String>> = levels.into_iter().map(|(id, _)| id).collect();
    let hero = hero.clone();
    let pick: Rc<dyn Fn(usize, &mut Window, &mut App)> = Rc::new(move |at, window, cx| {
        if let Some(effort) = ids.get(at) {
            let _ = hero.update(cx, |hero, cx| hero.slide_effort(effort.clone(), window, cx));
        }
    });
    Some(
        body.child(div().px(px(CONTROLS_PAD)).child(super::effort_slider::effort_slider(
            shown,
            tones,
            selected,
            card_width(ROOM.get().0) - 2.0 * CONTROLS_PAD,
            p.alias_label_primary.into(),
            p.alias_label_tertiary.into(),
            p.alias_interactive_bg_hover.into(),
            gpui::Hsla::from(p.alias_label_dimmed).opacity(0.25),
            if cx.theme().appearance.is_dark() { super::effort_slider::Ground::Dark } else { super::effort_slider::Ground::Light },
            pick,
        )))
        .into_any_element(),
    )
}

impl Hero {
    /// Applies an effort level from the slider and keeps the Effort pane open,
    /// so the user can keep sliding.
    fn slide_effort(&mut self, effort: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.with_model_view(|view| (view.model.provider.clone(), view.model.model.clone()));
        if let Some((provider, model)) = current {
            self.select_model(provider, model, effort, window, cx);
        }
        cx.notify();
    }

    /// The menu state the composer paints.
    pub(super) fn model_menu_view(&self) -> ModelMenu {
        ModelMenu {
            quota: self.quota.clone(),
            claude_usage: self.settings.claude_code.usage.clone(),
            claude_usage_mode: self.claude_usage_mode,
            codex: self.turn.codex_picker.clone(),
            team: self.team_mode(),
            team_saving: self.team_saving(),
            ultracode: self.ultracode_mode(),
            ultracode_saving: self.ultracode_saving(),
            // A draft has no projections yet; `choose_team` creates its
            // Session and applies the choice once it exists.
            team_selectable: self.turn.session.is_none()
                || self.turn.projections.borrow().model_selection.is_some(),
            label_scope: self.permission.label_scope(),
            awaiting_model: self.turn.session.is_some() && !self.turn.limits_settled(),
            projection_failed: self.turn.session.is_some() && self.permission.projection_failed(),
            ..self.model_menu.clone()
        }
    }

    /// Agent teamwork of the shown Session. Only root Sessions have the
    /// projection, and outside a draft the row exists only while it does
    /// (`TeamModeToggle.tsx:38-44`) or a change to it is on its way.
    fn team_mode(&self) -> Option<bool> {
        // The Session is created lazily (on first send, a model pick or this
        // switch), so a draft shows the choice it will apply on creation. Do
        // not drop this branch to match the original's projection-only rule:
        // its draft is already a blank Session with the projection.
        let session = self.turn.session.as_deref();
        let child = session.is_some_and(|session| self.subagents.root_of(session).is_some());
        let mode = match session {
            None => Some(self.turn.pending_team.unwrap_or_else(|| self.team_default())),
            // A change shows at once and stands until the saved state has been
            // read again, so the older one never shows in between.
            Some(session) => {
                self.team_changes.target(session).or_else(|| {
                    self.turn.projections.borrow().agent_team.as_ref().map(|team| team.enabled)
                })
            }
        };
        team_row_visible(session.is_none(), !child, mode.is_some()).then_some(mode)?
    }

    fn refresh_model_menu(&self, window: &Window, cx: &mut Context<Self>) {
        cx.defer_in(window, |hero, window, cx| hero.sync_composer(window, cx));
        cx.notify();
    }

    pub(super) fn open_model_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.model_menu.focus.is_none() {
            self.model_menu.focus = Some(cx.focus_handle());
        }
        if let Some(session) = &self.turn.session
            && self.subagents.address_of(session).is_some()
        {
            return;
        }
        self.yield_trigger(window, cx);
        self.sync_codex_choices(window, cx);
        self.model_menu.before = window.focused(cx);
        self.show_picker(window, cx);
        self.load_model_names(window, cx);
    }

    pub(super) fn close_model_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.turn.codex_picker.expanded = false;
        motion::forget(super::codex::picker::SHEET);
        self.model_menu.shown = false;
        self.model_menu.active = None;
        self.model_menu.search = None;
        self.model_menu.query.clear();
        if let Some(focus) = self.model_menu.before.take() {
            focus.focus(window);
        }
        self.sync_composer(window, cx);
        cx.notify();
    }

    /// Open the picker on the model in use, with the keyboard in its search field.
    fn show_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The start page's draft, and the chip with it, stays where it is.
        let stays = self.turn.session.is_none() && !self.turn.draft.is_empty();
        let closes = stays && self.touch_keyboard.open(window.viewport_size());
        self.model_menu.page.set(if closes { self.touch_keyboard.tallest() } else { 0.0 });
        let menu = &mut self.model_menu;
        menu.shown = true;
        menu.active = None;
        menu.query.clear();
        menu.scroll = ScrollHandle::new();
        menu.bar = Scrollbar::default();
        menu.favorites = load_favorites();
        if self.turn.selecting_model == 0 {
            super::effort_slider::clear_pending();
        }
        super::effort_slider::place();
        let placeholder = copy("search.placeholder", cx).to_string();
        let input = cx.new(|cx| {
            let mut input = TextInput::new("", 13.0, window, cx);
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
        self.reveal_in_use();
        self.sync_composer(window, cx);
        cx.notify();
    }

    /// Scroll the list to the model in use.
    fn reveal_in_use(&self) {
        let at = self
            .with_model_view(|view| view.highlighted(&view.picks(), None))
            .flatten();
        self.reveal_model(at);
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
                        // The picker opened before the catalog had rows.
                        if first && this.model_menu.shown {
                            this.reveal_in_use();
                        }
                        this.save_sidebar_snapshot(cx);
                    }
                    Err(error) => {
                        log::warn!("{error}");
                        this.model_menu.error = Some(error);
                    }
                }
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

    /// Provider and id of the model the next message goes to.
    pub(super) fn chosen_model(&self) -> Option<(String, String)> {
        self.with_model_view(|view| (view.model.provider.clone(), view.model.model.clone()))
    }

    fn search_models(&mut self, query: String, window: &Window, cx: &mut Context<Self>) {
        self.model_menu.query = query;
        self.turn.codex_picker.expanded = false;
        self.model_menu.active = Some(0);
        self.model_menu.scroll.set_offset(point(px(0.0), px(0.0)));
        self.refresh_model_menu(window, cx);
    }

    fn reveal_model(&self, index: Option<usize>) {
        let Some(index) = index else { return };
        let Some((top, height)) = self.with_model_view(|view| {
            let sizes: Vec<_> = view.sections.iter().map(|section| section.rows.len()).collect();
            let (_, height) = group_tops(&sizes);
            (row_top(&sizes, index), height)
        }) else {
            return;
        };
        let offset = -f32::from(self.model_menu.scroll.offset().y);
        let next = revealed(offset, top, list_max(ROOM.get().1).min(height));
        self.model_menu.scroll.set_offset(point(px(0.0), px(-next)));
    }

    /// Keys of the open menu and its dialog. Returns whether the key was used;
    /// unused keys are text for the search field.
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
        if !self.model_menu.shown {
            return false;
        }
        let (picks, highlighted, levels, level) = self
            .with_model_view(|view| {
                let picks = view.picks();
                let at = view.highlighted(&picks, self.model_menu.active);
                let levels: Vec<Option<String>> =
                    view.levels(cx).into_iter().map(|(id, _)| id).collect();
                let level = view.level(&view.levels(cx));
                (picks, at, levels, level)
            })
            .unwrap_or_default();
        match key {
            "escape" if self.turn.codex_picker.expanded => self.open_codex_options(false, window, cx),
            "escape" => self.close_model_menu(window, cx),
            "tab" if modifiers.shift => self.close_model_menu(window, cx),
            // With an empty search field the side arrows move the effort
            // slider; with text in it they move the caret.
            "left" | "right" | "home" | "end"
                if self.model_menu.query.is_empty() && !levels.is_empty() =>
            {
                let count = levels.len();
                let current = super::effort_slider::pending()
                    .filter(|at| *at < count)
                    .unwrap_or(level);
                let next = match key {
                    "left" => current.saturating_sub(1),
                    "right" => (current + 1).min(count - 1),
                    "home" => 0,
                    _ => count - 1,
                };
                if next != current {
                    super::effort_slider::set_pending(next);
                    self.slide_effort(levels[next].clone(), window, cx);
                }
            }
            "up" | "down" | "tab" if !picks.is_empty() => {
                let count = picks.len();
                let next = match (highlighted, key) {
                    (None, "up") => count - 1,
                    (None, _) => 0,
                    (Some(at), "up") => (at + count - 1) % count,
                    (Some(at), _) => (at + 1) % count,
                };
                self.turn.codex_picker.expanded = false;
                self.model_menu.active = Some(next);
                self.reveal_model(Some(next));
                self.sync_composer(window, cx);
                cx.notify();
            }
            // Enter takes the highlighted model and closes the picker.
            "enter" => match highlighted.and_then(|at| picks.get(at)) {
                Some(pick) => self.pick_model(pick.clone(), true, window, cx),
                None => self.close_model_menu(window, cx),
            },
            _ => return false,
        }
        true
    }

    /// Use `pick`. A click keeps the picker open so its effort can be set
    /// next; Enter closes it.
    fn pick_model(&mut self, pick: Pick, close: bool, window: &mut Window, cx: &mut Context<Self>) {
        let in_use = self
            .with_model_view(|view| view.in_use(&pick))
            .unwrap_or_default();
        if close {
            self.close_model_menu(window, cx);
        } else {
            self.model_menu.active = None;
        }
        self.turn.codex_picker.expanded = false;
        if !in_use {
            self.select_model(pick.provider, pick.model, None, window, cx);
        }
        self.sync_composer(window, cx);
        cx.notify();
    }

    /// Another window starred or unstarred a model.
    pub(super) fn reload_favorite_models(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.model_menu.favorites = load_favorites();
        if self.model_menu.shown {
            self.model_menu.active = None;
            self.refresh_model_menu(window, cx);
        }
    }

    /// Star or unstar a model; favourites persist across launches.
    fn star_model(&mut self, pick: Pick, window: &mut Window, cx: &mut Context<Self>) {
        toggle_favorite(&mut self.model_menu.favorites, pick);
        save_favorites(&self.model_menu.favorites);
        self.model_menu.active = None;
        self.refresh_model_menu(window, cx);
    }

    /// Change Agent teamwork; leaving it once a turn has run asks first.
    fn choose_team(&mut self, enabled: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.team_saving() {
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
            Some(session) if team_needs_confirmation(enabled, used) => {
                self.close_model_menu(window, cx);
                self.model_menu.disable = Some(Disable {
                    session,
                    saving: false,
                    error: None,
                });
                cx.notify();
            }
            Some(session) => self.save_team(session, enabled, true, window, cx),
            None => {
                self.turn.pending_team = Some(enabled);
                self.ensure_composer_session(window, cx);
                self.sync_composer(window, cx);
                cx.notify();
            }
        }
    }

    pub(super) fn leave_team_confirmation(&mut self) {
        self.model_menu.disable = None;
    }

    /// Whether the open chat's teamwork save is in flight.
    pub(super) fn team_saving(&self) -> bool {
        self.turn.session.as_deref()
            .is_some_and(|id| self.team_changes.in_flight(id).is_some())
    }

    /// Save a Session's teamwork value. One the person has `chosen` becomes the
    /// default of new chats as well.
    pub(super) fn save_team(
        &mut self,
        session: String,
        enabled: bool,
        chosen: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(version) = self.team_changes.start(&session, enabled) else { return };
        cx.spawn_in(window, async move |this, cx| {
            let result = transport::call(
                "agentTeams/setEnabled",
                json!({ "agentId": &session, "enabled": enabled }),
            )
            .await;
            let _ = this.update_in(cx, |hero, window, cx| {
                hero.finish_team_save(&session, version, chosen, result, window, cx);
            });
        })
        .detach();
        self.sync_composer(window, cx);
        cx.notify();
    }

    pub(super) fn finish_team_save(
        &mut self,
        session: &str,
        version: u64,
        chosen: bool,
        result: Result<(), String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let saved = result.is_ok();
        let Some(enabled) = self.team_changes.finish(session, version, saved) else { return };
        if let Err(error) = &result {
            log::warn!("agentTeams/setEnabled: {error}");
        } else if chosen {
            self.save_team_default(version, enabled, window, cx);
        }
        if self.turn.session.as_deref() != Some(session) {
            return;
        }
        let dialog = self.model_menu.disable.as_mut().filter(|dialog| dialog.session == session);
        match (result, dialog) {
            (Ok(()), Some(_)) => self.model_menu.disable = None,
            (Ok(()), None) => {}
            (Err(error), Some(dialog)) => {
                dialog.saving = false;
                dialog.error = Some(error);
            }
            (Err(error), None) => {
                let text = cx.t_with(TEAM, "mode.failed", &[("message", &error)]);
                self.show_composer_toast(text, window, cx);
            }
        }
        self.resume_after_setting_save(saved, window, cx);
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
                let Some(dialog) = hero.model_menu.disable.as_mut().filter(|dialog| {
                    !dialog.saving && hero.turn.session.as_deref() == Some(dialog.session.as_str())
                }) else {
                    return;
                };
                dialog.saving = true;
                dialog.error = None;
                let session = dialog.session.clone();
                hero.save_team(session, false, true, window, cx);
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
    use dsh_client_ui_core::locale::{Locale, MessageCatalog};

    fn reasoning(default_effort: Option<&str>, efforts: &[(&str, &str)]) -> ModelReasoning {
        ModelReasoning {
            default_effort: default_effort.map(str::to_owned),
            efforts: efforts
                .iter()
                .map(|(id, name)| ModelEffort {
                    id: (*id).to_owned(),
                    name: (*name).to_owned(),
                })
                .collect(),
        }
    }

    #[test]
    fn the_composer_caption_shows_the_saved_effort_over_the_provider_default() {
        let info = reasoning(Some("low"), &[("low", "Low"), ("high", "High")]);
        assert_eq!(caption_effort(Some("high"), Some(&info)), Some("high"));
        assert_eq!(caption_effort(None, Some(&info)), Some("low"));
        assert_eq!(caption_effort(None, None), None);
        assert_eq!(caption_effort_name("high", &info), "High");
        // A level the catalog dropped keeps its saved id rather than vanishing.
        assert_eq!(caption_effort_name("ultra", &info), "ultra");
    }

    #[test]
    fn the_provider_default_row_exists_only_without_a_model_default() {
        let none = reasoning(None, &[("low", "Low"), ("high", "High")]);
        assert_eq!(
            effort_choices(&none, "Provider default"),
            vec![
                (None, "Provider default".to_owned()),
                (Some("low".to_owned()), "Low".to_owned()),
                (Some("high".to_owned()), "High".to_owned()),
            ]
        );
        let some = reasoning(Some("low"), &[("low", "Low"), ("high", "High")]);
        assert_eq!(
            effort_choices(&some, "Provider default"),
            vec![
                (Some("low".to_owned()), "Low".to_owned()),
                (Some("high".to_owned()), "High".to_owned()),
            ]
        );
        let empty = reasoning(None, &[]);
        assert_eq!(
            effort_choices(&empty, "Provider default"),
            vec![(None, "Provider default".to_owned())]
        );
        assert!(effort_choices(&reasoning(Some("low"), &[]), "x").is_empty());
    }

    #[test]
    fn the_teamwork_row_shows_only_on_root_sessions_with_the_projection() {
        assert!(team_row_visible(false, true, true));
        // A subagent never shows it, and neither does a Session without the
        // `agentTeam` projection.
        assert!(!team_row_visible(false, false, true));
        assert!(!team_row_visible(false, true, false));
        assert!(!team_row_visible(false, false, false));
    }

    #[test]
    fn a_draft_composer_shows_the_teamwork_row_before_its_session_exists() {
        // The original's new chat is a blank Session with the projection; a
        // draft here has no Session and no projections until first use.
        assert!(team_row_visible(true, true, false));
    }

    #[test]
    fn a_new_session_gets_the_teamwork_value_its_draft_showed() {
        assert_eq!(team_on_create(Some(true), false, false), Some(true));
        assert_eq!(team_on_create(Some(true), true, false), Some(true));
        assert_eq!(team_on_create(Some(false), false, true), Some(false));
        // The Host gives a new Session the default itself.
        assert_eq!(team_on_create(None, false, false), None);
        assert_eq!(team_on_create(None, false, true), None);
        // The draft showed the default; a reused blank may have another value.
        assert_eq!(team_on_create(None, true, false), Some(false));
        assert_eq!(team_on_create(None, true, true), Some(true));
    }

    #[test]
    fn a_sent_toggle_value_stands_in_until_its_own_acknowledged_read() {
        let mut changes = ToggleChanges::default();
        let a = changes.start("a", true).unwrap();
        let before_ack = changes.read_mark("a");
        assert_eq!(changes.start("a", false), None, "do not overlap writes to the same toggle");
        assert_eq!(changes.target("b"), None);
        let b = changes.start("b", false).unwrap();
        assert_eq!(changes.finish("a", a, true), Some(true));
        assert_eq!(changes.finish("b", b, true), Some(false));
        changes.settle("a", before_ack);
        assert_eq!(changes.target("a"), Some(true));
        changes.settle("b", changes.read_mark("b"));
        assert_eq!(changes.target("b"), None);
        assert_eq!(changes.target("a"), Some(true));

        let before_second_save = changes.read_mark("a");
        let newer = changes.start("a", false).unwrap();
        assert_eq!(changes.finish("a", a, false), None);
        assert_eq!(changes.finish("a", newer, true), Some(false));
        changes.settle("a", before_second_save);
        assert_eq!(changes.target("a"), Some(false));
        changes.settle("a", changes.read_mark("a"));
        assert!(changes.sessions.is_empty());
    }

    #[test]
    fn turning_teamwork_off_after_use_asks_first() {
        assert!(team_needs_confirmation(false, true));
        assert!(!team_needs_confirmation(false, false));
        assert!(!team_needs_confirmation(true, true));
        assert!(!team_needs_confirmation(true, false));
    }

    #[test]
    fn the_card_sits_eight_pixels_above_the_trigger_inside_a_twelve_pixel_margin() {
        // `ModelSelect.module.css:230-240` pins the card to the trigger's top
        // edge + 8px and `Menu`-style 12px window margins.
        assert_eq!(MENU_GAP, 8.0);
        assert_eq!(WINDOW_MARGIN, 12.0);
        // The picker card fits a 12px-margined window down to 384px wide.
        assert!(CARD_WIDTH + 2.0 * WINDOW_MARGIN <= 384.0);
    }

    #[test]
    fn only_the_rows_in_sight_are_built() {
        assert_eq!(rows_between(-34.0, 266.0, 115), 0..9, "the top of the list");
        assert_eq!(rows_between(1000.0, 1300.0, 115), 20..32);
        assert_eq!(rows_between(4900.0, 5200.0, 115), 109..115, "its end");
        assert_eq!(rows_between(-900.0, -600.0, 73), 0..0, "a group further down");
        assert_eq!(rows_between(9000.0, 9300.0, 73), 73..73, "one scrolled past");
        assert_eq!(rows_between(-34.0, 266.0, 2), 0..2);
    }

    #[test]
    fn the_card_shrinks_to_the_room_above_the_chip() {
        // A tall window keeps the full list.
        assert_eq!(list_max(room_above(900.0, (1200.0, 1000.0)).1), LIST_MAX);
        // A short one gives the list what the chrome leaves.
        let room = room_above(400.0, (1200.0, 500.0)).1;
        assert!(cramped(room));
        assert_eq!(list_max(room), room - CARD_CHROME + CONTROLS_SLACK);
        assert!(CARD_CHROME - CONTROLS_SLACK + list_max(room) <= room);
        // The card stays below the window header.
        assert_eq!(room_above(400.0, (1200.0, 500.0)).1, 400.0 - MENU_GAP - HEADER_CLEARANCE);
        // Never fewer than two rows.
        assert_eq!(list_max(100.0), LIST_MIN);
        // On a phone the card goes under a chip that is high up, if there is more
        // room.
        let (high, phone) = ((340.0, 370.0), (393.0, 770.0));
        assert_eq!(room_at(high, phone), (room_above(340.0, phone), false), "a Mac keeps it above");
        dsh_ui_prelude::touch::set(true);
        assert_eq!(room_at(high, phone).1, true);
        assert_eq!(room_at(high, phone).0.1, 770.0 - 370.0 - MENU_GAP - WINDOW_MARGIN);
        assert!(!room_at((680.0, 710.0), phone).1, "at the bottom of a chat");
        assert!(!room_at(high, (393.0, 412.0)).1, "the keyboard is there");
        dsh_ui_prelude::touch::set(false);
        // Narrow windows narrow the card, down to its minimum.
        assert_eq!(card_width(room_above(0.0, (300.0, 0.0)).0), 300.0 - 2.0 * WINDOW_MARGIN);
        assert_eq!(card_width(100.0), CARD_MIN_WIDTH);
    }

    #[test]
    fn the_model_and_team_dictionaries_are_present_in_every_language() {
        for locale in Locale::ALL {
            let catalog = MessageCatalog::new(locale);
            for (namespace, key) in [
                ("model", "menu.model"),
                ("model", "menu.effort"),
                ("model", "effort.providerDefault"),
                ("model", "trigger.loading"),
                ("model", "trigger.fallback"),
                ("model", "search.placeholder"),
                ("model", "empty.models"),
                ("model", "empty.efforts"),
                ("model", "status.loading"),
                ("model", "retry"),
                ("agent-team", "mode.label"),
                ("agent-team", "mode.infoLabel"),
                ("agent-team", "mode.description"),
                ("agent-team", "mode.failed"),
                ("agent-team", "mode.defaultFailed"),
                ("agent-team", "disable.title"),
                ("agent-team", "disable.description"),
                ("agent-team", "disable.warning"),
                ("agent-team", "disable.cancel"),
                ("agent-team", "disable.confirm"),
                ("agent-team", "disable.close"),
            ] {
                assert!(
                    catalog
                        .lookup(namespace, key)
                        .is_some_and(|text| !text.is_empty() && text != key),
                    "{locale:?} is missing {namespace}/{key}"
                );
            }
        }
        let en = MessageCatalog::new(Locale::En);
        assert_eq!(en.lookup("model", "menu.model"), Some("Model"));
        assert_eq!(en.lookup("model", "menu.effort"), Some("Effort"));
        assert_eq!(
            en.lookup("agent-team", "mode.label"),
            Some("Enable agent teamwork")
        );
        assert_eq!(
            en.lookup("agent-team", "mode.infoLabel"),
            Some("About agent teamwork")
        );
        assert_eq!(
            en.lookup("agent-team", "mode.description"),
            Some("Coordinate work and progress across agents with a shared task board for better results on complex tasks, with correspondingly higher token costs.")
        );
    }

    #[test]
    fn rows_are_revealed_with_the_least_movement() {
        let sizes = [2, 6];
        assert_eq!(group_tops(&sizes), (vec![6.0, 126.0], 426.0));
        assert_eq!(row_top(&sizes, 0), 34.0);
        assert_eq!(row_top(&sizes, 2), 154.0);
        assert_eq!(revealed(0.0, 154.0, 300.0), 0.0);
        assert_eq!(revealed(0.0, 374.0, 300.0), 118.0);
        // A row above the view lands just under its sticky heading.
        assert_eq!(revealed(118.0, 34.0, 300.0), 6.0);
    }

    fn providers() -> Vec<ModelProvider> {
        serde_json::from_value(serde_json::json!([
            { "id": "anthropic", "name": "Anthropic", "models": [
                { "id": "claude-opus-5-5", "name": "Claude Opus 5.5", "reasoning": null },
                { "id": "claude-sonnet-5-5", "name": "Claude Sonnet 5.5", "reasoning": null }
            ]},
            { "id": "deepseek-account", "name": "DeepSeek", "models": [
                { "id": "deepseek-v4.1-flash", "name": "DeepSeek V4.1 Flash", "reasoning": null }
            ]}
        ]))
        .expect("providers decode")
    }

    fn pick(provider: &str, model: &str) -> Pick {
        Pick { provider: provider.into(), model: model.into() }
    }

    #[test]
    fn favourites_lead_the_list_and_leave_their_provider_section() {
        let all = providers();
        let favorites = [pick("deepseek-account", "deepseek-v4.1-flash"), pick("gone", "model")];
        let list = sections(&all, "", &favorites);
        assert_eq!(
            list,
            vec![
                Section { group: None, rows: vec![(1, 0)] },
                Section { group: Some(0), rows: vec![(0, 0), (0, 1)] },
            ]
        );
    }

    #[test]
    fn hidden_models_leave_the_list_and_an_empty_provider_says_so() {
        let all: Vec<ModelProvider> = serde_json::from_value(serde_json::json!([
            { "id": "openai-codex", "name": "Codex", "models": [
                { "id": "gpt-a", "name": "A", "reasoning": null },
                { "id": "gpt-b", "name": "B", "reasoning": null }
            ]},
            { "id": "other", "name": "Other", "models": [
                { "id": "gpt-a", "name": "A", "reasoning": null }
            ]}
        ]))
        .expect("providers decode");
        let show = |hidden: &[&str], query: &str| {
            let hidden: Vec<String> = hidden.iter().map(|id| (*id).to_owned()).collect();
            let starred = [pick("openai-codex", "gpt-a")];
            without_hidden(sections(&all, query, &starred), &all, &hidden, query.is_empty())
        };
        let other = Section { group: Some(1), rows: vec![(1, 0)] };
        assert_eq!(
            show(&["gpt-a"], ""),
            vec![Section { group: Some(0), rows: vec![(0, 1)] }, other.clone()]
        );
        assert_eq!(
            show(&["gpt-a", "gpt-b"], ""),
            vec![Section { group: Some(0), rows: vec![] }, other.clone()]
        );
        assert_eq!(show(&["gpt-a", "gpt-b"], "a"), vec![other]);
    }

    #[test]
    fn search_matches_provider_words_then_model_words() {
        let all = providers();
        assert_eq!(
            sections(&all, "anthropic opus", &[]),
            vec![Section { group: Some(0), rows: vec![(0, 0)] }]
        );
        assert_eq!(
            sections(&all, "Anthropic", &[pick("anthropic", "claude-opus-5-5")]),
            vec![Section { group: Some(0), rows: vec![(0, 0), (0, 1)] }]
        );
        assert_eq!(
            sections(&all, "deepseek flash", &[]),
            vec![Section { group: Some(1), rows: vec![(1, 0)] }]
        );
        assert!(sections(&all, "gemini", &[]).is_empty());
    }

    #[test]
    fn starring_twice_removes_a_favourite() {
        let mut favorites = Vec::new();
        toggle_favorite(&mut favorites, pick("anthropic", "claude-opus-5-5"));
        toggle_favorite(&mut favorites, pick("deepseek-account", "deepseek-v4.1-flash"));
        toggle_favorite(&mut favorites, pick("anthropic", "claude-opus-5-5"));
        assert_eq!(favorites, vec![pick("deepseek-account", "deepseek-v4.1-flash")]);
    }

    fn catalog() -> ModelCatalog {
        serde_json::from_value(serde_json::json!({
            "default": { "provider": "deepseek-account", "model": "deepseek-chat" },
            "groups": [{
                "id": "deepseek-account",
                "name": "DeepSeek",
                "models": [{
                    "id": "deepseek-chat",
                    "name": "DeepSeek Chat",
                    "description": "everyday model",
                    "reasoning": {
                        "defaultEffort": "high",
                        "efforts": [{ "id": "high", "name": "High" }]
                    }
                }]
            }],
            "failures": [{
                "id": "local",
                "name": "Local",
                "message": "request failed with apiKey=secret"
            }]
        }))
        .expect("catalog decodes")
    }

    #[test]
    fn cached_catalog_round_trips_picker_entries() {
        let live = catalog();
        let cached = live.cache();
        let restored = ModelCatalog::from_cached(&cached);
        assert_eq!(restored.default.provider, "deepseek-account");
        assert_eq!(restored.default.model, "deepseek-chat");
        assert_eq!(restored.groups.len(), 1);
        assert_eq!(restored.groups[0].id, "deepseek-account");
        assert_eq!(restored.groups[0].name, "DeepSeek");
        let model = &restored.groups[0].models[0];
        assert_eq!(model.id, "deepseek-chat");
        assert_eq!(model.name, "DeepSeek Chat");
        assert_eq!(model.description.as_deref(), Some("everyday model"));
        let reasoning = model.reasoning.as_ref().expect("efforts survive");
        assert_eq!(reasoning.default_effort.as_deref(), Some("high"));
        assert_eq!(reasoning.efforts[0].id, "high");
        assert_eq!(reasoning.efforts[0].name, "High");
        assert!(restored.failures.is_empty());
    }

    #[test]
    fn cached_catalog_never_keeps_provider_failure_text() {
        let cached = catalog().cache();
        let text = serde_json::to_string(&cached).expect("cached catalog encodes");
        assert!(!text.contains("apiKey"));
        assert!(!text.contains("request failed"));
        assert!(!text.contains("failures"));
    }
}
