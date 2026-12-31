//! Composer access-mode row: the trigger and the `Menu`-shaped preset popup.
//!
//! Ported from the installed
//! `@deepseek-ai/dsh-client-ui-permission-presets/src/client/PermissionSelect.tsx`
//! plus `PermissionSelect.module.css` and the shared `Menu` primitive
//! (`Menu.module.css`). Values are quoted with their source line in the port
//! report; the constants below name the ones the code needs more than once.

use dsh_ui_prelude::morph::morph;
use dsh_ui_prelude::menu_style::MenuStyle;
use std::{cell::{Cell, RefCell}, rc::Rc};

use dsh_client_ui_primitives::units::u131a::render::{RiskConfirmationProps, risk_confirmation};
use dsh_ui_prelude::{
    ActiveTheme, Localize,
    components::FocusRing,
    hint::{Side, hint},
    icon,
    metrics::radius,
};
use gpui::{
    AnyElement, App, Bounds, Context, FocusHandle, FontWeight, IntoElement, KeyDownEvent, Pixels,
    SharedString, WeakEntity, Window, div, prelude::*, px,
};
use dsh_client_ui_settings_general::units::u158b::general_controls::GeneralControlIntent;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Hero, transport};

const NS: &str = "permission.access";
const FULL: &str = "danger-full-access";
const AUTO: &str = "auto";

/// `PermissionSelect.module.css:1-30` — trigger box.
const TRIGGER_HEIGHT: f32 = 28.0;
/// `PermissionSelect.module.css:6` — `max-width: 220px`.
const TRIGGER_MAX_WIDTH: f32 = 220.0;
/// `PermissionSelect.module.css:8` — `padding: 0 4px 0 8px`.
const TRIGGER_PAD_START: f32 = 8.0;
const TRIGGER_PAD_END: f32 = 4.0;
/// `PermissionSelect.module.css:11` — 13px.
const TRIGGER_TEXT: f32 = 13.0;
/// `PermissionSelect.module.css:12` — 20px.
const TRIGGER_LINE: f32 = 20.0;
/// `PermissionSelect.module.css:54-57` — the 16px artwork renders at 14px here.
const TRIGGER_GLYPH: f32 = 14.0;
/// `Menu.module.css:296-306` — menu icon and check boxes.
const ROW_GLYPH: f32 = 14.0;
const CARD_MIN_WIDTH: f32 = 200.0;
/// `Menu.module.css:37` — `max-width: min(360px, calc(100vw - 24px))`.
const CARD_MAX_WIDTH: f32 = 360.0;
/// `Menu.module.css:58-59` — the window margin the card clamps to.
const WINDOW_MARGIN: f32 = 12.0;
/// `PermissionSelect.module.css:80-92` — the EXP badge.
const BADGE_TEXT: f32 = 8.0;
const BADGE_LINE: f32 = 10.0;

#[derive(Deserialize)]
struct Catalog {
    options: Vec<Preset>,
}

#[derive(Deserialize)]
struct Preset {
    value: String,
    name: String,
    /// Host copy for the option, shown as the trigger's tooltip
    /// (`PermissionSelect.tsx:54-59,179`).
    #[serde(default)]
    description: Option<String>,
}

/// The permission of new sessions while the settings name none.
pub(super) const DEFAULT: &str = "workspace-write";

#[derive(Clone)]
pub(super) struct DisplayMode {
    value: SharedString,
    scope: u64,
}

/// The last painted chip, not a permission used for session actions.
pub(super) type DisplayMemory = Rc<RefCell<Option<DisplayMode>>>;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Projection {
    #[default]
    Waiting,
    Read,
    Failed,
}

#[derive(Clone, Default)]
pub(super) struct Picker {
    options: Option<Rc<Vec<Preset>>>,
    loading: bool,
    pub(super) open: bool,
    confirmation: Option<String>,
    acknowledged: bool,
    pending: Option<String>,
    pub(super) saving: Option<String>,
    projection: Projection,
    scope: u64,
    /// The write succeeded, but reads sent before it can carry the old value.
    confirmed: Option<String>,
    write_revision: u64,
    pub(super) anchor: Rc<Cell<Bounds<Pixels>>>,
    /// The keyboard row of the open menu; `None` before the keyboard entered it.
    active: Option<usize>,
    /// Owns the arrow and Enter keys while the menu is open
    /// (`PermissionSelect.tsx` relies on the Menu primitive's row focus).
    focus: Option<FocusHandle>,
    /// Focus to hand back when the menu closes, so typing returns to the composer.
    before: Option<FocusHandle>,
}

impl Picker {
    #[cfg(test)]
    pub(super) fn trigger_bounds(&self) -> Bounds<Pixels> {
        self.anchor.get()
    }

    pub(super) fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn is_open(&self) -> bool {
        self.open || self.confirmation.is_some()
    }

    /// `PermissionSelect.tsx:103` — `busy = pick !== null || confirmation !== null`.
    fn busy(&self) -> bool {
        self.saving.is_some() || self.confirmation.is_some()
    }

    pub(super) fn dismiss(&mut self) {
        self.open = false;
        self.confirmation = None;
        self.acknowledged = false;
        self.pending = None;
        self.active = None;
        self.before = None;
    }

    pub(super) fn reset(&mut self) {
        self.dismiss();
        self.saving = None;
        self.focus = None;
    }

    /// Opening a different stored chat or starting a new draft gets a fresh
    /// label. Allocating the draft's session does not leave this scope.
    pub(super) fn enter_chat(&mut self) {
        self.reset();
        self.scope = self.scope.wrapping_add(1);
        self.projection = Projection::Waiting;
        self.confirmed = None;
    }

    pub(super) fn label_scope(&self) -> u64 {
        self.scope
    }

    pub(super) fn projection_failed(&self) -> bool {
        self.projection == Projection::Failed
    }

    pub(super) fn projection_request(&self) -> u64 {
        self.write_revision
    }

    pub(super) fn projection_answer(&mut self, revision: u64, success: bool) -> bool {
        let phase = if success { Projection::Read } else { Projection::Failed };
        let changed = std::mem::replace(&mut self.projection, phase) != phase;
        if success && revision == self.write_revision {
            self.confirmed = None;
        }
        if !success {
            self.open = false;
            self.active = None;
        }
        changed
    }

    pub(super) fn initial_follow_failed(&mut self) {
        if self.projection == Projection::Waiting {
            self.projection_answer(self.write_revision, false);
        }
    }

