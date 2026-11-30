//! Oracle-exact `settings.general.item` row machinery.
//!
//! The oracle General section is a slot-composed column
//! (`GeneralSection.tsx`): feature packages contribute rows with a stable id,
//! an `order`, and `whileServed`/availability lifetimes, and the section
//! strips only the trailing separator of the column
//! (`GeneralSection.module.css`). This module encodes that roster's ordering
//! and visibility rules plus the exact row geometry of the oracle CSS so the
//! native composition renders the identical column instead of hand-placed
//! approximations.
//!
//! Row-layout provenance:
//! - Toggle rows (`DeveloperToolsRow.module.css`, action-cards
//!   `SettingsRow.module.css`, session-log `UploadRow.module.css` — all three
//!   byte-identical): flex, items-center, justify-between, gap 24, padding
//!   16px 0, border-bottom 0.5px `--dsw-alias-border-l2`; title 14/20;
//!   description margin-top 4, `--dsw-alias-label-secondary`, 12/18.
//! - Selector rows (chat `PreferenceRow.module.css`, desktop-channel row):
//!   flex, items-center, gap 8, padding 16px 0, same separator; text column
//!   flex 1, min-width 0, gap 4, padding-right 48; title 14/22 primary;
//!   description 12/18 `--dsw-alias-label-tertiary`.
//! - `Switch` (`Switch.module.css` + `Switch.tsx`): 36×20 track, 2px padding,
//!   pill radius, `--dsw-alias-border-l3` off / `--dsw-alias-brand-primary`
//!   on; 16×16 circular thumb, `--dsw-alias-switch-thumb` off /
//!   `--dsw-alias-label-primary-foreground` on, translated 16px when on;
//!   disabled is cursor-default at 0.5 opacity; focus-visible outline uses
//!   the shared focus-ring width/color at a 2px offset.

use std::rc::Rc;

use dsh_ui_prelude::gpui::{App, Div, Stateful, Window, prelude::*};
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, FocusRing, Locale, div, icon, px};

use crate::units::u158a::{Dispatch, Gesture, copy};
use crate::units::u158b::general_controls::SwitchWriteLifecycle;

/// Oracle `order` values of the `settings.general.item` contributions, in
/// exactly the spelling of the registering packages. The column sorts by
/// `(order, registration sequence)`.
pub mod item_order {
    pub const PERMISSION: i32 = -20;
    pub const LANGUAGE: i32 = 0;
    pub const APPEARANCE: i32 = 10;
    pub const FONT_SIZE: i32 = 11;
    pub const TRANSCRIPT_VIEW: i32 = 12;
    pub const DEVELOPER_TOOLS: i32 = 15;
    pub const SHORTCUTS: i32 = 16;
    pub const LINK_OPENING: i32 = 17;
    pub const COMPOSER_ENTER: i32 = 20;
    pub const PERFORMANCE_USAGE: i32 = 30;
    pub const ACTION_CARDS: i32 = 40;
    pub const SESSION_LOG_UPLOAD: i32 = 90;
    pub const DESKTOP_UPDATE_CHANNEL: i32 = 95;
    pub const CURRENT_VERSION: i32 = 100;
}

/// Oracle `LinkOpeningRow`: the row renders `null` unless the built-in
/// browser tab is registered (`browserAvailable`). The row never appears in
/// the browser composition, so a native surface matching the oracle browser
/// must gate it on exactly this fact.
pub fn link_opening_row_visible(browser_available: bool) -> bool {
    browser_available
}

/// Oracle `whileServed` lifetime: the action-cards and session-log rows exist
/// only while the Host serves their settings namespace; a composition whose
/// backend does not serve the namespace shows no trace of the row.
pub fn served_row_visible(served_namespaces: impl Fn(&str) -> bool, namespace: &str) -> bool {
    served_namespaces(namespace)
}

