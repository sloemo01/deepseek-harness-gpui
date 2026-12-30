//! Settings section: the Computer Use permission panel
//! ("Authorize computer use").
//!
//! Oracle: packages/experimental/cua/src/client/PermissionPanel.tsx and its
//! controller. Every value here is read from the Host ('cuaAccess/*' Remote
//! routes); nothing is cached locally between refreshes beyond the last
//! observation, and a failed read keeps that observation without presenting
//! it as current.
//!
//! The oracle's two rows about its program runtime have no counterpart: DSH
//! runs computer use natively, and a card at the end names the engine instead.
//!
//! The application chip is the macOS provider's reported 'launchApplication':
//! the app name plus the bundle path the drag hands to System Settings.

pub(super) mod approval;
pub(super) mod bundle;
pub(super) mod drag;
#[cfg(target_os = "macos")]
mod guide;
pub(super) mod locales;
pub(super) mod model;
pub(super) mod setup;
mod system_input;

use std::collections::BTreeMap;

use dsh_ui_prelude::locale::Catalog;
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Locale};
use gpui::{
    AnyElement, App, Context, FontWeight, HighlightStyle, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement, SharedString, Styled, StyledText, Window, div,
    img, prelude::*, px,
};
use serde_json::{Value, json};

use self::model::{
    ApplicationGrant, ApplicationState, Engine, LaunchApplication, PermissionActionKind, Query,
    SystemPermissionState,
};
use super::cards::{ButtonVariant, button_frame};
use super::Hero;
use crate::transport;

/// `ui-cua.blockPreview`: no preview is opened, so none is captured.
struct PreviewsBlocked(bool);

impl gpui::Global for PreviewsBlocked {}

pub(in crate::app) fn previews_blocked(cx: &App) -> bool {
    cx.try_global::<PreviewsBlocked>().is_some_and(|blocked| blocked.0)
}

/// An open view closes at the next draw.
pub(in crate::app) fn block_previews(blocked: bool, cx: &mut App) {
    if previews_blocked(cx) != blocked {
        cx.set_global(PreviewsBlocked(blocked));
        cx.refresh_windows();
    }
}

/// 'cuaAccess' Remote routes (packages/experimental/cua/src/access.ts).
const SYSTEM_STATUS: &str = "cuaAccess/systemStatus";
/// Time between two reads of a permission the user was sent to allow.
const WATCH_INTERVAL: std::time::Duration = std::time::Duration::from_millis(1500);
/// Reads after one request: five minutes of them.
const WATCH_READS: usize = 200;
/// How long the drag guide over System Settings stays without the permission.
#[cfg(target_os = "macos")]
const GUIDE_LIFETIME: std::time::Duration = std::time::Duration::from_secs(600);
const APPLICATIONS: &str = "cuaAccess/applications";
const APPLICATION_ICONS: &str = "cuaAccess/applicationIcons";
const REQUEST_PERMISSION: &str = "cuaAccess/requestPermission";
const OPEN_SETTINGS: &str = "cuaAccess/openSettings";
const REVOKE: &str = "cuaAccess/revoke";
/// The Windows provider module the oracle probes when the native check fails.
const WINDOWS_PROVIDER: &str = "dsh-cua-windows";
const INVENTORY: &str = "pluginInventory/list";

/// The two macOS privileges the panel manages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Permission {
    Accessibility,
    ScreenRecording,
}

impl Permission {
    const ALL: [Self; 2] = [Self::Accessibility, Self::ScreenRecording];

    /// Wire name of the privilege.
    fn wire(self) -> &'static str {
        match self {
            Self::Accessibility => "accessibility",
            Self::ScreenRecording => "screenRecording",
        }
    }

    fn title_key(self) -> &'static str {
        match self {
            Self::Accessibility => locales::keys::ACCESSIBILITY,
            Self::ScreenRecording => locales::keys::SCREEN_RECORDING,
        }
    }

    fn sentence_key(self) -> &'static str {
        match self {
            Self::Accessibility => locales::keys::ACCESSIBILITY_PERMISSION,
            Self::ScreenRecording => locales::keys::SCREEN_RECORDING_PERMISSION,
        }
    }

    fn use_key(self) -> &'static str {
        match self {
            Self::Accessibility => locales::keys::ACCESSIBILITY_USE,
            Self::ScreenRecording => locales::keys::SCREEN_RECORDING_USE,
        }
    }
}

/// One panel operation; each serializes through the Host route the oracle uses.
#[derive(Clone, Debug, PartialEq, Eq)]
enum CuaAction {
    Request(Permission),
    OpenSettings(Permission),
    Revoke(String),
}

impl CuaAction {
    fn endpoint(&self) -> &'static str {
        match self {
            Self::Request(_) => REQUEST_PERMISSION,
            Self::OpenSettings(_) => OPEN_SETTINGS,
            Self::Revoke(_) => REVOKE,
        }
    }

    fn arguments(&self, locale: Locale) -> Value {
        match self {
            Self::Request(permission) | Self::OpenSettings(permission) => json!({
                "permission": permission.wire(),
                "locale": locale.code(),
            }),
            Self::Revoke(id) => json!({ "id": id }),
        }
    }

    /// The oracle toast copy for a successful operation.
    fn toast(&self) -> &'static str {
        match self {
            Self::Request(_) => locales::keys::REQUESTED,
            Self::OpenSettings(_) => locales::keys::OPENED,
            Self::Revoke(_) => locales::keys::REVOKED,
        }
    }

    /// Only a revocation is announced with the success tone.
    fn success_tone(&self) -> bool {
        matches!(self, Self::Revoke(_))
    }
}

