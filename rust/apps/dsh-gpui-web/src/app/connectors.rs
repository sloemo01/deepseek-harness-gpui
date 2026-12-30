//! Plugins → Connectors. The official catalog remains usable with no MCP service.
//! Custom rows, the server form and the import sheet share one live controller.

mod column;
mod controller;
mod detail;
mod form;
mod import;
mod list;
mod server_page;

pub(super) use column::Arrived;
pub(super) use controller::{Controller, Navigate};
use controller::Panels;

use std::rc::Rc;
use std::sync::{Arc, LazyLock};

use dsh_client_ui_plugin_manager::units::u153b::effects::Action;
use dsh_client_ui_plugin_manager::units::u153b::state::{ConfirmedSpec, FailedAction, NoticeKind, Snapshot, Status};
use dsh_client_ui_primitives::units::u146c::atoms::{ButtonSize, ButtonVariant, TagTone, button, tag};
use dsh_ui_prelude::ActiveTheme;
use dsh_ui_prelude::metrics::radius;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Image, ImageFormat, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, img, px,
};

/// The bundle that contributes the tab.
pub(super) const BUNDLE: &str = "@deepseek-ai/dsh-client-ui-connectors";
/// The tab's id beside Installed.
pub(super) const TAB: &str = "connectors";
/// Page key prefix of a connector's own page.
const CONNECTOR_PAGE: &str = "connector:";

/// One official connector bundle, in display order.
struct Connector {
    id: &'static str,
    package: &'static str,
    icon: &'static [u8],
    preview: &'static [u8],
    preview_zh: &'static [u8],
}

macro_rules! connector {
    ($id:literal, $package:literal) => {
        Connector {
            id: $id,
            package: $package,
            icon: include_bytes!(concat!("../../assets/connectors/", $id, ".svg")),
            preview: include_bytes!(concat!("../../assets/connectors/previews/", $id, ".svg")),
            preview_zh: include_bytes!(concat!("../../assets/connectors/previews/", $id, ".zh.svg")),
        }
    };
}

const CONNECTORS: [Connector; 7] = [
    connector!("feishu", "@deepseek-ai/dsh-feishu"),
    connector!("wecom", "@deepseek-ai/dsh-wecom"),
    connector!("dingtalk", "@deepseek-ai/dsh-dingtalk"),
    connector!("tencent-meeting", "@deepseek-ai/dsh-tencent-meeting"),
    connector!("notion", "@deepseek-ai/dsh-notion"),
    connector!("tencent-docs", "@deepseek-ai/dsh-tencent-docs"),
    connector!("linear", "@deepseek-ai/dsh-linear"),
];

/// Decoded artwork, one image per file, built on first use.
static ICONS: LazyLock<Vec<Arc<Image>>> = LazyLock::new(|| CONNECTORS.iter().map(|c| svg(c.icon)).collect());
static PREVIEWS: LazyLock<Vec<(Arc<Image>, Arc<Image>)>> =
    LazyLock::new(|| CONNECTORS.iter().map(|c| (svg(c.preview), svg(c.preview_zh))).collect());

fn svg(bytes: &'static [u8]) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Svg, bytes.to_vec()))
}

include!("connectors_copy.rs");

/// `t(key, { name })` over the tab's dictionary; English stands in for a language without the key.
fn t(language: &str, key: &str) -> String {
    let find = |lang: &str| COPY.iter().find(|(l, k, _)| *l == lang && *k == key).map(|(_, _, text)| *text);
    find(language).or_else(|| find("en")).unwrap_or(key).to_owned()
}

/// Substitute only placeholders in the dictionary, never text inserted by another argument.
fn fmt(language: &str, id: &str, args: &[(&str, &str)]) -> String {
    let template = t(language, id);
    let mut rest = template.as_str();
    let mut out = String::new();
    while let Some((left, after)) = rest.split_once('{') {
        let Some((name, tail)) = after.split_once('}') else { break; };
        out.push_str(left);
        if let Some((_, value)) = args.iter().find(|(arg, _)| *arg == name) {
            out.push_str(value);
        } else {
            out.push('{');
            out.push_str(name);
            out.push('}');
        }
        rest = tail;
    }
    out.push_str(rest);
    out
}