    fn confirm_write(&mut self, value: String) {
        self.write_revision = self.write_revision.wrapping_add(1);
        self.confirmed = Some(value);
    }

    pub(super) fn display(
        &self, session: bool, own: Option<&str>, default: Option<&str>, last: &DisplayMemory,
    ) -> Option<DisplayMode> {
        if session && self.projection == Projection::Failed {
            return None;
        }
        let mode = self.saving.as_deref().or(self.pending.as_deref()).or(self.confirmed.as_deref())
            .or(own).or_else(|| (!session).then(|| default.unwrap_or(DEFAULT)));
        let last = last.borrow();
        if let Some(mode) = mode {
            let value = last.as_ref().filter(|last| last.value.as_ref() == mode)
                .map_or_else(|| SharedString::from(mode.to_owned()), |last| last.value.clone());
            Some(DisplayMode { value, scope: self.scope })
        } else if self.projection == Projection::Waiting {
            last.clone()
        } else {
            None
        }
    }

    pub(super) fn menu_value<'a>(&self, session: bool, own: Option<&'a str>, default: Option<&'a str>) -> Option<&'a str> {
        if !session {
            Some(default.unwrap_or(DEFAULT))
        } else if self.projection == Projection::Read && self.confirmed.is_none() {
            own
        } else {
            None
        }
    }
}

pub(super) fn presentation(value: &str) -> (Option<&'static str>, Option<&'static str>) {
    match value {
        "read-only" => (Some("permission-read-only"), Some("preset.readOnly")),
        "workspace-write" => (
            Some("permission-workspace-write"),
            Some("preset.workspaceWrite"),
        ),
        FULL => (Some("permission-full-access"), Some("preset.fullAccess")),
        AUTO => (Some("permission-auto-review"), Some("auto.label")),
        _ => (None, None),
    }
}

/// Locale key of the option badge; only the experimental Auto preset has one
/// (`PermissionSelect.tsx:49-51`).
fn badge_key(value: &str) -> Option<&'static str> {
    (value == AUTO).then_some("auto.badge")
}

fn badge(value: &str, cx: &App) -> Option<SharedString> {
    badge_key(value).map(|key| cx.t(NS, key))
}

/// One label from `namespace`, then from the shared `common` vocabulary, then
/// the key itself — the oracle translator's lookup chain
/// (`client/locale/src/client/index.ts:470-475`).
fn copy_with(
    lookup: impl Fn(&str, &str) -> Option<&'static str>,
    namespace: &str,
    key: &str,
) -> String {
    lookup(namespace, key)
        .or_else(|| lookup("common", key))
        .unwrap_or(key)
        .to_owned()
}

fn copy(cx: &App, namespace: &str, key: &str) -> String {
    let catalog = cx.global::<dsh_ui_prelude::Catalog>();
    copy_with(|ns, key| catalog.lookup(ns, key), namespace, key)
}

/// Which risk dialog a permission gate shows. The composer picker and the
/// Settings row ask the same question from different dictionaries
/// (`PermissionSelect.tsx:153-164` vs `PermissionRow.tsx:107-112`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Gate {
    /// Composer picker: Full access.
    SessionFullAccess,
    /// Composer picker: Auto review.
    SessionAutoReview,
    /// Settings → General → Permission: the default for new sessions.
    SettingsFullAccess,
}

impl Gate {
    /// The namespace the oracle's translator binds for this gate.
    pub(super) fn namespace(self) -> &'static str {
        match self {
            Gate::SessionFullAccess | Gate::SessionAutoReview => NS,
            Gate::SettingsFullAccess => "settings.permission",
        }
    }

    /// `(title, description, acknowledge, enable)` keys.
    pub(super) fn keys(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Gate::SessionAutoReview => (
                "auto.confirm.title",
                "auto.confirm.description",
                "auto.confirm.acknowledge",
                "auto.confirm.enable",
            ),
            Gate::SessionFullAccess | Gate::SettingsFullAccess => (
                "confirm.title",
                "confirm.description",
                "confirm.acknowledge",
                "confirm.enable",
            ),
        }
    }

    /// The gate a composer pick opens (`PermissionSelect.tsx:135-139`).
    pub(super) fn for_session_pick(value: &str) -> Option<Self> {
        match value {
            FULL => Some(Gate::SessionFullAccess),
            AUTO => Some(Gate::SessionAutoReview),
            _ => None,
        }
    }

    /// The dialog copy this gate shows, read from the gate's own namespace.
    fn props(self, acknowledged: bool, cx: &App) -> RiskConfirmationProps {
        let (title, description, acknowledge, enable) = self.keys();
        let namespace = self.namespace();
        let text = |key: &str| copy(cx, namespace, key);
        RiskConfirmationProps {
            title: text(title),
            description: text(description),
            acknowledge_label: text(acknowledge),
            confirm_label: text(enable),
            cancel_label: text("confirm.cancel"),
            // The Settings dictionary declares no `close` key, so the shared
            // `common` vocabulary answers it, as the oracle's translator does
            // for every lookup (`client/locale/src/client/index.ts:470-475`).
            close_label: text("close"),
            acknowledged,
            disabled: false,
        }
    }
}

/// Whether applying `value` needs the risk dialog first
/// (`PermissionSelect.tsx:130-139`).
fn needs_confirmation(value: &str) -> bool {
    Gate::for_session_pick(value).is_some()
}

/// `PermissionSelect.tsx:53-59` — the Auto preset's description is locale-owned.
fn description(picker: &Picker, value: &str, cx: &App) -> Option<SharedString> {
    if value == AUTO {
        return Some(cx.t(NS, "auto.description"));
    }
    picker
        .options
        .as_deref()
        .and_then(|options| options.iter().find(|row| row.value == value))
        .and_then(|row| row.description.clone())
        .map(SharedString::from)
}

pub(super) fn label(picker: &Picker, value: &str, cx: &App) -> SharedString {
    match presentation(value).1 {
        Some(key) => cx.t(NS, key),
        None => {
            let name = picker
                .options
                .as_deref()
                .and_then(|options| options.iter().find(|row| row.value == value))
                .map_or(value, |row| row.name.as_str());
            title_case(name).into()
        }
    }
}

