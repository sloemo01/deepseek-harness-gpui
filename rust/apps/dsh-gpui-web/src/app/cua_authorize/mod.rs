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
//! runs computer use natively, and the first row names the engine instead.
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

use std::collections::BTreeMap;

use dsh_ui_prelude::locale::Catalog;
use dsh_ui_prelude::metrics::radius;
use dsh_ui_prelude::{ActiveTheme, Locale};
use gpui::{
    AnyElement, App, Context, FontWeight, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement, SharedString, Styled, Window, div, img, prelude::*, px,
};
use serde_json::{Value, json};

use self::model::{
    ApplicationGrant, ApplicationState, Engine, LaunchApplication, PermissionActionKind, Query,
    SystemPermissionState,
};
use super::cards::{ButtonVariant, button_frame};
use super::Hero;
use crate::transport;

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
const RETRY_APPROVAL: &str = "cuaAccess/retryApproval";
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
    Revoke(Vec<String>),
    RetryApproval(Vec<String>),
}

impl CuaAction {
    fn endpoint(&self) -> &'static str {
        match self {
            Self::Request(_) => REQUEST_PERMISSION,
            Self::OpenSettings(_) => OPEN_SETTINGS,
            Self::Revoke(_) => REVOKE,
            Self::RetryApproval(_) => RETRY_APPROVAL,
        }
    }

    fn arguments(&self, locale: Locale) -> Vec<Value> {
        match self {
            Self::Request(permission) | Self::OpenSettings(permission) => vec![json!({
                "permission": permission.wire(),
                "locale": locale.code(),
            })],
            Self::Revoke(ids) | Self::RetryApproval(ids) => {
                ids.iter().map(|id| json!({"id":id})).collect()
            }
        }
    }

    /// The oracle toast copy for a successful operation.
    fn toast(&self) -> &'static str {
        match self {
            Self::Request(_) => locales::keys::REQUESTED,
            Self::OpenSettings(_) => locales::keys::OPENED,
            Self::Revoke(_) => locales::keys::REVOKED,
            Self::RetryApproval(_) => locales::keys::RETRY_ALLOWED,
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
fn decode_icon(url: &str) -> Option<std::sync::Arc<gpui::Image>> {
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
        .bg(cx.theme().palette.alias_border_l3)
        .into_any_element()
}

/// A card: hairline border, rows separated by hairlines.
fn card(cx: &App) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .rounded(px(radius::MD))
        .border(dsh_ui_prelude::components::hairline())
        .border_color(cx.theme().palette.alias_border_l3)
}

/// Section heading, at the oracle's 14px medium.
fn heading(text: SharedString, cx: &App) -> AnyElement {
    div()
        .text_size(px(14.0))
        .line_height(px(22.0))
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
        .child(div().flex_1().min_w(px(140.0)).flex().flex_col().gap(px(4.0)).child(left))
        .child(div().flex_none().when(!cfg!(windows), |d| d.w(px(168.0)))
            .flex().justify_end().child(right))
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
    let missing = application.filter(|_| granted == Some(false));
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
                .gap(px(4.0))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(copy(locale, locales::keys::WINDOWS_DESKTOP)),
                )
                .child(body(copy(locale, locales::keys::WINDOWS_DESKTOP_USE), cx)),
            status(model::windows_desktop_status(*session_locked, uncertain)),
            cx,
        ),
        permission_row(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(copy(locale, locales::keys::WINDOWS_CAPTURE)),
                )
                .child(body(copy(locale, "windowsCaptureUse"), cx)),
            status(model::windows_capture_status(
                *session_locked,
                *capture_available,
                uncertain,
            )),
            cx,
        ),
    ]
}

/// Windows identifies a session grant by process. Use one row per executable
/// within each decision group, keeping every original revocation key.
fn grouped_apps(entries: &[ApplicationGrant]) -> Vec<(&ApplicationGrant, Vec<String>)> {
    let mut groups = Vec::<(&ApplicationGrant, Vec<String>)>::new();
    let mut paths = std::collections::HashMap::new();
    for app in entries {
        if cfg!(windows) && let Some(path) = app.executable_path.as_ref().filter(|p| !p.is_empty()) {
            let index = *paths.entry(path).or_insert(groups.len());
            if let Some((_, ids)) = groups.get_mut(index) {
                ids.push(app.id.clone());
                continue;
            }
        }
        groups.push((app, vec![app.id.clone()]));
    }
    groups
}

