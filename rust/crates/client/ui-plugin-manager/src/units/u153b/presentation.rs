//! Localized labels for the native page, dialogs and toasts.

use super::{
    locales::message,
    protocol::{ErrorCode, IncompatiblePlugin, LocalizedText, Metadata, RestartReason},
    state::{BackgroundOutcome, FailedAction, Notice, NoticeKind, PackageRow, PackageView},
};
use dsh_ui_prelude::gpui::http_client::Url;

/// Translate function supplied by the locale seat.
pub type Translate<'a> = dyn Fn(&str, &[(&str, &str)]) -> String + 'a;

/// Lookup the original plugin-manager dictionary for the selected language.
pub fn translate(language: &str, key: &str, values: &[(&str, &str)]) -> String {
    message(language, key, values)
}

pub(super) fn js_whitespace(c: char) -> bool {
    matches!(c, '\u{0009}'..='\u{000D}' | '\u{0020}' | '\u{00A0}' | '\u{1680}' |
        '\u{2000}'..='\u{200A}' | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}' | '\u{FEFF}')
}

pub(super) fn js_trim(value: &str) -> &str {
    value.trim_matches(js_whitespace)
}

/// Short technical name used for ordering, not the localized card title.
pub fn short_name(name: &str) -> &str {
    let unscoped = if name.starts_with('@') {
        name.split_once('/').map_or(name, |(_, tail)| tail)
    } else {
        name
    };
    unscoped.strip_prefix("dsh-").map_or(unscoped, |tail| {
        tail.strip_prefix("host-")
            .or_else(|| tail.strip_prefix("client-"))
            .unwrap_or(tail)
    })
}

const NPM_HOST: &str = "registry.npmjs.org";

/// Label and actual host separately; malformed remembered choices are displayed verbatim.
pub fn registry_text(
    registry: Option<&str>,
    resolved: Option<&str>,
    t: &Translate<'_>,
) -> (String, String) {
    let Some(raw) = registry.or(resolved) else {
        return (t("registryDefault", &[]), NPM_HOST.into());
    };
    let host = match Url::parse(raw) {
        Ok(url) => {
            let host = url.host_str().unwrap_or_default();
            url.port()
                .map_or_else(|| host.to_owned(), |port| format!("{host}:{port}"))
        }
        Err(_) => raw.to_owned(),
    };
    let label = match host.as_str() {
        NPM_HOST => t("registryOfficial", &[]),
        "registry.npmmirror.com" => t("registryNpmmirror", &[]),
        _ => host.clone(),
    };
    (label, host)
}

pub use dsh_util_official_bundles::units::u072b::EXPERIMENTAL_BUNDLES;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayText {
    pub title: String,
    pub description: Option<String>,
}

const CONNECTORS: &str = "@deepseek-ai/dsh-client-ui-connectors";

/// What the Connectors plugin does here. The text in its package names a tab
/// that the page no longer has.
const CONNECTORS_TEXT: [(&str, &str); 8] = [
    ("en", "Install and open official connectors from the Connectors group in Plugins, or add custom MCP servers."),
    ("zh", "在“插件”页的“连接器”分组中安装和打开官方连接器，也可添加自定义 MCP 服务器。"),
    ("ja", "「プラグイン」の「コネクタ」グループから公式コネクタをインストールして開けます。カスタム MCP サーバーも追加できます。"),
    ("es", "Instala y abre los conectores oficiales desde el grupo Conectores de Complementos, o añade servidores MCP personalizados."),
    ("fr", "Installez et ouvrez les connecteurs officiels depuis le groupe Connecteurs des Plugins, ou ajoutez des serveurs MCP personnalisés."),
    ("de", "Offizielle Konnektoren in der Gruppe „Konnektoren“ unter Plugins installieren und öffnen oder eigene MCP-Server hinzufügen."),
    ("ru", "Устанавливайте и открывайте официальные коннекторы в группе «Коннекторы» на странице «Плагины» или добавляйте пользовательские MCP-серверы."),
    ("pt", "Instale e abra os conectores oficiais no grupo Conectores dos Plug-ins ou adicione servidores MCP personalizados."),
];

fn connectors_text() -> LocalizedText {
    LocalizedText::Translations {
        english: CONNECTORS_TEXT[0].1.into(),
        values: CONNECTORS_TEXT
            .iter()
            .map(|(language, text)| ((*language).to_owned(), (*text).to_owned()))
            .collect(),
    }
}

fn display_text(
    name: &str,
    metadata: Option<&Metadata>,
    resolve: impl Fn(&LocalizedText) -> String,
) -> DisplayText {
    let own = (name == CONNECTORS).then(connectors_text);
    DisplayText {
        title: metadata
            .and_then(|meta| meta.title.as_ref())
            .map_or_else(|| name.into(), &resolve),
        description: own
            .as_ref()
            .or_else(|| metadata.and_then(|meta| meta.description.as_ref()))
            .map(resolve)
            .filter(|value| !value.is_empty()),
    }
}