/// Whether `package` is one of the official connectors.
pub(super) fn is_connector(package: &str) -> bool {
    CONNECTORS.iter().any(|connector| connector.package == package)
}

/// The packages of the official connectors.
pub(super) fn packages() -> Vec<String> {
    CONNECTORS.iter().map(|connector| connector.package.to_owned()).collect()
}

/// The picture of an official connector.
pub(super) fn icon_of(package: &str) -> Option<Arc<Image>> {
    let at = CONNECTORS.iter().position(|connector| connector.package == package)?;
    Some(ICONS[at].clone())
}

/// The key of an official connector's own page.
pub(super) fn page_of(package: &str) -> Option<String> {
    let connector = CONNECTORS.iter().find(|connector| connector.package == package)?;
    Some(format!("{CONNECTOR_PAGE}{}", connector.id))
}

pub(super) fn official_page(page: Option<&str>) -> bool {
    page.and_then(|page| page.strip_prefix(CONNECTOR_PAGE))
        .is_some_and(|id| CONNECTORS.iter().any(|c| c.id == id))
}

/// The tab's label.
pub(super) fn title(language: &str) -> String {
    t(language, "title")
}

fn t_name(language: &str, key: &str, name: &str) -> String {
    t(language, key).replace("{name}", name)
}

/// rc.3 `ConnectorStatus`, read from the plugin manager's bundle list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Missing,
    Installed,
    Enabled,
}

/// A connector's state once the list is read; `None` before then.
fn state_of(snapshot: &Snapshot, package: &str) -> Option<State> {
    if !matches!(snapshot.status, Status::Ready) {
        return None;
    }
    Some(match snapshot.packages.iter().find(|bundle| bundle.name == package) {
        Some(bundle) if bundle.installed && bundle.enabled => State::Enabled,
        Some(bundle) if bundle.installed => State::Installed,
        _ => State::Missing,
    })
}

/// What a click on the tab asks the Plugins page to do.
pub(super) enum Intent {
    /// rc.3 `openPage(page)`.
    OpenPage(String),
    /// rc.3 `openPackage(name)`: the bundle's page on the Installed tab, returning to this tab.
    OpenPackage(String),
    /// A plugin manager action: install, switch, or reload.
    Act(Action),
}

pub(super) type Dispatch = Rc<dyn Fn(Intent, &mut Window, &mut App)>;