/// A preset key such as `my-preset` as a title; other names stay as they are.
fn title_case(name: &str) -> String {
    let key = !name.is_empty()
        && name.split('-').all(|word| {
            !word.is_empty() && word.chars().all(|c| matches!(c, 'a'..='z' | '0'..='9'))
        });
    if !key {
        return name.to_owned();
    }
    let words = name
        .split('-')
        .map(|word| word[..1].to_uppercase() + &word[1..]);
    words.collect::<Vec<_>>().join(" ")
}

/// The row a navigation key moves to. A menu opens with no row marked, and the
/// first arrow enters at the end it comes from (`Menu.tsx`).
fn step_row(at: Option<usize>, count: usize, key: &str) -> Option<usize> {
    let last = count.checked_sub(1)?;
    Some(match (key, at.filter(|at| *at <= last)) {
        ("home", _) | ("down", None) => 0,
        ("end", _) | (_, None) => last,
        ("down", Some(at)) => (at + 1) % count,
        (_, Some(at)) => (at + last) % count,
    })
}

/// One preset row: glyph, label with its optional badge, trailing check.
fn option_row(
    picker: &Picker,
    value: &str,
    selected: bool,
    active: bool,
    owner: &WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let label = label(picker, value, cx);
    let mut copy = div()
        .flex()
        .flex_1()
        .items_center()
        .gap(px(4.0))
        .min_w_0()
        .child(div().min_w_0().truncate().child(label));
    if let Some(badge) = badge(value, cx) {
        copy = copy.child(
            div()
                .flex_none()
                .text_size(px(BADGE_TEXT))
                .line_height(px(BADGE_LINE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.alias_label_tertiary)
                .child(badge),
        );
    }
    let click = {
        let owner = owner.clone();
        let value = value.to_owned();
        move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
            cx.stop_propagation();
            let value = value.clone();
            let _ = owner.update(cx, |hero, cx| {
                hero.choose_permission(value, window, cx);
            });
        }
    };
    div()
        .id(SharedString::from(format!("permission-{value}")))
        .menu_row()
        .text_color(p.alias_label_primary)
        .cursor_pointer()
        .when(active, |row| row.bg(p.alias_interactive_bg_hover))
        .hover(move |style| style.bg(p.alias_interactive_bg_hover))
        .when_some(presentation(value).0, |row, glyph| {
            row.child(icon(glyph).size(ROW_GLYPH).color(p.alias_menu_icon))
        })
        .child(copy)
        .child(super::menu::mark(selected, cx))
        .on_click(click)
        .into_any_element()
}

fn menu(
    picker: &Picker,
    current: Option<&str>,
    owner: WeakEntity<Hero>,
    cx: &App,
) -> Option<AnyElement> {
    let options = picker.options.as_deref().filter(|_| picker.open)?;
    let p = cx.theme().palette;
    let outside = owner.clone();
    let anchor = picker.anchor.clone();
    let body = div()
        .id("permission-menu")
        .occlude()
        .min_w(px(CARD_MIN_WIDTH))
        .max_w(px(CARD_MAX_WIDTH))
        .max_h(px(360.0))
        .overflow_y_scroll()
        .menu_card()
        .backdrop_filter(px(40.0), 1.5)
        .bg(p.menu_surface_fill)
        .shadow(cx.theme().elevation_prominent(p.alias_border_l1))
        .on_mouse_down_out(move |event, window, cx| {
            if !anchor.get().contains(&event.position) {
                let _ = outside.update(cx, |hero, cx| hero.dismiss_permission(window, cx));
            }
        })
        .children(options.iter().enumerate().map(|(at, option)| {
            option_row(
                picker,
                &option.value,
                current == Some(option.value.as_str()),
                picker.active == Some(at),
                &owner,
                cx,
            )
        }));
    #[cfg(test)]
    let body = body.debug_selector(|| "permission-menu-card".to_owned());
    Some(
        div()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .child(
                gpui::deferred(
                    gpui::anchored()
                        .anchor(gpui::Corner::BottomLeft)
                        .snap_to_window_with_margin(px(WINDOW_MARGIN))
                         // The anchor uses layout bounds; a margin would not lift the card.
                         .child(div().pb(px(super::menu::COMPOSER_GAP)).child(super::motion::menu(
                            "permission-menu",
                            div().child(body),
                        ))),
                )
                .with_priority(2),
            )
            .into_any_element(),
    )
}

/// When the glyph replaces the label, name the current mode above the same
/// description. Without a description, show just the localized mode line.
fn trigger_hint(
    icon_only: bool,
    label: &str,
    description: Option<SharedString>,
    catalog: &dsh_ui_prelude::Catalog,
) -> Option<(Option<SharedString>, SharedString)> {
    if !icon_only {
        return description.map(|text| (None, text));
    }
    let mode = catalog.t_with(NS, "mode", &[("name", label)]);
    Some(match description.filter(|text| !text.is_empty()) {
        Some(text) => (Some(mode), text),
        None => (None, mode),
    })
}