/// Settings namespace of the oracle action-cards settings row.
pub const ACTION_CARDS_NAMESPACE: &str = "action-cards";
/// Settings namespace of the oracle session-log upload row.
pub const SESSION_LOG_NAMESPACE: &str = "session-log-deepseek";

/// One row of the projected oracle General column. `id` and `order` are the
/// oracle contribution identity; `visible` already folds the contribution's
/// lifetime rule (served namespaces, browser availability).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneralItemProjection {
    pub id: &'static str,
    pub order: i32,
    pub visible: bool,
}

/// Project the oracle General roster for one composition state. This is the
/// complete ordering/visibility contract of the oracle column: every row the
/// oracle can show appears here exactly once, in oracle order, and rows whose
/// lifetime rule fails are present but invisible so callers can assert the
/// full roster. `served` answers Host namespace serving; `browser_available`
/// is the built-in browser tab registration fact.
pub fn project_general_items(
    served: &dyn Fn(&str) -> bool,
    browser_available: bool,
) -> Vec<GeneralItemProjection> {
    let mut rows = vec![
        GeneralItemProjection {
            id: "permission",
            order: item_order::PERMISSION,
            visible: true,
        },
        GeneralItemProjection {
            id: "language",
            order: item_order::LANGUAGE,
            visible: true,
        },
        GeneralItemProjection {
            id: "appearance",
            order: item_order::APPEARANCE,
            visible: true,
        },
        GeneralItemProjection {
            id: "font-size",
            order: item_order::FONT_SIZE,
            visible: true,
        },
        GeneralItemProjection {
            id: "transcript-view",
            order: item_order::TRANSCRIPT_VIEW,
            visible: true,
        },
        GeneralItemProjection {
            id: "developer-tools",
            order: item_order::DEVELOPER_TOOLS,
            visible: true,
        },
        GeneralItemProjection {
            id: "shortcuts",
            order: item_order::SHORTCUTS,
            visible: true,
        },
        GeneralItemProjection {
            id: "link-opening",
            order: item_order::LINK_OPENING,
            visible: link_opening_row_visible(browser_available),
        },
        GeneralItemProjection {
            id: "composer-enter",
            order: item_order::COMPOSER_ENTER,
            visible: true,
        },
        GeneralItemProjection {
            id: "performance-usage",
            order: item_order::PERFORMANCE_USAGE,
            visible: true,
        },
        GeneralItemProjection {
            id: "action-cards",
            order: item_order::ACTION_CARDS,
            visible: served_row_visible(served, ACTION_CARDS_NAMESPACE),
        },
        GeneralItemProjection {
            id: SESSION_LOG_NAMESPACE,
            order: item_order::SESSION_LOG_UPLOAD,
            visible: served_row_visible(served, SESSION_LOG_NAMESPACE),
        },
        GeneralItemProjection {
            id: "desktop-update-channel",
            order: item_order::DESKTOP_UPDATE_CHANNEL,
            visible: true,
        },
        GeneralItemProjection {
            id: "current-version",
            order: item_order::CURRENT_VERSION,
            visible: true,
        },
    ];
    rows.sort_by_key(|row| row.order);
    rows
}