/// The tab's content: a connector's own page when `page` names one, otherwise the official list.
pub(super) fn render(
    page: Option<&str>,
    snapshot: &Snapshot,
    language: &str,
    dispatch: Dispatch,
    custom: Panels,
    cx: &App,
) -> AnyElement {
    if let Some(detail) = custom.detail { return detail; }
    // The connectors are released with DSH at the version of this bundle.
    let version =
        snapshot.packages.iter().find(|bundle| bundle.name == BUNDLE).and_then(|bundle| bundle.version.clone());
    let section = div().flex().flex_col().gap(px(12.0));
    if let Some(index) = page
        .and_then(|page| page.strip_prefix(CONNECTOR_PAGE))
        .and_then(|id| CONNECTORS.iter().position(|c| c.id == id))
    {
        return section
            .child(connector_page(
                index,
                state_of(snapshot, CONNECTORS[index].package),
                version,
                language,
                dispatch,
                cx,
            ))
            .into_any_element();
    }
    let p = cx.theme().palette;
    let failed = match snapshot.notice.as_ref().map(|notice| &notice.kind) {
        Some(NoticeKind::Failed { action: FailedAction::Enable | FailedAction::Disable, package, .. }) => {
            CONNECTORS.iter().find(|c| c.package == package)
        }
        _ => None,
    };
    let notice = |text: String| {
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .text_size(px(13.0))
            .line_height(px(18.0))
            .text_color(p.alias_label_secondary)
            .child(text)
    };
    let retry = dispatch.clone();
    section
        .child(
            div().flex().flex_wrap().items_center().gap_x(px(12.0)).gap_y(px(8.0)).child(
                div()
                    .text_size(px(14.0))
                    .line_height(px(20.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(p.alias_label_secondary)
                    .child(t(language, "official")),
            ).when_some(custom.actions, |heading, actions| {
                heading.child(div().flex_1()).child(actions)
            }),
        )
        .when(matches!(snapshot.status, Status::Error | Status::Unavailable), |el| {
            el.child(notice(t(language, "loadFailed")).child(button(
                "connectors-retry",
                t(language, "retry"),
                ButtonVariant::Ghost,
                ButtonSize::Sm,
                None,
                false,
                Some(Rc::new(move |window: &mut Window, cx: &mut App| retry(Intent::Act(Action::Refresh), window, cx))),
                cx,
            )))
        })
        .when_some(failed, |el, connector| {
            el.child(notice(t_name(language, "switchFailed", &t(language, &format!("{}.title", connector.id)))))
        })
        .child(div().flex().flex_col().gap(px(2.0)).children(CONNECTORS.iter().enumerate().map(
            |(index, connector)| {
                row(
                    index,
                    state_of(snapshot, connector.package),
                    snapshot.bundle_busy(connector.package),
                    version.clone(),
                    language,
                    dispatch.clone(),
                    cx,
                )
            },
        )))
        .children(custom.list)
        .into_any_element()
}

fn icon_box(index: usize, cx: &App) -> gpui::Div {
    let p = cx.theme().palette;
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(48.0))
        .border(dsh_ui_prelude::components::hairline())
        .border_color(p.alias_border_l3)
        .rounded(px(radius::LG))
        .child(img(ICONS[index].clone()).size(px(36.0)))
}

fn install_button(
    id: SharedString,
    connector: &Connector,
    title: String,
    version: String,
    language: &str,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let spec = format!("{}@{version}", connector.package);
    button(
        id,
        t(language, "install"),
        ButtonVariant::Outline,
        ButtonSize::Sm,
        None,
        false,
        Some(Rc::new(move |window: &mut Window, cx: &mut App| {
            dispatch(
                Intent::Act(Action::InstallFrom {
                    spec: spec.clone(),
                    registry: None,
                    confirmed: ConfirmedSpec { title: title.clone(), version: version.clone() },
                }),
                window,
                cx,
            )
        })),
        cx,
    )
    .into_any_element()
}

/// rc.3 `ConnectorRow`: a read row opens the bundle page once installed and the connector's own page before; the
/// switch or Install sits at its end.
fn row(
    index: usize,
    state: Option<State>,
    busy: bool,
    version: Option<String>,
    language: &str,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let connector = &CONNECTORS[index];
    let title = t(language, &format!("{}.title", connector.id));
    let installed = matches!(state, Some(State::Installed | State::Enabled));
    let mut end = div().flex().flex_none().items_center();
    if installed {
        let toggle = dispatch.clone();
        let package = connector.package;
        let enabled = state == Some(State::Enabled);
        end = end.child(
            dsh_client_ui_primitives::units::u129a::switch(
                SharedString::from(format!("connector-switch-{}", connector.id)),
                enabled,
                (!busy).then_some(move |checked: bool, window: &mut Window, cx: &mut App| {
                    toggle(Intent::Act(Action::SetEnabled { package: package.into(), enabled: checked }), window, cx)
                }),
                cx,
            )
            // A click on the switch does not open the row.
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation()),
        );
    }
    if state == Some(State::Missing)
        && let Some(version) = version
    {
        end = end.child(div().on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(
            install_button(
                SharedString::from(format!("connector-install-{}", connector.id)),
                connector,
                title.clone(),
                version,
                language,
                dispatch.clone(),
                cx,
            ),
        ));
    }
    let main = div()
        .flex()
        .flex_1()
        .flex_col()
        .gap(px(2.0))
        .min_w_0()
        .child(div().text_size(px(14.0)).line_height(px(20.0)).font_weight(gpui::FontWeight::MEDIUM).child(title))
        .child(
            div()
                .text_size(px(13.0))
                .line_height(px(18.0))
                .text_color(p.alias_label_tertiary)
                .truncate()
                .child(t(language, &format!("{}.description", connector.id))),
        );
    let body = div()
        .id(SharedString::from(format!("connector-{}", connector.id)))
        .flex()
        .items_center()
        .gap(px(14.0))
        .mx(px(-8.0))
        .p(px(8.0))
        .rounded(px(radius::XL))
        .child(icon_box(index, cx))
        .child(main)
        .child(end);
    if state.is_none() {
        return body.into_any_element();
    }
    let package = connector.package;
    let id = connector.id;
    body.cursor_pointer()
        .hover(|el| el.bg(p.alias_interactive_bg_hover))
        .active(|el| el.bg(p.alias_interactive_bg_active))
        .on_click(move |_, window, cx| {
            let intent = if installed {
                Intent::OpenPackage(package.into())
            } else {
                Intent::OpenPage(format!("{CONNECTOR_PAGE}{id}"))
            };
            dispatch(intent, window, cx)
        })
        .into_any_element()
}