/// Composer access-mode trigger. `compact` is the oracle's 460px container
/// query: a trigger that carries a mode glyph drops its label
/// (`PermissionSelect.module.css:68-73`).
pub(super) fn chip(
    display: DisplayMode,
    selected: Option<&str>,
    last: DisplayMemory,
    compact: bool,
    picker: &Picker,
    locked: bool,
    owner: WeakEntity<Hero>,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let value = display.value.as_ref();
    let scope = display.scope;
    let glyph = presentation(value).0;
    let disabled = locked || picker.busy();
    let toggle = owner.clone();
    let anchor = picker.anchor.clone();
    let open = picker.open && !disabled;
    let label = label(picker, value, cx);
    let icon_only = compact && glyph.is_some();
    #[cfg(test)]
    display_tests::observe(value, &label, glyph, icon_only, scope, selected);
    let tip = trigger_hint(
        icon_only,
        &label,
        description(picker, value, cx),
        cx.global::<dsh_ui_prelude::Catalog>(),
    );
    let mut chip = div()
        .id("composer-permission")
        .relative()
        .flex()
        .items_center()
        .gap(px(4.0))
        .h(px(TRIGGER_HEIGHT))
        .max_w(px(TRIGGER_MAX_WIDTH))
        .pl(px(TRIGGER_PAD_START))
        .pr(px(TRIGGER_PAD_END))
        .rounded(px(radius::SM))
        .text_size(px(TRIGGER_TEXT))
        .line_height(px(TRIGGER_LINE))
        .font_weight(FontWeight::MEDIUM);
    if let Some(focus) = picker.focus.clone() {
        chip = chip.track_focus(&focus);
    }
    chip = chip
        .when(!disabled, |chip| {
            chip.cursor_pointer()
                .focus_ring(cx)
                .hover(move |s| s.bg(p.alias_interactive_bg_hover))
                .map(|chip| {
                    let toggle = move |window: &mut Window, cx: &mut App| {
                        let _ = toggle.update(cx, |hero, cx| hero.toggle_permission(window, cx));
                    };
                    let pressed = toggle.clone();
                    // The menu follows the press, as menus of the system do.
                    chip.on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                        pressed(window, cx);
                    })
                    .on_click(move |event, window, cx| {
                        if event.is_keyboard() {
                            toggle(window, cx);
                        }
                    })
                })
        })
        .when_some(glyph, |chip, glyph| {
            chip.child(icon(glyph).size(TRIGGER_GLYPH))
        })
        .when(!icon_only, |chip| {
            chip.child(
                div()
                    .id(gpui::ElementId::Integer(scope))
                    .min_w_0()
                    .truncate()
                    .child(morph("composer-permission-name", label)),
            )
        })
        .child(super::motion::turning_chevron(
            "composer-permission",
            open,
            120,
            TRIGGER_GLYPH,
            p.alias_label_caption,
        ))
        .child(
            gpui::canvas(|_, _, _| (), move |bounds, (), _, _| {
                anchor.set(bounds);
                *last.borrow_mut() = Some(display.clone());
            })
                .absolute()
                .inset_0(),
        );
    if let Some((title, text)) = tip {
        let bubble = hint("permission-tip", text, Side::Top);
        chip = chip.child(match title {
            Some(title) => bubble.title(title),
            None => bubble,
        });
    }
    let keyed = owner.clone();
    chip = chip.on_key_down(move |event: &KeyDownEvent, window, cx| {
        let used = keyed
            .update(cx, |hero, cx| hero.permission_key(event, window, cx))
            .unwrap_or(false);
        if used {
            cx.stop_propagation();
        }
    });
    chip = chip.when_some(
        (!disabled)
            .then(|| menu(picker, selected, owner, cx))
            .flatten(),
        |chip, menu| chip.child(menu),
    );
    // Saving a picked model locks the composer for a moment, which is not to show.
    super::motion::sprung("composer-permission-lock", if disabled { 1.0 } else { 0.0 }, LOCK_FADE, move |t| {
        div()
            .flex()
            .min_w_0()
            .text_color(lock_ink(p.alias_label_secondary, p.alias_label_dimmed, t))
            .child(chip)
            .into_any_element()
    })
}

/// Seconds the trigger takes to grey out when it is locked. The first half of
/// the way, about 0.2 seconds, does not show.
const LOCK_FADE: f32 = 0.8;

/// How grey the trigger is at `t` of the way into the lock.
fn lock_grey(t: f32) -> f32 {
    (t * 2.0 - 1.0).clamp(0.0, 1.0)
}

fn lock_ink(free: gpui::Rgba, locked: gpui::Rgba, t: f32) -> gpui::Rgba {
    let grey = lock_grey(t);
    let part = |from: f32, to: f32| from + (to - from) * grey;
    gpui::Rgba {
        r: part(free.r, locked.r),
        g: part(free.g, locked.g),
        b: part(free.b, locked.b),
        a: part(free.a, locked.a),
    }
}

#[cfg(test)]
mod display_tests;