/// Resolve metadata with the application's locale chain and independently mark experimental bundles.
pub fn package_text(
    package: &PackageView,
    resolve: impl Fn(&LocalizedText) -> String,
) -> (DisplayText, bool) {
    (
        display_text(&package.name, package.meta.as_ref(), resolve),
        EXPERIMENTAL_BUNDLES.contains(&package.name.as_str()),
    )
}

/// Resolve row metadata with its full module specifier as the final title fallback.
pub fn row_text(row: &PackageRow, resolve: impl Fn(&LocalizedText) -> String) -> DisplayText {
    display_text(
        &row.declared.module_name,
        row.declared.meta.as_ref(),
        resolve,
    )
}

/// Show familiar names for known platforms, preserving other Node ids verbatim.
pub fn platform_text(platforms: &[String], t: &Translate<'_>) -> String {
    if platforms.is_empty() {
        return t("reasonUnsupportedPlatform", &[]);
    }
    let mut list = String::new();
    for (index, platform) in platforms.iter().enumerate() {
        if index != 0 {
            let separator = if index + 1 == platforms.len() {
                "platformListLastSeparator"
            } else {
                "platformListSeparator"
            };
            list.push_str(&t(separator, &[]));
        }
        let label = match platform.as_str() {
            "darwin" => t("platformDarwin", &[]),
            "win32" => t("platformWin32", &[]),
            "linux" => t("platformLinux", &[]),
            "wsl" => t("platformWsl", &[]),
            _ => platform.clone(),
        };
        list.push_str(&label);
    }
    t("reasonUnsupportedPlatformList", &[("platforms", &list)])
}

/// Render a refusal, preserving diagnostics only where the Host's operation-error calls for them.
pub fn management_text(
    code: ErrorCode,
    diagnostic: Option<&str>,
    incompatible: &[IncompatiblePlugin],
    platforms: &[String],
    installing: bool,
    t: &Translate<'_>,
) -> String {
    let key = match code {
        ErrorCode::ManagementRequired => "reasonManagementRequired",
        ErrorCode::Unaddressable => "reasonUnaddressable",
        ErrorCode::UnknownPlugin => "reasonUnknownPlugin",
        ErrorCode::InvalidSpec => "reasonInvalidSpec",
        ErrorCode::AlreadyInstalled => "reasonAlreadyInstalled",
        ErrorCode::AmbiguousInstall => "reasonAmbiguousInstall",
        ErrorCode::NotBundle => "reasonNotBundle",
        ErrorCode::UnreadableAtStartup => "reasonUnreadableAtStartup",
        ErrorCode::NotRemovable => "reasonNotRemovable",
        ErrorCode::StopProfile => "reasonStopProfile",
        ErrorCode::BundleInUse => "reasonBundleInUse",
        ErrorCode::StaleApproval => "reasonStaleApproval",
        ErrorCode::UnsupportedPlatform => return platform_text(platforms, t),
        ErrorCode::UnexpectedPackage => "reasonUnexpectedPackage",
        ErrorCode::OperationError => {
            return diagnostic
                .filter(|s| !s.is_empty())
                .map_or_else(|| t("reasonOperationError", &[]), str::to_owned);
        }
        ErrorCode::IncompatibleVersion => {
            let mut sentences = Vec::new();
            if incompatible.is_empty() {
                sentences.push(t("reasonIncompatibleVersionUnnamed", &[]));
            }
            for item in incompatible {
                let name = format!("{}@{}", item.name, item.version);
                let requirements = item
                    .requirements
                    .iter()
                    .map(|(name, range)| format!("{name} {range}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                sentences.push(t(
                    "reasonIncompatibleVersion",
                    &[
                        ("plugin", &name),
                        ("runtime", &item.runtime_version),
                        ("requirements", &requirements),
                    ],
                ));
            }
            sentences.push(t(
                if installing {
                    "reasonIncompatibleInstall"
                } else {
                    "reasonIncompatibleInstalled"
                },
                &[],
            ));
            return sentences.join(&t("sentenceSeparator", &[]));
        }
    };
    t(key, &[])
}

/// Render either restart prompt; missing reasons do not leave a trailing space.
pub fn restart_text(key: &str, reason: Option<RestartReason>, t: &Translate<'_>) -> String {
    let name = reason
        .map(|reason| {
            t(
                match reason {
                    RestartReason::NoHmr => "restartReasonNoHmr",
                    RestartReason::PackageMoved => "restartReasonPackageMoved",
                    RestartReason::HostModule => "restartReasonHostModule",
                    RestartReason::UnmanagedPlugin => "restartReasonUnmanagedPlugin",
                    RestartReason::ModuleComparison => "restartReasonModuleComparison",
                },
                &[],
            )
        })
        .unwrap_or_default();
    t(key, &[("reason", &name)])
        .trim_end_matches(js_whitespace)
        .to_owned()
}