/// One application row: icon, name, and the row's action.
fn application_row(
    application: &ApplicationGrant,
    ids: Vec<String>,
    icon: Option<&String>,
    label: SharedString,
    disabled: bool,
    action: fn(&mut Hero, Vec<String>, &mut Window, &mut Context<Hero>),
    cx: &mut Context<Hero>,
) -> AnyElement {
    let p = cx.theme().palette;
    let image = icon.and_then(|icon| decode_icon(icon));
    let mut button = row_action(
        SharedString::from(format!("cua-app-action-{}", application.id)),
        ButtonVariant::Outline,
        disabled,
        label,
        cx,
    );
    if !disabled {
        button = button.on_click(cx.listener(move |hero, _, window, cx| {
            action(hero, ids.clone(), window, cx);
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

        // The native Windows installer already contains the helper.
        let mut guidance: Vec<AnyElement> = vec![body(copy(locale, locales::keys::PREVIEW_NOTICE), cx)];
        #[cfg(not(windows))]
        if windows {
            guidance.push(body(copy(locale, locales::keys::WINDOWS_HELPER_BUILD), cx));
            guidance.push(body(copy(locale, locales::keys::WINDOWS_HELPER_PATH), cx));
        }
        #[cfg(windows)]
        if windows {
            guidance.push(body(copy(locale, "windowsLiveView"), cx));
        }

        let mut rows: Vec<AnyElement> = Vec::new();
        if !windows {
            rows.push(engine_row(model::engine(&system), locale, cx));
        }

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
                    rows.push(separator(cx));
                    rows.push(permission_row(
                        left,
                        status_text(copy(locale, locales::keys::UNKNOWN), cx),
                        cx,
                    ));
                }
            }
            Some(SystemPermissionState::Windows { .. }) => {
                let system_value = observed.clone().expect("windows observation");
                for row in windows_rows(&system_value, system.error.is_some(), locale, cx) {
                    rows.push(separator(cx));
                    rows.push(row);
                }
            }
            Some(SystemPermissionState::Darwin { .. }) => {
                for permission in Permission::ALL {
                    let granted =
                        model::mac_permission_granted(&system, permission == Permission::Accessibility);
                    rows.push(separator(cx));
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

        #[cfg(not(windows))]
        if windows {
            // Without the engine row the first separator has nothing above it.
            rows.remove(0);
        }
        #[cfg(windows)]
        if windows {
            let status = if system.error.is_none() && observed.is_some() {
                copy(locale, locales::keys::AVAILABLE)
            } else {
                copy(locale, locales::keys::UNKNOWN)
            };
            rows.insert(0, permission_row(
                div().flex().flex_col().gap(px(4.0))
                    .child(div().font_weight(FontWeight::MEDIUM).child(copy(locale, locales::keys::ENGINE_TITLE)))
                    .child(body(copy(locale, "windowsEngineUse"), cx)),
                status_text(status, cx),
                cx,
            ));
        }

        let hint = match observed {
            Some(SystemPermissionState::Windows { elevated, .. }) => {
                let mut text = copy(locale, "windowsBackground").to_string();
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
        if let Some(error) = applications.error.as_deref() {
            app_body.push(notice(
                copy_with(locale, locales::keys::APPLICATIONS_FAILED, &[("message", error)]),
                cx,
            ));
        }
        if let Some(error) = icons.error.as_deref() {
            app_body.push(notice(
                copy_with(locale, locales::keys::ICONS_FAILED, &[("message", error)]),
                cx,
            ));
        }
        match &apps {
            None => app_body.push(body(copy(locale, locales::keys::NO_APPS), cx)),
            Some(apps) => {
                if apps.allowed_apps.is_empty() && apps.blocked_apps.is_empty() && apps.session_grants.is_empty() {
                    app_body.push(body(copy(locale, locales::keys::NO_APPS), cx));
                }
                for (title, entries) in [
                    (locales::keys::ALLOWED_APPS, &apps.allowed_apps),
                    ("sessionGrants", &apps.session_grants),
                ] {
                    if entries.is_empty() {
                        continue;
                    }
                    let icons = icons.value.as_ref();
                    let rows: Vec<AnyElement> = grouped_apps(entries)
                        .into_iter()
                        .map(|(app, ids)| {
                            application_row(
                                app,
                                ids,
                                app.executable_path
                                    .as_ref()
                                    .and_then(|path| icons.and_then(|icons| icons.get(path))),
                                copy(locale, locales::keys::REVOKE),
                                busy || (title == locales::keys::ALLOWED_APPS && !apps.persistent_available),
                                |hero, id, window, cx| {
                                    hero.perform_cua_action(CuaAction::Revoke(id), window, cx)
                                },
                                cx,
                            )
                        })
                        .collect();
                    app_body.push(group(copy(locale, title), rows, cx));
                }
                if !apps.blocked_apps.is_empty() {
                    let rows: Vec<AnyElement> = grouped_apps(&apps.blocked_apps)
                        .into_iter()
                        .map(|(app, ids)| {
                            application_row(
                                app,
                                ids,
                                app.executable_path.as_ref().and_then(|path| icons.value.as_ref()?.get(path)),
                                copy(locale, locales::keys::RETRY_APPROVAL),
                                busy,
                                |hero, id, window, cx| {
                                    hero.perform_cua_action(CuaAction::RetryApproval(id), window, cx)
                                },
                                cx,
                            )
                        })
                        .collect();
                    app_body.push(group(copy(locale, locales::keys::BLOCKED_APPS), rows, cx));
                }
            }
        }

        let p = cx.theme().palette;
        div()
            .flex()
            .flex_col()
            .gap(px(32.0))
            .pt(px(8.0))
            .text_size(px(13.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(div().flex().flex_col().gap(px(8.0)).children(guidance))
                    .child(heading(copy(locale, locales::keys::TITLE), cx))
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
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .line_height(px(20.8))
                            .text_color(p.alias_label_secondary)
                            .child(hint),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(heading(copy(locale, locales::keys::APPLICATIONS_TITLE), cx))
                    .child(card(cx).child(div().flex().flex_col().gap(px(16.0)).p(px(16.0)).children(app_body))),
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
            let mut result = Ok(());
            for args in arguments {
                if let Err(error) = transport::call(endpoint, args).await {
                    result = Err(error);
                }
            }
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
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(13.0))
                .line_height(px(20.8))
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().palette.alias_label_secondary)
                .child(title),
        )
        .children(rows.into_iter().enumerate().map(|(index, row)| {
            div().when(index != 0, |d| d.child(separator(cx))).child(row)
        }))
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
const PREVIEW_ROOT: &str = r#"width="640" height="300" viewBox="0 0 640 300""#;

/// The page's preview as the original's `.preview` shows it: the column's full
/// width at the picture's 640:300 proportions, 24px above the panel. It is drawn
/// at twice its size in two halves, since one image in GPUI's sprite atlas is
/// at most 1024px a side and the whole picture at 2x is 1280px wide.
pub(super) fn preview(chinese: bool) -> AnyElement {
    use std::sync::{Arc, OnceLock};
    static HALVES: [OnceLock<[Arc<gpui::Image>; 2]>; 2] = [OnceLock::new(), OnceLock::new()];
    let halves = HALVES[usize::from(chinese)].get_or_init(|| {
        let svg = std::str::from_utf8(if chinese { PREVIEW_ZH_SVG } else { PREVIEW_SVG })
            .expect("the preview is UTF-8");
        [0, 320].map(|left| {
            let root = format!(r#"width="640" height="600" viewBox="{left} 0 320 300""#);
            Arc::new(gpui::Image::from_bytes(
                gpui::ImageFormat::Svg,
                svg.replacen(PREVIEW_ROOT, &root, 1).into_bytes(),
            ))
        })
    });
    let mut frame = gpui::div().flex().w_full().mb(gpui::px(24.0));
    frame.style().aspect_ratio = Some(640.0 / 300.0);
    frame
        .children(halves.iter().map(|half| gpui::img(half.clone()).w_1_2().h_full()))
        .into_any_element()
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
        assert_eq!(RETRY_APPROVAL, "cuaAccess/retryApproval");
        assert_eq!(WINDOWS_PROVIDER, "dsh-cua-windows");
        assert_eq!(INVENTORY, "pluginInventory/list");
    }

    #[test]
    #[cfg(windows)]
    fn application_actions_group_only_matching_executable_paths() {
        let app = |id: &str, path: Option<&str>| ApplicationGrant {
            id: id.into(),
            name: "Editor".into(),
            executable_path: path.map(str::to_owned),
        };
        let entries = [
            app("first", Some(r"C:\Editor.exe")),
            app("second", Some(r"C:\Editor.exe")),
            app("third", Some(r"D:\Editor.exe")),
            app("fourth", None),
            app("fifth", None),
        ];
        let rows = grouped_apps(&entries);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].1, ["first", "second"]);
        assert_eq!(rows[1].1, ["third"]);
    }

    #[test]
    fn permission_actions_carry_the_wire_name_and_the_client_language() {
        let locale = Locale::Ru;
        assert_eq!(
            CuaAction::Request(Permission::Accessibility).arguments(locale),
            vec![json!({"permission": "accessibility", "locale": "ru"})]
        );
        assert_eq!(
            CuaAction::OpenSettings(Permission::ScreenRecording).arguments(locale),
            vec![json!({"permission": "screenRecording", "locale": "ru"})]
        );
        assert_eq!(
            CuaAction::Revoke(vec!["one".into(), "two".into()]).arguments(locale),
            vec![json!({"id": "one"}), json!({"id": "two"})]
        );
        assert_eq!(
            CuaAction::RetryApproval(vec!["com.example.app".into()]).arguments(locale),
            vec![json!({"id": "com.example.app"})]
        );
    }

    #[test]
    fn action_toasts_match_the_oracle_outcomes() {
        assert_eq!(CuaAction::Request(Permission::Accessibility).toast(), "requested");
        assert_eq!(
            CuaAction::OpenSettings(Permission::ScreenRecording).toast(),
            "opened"
        );
        assert_eq!(CuaAction::Revoke(vec!["a".into()]).toast(), "revoked");
        assert_eq!(CuaAction::RetryApproval(vec!["a".into()]).toast(), "retryAllowed");
        assert!(CuaAction::Revoke(vec!["a".into()]).success_tone());
        assert!(!CuaAction::Request(Permission::Accessibility).success_tone());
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