/// rc.3 `ConnectorPage`: the icon with Install or Installed at its end, the title with its state, the description,
/// and the feature preview at its drawn size or the page's width, whichever is smaller.
fn connector_page(
    index: usize,
    state: Option<State>,
    version: Option<String>,
    language: &str,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let connector = &CONNECTORS[index];
    let title = t(language, &format!("{}.title", connector.id));
    let mut head = div().flex().items_center().justify_between().gap(px(12.0)).child(icon_box(index, cx));
    if state == Some(State::Missing)
        && let Some(version) = version
    {
        head = head.child(install_button(
            "connector-page-install".into(),
            connector,
            title.clone(),
            version,
            language,
            dispatch.clone(),
            cx,
        ));
    }
    if matches!(state, Some(State::Installed | State::Enabled)) {
        let package = connector.package;
        let open = dispatch.clone();
        head = head.child(button(
            "connector-page-open",
            t(language, "installed"),
            ButtonVariant::Ghost,
            ButtonSize::Sm,
            None,
            false,
            Some(Rc::new(move |window: &mut Window, cx: &mut App| {
                open(Intent::OpenPackage(package.into()), window, cx)
            })),
            cx,
        ));
    }
    let (english, chinese) = &PREVIEWS[index];
    div()
        .flex()
        .flex_col()
        .child(head)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .min_w_0()
                .mt(px(20.0))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.0))
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(20.0))
                                .line_height(px(28.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .child(title),
                        )
                        .when(state == Some(State::Missing), |el| {
                            el.child(tag(TagTone::Outline, t(language, "notInstalled"), cx))
                        }),
                )
                .child(
                    div()
                        .text_size(px(14.0))
                        .line_height(px(22.0))
                        .text_color(p.alias_label_secondary)
                        .child(t(language, &format!("{}.description", connector.id))),
                ),
        )
        .child(div().mt(px(32.0)).w_full().max_w(px(640.0)).child(
            img(if language == "zh" { chinese.clone() } else { english.clone() }).w_full().rounded(px(radius::MD)),
        ))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_all_eight_languages() {
        let keys: Vec<&str> = COPY.iter().filter(|(l, _, _)| *l == "en").map(|(_, k, _)| *k).collect();
        assert_eq!(keys.len(), 137);
        for lang in ["zh", "ja", "es", "fr", "de", "ru", "pt"] {
            for key in &keys {
                assert!(COPY.iter().any(|(l, k, _)| *l == lang && k == key), "{lang} {key}");
            }
        }
        assert_eq!(t("ja", "official"), COPY.iter().find(|(l, k, _)| *l == "ja" && *k == "official").unwrap().2);
        assert!(!t_name("en", "switchFailed", "Notion").contains("{name}"));
    }

    #[test]
    fn custom_routes_and_placeholder_values_are_not_reinterpreted() {
        assert!(official_page(Some("connector:linear")));
        assert!(!official_page(Some("server:linear")));
        assert!(!official_page(Some("new")));
        let refusal = fmt("en", "custom.refused", &[("message", "{name}"), ("name", "other")]);
        assert!(refusal.contains("{name}"));
        assert_eq!(fmt("en", "import.blocked.template", &[]), t("en", "import.blocked.template"));
    }

    #[test]
    fn states_follow_the_bundle_list() {
        let mut snapshot = Snapshot::default();
        assert_eq!(state_of(&snapshot, "@deepseek-ai/dsh-notion"), None);
        snapshot.status = Status::Ready;
        assert_eq!(state_of(&snapshot, "@deepseek-ai/dsh-notion"), Some(State::Missing));
    }
}