/// Settings > Authorize computer use state: independently settled
/// observations plus the section's own admission flags.
#[derive(Default)]
pub(super) struct CuaAuthorize {
    system: Query<SystemPermissionState>,
    applications: Query<ApplicationState>,
    icons: Query<BTreeMap<String, String>>,
    windows_provider: Query<bool>,
    /// An action is on the wire; every row's buttons disable meanwhile.
    busy: bool,
    /// Supersedes settlements of earlier reads and actions.
    generation: u64,
    /// The permission the user was sent to System Settings for.
    requested: Option<Permission>,
    /// The section ran its mount refresh for this visit.
    mounted: bool,
    /// The press a chip drag starts from.
    press: drag::PressArm,
    /// The drag guide pinned over System Settings while a permission is asked for.
    #[cfg(target_os = "macos")]
    guide: Option<gpui::AnyWindowHandle>,
}

impl CuaAuthorize {
    /// Leaving the section ends the visit so the next one reads afresh.
    pub(super) fn unload(&mut self) {
        self.mounted = false;
        self.requested = None;
        self.press.clear();
    }

    /// Close the drag guide over System Settings, if one is open.
    pub(super) fn close_guide(&mut self, cx: &mut gpui::App) {
        #[cfg(target_os = "macos")]
        if let Some(guide) = self.guide.take() {
            guide::close(guide, cx);
        }
        #[cfg(not(target_os = "macos"))]
        let _ = cx;
    }

    fn next_generation(&mut self) -> u64 {
        self.generation += 1;
        self.generation
    }

    fn begin_reads(&mut self) {
        self.busy = true;
        self.system.begin();
        self.applications.begin();
        self.icons.begin();
    }
}

fn copy(locale: Locale, key: &'static str) -> SharedString {
    SharedString::from(locales::get(locale, key))
}

fn copy_with(locale: Locale, key: &'static str, args: &[(&str, &str)]) -> SharedString {
    SharedString::from(locales::get_with(locale, key, args))
}

/// The navigation label of the section: the oracle panel title.
pub(super) fn nav_label(cx: &App) -> SharedString {
    let locale = cx.global::<Catalog>().locale();
    copy(locale, locales::keys::TITLE)
}

/// A data-URL application icon as a GPUI image.
pub(super) fn decode_icon(url: &str) -> Option<std::sync::Arc<gpui::Image>> {
    let data = url.strip_prefix("data:image/png;base64,")?;
    let bytes = crate::platform::base64_decode(data)?;
    Some(std::sync::Arc::new(gpui::Image::from_bytes(
        gpui::ImageFormat::Png,
        bytes,
    )))
}

/// Hairline between two rows of one card.
fn separator(cx: &App) -> AnyElement {
    div()
        .h(px(0.5))
        .flex_none()
        .bg(cx.theme().palette.alias_border_l4)
        .into_any_element()
}

/// The settings card: filled, hairline border, rows separated by hairlines.
fn card(cx: &App) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .rounded(px(radius::LG))
        .border(dsh_ui_prelude::components::hairline())
        .border_color(cx.theme().palette.alias_border_l4)
        .bg(cx.theme().palette.alias_bg_layer_2)
}

/// Section heading, at the oracle's 14px medium.
fn heading(text: SharedString, cx: &App) -> AnyElement {
    div()
        .text_size(px(14.0))
        .line_height(px(20.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(cx.theme().palette.alias_label_primary)
        .child(text)
        .into_any_element()
}

/// Panel body copy: 13px secondary, 1.6 line height.
fn body(text: SharedString, cx: &App) -> AnyElement {
    div()
        .text_size(px(13.0))
        .line_height(px(20.8))
        .text_color(cx.theme().palette.alias_label_secondary)
        .child(text)
        .into_any_element()
}

/// The page's first paragraph, its warning in bold.
fn intro(locale: Locale, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let lead = locales::get(locale, locales::keys::INTRO);
    let caution = locales::get(locale, locales::keys::INTRO_CAUTION);
    let space = if matches!(locale, Locale::Zh | Locale::Ja) { "" } else { " " };
    let text = format!("{lead}{space}{caution}");
    let strong = text.len() - caution.len()..text.len();
    let style = HighlightStyle {
        font_weight: Some(FontWeight::MEDIUM),
        color: Some(p.alias_label_primary.into()),
        ..Default::default()
    };
    div()
        .text_size(px(13.0))
        .line_height(px(20.8))
        .text_color(p.alias_label_secondary)
        .child(StyledText::new(text).with_highlights(vec![(strong, style)]))
        .into_any_element()
}

/// The helper's icon and name inside a permission's sentence.
fn application_badge(permission: Permission, application: &LaunchApplication, cx: &App) -> AnyElement {
    let p = cx.theme().palette;
    let icon = application.icon.as_deref().and_then(decode_icon);
    div()
        .debug_selector(move || format!("cua-app-badge-{}", permission.wire()))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .px(px(6.0))
        .py(px(2.0))
        .rounded(px(radius::SM))
        .border(dsh_ui_prelude::components::hairline())
        .border_color(p.alias_border_l1)
        .text_color(p.alias_label_primary)
        .children(icon.map(|icon| img(icon).size(px(20.0)).flex_none()))
        .child(SharedString::from(application.name.clone()))
        .into_any_element()
}

/// One row of the permission card: copy on the left, its action on the right.
fn permission_row(left: impl IntoElement, right: impl IntoElement, cx: &App) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(12.0))
        .min_h(px(80.0))
        .p(px(16.0))
        .text_size(px(13.0))
        .line_height(px(20.8))
        .text_color(cx.theme().palette.alias_label_primary)
        .child(div().flex_1().min_w(px(140.0)).flex().flex_col().gap(px(2.0)).child(left))
        .child(div().flex_none().w(px(168.0)).flex().justify_end().child(right))
        .into_any_element()
}