/// Change callback for a settings switch: receives the requested next state,
/// exactly like the oracle `Switch` `onChange`.
pub type SwitchChange = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// Oracle `Switch` as a fully interactive control: click and Enter/Space
/// request the negated state; a disabled switch ignores input, paints at 0.5
/// opacity, and keeps the default cursor. State is fully controlled — the
/// owner repaints the accepted value; the control itself never optimistically
/// flips.
pub fn switch_control(
    id: impl Into<dsh_ui_prelude::gpui::ElementId>,
    checked: bool,
    disabled: bool,
    on_change: SwitchChange,
    cx: &App,
) -> Stateful<Div> {
    let p = cx.theme().palette;
    let click = on_change.clone();
    let key = on_change;
    let track = div()
        .flex()
        .flex_none()
        .items_center()
        .w(px(36.0))
        .h(px(20.0))
        .p(px(2.0))
        .rounded(px(radius::PILL))
        .bg(if checked {
            p.alias_brand_primary
        } else {
            p.alias_border_l3
        })
        .when(checked, |d| d.justify_end())
        .when(!checked, |d| d.justify_start())
        .child(
            div()
                .size(px(16.0))
                .rounded(px(radius::PILL))
                .bg(if checked {
                    p.alias_label_primary_foreground
                } else {
                    p.alias_switch_thumb
                }),
        );
    let control = div()
        .id(id)
        .flex_none()
        .focusable()
        .tab_index(0)
        .focus_ring(cx)
        .when(disabled, |d| d.cursor_default().opacity(0.5))
        .when(!disabled, |d| {
            d.cursor_pointer()
                .on_click(move |_, window, cx| click(!checked, window, cx))
                .on_key_down(move |event, window, cx| {
                    if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        cx.stop_propagation();
                        key(!checked, window, cx);
                    }
                })
        })
        .child(track);
    control
}

/// Oracle `GeneralSection`: one flat full-width column. There are no group
/// headings, nested cards, or horizontal padding at this layer; contributed
/// rows own their own chrome and separators. Callers pass rows in
/// [`crate::units::u158b::general_controls::project_general_control_rows`]
/// order and suppress the final row separator, matching the oracle's
/// `:last-child` rule.
pub fn general_section(children: Vec<dsh_ui_prelude::gpui::AnyElement>) -> Div {
    div().flex().flex_col().w_full().children(children)
}

/// Row separator geometry shared by every oracle general item; the section
/// strips the border only on the final row of the column, so individual rows
/// always draw it.
pub(crate) fn row_separator(d: Div, cx: &App) -> Div {
    let p = cx.theme().palette;
    d.border_b(dsh_ui_prelude::components::hairline()).border_color(p.alias_border_l2)
}

/// Click callback for the General row controls. GPUI's keyboard and pointer
/// paths share the same operation identity, matching the oracle button's
/// single activation behavior.
pub type ControlAction = Rc<dyn Fn(&mut Window, &mut App)>;

fn activate_on_click_or_key(
    control: Stateful<Div>,
    action: ControlAction,
    disabled: bool,
) -> Stateful<Div> {
    let click = action.clone();
    let key = action;
    control
        .focusable()
        .tab_index(0)
        .when(disabled, |d| d.cursor_default().opacity(0.5))
        .when(!disabled, |d| {
            d.cursor_pointer()
                .on_click(move |_, window, cx| click(window, cx))
                .on_key_down(move |event, window, cx| {
                    if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        cx.stop_propagation();
                        key(window, cx);
                    }
                })
        })
}

/// Oracle `PreferenceRow` selector button: 36px high platform-module pill,
/// 14px horizontal padding, 12px label/chevron gap, inherit-sized 14/22
/// primary text and a 14px down chevron. The callback toggles the owner-owned
/// menu; selection itself is intentionally not hard-coded here because the
/// feature row owns focus restoration and the settings write.
pub fn selector_button(
    id: impl Into<dsh_ui_prelude::gpui::ElementId>,
    selected_label: impl Into<String>,
    disabled: bool,
    on_toggle: ControlAction,
    cx: &App,
) -> Stateful<Div> {
    let p = cx.theme().palette;
    let control = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(12.0))
        .h(px(36.0))
        .px(px(14.0))
        .rounded(px(radius::MD))
        .bg(p.alias_bg_module_platform)
        .when(!disabled, |d| {
            d.hover(|style| style.bg(p.alias_interactive_bg_hover))
        })
        .focus_ring(cx)
        .text_size(px(14.0))
        .line_height(px(22.0))
        .text_color(p.alias_label_primary)
        .child(selected_label.into())
        .child(
            icon("chevron-down-outline")
                .size(14.0)
                .color(p.alias_label_primary),
        );
    activate_on_click_or_key(control, on_toggle, disabled)
}