impl Hero {
    /// Arrow, Enter and Escape handling for the open access menu. Escape is
    /// also handled by the window interceptor; both paths dismiss.
    pub(super) fn permission_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.permission.open && self.permission.confirmation.is_none() {
            return false;
        }
        let key = event.keystroke.key.as_str();
        match key {
            "escape" => {
                self.dismiss_permission(window, cx);
                true
            }
            "up" | "down" | "home" | "end" => {
                let count = self.permission.options.as_deref().map_or(0, Vec::len);
                self.permission.active = step_row(self.permission.active, count, key);
                self.sync_composer(window, cx);
                cx.notify();
                true
            }
            "enter" => {
                let options = self.permission.options.as_deref();
                let row = self.permission.active.and_then(|at| options?.get(at));
                match row.map(|row| row.value.clone()) {
                    Some(value) => self.choose_permission(value, window, cx),
                    None => self.dismiss_permission(window, cx),
                }
                true
            }
            _ => false,
        }
    }

    /// Apply one menu pick. Full access and Auto review ask first
    /// (`PermissionSelect.tsx:130-139`).
    pub(super) fn choose_permission(
        &mut self,
        value: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.session_permission();
        self.dismiss_permission(window, cx);
        if current.as_deref() == Some(value.as_str()) {
            return;
        }
        if needs_confirmation(&value) {
            self.permission.acknowledged = false;
            self.permission.confirmation = Some(value);
            cx.notify();
            return;
        }
        self.queue_permission(value, window, cx);
    }

    pub(super) fn toggle_permission(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.permission.open {
            return self.dismiss_permission(window, cx);
        }
        self.yield_trigger(window, cx);
        self.permission.open = true;
        self.permission.active = None;
        if self.permission.focus.is_none() {
            self.permission.focus = Some(cx.focus_handle());
        }
        if self.permission.before.is_none() {
            self.permission.before = window.focused(cx);
        }
        if let Some(focus) = self.permission.focus.clone() {
            cx.defer_in(window, move |_, window, _| {
                window.focus(&focus);
            });
        }
        if !self.permission.loading {
            self.permission.loading = true;
            cx.spawn_in(window, async move |owner, cx| {
                let result =
                    transport::unary::<Catalog>("permissionPresets/catalog", json!({})).await;
                let _ = owner.update_in(cx, |hero, window, cx| {
                    hero.permission.loading = false;
                    match result {
                        Ok(catalog) => hero.permission.options = Some(Rc::new(catalog.options)),
                        Err(error) => {
                            log::warn!("{error}");
                            hero.permission.open = false;
                        }
                    }
                    hero.sync_composer(window, cx);
                    cx.notify();
                });
            })
            .detach();
        }
        self.sync_composer(window, cx);
        cx.notify();
    }

    pub(super) fn dismiss_permission(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.permission.before.clone();
        let menu_focus = self.permission.focus.clone();
        self.permission.dismiss();
        if let Some(restore) = before
            && window.focused(cx).as_ref() == menu_focus.as_ref()
        {
            restore.focus(window);
        }
        self.sync_composer(window, cx);
        cx.notify();
    }

    /// The permission of the open session, once its projections are here. A
    /// change the Host confirmed counts before they are read again; compared
    /// with the older value, going back at once would not be sent.
    fn session_permission(&self) -> Option<String> {
        self.permission.confirmed.clone().or_else(|| {
            self.turn.projections.borrow().permissions.as_ref()?.current_value.clone()
        })
    }

    /// The permission of new sessions, as far as it is known.
    pub(super) fn shown_permission(&self) -> Option<&String> {
        self.settings.general.permission.as_ref().or(self.cached_permission.as_ref())
    }

    /// Queue the permission the start page shows for the session about to
    /// open, unless a preset was already picked for it.
    pub(super) fn pin_default_permission(&mut self) {
        if self.permission.pending.is_none() {
            let shown = self.shown_permission().map_or(DEFAULT, String::as_str).to_owned();
            self.permission.pending = Some(shown);
        }
    }

    pub(super) fn queue_permission(&mut self, value: String, window: &mut Window, cx: &mut Context<Self>) {
        self.permission.pending = Some(value);
        self.ensure_composer_session(window, cx);
        if !self.turn.snapshot_ready {
            self.sync_composer(window, cx);
        }
        self.dispatch_permission(window, cx);
    }

    pub(super) fn dispatch_permission(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !self.turn.snapshot_ready {
            return;
        }
        let (Some(session), Some(value)) =
            (self.turn.session.clone(), self.permission.pending.take())
        else {
            return;
        };
        if self.session_permission().as_deref() == Some(value.as_str()) {
            return;
        }
        self.permission.saving = Some(value.clone());
        self.sync_composer(window, cx);
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<Value>(
                "commands/execute",
                json!({ "agentId": session, "line": format!("/permission {value}"), "submittedAttachments": [] }),
            ).await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                if hero.turn.session.as_ref() != Some(&session) || hero.permission.saving.as_ref() != Some(&value) {
                    return;
                }
                hero.permission.saving = None;
                match result.and_then(|value| {
                    if value.get("matched").and_then(Value::as_bool) == Some(false)
                        || value.pointer("/result/kind").and_then(Value::as_str) == Some("error")
                    {
                        Err(value.pointer("/result/text").and_then(Value::as_str).unwrap_or("Permission command did not succeed").to_owned())
                    } else {
                        Ok(())
                    }
                }) {
                    Ok(()) => hero.permission.confirm_write(value),
                    Err(error) => log::warn!("{error}"),
                }
                hero.refresh_projections(window, cx);
                hero.send_queued_prompt(window, cx);
                hero.sync_composer(window, cx);
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn permission_confirmation(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let value = self.permission.confirmation.clone()?;
        let gate = Gate::for_session_pick(&value)?;
        let props = gate.props(self.permission.acknowledged, cx);
        let acknowledge = cx.weak_entity();
        let cancel = acknowledge.clone();
        let confirm = acknowledge.clone();
        Some(
            risk_confirmation(
                &props,
                Rc::new(move |checked, _, cx| {
                    let _ = acknowledge.update(cx, |hero, cx| {
                        hero.permission.acknowledged = checked;
                        cx.notify();
                    });
                }),
                Rc::new(move |window, cx| {
                    let _ = cancel.update(cx, |hero, cx| hero.dismiss_permission(window, cx));
                }),
                Rc::new(move |window, cx| {
                    let _ = confirm.update(cx, |hero, cx| {
                        if hero.permission.acknowledged {
                            hero.dismiss_permission(window, cx);
                            hero.queue_permission(value.clone(), window, cx);
                        }
                    });
                }),
                cx,
            )
            .into_any_element(),
        )
    }

    /// The Settings default-permission choice asks the same risk question
    /// before it writes Full access; the reducer holds the pending answer.
    pub(super) fn settings_full_access_confirmation(
        &self,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let confirmation = self.settings.general.permission_confirmation?;
        let props = Gate::SettingsFullAccess.props(confirmation.acknowledged, cx);
        let acknowledge = cx.weak_entity();
        let cancel = acknowledge.clone();
        let confirm = acknowledge.clone();
        Some(
            risk_confirmation(
                &props,
                Rc::new(move |checked, window, cx| {
                    let _ = acknowledge.update(cx, |hero, cx| {
                        hero.general_intent(
                            GeneralControlIntent::SetFullAccessAcknowledged(checked),
                            window,
                            cx,
                        );
                    });
                }),
                Rc::new(move |window, cx| {
                    let _ = cancel.update(cx, |hero, cx| {
                        hero.general_intent(
                            GeneralControlIntent::CancelFullAccessPermission,
                            window,
                            cx,
                        );
                    });
                }),
                Rc::new(move |window, cx| {
                    let _ = confirm.update(cx, |hero, cx| {
                        hero.general_intent(
                            GeneralControlIntent::ConfirmFullAccessPermission,
                            window,
                            cx,
                        );
                    });
                }),
                cx,
            )
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picker(values: &[(&str, &str)]) -> Picker {
        Picker {
            options: Some(Rc::new(
                values
                    .iter()
                    .map(|(value, name)| Preset {
                        value: (*value).to_owned(),
                        name: (*name).to_owned(),
                        description: None,
                    })
                    .collect(),
            )),
            ..Picker::default()
        }
    }

    #[gpui::test]
    fn access_popup_leaves_eight_pixels_at_the_composer_trigger(cx: &mut gpui::TestAppContext) {
        use gpui::{Modifiers, point, size};
        use dsh_ui_prelude::{Appearance, Locale, Theme};

        cx.update(|cx| dsh_ui_prelude::init(cx, Appearance::Dark, Locale::En));
        let (view, cx) = cx.add_window_view(Hero::new);
        let paint = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear();
            });
        };
        for (width, appearance) in [(1250.0, Appearance::Dark), (450.0, Appearance::Light)] {
            for in_chat in [false, true] {
                cx.simulate_resize(size(px(width), px(820.0)));
                view.update_in(cx, |hero, window, cx| {
                    Theme::init(cx, appearance);
                    hero.settings.general.permission = Some(FULL.to_owned());
                    hero.selected_workspace = Some("access-menu-fixture".into());
                    hero.permission = picker(&[(FULL,"Full access"), ("read-only","Read only"), ("workspace-write","Workspace write")]);
                    hero.permission.loading = true; // The fixture supplies the catalog without Host reads.
                    hero.turn = super::super::composer::Turn::new();
                    if in_chat {
                        hero.turn.session = Some("access-popup-fixture".to_owned());
                        hero.receive_session(json!({"type":"snapshot","cursor":1,"hasMore":false,"records":[
                            {"type":"event","event":{"type":"turn/start","seq":0,"time":3000,"data":{"turn":1}}},
                            {"type":"event","event":{"type":"user/message","seq":1,"time":3001,"surfaceOp":"append",
                                "data":{"id":"input","role":"user","source":{"kind":"user"},"content":[{"type":"text","text":"Test the menu"}]}}}
                        ],"projections":{}}), window, cx);
                        hero.turn.projections.borrow_mut().permissions = Some(super::super::chat::Permissions {
                            current_value: Some(FULL.into()),
                        });
                    }
                    hero.sync_composer(window, cx);
                });
                paint(cx);
                let button = view.read_with(cx, |hero, _| hero.permission.anchor.get());
                assert!(button.size.width > px(0.0));
                cx.simulate_click(button.center(), Modifiers::default());
                assert!(view.read_with(cx, |hero, _| hero.permission.open), "clicked the access trigger");
                let now = gpui::Instant::now();
                gpui::at_test_frame(now, || paint(cx));
                gpui::at_test_frame(now + std::time::Duration::from_millis(600), || paint(cx));
                let card = cx.debug_bounds("permission-menu-card").expect("clicked access menu");
                // The composer can finish its home-to-chat flight while the
                // card settles. Compare geometry from the same painted frame.
                let button = view.read_with(cx, |hero, _| hero.permission.anchor.get());
                assert!((card.left() - button.left()).abs() < px(0.01), "width {width}, in chat {in_chat}");
                let gap = button.top() - card.bottom();
                assert!((gap - px(8.0)).abs() < px(0.01), "gap {gap:?}, width {width}, in chat {in_chat}");

                let gap = point(button.left() + px(8.0), button.top() - px(4.0));
                cx.simulate_click(gap, Modifiers::default());
                view.read_with(cx, |hero, _| {
                    assert!(!hero.permission.open, "the gap is outside the card");
                    assert!(hero.permission.confirmation.is_none() && hero.permission.saving.is_none());
                });
            }
        }
    }

    #[gpui::test]
    fn a_tall_access_popup_keeps_the_low_window_margin(cx: &mut gpui::TestAppContext) {
        use gpui::{Modifiers, size};
        use dsh_ui_prelude::{Appearance, Locale};

        cx.update(|cx| dsh_ui_prelude::init(cx, Appearance::Dark, Locale::En));
        let (view, cx) = cx.add_window_view(Hero::new);
        cx.simulate_resize(size(px(900.0), px(420.0)));
        view.update_in(cx, |hero, window, cx| {
            hero.settings.general.permission = Some(FULL.into());
            hero.selected_workspace = Some("low-window-fixture".into());
            hero.permission.loading = true;
            hero.permission.options = Some(Rc::new((0..14).map(|ix| Preset {
                value: format!("preset-{ix}"), name: format!("Preset {ix}"), description: None,
            }).collect()));
            hero.sync_composer(window, cx);
        });
        let paint = |cx: &mut gpui::VisualTestContext| cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear();
        });
        paint(cx);
        let button = view.read_with(cx, |hero, _| hero.permission.anchor.get());
        cx.simulate_click(button.center(), Modifiers::default());
        assert!(view.read_with(cx, |hero, _| hero.permission.open));
        let now = gpui::Instant::now();
        gpui::at_test_frame(now, || paint(cx));
        gpui::at_test_frame(now + std::time::Duration::from_millis(600), || paint(cx));
        let card = cx.debug_bounds("permission-menu-card").expect("tall access menu in a low window");
        assert_eq!(card.top(), px(12.0), "card={card:?}, trigger={button:?}");
        assert!(card.bottom() <= px(408.0), "{card:?}");
    }

    /// A chat taken over for a new one gets the default permission only where
    /// it has another.
    #[gpui::test]
    fn a_permission_the_chat_has_is_not_set_again(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.run_until_parked();
        chat.update_in(cx, |chat, window, cx| {
            chat.turn.session = Some("blank".to_owned());
            chat.turn.snapshot_ready = true;
            chat.turn.projections.borrow_mut().permissions =
                Some(super::super::chat::Permissions { current_value: Some("default".to_owned()) });
            chat.settings.general.permission = Some("default".to_owned());
            chat.pin_default_permission();
            chat.dispatch_permission(window, cx);
            assert!(chat.permission.pending.is_none() && chat.permission.saving.is_none());

            chat.settings.general.permission = Some("read-only".to_owned());
            chat.pin_default_permission();
            chat.dispatch_permission(window, cx);
            assert_eq!(chat.permission.saving.as_deref(), Some("read-only"));
        });
    }

    /// The Host reports no default until one is chosen, and the start page then
    /// shows workspace write; an unused chat left with full access follows it.
    #[gpui::test]
    fn an_unused_chat_with_full_access_gets_the_permission_the_page_shows(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.run_until_parked();
        chat.update_in(cx, |chat, window, cx| {
            assert!(chat.settings.general.permission.is_none());
            for (cached, expected) in [(None, DEFAULT), (Some("read-only"), "read-only")] {
                chat.cached_permission = cached.map(str::to_owned);
                chat.permission.enter_chat();
                chat.turn.session = Some("blank".to_owned());
                chat.turn.snapshot_ready = true;
                chat.turn.projections.borrow_mut().permissions =
                    Some(super::super::chat::Permissions { current_value: Some(FULL.to_owned()) });
                chat.pin_default_permission();
                chat.dispatch_permission(window, cx);
                assert_eq!(chat.permission.saving.as_deref(), Some(expected));
            }

            // A preset picked on the page stays.
            chat.permission.enter_chat();
            chat.permission.pending = Some(FULL.to_owned());
            chat.pin_default_permission();
            assert_eq!(chat.permission.pending.as_deref(), Some(FULL));
        });
    }

    #[gpui::test]
    fn going_back_right_after_a_confirmed_change_is_sent(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (chat, cx) = cx.add_window_view(|window, cx| Hero::new(window, cx));
        cx.run_until_parked();
        chat.update_in(cx, |chat, window, cx| {
            chat.turn.session = Some("open".to_owned());
            chat.turn.snapshot_ready = true;
            chat.turn.projections.borrow_mut().permissions =
                Some(super::super::chat::Permissions { current_value: Some("read-only".to_owned()) });
            // The Host took the change, and the projections still show the value before it.
            chat.permission.confirm_write(FULL.to_owned());
            chat.choose_permission(FULL.to_owned(), window, cx);
            assert!(chat.permission.saving.is_none(), "the chat has it already");
            chat.choose_permission("read-only".to_owned(), window, cx);
            assert_eq!(chat.permission.saving.as_deref(), Some("read-only"));
        });
    }

    #[test]
    fn preset_values_map_to_the_shipped_glyphs_and_copy() {
        assert_eq!(
            presentation("read-only"),
            (Some("permission-read-only"), Some("preset.readOnly"))
        );
        assert_eq!(
            presentation("workspace-write"),
            (Some("permission-workspace-write"), Some("preset.workspaceWrite"))
        );
        assert_eq!(
            presentation("danger-full-access"),
            (Some("permission-full-access"), Some("preset.fullAccess"))
        );
        assert_eq!(
            presentation("auto"),
            (Some("permission-auto-review"), Some("auto.label"))
        );
        // A host-configured preset keeps its name and gets no design glyph.
        assert_eq!(presentation("custom-mode"), (None, None));
    }

    #[test]
    fn host_names_are_title_cased_like_the_oracle() {
        assert_eq!(title_case("my-custom-mode"), "My Custom Mode");
        assert_eq!(title_case("Already Title"), "Already Title");
        assert_eq!(title_case("UPPER-case"), "UPPER-case");
        assert_eq!(title_case(""), "");
    }

    #[test]
    fn only_full_access_and_auto_review_ask_before_applying() {
        assert!(needs_confirmation(FULL));
        assert!(needs_confirmation(AUTO));
        for value in ["read-only", "workspace-write", "custom-mode"] {
            assert!(!needs_confirmation(value), "{value} applies without a dialog");
        }
    }

    #[test]
    fn only_the_auto_option_carries_the_exp_badge() {
        assert_eq!(badge_key(AUTO), Some("auto.badge"));
        for value in ["read-only", "workspace-write", FULL, "custom-mode"] {
            assert_eq!(badge_key(value), None, "{value} has no badge");
        }
    }

    #[test]
    fn the_access_dictionary_matches_the_installed_copy_in_every_language() {
        use dsh_client_ui_core::locale::{Locale, MessageCatalog};
        // `en` and `zh` are the key-set sources; every other language is
        // checked against the same key list (`locales.ts:41-100`).
        let keys = [
            "mode",
            "close",
            "preset.readOnly",
            "preset.workspaceWrite",
            "preset.fullAccess",
            "confirm.title",
            "confirm.description",
            "confirm.acknowledge",
            "confirm.cancel",
            "confirm.enable",
            "auto.label",
            "auto.badge",
            "auto.description",
            "auto.confirm.title",
            "auto.confirm.description",
            "auto.confirm.acknowledge",
            "auto.confirm.enable",
        ];
        for locale in Locale::ALL {
            let catalog = MessageCatalog::new(locale);
            for key in keys {
                let text = catalog.lookup(NS, key);
                assert!(
                    text.is_some_and(|text| !text.is_empty() && text != key),
                    "{locale:?} is missing {NS}/{key}"
                );
            }
        }
        let en = MessageCatalog::new(Locale::En);
        assert_eq!(en.lookup(NS, "preset.readOnly"), Some("Read Only"));
        assert_eq!(en.lookup(NS, "preset.workspaceWrite"), Some("Workspace Write"));
        assert_eq!(en.lookup(NS, "preset.fullAccess"), Some("Full access"));
        assert_eq!(en.lookup(NS, "auto.label"), Some("Auto review"));
        assert_eq!(en.lookup(NS, "auto.badge"), Some("EXP"));
        assert_eq!(en.lookup(NS, "confirm.enable"), Some("Enable Full access"));
        assert_eq!(en.lookup(NS, "auto.confirm.enable"), Some("Enable Auto review"));
        assert_eq!(en.lookup(NS, "mode"), Some("Access mode, current: {name}"));
        let de = MessageCatalog::new(Locale::De);
        assert_eq!(de.lookup(NS, "preset.readOnly"), Some("Nur lesen"));
        // The shipped dictionaries leave the Auto label untranslated outside
        // en/zh/ja (`locales.ts:219-300`).
        assert_eq!(de.lookup(NS, "auto.label"), Some("Auto review"));
    }

    #[test]
    fn compact_hint_names_the_mode_and_keeps_the_description_in_every_locale() {
        use dsh_ui_prelude::{Catalog, Locale};
        for locale in Locale::ALL {
            let catalog = Catalog::new(locale);
            let label = catalog.t(NS, "preset.readOnly");
            let mode = catalog.lookup(NS, "mode").unwrap().replace("{name}", &label);
            let description = SharedString::from("Host description");
            let (title, text) = trigger_hint(true, &label, Some(description.clone()), &catalog).unwrap();
            assert_eq!(title.as_ref().map(SharedString::as_str), Some(mode.as_str()), "{locale:?}");
            assert_eq!(text, description);
            assert_eq!(trigger_hint(true, &label, None, &catalog), Some((None, mode.into())));
        }
    }

    #[test]
    fn visible_permission_labels_keep_the_description_only_hint() {
        let catalog = dsh_ui_prelude::Catalog::new(dsh_ui_prelude::Locale::En);
        let text = catalog.t(NS, "auto.description");
        assert_eq!(trigger_hint(false, "Auto review", Some(text.clone()), &catalog), Some((None, text)));
        assert_eq!(trigger_hint(false, "Custom mode", None, &catalog), None);
    }

    #[test]
    fn a_short_lock_does_not_grey_the_trigger() {
        let mut lock = dsh_client_ui_core::spring::Spring::from_duration(0.0, LOCK_FADE, 0.0);
        lock.set_target(1.0);
        let mut grey = Vec::new();
        for _ in 0..20 {
            lock.step(0.05);
            grey.push(lock_grey(lock.value()));
        }
        assert_eq!(grey[..4], [0.0; 4], "nothing shows in the first 0.2 seconds");
        assert!(grey[19] > 0.95, "a lock of a second is grey: {}", grey[19]);
        assert!(grey.windows(2).all(|pair| pair[1] >= pair[0]));
    }

    #[test]
    fn busy_covers_an_in_flight_pick_and_an_open_confirmation() {
        let mut state = picker(&[("read-only", "read-only")]);
        assert!(!state.busy());
        state.saving = Some("workspace-write".into());
        assert!(state.busy(), "the optimistic pick disables the trigger");
        state.saving = None;
        state.confirmation = Some(FULL.into());
        assert!(state.busy(), "the risk dialog disables the trigger");
        state.dismiss();
        assert!(!state.busy());
        assert_eq!(state.active, None);
    }

    #[test]
    fn the_first_arrow_marks_a_row_and_later_ones_wrap() {
        assert_eq!(step_row(None, 4, "down"), Some(0));
        assert_eq!(step_row(None, 4, "up"), Some(3));
        assert_eq!(step_row(Some(3), 4, "down"), Some(0));
        assert_eq!(step_row(Some(0), 4, "up"), Some(3));
        assert_eq!(step_row(Some(1), 4, "end"), Some(3));
        assert_eq!(step_row(Some(9), 4, "down"), Some(0));
        assert_eq!(step_row(None, 0, "down"), None);
    }

    #[test]
    fn only_full_access_and_auto_review_open_a_gate() {
        assert_eq!(Gate::for_session_pick(FULL), Some(Gate::SessionFullAccess));
        assert_eq!(Gate::for_session_pick(AUTO), Some(Gate::SessionAutoReview));
        for value in ["read-only", "workspace-write", "custom-mode", ""] {
            assert_eq!(Gate::for_session_pick(value), None, "{value} applies at once");
        }
    }

    #[test]
    fn the_settings_row_asks_with_the_settings_permission_copy() {
        use dsh_client_ui_core::locale::{Locale, MessageCatalog};
        let gate = Gate::SettingsFullAccess;
        // `PermissionRow` binds its translator to 'settings.permission'
        // (`PermissionRow.tsx:41`).
        assert_eq!(gate.namespace(), "settings.permission");
        let (title, description, acknowledge, enable) = gate.keys();
        assert_eq!(
            (title, acknowledge, enable),
            ("confirm.title", "confirm.acknowledge", "confirm.enable")
        );
        for locale in Locale::ALL {
            let catalog = MessageCatalog::new(locale);
            for key in [title, description, acknowledge, enable, "confirm.cancel"] {
                let text = catalog.lookup(gate.namespace(), key);
                assert!(
                    text.is_some_and(|text| !text.is_empty() && text != key),
                    "{locale:?} is missing {}/{key}",
                    gate.namespace()
                );
            }
        }
        // The settings dialog asks about new sessions; the composer one about
        // the current task (`locales.ts:35` vs `:73`).
        let en = MessageCatalog::new(Locale::En);
        let settings = en
            .lookup(gate.namespace(), description)
            .expect("settings description");
        let session = en
            .lookup(NS, "confirm.description")
            .expect("current-session description");
        assert!(settings.contains("new sessions"), "{settings}");
        assert!(session.contains("current task"), "{session}");
        assert_eq!(
            en.lookup(gate.namespace(), enable),
            Some("Enable Full access")
        );
    }

    #[test]
    fn the_composer_picker_asks_in_its_own_copy_for_both_gated_presets() {
        use dsh_client_ui_core::locale::{Locale, MessageCatalog};
        for gate in [Gate::SessionFullAccess, Gate::SessionAutoReview] {
            assert_eq!(gate.namespace(), NS);
            let (title, description, acknowledge, enable) = gate.keys();
            for locale in Locale::ALL {
                let catalog = MessageCatalog::new(locale);
                for key in [title, description, acknowledge, enable, "confirm.cancel", "close"] {
                    let text = catalog.lookup(NS, key);
                    assert!(
                        text.is_some_and(|text| !text.is_empty() && text != key),
                        "{locale:?} is missing {NS}/{key}"
                    );
                }
            }
        }
        let en = MessageCatalog::new(Locale::En);
        assert_eq!(
            en.lookup(NS, Gate::SessionAutoReview.keys().0),
            Some("Enable Auto review (experimental)?")
        );
        assert_eq!(
            en.lookup(NS, Gate::SessionAutoReview.keys().3),
            Some("Enable Auto review")
        );
        assert_eq!(
            en.lookup(NS, Gate::SessionFullAccess.keys().0),
            Some("Enable Full access?")
        );
    }


    #[test]
    fn the_label_lookup_falls_through_to_the_shared_vocabulary() {
        use dsh_client_ui_core::locale::{Locale, MessageCatalog};
        // `t` reads the gate's namespace, then `common`, then the key
        // (`client/locale/src/client/index.ts:470-475`). The Settings
        // dictionary has no `close`, so the modal's close label is the shared
        // one in every language.
        for locale in Locale::ALL {
            let catalog = MessageCatalog::new(locale);
            let lookup = |namespace: &str, key: &str| catalog.lookup(namespace, key);
            let close = copy_with(lookup, Gate::SettingsFullAccess.namespace(), "close");
            let shared = copy_with(lookup, "common", "close");
            assert_eq!(close, shared, "{locale:?}");
            assert_ne!(close, "close", "{locale:?} left the key untranslated");
            // A key neither dictionary carries still renders as the key.
            assert_eq!(
                copy_with(lookup, Gate::SettingsFullAccess.namespace(), "no.such.key"),
                "no.such.key"
            );
        }
        let en = MessageCatalog::new(Locale::En);
        assert_eq!(
            copy_with(|ns, key| en.lookup(ns, key), Gate::SettingsFullAccess.namespace(), "close"),
            "Close"
        );
    }

    #[test]
    fn cancelling_a_gate_leaves_the_pick_unapplied() {
        // Cancel, the close control and Escape all close the gate and never
        // select (`PermissionSelect.tsx:143-151`): nothing is queued.
        let mut state = picker(&[("read-only", "read-only")]);
        state.confirmation = Some(FULL.into());
        state.acknowledged = true;
        state.pending = Some(FULL.into());
        state.dismiss();
        assert_eq!(state.confirmation, None);
        assert_eq!(state.pending, None, "cancel queues no permission change");
        assert!(!state.acknowledged, "the checkbox resets for the next gate");
    }
}