/// A primary or outline row action, 28px high like the oracle's small button.
fn row_action(
    id: SharedString,
    variant: ButtonVariant,
    disabled: bool,
    label: SharedString,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    button_frame(id, variant, disabled, cx)
        .h(px(28.0))
        .px(px(10.0))
        .rounded(px(radius::SM))
        .text_size(px(12.0))
        .line_height(px(18.0))
        .child(label)
}

/// The row that names the program operating applications.
fn engine_row(engine: Option<&Engine>, locale: Locale, cx: &App) -> AnyElement {
    let left = div()
        .flex()
        .flex_col()
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .child(copy(locale, locales::keys::ENGINE_TITLE)),
        )
        .child(body(copy(locale, locales::keys::ENGINE_BODY), cx));
    let right = engine.map_or_else(
        || copy(locale, locales::keys::UNKNOWN),
        |engine| format!("{} {}", engine.name, engine.version).into(),
    );
    permission_row(left, status_text(right, cx), cx)
}

/// The application as something to drag into a list of System Settings.
fn application_chip(
    permission: Permission,
    application: &LaunchApplication,
    cx: &mut Context<Hero>,
) -> AnyElement {
    let p = cx.theme().palette;
    let icon = application.icon.as_deref().and_then(decode_icon);
    let path = application.path.clone();
    let slot = permission as usize;
    div()
        .id(SharedString::from(format!("cua-chip-{}", permission.wire())))
        .relative()
        .flex()
        .items_center()
        .gap(px(6.0))
        .flex_none()
        .h(px(32.0))
        .pl(px(4.0))
        .pr(px(10.0))
        .rounded(px(radius::SM))
        .border(dsh_ui_prelude::components::hairline())
        .border_color(p.alias_border_l2)
        .bg(p.alias_bg_layer_1)
        .hover(|style| style.bg(p.alias_interactive_bg_hover))
        .text_color(p.alias_label_primary)
        .cursor_grab()
        .child(
            dsh_ui_prelude::icon("drag-handle-outline")
                .size(16.0)
                .color(p.alias_label_tertiary),
        )
        .children(icon.map(|icon| img(icon).size(px(20.0)).flex_none()))
        .child(SharedString::from(application.name.clone()))
        .child(
            gpui::canvas(
                move |bounds, window, _| drag::keep_behind(slot, bounds, window),
                |_, (), _, _| {},
            )
            .absolute()
            .inset_0(),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|hero, event: &MouseDownEvent, _, _| {
                hero.settings.cua_authorize.press.arm(event.position);
            }),
        )
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|hero, _: &gpui::MouseUpEvent, _, _| {
                hero.settings.cua_authorize.press.clear();
            }),
        )
        .on_mouse_move(cx.listener(move |hero, event: &MouseMoveEvent, window, cx| {
            if event.pressed_button != Some(MouseButton::Left) {
                return;
            }
            if !hero.settings.cua_authorize.press.take_past_threshold(event.position) {
                return;
            }
            if drag::begin_file_drag(window, &path, event.position) {
                cx.notify();
            }
        }))
        .into_any_element()
}

/// What a permission is for and, while it is missing, how to allow it.
fn permission_description(
    permission: Permission,
    granted: Option<bool>,
    application: Option<&LaunchApplication>,
    locale: Locale,
    cx: &mut Context<Hero>,
) -> AnyElement {
    // While the permission is missing the helper stands below, ready to be dragged.
    if let Some(application) = application.filter(|_| granted != Some(false)) {
        let (before, after) = locales::get(locale, permission.sentence_key())
            .split_once("{application}")
            .unwrap_or_default();
        return div()
            .flex()
            .flex_wrap()
            .items_center()
            .text_color(cx.theme().palette.alias_label_secondary)
            .children((!before.trim().is_empty()).then(|| {
                div().flex_none().mr(px(6.0)).child(before.trim())
            }))
            .child(application_badge(permission, application, cx))
            .child(
                div()
                    .flex_1()
                    .min_w(px(160.0))
                    .when(!after.starts_with([',', '.', '，', '、', '。']), |end| end.pl(px(6.0)))
                    .child(after.trim()),
            )
            .into_any_element();
    }
    let missing = application;
    let (before, after) = locales::get(locale, locales::keys::DRAG)
        .split_once("{application}")
        .unwrap_or_default();
    let steps = missing.map(|application| {
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .pt(px(6.0))
            .children((!before.is_empty()).then(|| div().flex_none().child(before.trim())))
            .child(application_chip(permission, application, cx))
            .child(div().flex_1().min_w_0().child(after.trim()))
    });
    div()
        .flex()
        .flex_col()
        .text_color(cx.theme().palette.alias_label_secondary)
        .child(copy(locale, permission.use_key()))
        .children(steps)
        .into_any_element()
}

/// The permission action: request while denied, otherwise open the pane.
fn permission_action_button(
    permission: Permission,
    granted: Option<bool>,
    disabled: bool,
    locale: Locale,
    cx: &mut Context<Hero>,
) -> AnyElement {
    let kind = model::permission_action(granted);
    let (label, variant) = match kind {
        PermissionActionKind::Request => (copy(locale, locales::keys::REQUEST), ButtonVariant::Primary),
        PermissionActionKind::OpenSettingsGranted => {
            (copy(locale, locales::keys::GRANTED), ButtonVariant::Outline)
        }
        PermissionActionKind::OpenSettingsUnknown => {
            (copy(locale, locales::keys::UNKNOWN), ButtonVariant::Outline)
        }
    };
    let mut button = row_action(
        SharedString::from(format!("cua-permission-{}", permission.wire())),
        variant,
        disabled,
        label,
        cx,
    );
    if !disabled {
        button = button.on_click(cx.listener(move |hero, _, window, cx| {
            match kind {
                PermissionActionKind::Request => hero.perform_cua_action(CuaAction::Request(permission), window, cx),
                PermissionActionKind::OpenSettingsGranted
                | PermissionActionKind::OpenSettingsUnknown => {
                    hero.perform_cua_action(CuaAction::OpenSettings(permission), window, cx)
                }
            }
            cx.notify();
        }));
    }
    button = button.w(px(168.0));
    if kind != PermissionActionKind::Request {
        button = button
            .gap(px(4.0))
            .child(dsh_ui_prelude::icon("settings-outline").size(14.0));
    }
    button.into_any_element()
}