/// Oracle shortcuts-row action button (`Reference.module.css`): 36px high,
/// minimum 90px/maximum 280px, platform-module pill with 14px horizontal
/// padding. The label is row-owned localized copy (`view` in the oracle
/// dictionaries; the rendered English text is “Edit shortcuts”).
pub fn settings_action_button(
    id: impl Into<dsh_ui_prelude::gpui::ElementId>,
    label: impl Into<String>,
    disabled: bool,
    on_click: ControlAction,
    cx: &App,
) -> Stateful<Div> {
    let p = cx.theme().palette;
    let control = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(36.0))
        .min_w(px(90.0))
        .max_w(px(280.0))
        .px(px(14.0))
        .rounded(px(radius::MD))
        .bg(p.alias_bg_module_platform)
        .when(!disabled, |d| {
            d.hover(|style| style.bg(p.alias_interactive_bg_hover))
        })
        .focus_ring(cx)
        .text_size(px(14.0))
        .line_height(px(22.0))
        .text_color(p.alias_label_primary)
        .child(label.into());
    activate_on_click_or_key(control, on_click, disabled)
}

/// Oracle General shortcuts row. It is an action row, not a selector: the
/// right-hand button opens the singleton shortcut-reference overlay. Keyboard
/// shortcut badges participate only in the tooltip/aria metadata owned by the
/// shortcuts feature, so this renderer keeps the row visually exact without
/// duplicating catalog behavior.
pub fn shortcut_settings_row(
    id: impl Into<dsh_ui_prelude::gpui::ElementId>,
    title: impl Into<String>,
    description: impl Into<String>,
    action_label: impl Into<String>,
    disabled: bool,
    on_open: ControlAction,
    cx: &App,
) -> Div {
    let p = cx.theme().palette;
    row_separator(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .min_h(px(60.0))
            .py(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.0))
                    .pr(px(48.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(22.0))
                            .text_color(p.alias_label_primary)
                            .child(title.into()),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .text_color(p.alias_label_tertiary)
                            .child(description.into()),
                    ),
            )
            .child(settings_action_button(
                id,
                action_label,
                disabled,
                on_open,
                cx,
            )),
        cx,
    )
}

/// Specification of one oracle toggle row (`SettingsRow`/`UploadRow`/
/// `DeveloperToolsRow`): title plus secondary description on the left, the
/// switch on the right, an optional error line under the description, and an
/// optional trailing info affordance beside the description text.
pub struct ToggleRowSpec {
    pub title: String,
    pub description: Option<String>,
    /// Oracle renders failure copy in an unstyled `role="alert"` line.
    pub error: Option<String>,
    pub checked: bool,
    pub disabled: bool,
    /// Info affordance copy (action-cards `settings.details`): present only
    /// when the oracle row carries the info glyph.
    pub info_label: Option<String>,
    pub info_tooltip: Option<String>,
}