/// Produce the exact localized toast sentence for an action's outcome.
pub fn notice_text(notice: &Notice, t: &Translate<'_>) -> String {
    match &notice.kind {
        NoticeKind::Restart { reason, .. } => restart_text("restartNotice", *reason, t),
        NoticeKind::Overridden { package } => t("overriddenNotice", &[("name", package)]),
        NoticeKind::Cancelled => t("installCancelled", &[]),
        NoticeKind::RefreshFailed => t("refreshError", &[]),
        NoticeKind::Install(outcome) => t(
            match outcome {
                BackgroundOutcome::Done => "installBackgroundDone",
                BackgroundOutcome::Failed => "installBackgroundFailed",
                BackgroundOutcome::Unconfirmed => "installBackgroundUnconfirmed",
                BackgroundOutcome::Applying => "installBackgroundApplying",
                BackgroundOutcome::Unknown => "installBackgroundUnknown",
            },
            &[],
        ),
        NoticeKind::Failed {
            action,
            reason,
            code,
            incompatible,
            platforms,
            ..
        } => {
            let mut reason = code.map_or_else(
                || reason.clone(),
                |code| management_text(code, Some(reason), incompatible, platforms, false, t),
            );
            if reason.is_empty() {
                reason = t("reasonOperationError", &[]);
            }
            t(
                match action {
                    FailedAction::Enable => "failedEnable",
                    FailedAction::Disable => "failedDisable",
                    FailedAction::Uninstall => "failedUninstall",
                    FailedAction::RowEnable => "failedRowEnable",
                    FailedAction::RowDisable => "failedRowDisable",
                },
                &[("reason", &reason)],
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_connectors_plugin_names_its_group_and_not_the_tab_of_before() {
        let packaged = Metadata {
            description: Some(LocalizedText::Literal("Adds a Connectors tab to Plugins.".into())),
            ..Default::default()
        };
        let english = |text: &LocalizedText| match text {
            LocalizedText::Literal(text) => text.clone(),
            LocalizedText::Translations { english, values } => {
                assert_eq!(values.len(), 8);
                english.clone()
            }
        };
        let shown = |name: &str| display_text(name, Some(&packaged), english).description.unwrap();
        assert!(shown(CONNECTORS).contains("Connectors group"));
        assert_eq!(shown("@deepseek-ai/other"), "Adds a Connectors tab to Plugins.");
    }

    #[test]
    fn registry_labels_report_the_registry_pnpm_actually_names() {
        let t = |key: &str, _: &[(&str, &str)]| key.to_owned();
        assert_eq!(
            registry_text(None, None, &t),
            ("registryDefault".into(), NPM_HOST.into())
        );
        assert_eq!(
            registry_text(None, Some("https://REGISTRY.NPMJS.ORG:443"), &t),
            ("registryOfficial".into(), NPM_HOST.into())
        );
        assert_eq!(
            registry_text(Some("https://private.example:8443/a"), None, &t),
            ("private.example:8443".into(), "private.example:8443".into())
        );
    }

    #[test]
    fn unsupported_platform_copy_preserves_unknown_ids_and_localized_joiners() {
        let en = |name: &str, args: &[(&str, &str)]| translate("en", name, args);
        let zh = |name: &str, args: &[(&str, &str)]| translate("zh", name, args);
        assert_eq!(platform_text(&[], &en), en("reasonUnsupportedPlatform", &[]));
        assert_eq!(platform_text(&["wsl".into()], &en), "This plugin only supports WSL.");
        let names = ["darwin", "win32", "linux", "freebsd"].map(str::to_owned);
        assert_eq!(platform_text(&names, &en), "This plugin only supports macOS, Windows, Linux and freebsd.");
        assert_eq!(platform_text(&names, &zh), "此插件仅支持 macOS、Windows、Linux 和 freebsd");
    }

    #[test]
    fn localization_keeps_separator_and_host_diagnostic() {
        let t = |key: &str, args: &[(&str, &str)]| translate("zh", key, args);
        assert_eq!(translate("fr", "sentenceSeparator", &[]), "  ");
        assert_eq!(translate("zh", "sentenceSeparator", &[]), "");
        assert_eq!(
            management_text(
                ErrorCode::OperationError,
                Some("pnpm stderr"),
                &[],
                &[],
                false,
                &t
            ),
            "pnpm stderr"
        );
        let text = management_text(ErrorCode::IncompatibleVersion, None, &[], &[], true, &t);
        assert_eq!(
            text,
            format!(
                "{}{}",
                t("reasonIncompatibleVersionUnnamed", &[]),
                t("reasonIncompatibleInstall", &[])
            )
        );
    }
}