/// The Windows status rows the oracle renders when the provider is the Windows
/// helper.
fn windows_rows(
    system: &SystemPermissionState,
    uncertain: bool,
    locale: Locale,
    cx: &App,
) -> Vec<AnyElement> {
    let SystemPermissionState::Windows {
        session_locked,
        capture_available,
        ..
    } = system
    else {
        return Vec::new();
    };
    let status = |key: &'static str| {
        div()
            .text_size(px(13.0))
            .line_height(px(20.8))
            .text_color(cx.theme().palette.alias_label_secondary)
            .child(copy(locale, key))
            .into_any_element()
    };
    vec![
        permission_row(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(copy(locale, locales::keys::WINDOWS_DESKTOP)),
                )
                .child(body(copy(locale, locales::keys::WINDOWS_DESKTOP_USE), cx)),
            status(model::windows_desktop_status(*session_locked, uncertain)),
            cx,
        ),
        separator(cx),
        permission_row(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(copy(locale, locales::keys::WINDOWS_CAPTURE)),
                )
                .child(body(copy(locale, locales::keys::SCREEN_RECORDING_USE), cx)),
            status(model::windows_capture_status(
                *session_locked,
                *capture_available,
                uncertain,
            )),
            cx,
        ),
    ]
}

/// One application row: icon, name, and the row's action.
fn application_row(
    application: &ApplicationGrant,
    icon: Option<&String>,
    disabled: bool,
    locale: Locale,
    cx: &mut Context<Hero>,
) -> AnyElement {
    let p = cx.theme().palette;
    let image = icon.and_then(|icon| decode_icon(icon));
    let id = application.id.clone();
    let mut button = row_action(
        SharedString::from(format!("cua-app-revoke-{id}")),
        ButtonVariant::Outline,
        disabled,
        copy(locale, locales::keys::REVOKE),
        cx,
    )
    .debug_selector({
        let id = id.clone();
        move || format!("cua-app-revoke-{id}")
    });
    if !disabled {
        button = button.on_click(cx.listener(move |hero, _, window, cx| {
            hero.perform_cua_action(CuaAction::Revoke(id.clone()), window, cx);
            cx.notify();
        }));
    }
    let leading: AnyElement = match image {
        Some(image) => img(image)
            .size(px(32.0))
            .flex_none()
            .into_any_element(),
        None => div()
            .size(px(32.0))
            .flex_none()
            .rounded(px(radius::XS))
            .bg(p.alias_bg_skeleton)
            .into_any_element(),
    };
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(12.0))
        .py(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .flex_1()
                .min_w(px(140.0))
                .child(leading)
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(13.0))
                        .line_height(px(20.8))
                        .child(SharedString::from(application.name.clone())),
                ),
        )
        .child(button.into_any_element())
        .into_any_element()
}

impl Hero {
    /// Pin the drag guide over System Settings while `permission` is missing
    /// and DSH knows which helper to drag. It closes when the permission is
    /// allowed, when the section is visited again, or after
    /// [`GUIDE_LIFETIME`].
    #[cfg(target_os = "macos")]
    fn open_cua_guide(
        &mut self,
        permission: Permission,
        locale: Locale,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let state = &mut self.settings.cua_authorize;
        if model::mac_permission_granted(&state.system, permission == Permission::Accessibility)
            == Some(true)
        {
            return;
        }
        let Some(application) = model::launch_application(&state.system).cloned() else {
            return;
        };
        state.close_guide(cx);
        let guide = match guide::open(application, locale, cx) {
            Ok(guide) => guide,
            Err(error) => {
                log::warn!("the System Settings drag guide could not open: {error}");
                return;
            }
        };
        self.settings.cua_authorize.guide = Some(guide);
        cx.spawn_in(window, async move |hero, cx| {
            let ticks = GUIDE_LIFETIME.as_millis() / guide::FOLLOW_INTERVAL.as_millis();
            for _ in 0..ticks {
                cx.background_executor().timer(guide::FOLLOW_INTERVAL).await;
                let current = hero
                    .update(cx, |hero, cx| {
                        if hero.settings.cua_authorize.guide != Some(guide) {
                            return false;
                        }
                        guide::follow(guide, cx);
                        true
                    })
                    .unwrap_or(false);
                if !current {
                    return;
                }
            }
            let _ = hero.update(cx, |hero, cx| {
                if hero.settings.cua_authorize.guide == Some(guide) {
                    hero.settings.cua_authorize.close_guide(cx);
                }
            });
        })
        .detach();
    }

    #[cfg(not(target_os = "macos"))]
    fn open_cua_guide(&mut self, _: Permission, _: Locale, _: &Window, _: &mut Context<Self>) {}