/// Render the oracle toggle-row shell with an interactive switch. Geometry
/// and colors are byte-derived from the three identical oracle row modules.
pub fn toggle_row(
    id: impl Into<dsh_ui_prelude::gpui::ElementId>,
    spec: &ToggleRowSpec,
    on_change: SwitchChange,
    cx: &App,
) -> Div {
    let p = cx.theme().palette;
    let mut text = div().flex().flex_col().flex_1().min_w_0().child(
        div()
            .text_size(px(14.0))
            .line_height(px(20.0))
            .text_color(p.alias_label_primary)
            .child(spec.title.clone()),
    );
    if let Some(description) = &spec.description {
        let mut description_row = div()
            .mt(px(4.0))
            .flex()
            .items_center()
            .gap(px(4.0))
            .text_size(px(12.0))
            .line_height(px(18.0))
            .text_color(p.alias_label_secondary)
            .child(description.clone());
        if let Some(info_label) = &spec.info_label {
            // Oracle `.infoButton`: 20×20 ghost sm button, 11px info glyph in
            // caption color, opening the details tooltip on click.
            let tooltip_text = spec.info_tooltip.clone().unwrap_or_default();
            description_row = description_row.child(
                div()
                    .id("general-item-info")
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(20.0))
                    .cursor_pointer()
                    .text_color(p.alias_label_caption)
                    .tooltip(move |_window, cx| {
                        cx.new(|_| crate::units::u158b::views::TextTooltip(tooltip_text.clone()))
                            .into()
                    })
                    .child(icon("info-outline").size(11.0))
                    .child(
                        div()
                            .absolute()
                            .size(px(1.0))
                            .overflow_hidden()
                            .opacity(0.0)
                            .child(info_label.clone()),
                    ),
            );
        }
        text = text.child(description_row);
    }
    if let Some(error) = &spec.error {
        // Oracle `role="alert"` lines carry no class: they inherit the row's
        // default text rather than an error recolor.
        text = text.child(div().child(error.clone()));
    }
    row_separator(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(24.0))
            .py(px(16.0))
            .child(text)
            .child(switch_control(
                id,
                spec.checked,
                spec.disabled,
                on_change,
                cx,
            )),
        cx,
    )
}

/// Render the oracle selector-row shell (`PreferenceRow`): label column with
/// the wide-row 48px gutter and the controlling element pinned right. The
/// control arrives fully built because each feature owns its selector or
/// menu geometry.
pub fn preference_row(
    title: impl Into<String>,
    description: Option<String>,
    control: impl IntoElement,
    cx: &App,
) -> Div {
    let p = cx.theme().palette;
    let mut text = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(4.0))
        .pr(px(48.0))
        .child(
            div()
                .text_size(px(14.0))
                .line_height(px(22.0))
                .text_color(p.alias_label_primary)
                .child(title.into()),
        );
    if let Some(description) = description {
        text = text.child(
            div()
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(p.alias_label_tertiary)
                .child(description),
        );
    }
    row_separator(
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .py(px(16.0))
            .child(text)
            .child(control),
        cx,
    )
}

/// Developer-tools row copy keys (`locales` namespace `settings`): the oracle
/// row reads `developerTools.title` / `.description` / `.error`.
pub fn developer_tools_spec(
    locale: Locale,
    enabled: bool,
    busy: bool,
    failed: bool,
) -> ToggleRowSpec {
    ToggleRowSpec {
        title: copy(locale, "developerTools.title"),
        description: Some(copy(locale, "developerTools.description")),
        error: if failed {
            Some(copy(locale, "developerTools.error"))
        } else {
            None
        },
        checked: enabled,
        disabled: busy,
        info_label: None,
        info_tooltip: None,
    }
}

/// Fully wired oracle `DeveloperToolsRow`. The switch is strictly controlled:
/// `enabled` is Host-accepted state, `lifecycle` owns the busy-disable and the
/// `role="alert"` failure line exactly as the oracle row's `busy`/`failed`
/// pair, and every activation requests the negated state through
/// [`Gesture::ToggleDeveloperTools`] without a local optimistic flip. The
/// shell settles the lifecycle and repaints; the oracle write orchestration
/// and analytics decision are documented on
/// [`crate::units::u158b::general_controls::should_track_code_work_view_toggle`].
pub fn render_developer_tools_row(
    id: impl Into<dsh_ui_prelude::gpui::ElementId>,
    locale: Locale,
    enabled: bool,
    lifecycle: SwitchWriteLifecycle,
    dispatch: &Dispatch,
    cx: &App,
) -> Div {
    let spec = developer_tools_spec(locale, enabled, lifecycle.busy, lifecycle.failed);
    let owner = dispatch.clone();
    toggle_row(
        id,
        &spec,
        Rc::new(move |next, window, cx| {
            owner(Gesture::ToggleDeveloperTools(next), window, cx);
        }),
        cx,
    )
}

