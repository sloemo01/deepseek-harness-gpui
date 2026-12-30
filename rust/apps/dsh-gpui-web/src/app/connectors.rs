//! The connectors of the Plugins page. The official ones remain usable with no MCP service.
//! Custom rows, the server form and the import sheet share one live controller.

mod column;
mod controller;
mod detail;
mod form;
mod frame;
mod import;
mod list;
mod server_page;
mod toggle;

pub(super) use column::Arrived;
pub(super) use frame::sixteen_by_nine;
pub(super) use controller::{Controller, Navigate};

use std::rc::Rc;
use std::sync::{Arc, LazyLock};

use dsh_client_ui_plugin_manager::units::u153b::effects::Action;
use dsh_client_ui_plugin_manager::units::u153b::state::{ConfirmedSpec, Snapshot, Status};
use dsh_client_ui_primitives::units::u146c::atoms::{ButtonSize, ButtonVariant, TagTone, button, tag};
use dsh_ui_prelude::ActiveTheme;
use dsh_ui_prelude::metrics::radius;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Image, ImageFormat, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, Styled as _, Window, div, img, px,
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
    LazyLock::new(|| CONNECTORS.iter().map(|c| (preview(c.preview), preview(c.preview_zh))).collect());

/// A feature picture at 16:9, drawn large enough to stay sharp.
fn preview(bytes: &'static [u8]) -> Arc<Image> {
    let text = std::str::from_utf8(bytes).expect("the preview is UTF-8");
    let framed = sixteen_by_nine(text).replacen(r#"width="640" height="360""#, r#"width="1024" height="576""#, 1);
    Arc::new(Image::from_bytes(ImageFormat::Svg, framed.into_bytes()))
}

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

/// What a connector's page asks the Plugins page to do.
pub(super) enum Intent {
    /// The page of its bundle.
    OpenPackage(String),
    /// A plugin manager action: install, switch, or reload.
    Act(Action),
}

pub(super) type Dispatch = Rc<dyn Fn(Intent, &mut Window, &mut App)>;

/// The page of the official connector that `page` names, in a column of `width`.
pub(super) fn render(
    page: &str,
    snapshot: &Snapshot,
    language: &str,
    width: f32,
    dispatch: Dispatch,
    cx: &App,
) -> Option<AnyElement> {
    let id = page.strip_prefix(CONNECTOR_PAGE)?;
    let index = CONNECTORS.iter().position(|connector| connector.id == id)?;
    let package = CONNECTORS[index].package;
    // The connectors are released with DSH at the version of this bundle.
    let version =
        snapshot.packages.iter().find(|bundle| bundle.name == BUNDLE).and_then(|bundle| bundle.version.clone());
    let busy = snapshot.bundle_busy(package);
    Some(connector_page(index, state_of(snapshot, package), busy, version, language, width, dispatch, cx))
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
    dsh_client_ui_primitives::units::u146c::plugin_action_button(
        id,
        dsh_client_ui_primitives::units::u146c::PluginAction::Install,
        t(language, "install"),
        true,
        None,
        false,
        Rc::new(move |window: &mut Window, cx: &mut App| {
            dispatch(
                Intent::Act(Action::InstallFrom {
                    spec: spec.clone(),
                    registry: None,
                    confirmed: ConfirmedSpec { title: title.clone(), version: version.clone() },
                }),
                window,
                cx,
            )
        }),
        cx,
    )
    .into_any_element()
}

/// A connector's own page, laid out as a plugin's: picture, name with its state, description, the one
/// button and the 16:9 feature preview.
fn connector_page(
    index: usize,
    state: Option<State>,
    busy: bool,
    version: Option<String>,
    language: &str,
    width: f32,
    dispatch: Dispatch,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let connector = &CONNECTORS[index];
    let title = t(language, &format!("{}.title", connector.id));
    let mut actions = div().debug_selector(|| "connector-page-actions".into()).flex().flex_wrap().items_center().gap(px(10.0)).mt(px(16.0));
    if state == Some(State::Missing)
        && let Some(version) = version
    {
        actions = actions.child(install_button(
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
        let toggle = dispatch.clone();
        let open = dispatch.clone();
        actions = actions
            .child(toggle::enable_button(
                "connector-page-enable",
                state == Some(State::Enabled),
                busy,
                false,
                move |enabled, window, cx| {
                    toggle(Intent::Act(Action::SetEnabled { package: package.into(), enabled }), window, cx)
                },
                cx,
            ))
            .child(button(
                "connector-page-open",
                t(language, "installed"),
                ButtonVariant::Ghost,
                ButtonSize::Md,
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
        .debug_selector(|| "connector-page".into())
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(48.0))
                .mb(px(14.0))
                .rounded(px(radius::MD))
                .bg(p.alias_bg_layer_2)
                .border(dsh_ui_prelude::components::hairline())
                .border_color(p.alias_border_l2)
                .child(img(ICONS[index].clone()).size(px(36.0))),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .min_w_0()
                .child(
                    div()
                        .text_size(px(22.0))
                        .line_height(px(30.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .child(title),
                )
                .when(state == Some(State::Missing), |el| {
                    el.child(tag(TagTone::Outline, t(language, "notInstalled"), cx))
                }),
        )
        .child(
            div()
                .mt(px(8.0))
                .text_size(px(14.0))
                .line_height(px(24.0))
                .text_color(p.alias_label_secondary)
                .child(t(language, &format!("{}.description", connector.id))),
        )
        .child(actions)
        .child(
            // Sized here, since a picture sized by the layout engine keeps the
            // height it would have at its largest width.
            div()
                .debug_selector(|| "connector-page-preview".into())
                .flex_none()
                .mt(px(24.0))
                .w(px(width.min(960.0)))
                .h(px(width.min(960.0) * 9.0 / 16.0))
                .child(
                    img(if language == "zh" { chinese.clone() } else { english.clone() })
                        .size_full()
                        .rounded(px(radius::XL)),
                ),
        )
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
    }

    #[test]
    fn custom_routes_and_placeholder_values_are_not_reinterpreted() {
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