    /// The section body, from the last observations the Host reported.
    pub(super) fn cua_authorize_view(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !self.settings.cua_authorize.mounted {
            self.settings.cua_authorize.mounted = true;
            let owner = cx.weak_entity();
            // A render cannot spawn through its own context; the next effect
            // cycle reads the Host, exactly as the oracle loads on mount.
            window.defer(cx, move |window, cx| {
                let _ = owner.update(cx, |hero, cx| hero.refresh_cua_authorize(window, cx));
            });
        }
        let locale = cx.global::<Catalog>().locale();
        let state = &self.settings.cua_authorize;
        let system = state.system.clone();
        let applications = state.applications.clone();
        let icons = state.icons.clone();
        let windows_provider = state.windows_provider.clone();
        let busy = state.busy;

        let windows = model::presents_windows(&system, &windows_provider);
        let observed = system.value.clone();
        let application = model::launch_application(&system).cloned();

        // Guidance and the oracle's Windows helper instructions.
        let mut guidance: Vec<AnyElement> = vec![intro(locale, cx)];
        if windows {
            guidance.push(body(copy(locale, locales::keys::WINDOWS_HELPER_BUILD), cx));
            guidance.push(body(copy(locale, locales::keys::WINDOWS_HELPER_PATH), cx));
        }

        let mut rows: Vec<AnyElement> = Vec::new();
        // Query failures keep the last observation and offer a retry.
        let mut notices: Vec<AnyElement> = Vec::new();
        if let Some(error) = system.error.as_deref() {
            notices.push(notice(
                copy_with(locale, locales::keys::QUERY_FAILED, &[("message", error)]),
                cx,
            ));
        }
        if windows && observed.is_none() {
            if let Some(error) = windows_provider.error.as_deref() {
                notices.push(notice(
                    copy_with(locale, locales::keys::PROVIDER_LOOKUP_FAILED, &[("message", error)]),
                    cx,
                ));
            }
        }

        match &observed {
            None => {
                for permission in Permission::ALL {
                    let left = div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .child(copy(locale, permission.title_key())),
                        )
                        .child(permission_description(permission, None, None, locale, cx));
                    if !rows.is_empty() {
                        rows.push(separator(cx));
                    }
                    rows.push(permission_row(
                        left,
                        status_text(copy(locale, locales::keys::UNKNOWN), cx),
                        cx,
                    ));
                }
            }
            Some(SystemPermissionState::Windows { .. }) => {
                let system_value = observed.clone().expect("windows observation");
                rows.extend(windows_rows(&system_value, system.error.is_some(), locale, cx));
            }
            Some(SystemPermissionState::Darwin { .. }) => {
                for permission in Permission::ALL {
                    let granted =
                        model::mac_permission_granted(&system, permission == Permission::Accessibility);
                    if !rows.is_empty() {
                        rows.push(separator(cx));
                    }
                    rows.push(permission_row(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(copy(locale, permission.title_key())),
                            )
                            .child(permission_description(
                                permission,
                                granted,
                                application.as_ref(),
                                locale,
                                cx,
                            )),
                        permission_action_button(
                            permission,
                            granted,
                            busy || system.busy,
                            locale,
                            cx,
                        ),
                        cx,
                    ));
                }
            }
        }

        let preferences = (!windows).then(|| system_input::row(window, cx));
        let engine = (!windows).then(|| card(cx).child(engine_row(model::engine(&system), locale, cx)));
        let permissions_intro = (observed.is_some() || system.error.is_none())
            .then(|| body(copy(locale, locales::keys::PERMISSIONS_INTRO), cx));

        let hint = match observed {
            Some(SystemPermissionState::Windows { elevated, .. }) => {
                let mut text = copy(locale, locales::keys::WINDOWS_INSTRUCTIONS).to_string();
                text.push(' ');
                text.push_str(&locales::get(
                    locale,
                    if elevated {
                        locales::keys::ELEVATED
                    } else {
                        locales::keys::STANDARD_PRIVILEGES
                    },
                ));
                SharedString::from(text)
            }
            _ => copy(locale, locales::keys::PERMISSION_HINT),
        };

        // Applications.
        let apps = applications.value.clone();
        let mut app_body: Vec<AnyElement> = Vec::new();
        for (error, key) in [
            (applications.error.as_deref(), locales::keys::APPLICATIONS_FAILED),
            (icons.error.as_deref(), locales::keys::ICONS_FAILED),
        ] {
            if let Some(error) = error {
                let text = copy_with(locale, key, &[("message", error)]);
                app_body.push(div().p(px(16.0)).child(notice(text, cx)).into_any_element());
            }
        }
        let empty = |cx: &App| {
            div()
                .p(px(16.0))
                .child(body(copy(locale, locales::keys::NO_APPS), cx))
                .into_any_element()
        };
        match &apps {
            None => app_body.push(empty(cx)),
            Some(apps) => {
                if apps.allowed_apps.is_empty() && apps.blocked_apps.is_empty() {
                    app_body.push(empty(cx));
                }
                let icons = icons.value.as_ref();
                for (title, list) in [
                    (locales::keys::ALLOWED_APPS, &apps.allowed_apps),
                    (locales::keys::BLOCKED_APPS, &apps.blocked_apps),
                ] {
                    if list.is_empty() {
                        continue;
                    }
                    let rows = list
                        .iter()
                        .map(|app| {
                            let icon = app
                                .executable_path
                                .as_ref()
                                .and_then(|path| icons.and_then(|icons| icons.get(path)));
                            application_row(app, icon, busy || !apps.persistent_available, locale, cx)
                        })
                        .collect();
                    app_body.push(group(copy(locale, title), rows, cx));
                }
            }
        }

        let mut app_card = card(cx);
        for (index, block) in app_body.into_iter().enumerate() {
            if index > 0 {
                app_card = app_card.child(separator(cx));
            }
            app_card = app_card.child(block);
        }

        let p = cx.theme().palette;
        div()
            .debug_selector(|| "computer-use-permissions".into())
            .flex()
            .flex_col()
            .gap(px(32.0))
            .text_size(px(13.0))
            .child(div().flex().flex_col().gap(px(12.0)).children(guidance))
            // The preferences bring their own distance.
            .child(div().flex().flex_col().child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(heading(copy(locale, locales::keys::SYSTEM_PERMISSIONS), cx))
                    .children(permissions_intro)
                    .child(
                        card(cx)
                            .children(rows)
                            .when(!notices.is_empty(), |card| {
                                card.child(separator(cx)).child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(8.0))
                                        .p(px(16.0))
                                        .children(notices)
                                        .child(
                                            row_action(
                                                SharedString::from("cua-retry"),
                                                ButtonVariant::Outline,
                                                busy,
                                                copy(locale, locales::keys::RETRY),
                                                cx,
                                            )
                                            .on_click(cx.listener(|hero, _, window, cx| {
                                                hero.refresh_cua_authorize(window, cx);
                                                cx.notify();
                                            })),
                                        ),
                                )
                            }),
                    ),
            )
            .children(preferences))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(heading(copy(locale, locales::keys::APPLICATIONS_TITLE), cx))
                    .child(app_card),
            )
            // What only DSH shows stands last.
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .children(engine)
                    .child(
                        div()
                            .debug_selector(|| "cua-permission-hint".into())
                            .text_size(px(13.0))
                            .line_height(px(20.8))
                            .text_color(p.alias_label_secondary)
                            .child(hint),
                    ),
            )
            .into_any_element()
    }

    /// Read every observation the panel presents.
    pub(super) fn refresh_cua_authorize(&mut self, window: &Window, cx: &mut Context<Self>) {
        let generation = {
            let state = &mut self.settings.cua_authorize;
            state.begin_reads();
            // A refresh outside the render path also starts the visit, so the
            // first render does not queue a second read.
            state.mounted = true;
            state.next_generation()
        };
        cx.spawn_in(window, async move |hero, cx| {
            let (system, applications, icons) = futures::join!(
                transport::unary::<Value>(SYSTEM_STATUS, json!({})),
                transport::unary::<Value>(APPLICATIONS, json!({})),
                transport::unary::<Value>(APPLICATION_ICONS, json!({})),
            );
            // The Windows helper can be missing before its first permission
            // response: probe the enabled provider when the native check failed.
            let provider = if system.is_err() {
                windows_provider().await
            } else {
                None
            };
            let _ = hero.update_in(cx, |hero, window, cx| {
                hero.settle_cua_reads(
                    generation,
                    CuaReads {
                        system,
                        applications,
                        icons,
                        provider,
                    },
                );
                hero.watch_cua_permission(generation, window, cx);
                super::app_chips::reload(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Show a requested permission as soon as the user allows it, and go on
    /// to Screen Recording after Accessibility. Another read takes over.
    fn watch_cua_permission(&mut self, generation: u64, window: &Window, cx: &mut Context<Self>) {
        let state = &mut self.settings.cua_authorize;
        let Some(permission) = state.requested else { return };
        let granted = |state: &CuaAuthorize, permission| {
            model::mac_permission_granted(&state.system, permission == Permission::Accessibility)
                == Some(true)
        };
        if granted(state, permission) {
            state.requested = None;
            state.close_guide(cx);
            let next = Permission::ScreenRecording;
            if permission == Permission::Accessibility && !granted(state, next) {
                self.perform_cua_action(CuaAction::Request(next), window, cx);
            }
            return;
        }
        cx.spawn_in(window, async move |hero, cx| {
            for _ in 0..WATCH_READS {
                cx.background_executor().timer(WATCH_INTERVAL).await;
                let watched = move |hero: &Self| {
                    let state = &hero.settings.cua_authorize;
                    state.mounted && state.generation == generation
                };
                if !hero.read_with(cx, |hero, _| watched(hero)).unwrap_or(false) {
                    return;
                }
                let system = transport::unary::<Value>(SYSTEM_STATUS, json!({}))
                    .await
                    .and_then(|value| model::parse_system_permission(&value));
                let done = hero.update_in(cx, |hero, window, cx| {
                    if !watched(hero) {
                        return true;
                    }
                    let state = &mut hero.settings.cua_authorize;
                    state.system.settle(logged(SYSTEM_STATUS, system));
                    cx.notify();
                    let done = granted(state, permission);
                    if done {
                        hero.watch_cua_permission(generation, window, cx);
                    }
                    done
                });
                if done.unwrap_or(true) {
                    return;
                }
            }
        })
        .detach();
    }

    fn settle_cua_reads(&mut self, generation: u64, reads: CuaReads) {
        let state = &mut self.settings.cua_authorize;
        if generation != state.generation {
            // A newer read owns the panel; these settlements are dropped.
            return;
        }
        let CuaReads {
            system,
            applications,
            icons,
            provider,
        } = reads;
        state.system.settle(logged(
            SYSTEM_STATUS,
            system.and_then(|value| model::parse_system_permission(&value)),
        ));
        state.applications.settle(logged(
            APPLICATIONS,
            applications.and_then(|value| model::parse_applications(&value)),
        ));
        state.icons.settle(logged(
            APPLICATION_ICONS,
            icons.and_then(|value| model::parse_icons(&value)),
        ));
        if let Some(provider) = provider {
            state.windows_provider.settle(logged(INVENTORY, provider));
        }
        state.busy = false;
    }

    /// Serialize one panel operation, then refresh every observation.
    fn perform_cua_action(
        &mut self,
        action: CuaAction,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        {
            let state = &mut self.settings.cua_authorize;
            state.busy = true;
            state.system.begin();
            // Reads already on the wire predate the action and are dropped.
            state.next_generation();
        }
        let locale = cx.global::<Catalog>().locale();
        let endpoint = action.endpoint();
        let arguments = action.arguments(locale);
        let toast = action.toast();
        let success = action.success_tone();
        if let CuaAction::Request(permission) = action {
            self.settings.cua_authorize.requested = Some(permission);
        }
        if let CuaAction::Request(permission) | CuaAction::OpenSettings(permission) = action {
            self.open_cua_guide(permission, locale, window, cx);
        }
        cx.spawn_in(window, async move |hero, cx| {
            let result = transport::call(endpoint, arguments).await;
            let _ = hero.update_in(cx, |hero, window, cx| {
                // The outcome toast is shell-wide (oracle `cua-permission-outcome`
                // overlay): a refresh that started meanwhile supersedes the
                // reads, not the report of what the action did.
                match result {
                    Ok(()) => {
                        let text = copy(locale, toast);
                        if success {
                            hero.show_success_toast(text, window, cx);
                        } else {
                            hero.show_toast(text, window, cx);
                        }
                    }
                    Err(message) => {
                        log::warn!("{endpoint}: {message}");
                        hero.show_toast(
                            copy_with(locale, locales::keys::FAILED, &[("message", &message)]),
                            window,
                            cx,
                        );
                    }
                }
                hero.refresh_cua_authorize(window, cx);
                cx.notify();
            });
        })
        .detach();
    }
}

/// One refresh's settled Host reads.
struct CuaReads {
    system: Result<Value, String>,
    applications: Result<Value, String>,
    icons: Result<Value, String>,
    provider: Option<Result<bool, String>>,
}

/// A failed read keeps its last observation; the failure text goes to the log
/// so a panel row that reads "could not read" has a visible cause.
fn logged<T>(endpoint: &str, outcome: Result<T, String>) -> Result<T, String> {
    if let Err(message) = &outcome {
        log::warn!("{endpoint}: {message}");
    }
    outcome
}

/// A status text in the row's action slot.
fn status_text(text: SharedString, cx: &App) -> AnyElement {
    div()
        .text_size(px(13.0))
        .line_height(px(20.8))
        .text_color(cx.theme().palette.alias_label_secondary)
        .child(text)
        .into_any_element()
}

/// A failure notice inside a card.
fn notice(text: SharedString, cx: &App) -> AnyElement {
    div()
        .text_size(px(12.0))
        .line_height(px(18.0))
        .text_color(cx.theme().palette.alias_state_error_primary)
        .child(text)
        .into_any_element()
}

/// One titled group of application rows.
fn group(title: SharedString, rows: Vec<AnyElement>, cx: &App) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        // The rows bring 12px of their own below.
        .p(px(16.0))
        .pb(px(4.0))
        .child(
            div()
                .text_size(px(13.0))
                .line_height(px(20.8))
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().palette.alias_label_secondary)
                .child(title),
        )
        .children(rows)
        .into_any_element()
}

/// The enabled-module probe the oracle runs when the native check failed.
async fn windows_provider() -> Option<Result<bool, String>> {
    let inventory = transport::unary::<Value>(INVENTORY, json!({})).await;
    Some(inventory.map(|value| {
        value
            .get("entries")
            .and_then(Value::as_array)
            .is_some_and(|entries| {
                entries.iter().any(|entry| {
                    entry.get("enabled").and_then(Value::as_bool) == Some(true)
                        && entry
                            .get("moduleName")
                            .and_then(Value::as_str)
                            .is_some_and(|module| module.ends_with(WINDOWS_PROVIDER))
                })
            })
    }))
}

/// Plugins page item id of Computer Use (oracle `plugins.item` id `ui-cua`,
/// order 50), which is also the profile row its switch turns on and off.
pub(super) const ITEM: &str = "ui-cua";
/// Module of the `ui-cua` row.
pub(super) const ROW_MODULE: &str = "@deepseek-ai/dsh-cua";
/// The item's icon and its page's preview, byte-for-byte from the original.
pub(super) const ICON_SVG: &str = include_str!("assets/icon.svg");
pub(super) const PREVIEW_SVG: &[u8] = include_bytes!("assets/preview.svg");
pub(super) const PREVIEW_ZH_SVG: &[u8] = include_bytes!("assets/preview.zh.svg");

/// The preview's root element as the original ships it.
const PREVIEW_ROOT: &str = r#"width="640" height="360" viewBox="0 0 640 360""#;

/// The two halves of the picture in the head of the page, 16:9. They are at
/// twice their size, since one image in GPUI's sprite atlas is at most 1024px a
/// side and the whole picture at 2x is 1280px wide.
pub(super) fn preview(chinese: bool) -> &'static [std::sync::Arc<gpui::Image>; 2] {
    use std::sync::{Arc, OnceLock};
    static HALVES: [OnceLock<[Arc<gpui::Image>; 2]>; 2] = [OnceLock::new(), OnceLock::new()];
    HALVES[usize::from(chinese)].get_or_init(|| {
        let svg = std::str::from_utf8(if chinese { PREVIEW_ZH_SVG } else { PREVIEW_SVG })
            .expect("the preview is UTF-8");
        [0, 320].map(|left| {
            let root = format!(r#"width="640" height="720" viewBox="{left} 0 320 360""#);
            Arc::new(gpui::Image::from_bytes(
                gpui::ImageFormat::Svg,
                svg.replacen(PREVIEW_ROOT, &root, 1).into_bytes(),
            ))
        })
    })
}

/// The Computer Use permission panel, shown on the Computer use item's page
/// while the switch is on (oracle `ComputerUseSettings`). The panel state
/// lives on [`Hero`]; this card draws it and redraws when the Hero changes.
pub(super) struct CuaAuthorizeCard {
    hero: gpui::WeakEntity<Hero>,
    _observe: gpui::Subscription,
}

impl CuaAuthorizeCard {
    pub(super) fn new(hero: &gpui::Entity<Hero>, cx: &mut gpui::Context<Self>) -> Self {
        Self {
            hero: hero.downgrade(),
            _observe: cx.observe(hero, |_, _, cx| cx.notify()),
        }
    }
}

impl gpui::Render for CuaAuthorizeCard {
    fn render(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        self.hero
            .update(cx, |hero, cx| hero.cua_authorize_view(window, cx))
            .unwrap_or_else(|_| gpui::div().into_any_element())
    }
}

#[cfg(test)]
impl Hero {
    /// Show the page as after a read of a Mac with these saved applications.
    pub(in crate::app) fn observe_cua_for_test(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.settings.cua_authorize;
        state.mounted = true;
        state.busy = false;
        state.system.settle(model::parse_system_permission(&json!({
            "platform": "darwin",
            "accessibility": true,
            "screenRecording": false,
            "launchApplication": { "name": "DSH Computer Use.app", "path": "/tmp/helper.app" },
        })));
        state.applications.settle(model::parse_applications(&json!({
            "allowedApps": [{ "id": "a", "name": "Finder" }, { "id": "b", "name": "DeepSeek Harness" }],
            "blockedApps": [],
            "persistentAvailable": true,
        })));
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_reads_the_oracle_routes() {
        assert_eq!(SYSTEM_STATUS, "cuaAccess/systemStatus");
        assert_eq!(APPLICATIONS, "cuaAccess/applications");
        assert_eq!(APPLICATION_ICONS, "cuaAccess/applicationIcons");
        assert_eq!(REQUEST_PERMISSION, "cuaAccess/requestPermission");
        assert_eq!(OPEN_SETTINGS, "cuaAccess/openSettings");
        assert_eq!(REVOKE, "cuaAccess/revoke");
        assert_eq!(WINDOWS_PROVIDER, "dsh-cua-windows");
        assert_eq!(INVENTORY, "pluginInventory/list");
    }

    #[test]
    fn permission_actions_carry_the_wire_name_and_the_client_language() {
        let locale = Locale::Ru;
        assert_eq!(
            CuaAction::Request(Permission::Accessibility).arguments(locale),
            json!({"permission": "accessibility", "locale": "ru"})
        );
        assert_eq!(
            CuaAction::OpenSettings(Permission::ScreenRecording).arguments(locale),
            json!({"permission": "screenRecording", "locale": "ru"})
        );
        assert_eq!(
            CuaAction::Revoke("com.example.app".into()).arguments(locale),
            json!({"id": "com.example.app"})
        );
    }

    #[test]
    fn action_toasts_match_the_oracle_outcomes() {
        assert_eq!(CuaAction::Request(Permission::Accessibility).toast(), "requested");
        assert_eq!(
            CuaAction::OpenSettings(Permission::ScreenRecording).toast(),
            "opened"
        );
        assert_eq!(CuaAction::Revoke("a".into()).toast(), "revoked");
        assert!(CuaAction::Revoke("a".into()).success_tone());
        assert!(!CuaAction::Request(Permission::Accessibility).success_tone());
    }

    struct Panel(gpui::Entity<Hero>);

    impl gpui::Render for Panel {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .child(self.0.update(cx, |hero, cx| hero.cua_authorize_view(window, cx)))
        }
    }

    #[gpui::test]
    fn every_listed_application_can_be_revoked(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
        let (_, cx) = cx.add_window_view({
            let slot = slot.clone();
            move |window, cx| {
                let hero = cx.new(|cx| Hero::new(window, cx));
                *slot.borrow_mut() = Some(hero.clone());
                Panel(hero)
            }
        });
        let hero = slot.borrow_mut().take().unwrap();
        cx.simulate_resize(gpui::size(px(800.0), px(2000.0)));
        let app = |id: &str| json!({ "id": id, "name": id, "executablePath": null });
        let listed = json!({
            "allowedApps": [app("allowed-1"), app("allowed-2")],
            "blockedApps": [app("never")],
            "persistentAvailable": true,
        });
        for id in ["allowed-1", "allowed-2", "never"] {
            let before = cx.update(|_, cx| {
                hero.update(cx, |hero, cx| {
                    let state = &mut hero.settings.cua_authorize;
                    state.mounted = true;
                    state.busy = false;
                    state.applications.settle(model::parse_applications(&listed));
                    cx.notify();
                    state.generation
                })
            });
            cx.run_until_parked();
            let selector: &'static str = Box::leak(format!("cua-app-revoke-{id}").into_boxed_str());
            let button = cx.debug_bounds(selector).unwrap_or_else(|| panic!("{id} has no button"));
            cx.simulate_click(button.center(), gpui::Modifiers::default());
            let after = cx.read(|cx| hero.read(cx).settings.cua_authorize.generation);
            assert!(after > before, "a click on {id} does nothing");
        }
    }

    #[test]
    fn section_labels_follow_the_oracle_dictionary() {
        let english = dsh_ui_prelude::Locale::En;
        assert_eq!(locales::get(english, locales::keys::TITLE), "Authorize computer use");
        assert_eq!(locales::get(Locale::De, locales::keys::ENGINE_TITLE), "Engine");
    }

    #[test]
    fn decoded_icons_accept_only_native_png_data_urls() {
        // 1x1 transparent PNG.
        let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
        assert!(decode_icon(png).is_some());
        assert!(decode_icon("data:image/svg+xml;base64,PHN2Zy8+").is_none());
        assert!(decode_icon("https://example.test/icon.png").is_none());
    }
}

#[cfg(test)]
mod preview_tests {
    #[test]
    fn both_previews_have_the_root_the_halves_replace() {
        for svg in [super::PREVIEW_SVG, super::PREVIEW_ZH_SVG] {
            assert!(std::str::from_utf8(svg).unwrap().contains(super::PREVIEW_ROOT));
        }
    }
}