/// Contribution ids this crate owns in the oracle General column. Feature
/// crates own every other row of [`project_general_items`]; the shell lane
/// composes each row at exactly the projected position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnedGeneralRow {
    /// `developer-tools` (order 15): the controlled coding-view switch.
    DeveloperTools,
    /// `desktop-update-channel` (order 95): desktop only, gated on the update
    /// bridge; rendered by `views::render_desktop_channel_row`.
    DesktopUpdateChannel,
    /// `current-version` (order 100): the build-version text row, omitted
    /// entirely when build metadata is absent.
    CurrentVersion,
}

impl OwnedGeneralRow {
    /// Oracle contribution id.
    pub const fn contribution_id(self) -> &'static str {
        match self {
            Self::DeveloperTools => "developer-tools",
            Self::DesktopUpdateChannel => "desktop-update-channel",
            Self::CurrentVersion => "current-version",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roster_matches_oracle_order_and_ids() {
        let rows = project_general_items(&|_| true, true);
        let ids: Vec<_> = rows.iter().map(|row| (row.id, row.order)).collect();
        assert_eq!(
            ids,
            vec![
                ("permission", -20),
                ("language", 0),
                ("appearance", 10),
                ("font-size", 11),
                ("transcript-view", 12),
                ("developer-tools", 15),
                ("shortcuts", 16),
                ("link-opening", 17),
                ("composer-enter", 20),
                ("performance-usage", 30),
                ("action-cards", 40),
                ("session-log-deepseek", 90),
                ("desktop-update-channel", 95),
                ("current-version", 100),
            ]
        );
    }

    #[test]
    fn link_opening_follows_browser_availability_exactly() {
        let without_browser = project_general_items(&|_| true, false);
        assert!(
            !without_browser
                .iter()
                .find(|row| row.id == "link-opening")
                .expect("roster row")
                .visible
        );
        let with_browser = project_general_items(&|_| true, true);
        assert!(
            with_browser
                .iter()
                .find(|row| row.id == "link-opening")
                .expect("roster row")
                .visible
        );
    }

    #[test]
    fn served_rows_follow_namespace_serving_exactly() {
        let unserved = project_general_items(&|_| false, true);
        for id in ["action-cards", "session-log-deepseek"] {
            assert!(
                !unserved
                    .iter()
                    .find(|row| row.id == id)
                    .expect("roster row")
                    .visible,
                "{id} must vanish when its namespace is not served"
            );
        }
        let served = project_general_items(&|ns| ns == "action-cards", true);
        assert!(
            served
                .iter()
                .find(|row| row.id == "action-cards")
                .expect("roster row")
                .visible
        );
        assert!(
            !served
                .iter()
                .find(|row| row.id == "session-log-deepseek")
                .expect("roster row")
                .visible
        );
    }

    #[test]
    fn visibility_rules_are_the_plain_oracle_predicates() {
        assert!(!link_opening_row_visible(false));
        assert!(link_opening_row_visible(true));
        assert!(served_row_visible(
            |ns| ns == "action-cards",
            "action-cards"
        ));
        assert!(!served_row_visible(
            |ns| ns == "action-cards",
            "session-log-deepseek"
        ));
    }

    #[test]
    fn developer_tools_spec_carries_oracle_copy_and_states() {
        let spec = developer_tools_spec(Locale::En, true, false, false);
        assert_eq!(spec.title, "Show coding view");
        assert!(spec.checked);
        assert!(!spec.disabled);
        assert!(spec.error.is_none());
        let failed = developer_tools_spec(Locale::En, false, true, true);
        assert!(failed.disabled);
        assert_eq!(
            failed.error.as_deref(),
            Some(copy(Locale::En, "developerTools.error").as_str())
        );
    }
}
