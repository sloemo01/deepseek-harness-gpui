//! Plugin mechanisms the native shell cannot host, read from install-time
//! classification so the plugin page reports them instead of the plugin
//! silently doing nothing.

use dsh_ui_prelude::Locale;

/// A mechanism a plugin relies on that has no native counterpart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Unsupported {
    /// Client code that queries and patches the Web client's slot DOM.
    DomPatching,
    /// Host code that injects markup into the Web server's boot HTML.
    IndexInject,
}

impl Unsupported {
    fn key(self) -> &'static str {
        match self {
            Self::DomPatching => "reason.domPatching",
            Self::IndexInject => "reason.indexInject",
        }
    }
}

/// The mechanisms `source`, one package file, relies on.
pub(crate) fn detect(source: &str) -> Vec<Unsupported> {
    let mut found = Vec::new();
    if source.contains("querySelector") && source.contains("[data-slot=") {
        found.push(Unsupported::DomPatching);
    }
    if source.contains("webserver/index-inject") {
        found.push(Unsupported::IndexInject);
    }
    found
}

/// Mechanisms the installed desktop-profile package `name` relies on, read
/// from the validated zero-copy install-time index. The UI thread never scans
/// `node_modules`; install-time classification already owns that evidence.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn installed(name: &str, _version: Option<&str>) -> Vec<Unsupported> {
    let (host_dom, index_inject) = crate::platform::plugin_index_native::package_mechanisms(name);
    let mut found = Vec::new();
    if host_dom {
        found.push(Unsupported::DomPatching);
    }
    if index_inject {
        found.push(Unsupported::IndexInject);
    }
    found
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn installed(_name: &str, _version: Option<&str>) -> Vec<Unsupported> {
    Vec::new()
}

const COPY: &[(Locale, &str, &str)] = &[
    (Locale::En, "badge", "Unsupported in native app"),
    (
        Locale::En,
        "reason.domPatching",
        "Unsupported in the native app: this plugin finds and patches the Web client's page elements (querySelector on data-slot), which the native app does not render.",
    ),
    (
        Locale::En,
        "reason.indexInject",
        "Unsupported in the native app: this plugin injects into the Web server's boot page (webserver/index-inject), which the native app does not load.",
    ),
    (Locale::Zh, "badge", "原生应用不支持"),
    (
        Locale::Zh,
        "reason.domPatching",
        "原生应用不支持：此插件查找并修改 Web 客户端的页面元素（对 data-slot 使用 querySelector），原生应用不渲染这些元素。",
    ),
    (
        Locale::Zh,
        "reason.indexInject",
        "原生应用不支持：此插件向 Web 服务器的启动页面注入内容（webserver/index-inject），原生应用不加载该页面。",
    ),
];

fn text(locale: Locale, key: &str) -> String {
    let find = |locale| {
        COPY.iter()
            .find(|(l, k, _)| *l == locale && *k == key)
            .map(|(_, _, text)| *text)
    };
    find(locale)
        .or_else(|| find(Locale::En))
        .unwrap_or(key)
        .to_owned()
}

/// Badge text for a package with unsupported mechanisms.
pub(crate) fn badge(locale: Locale) -> String {
    text(locale, "badge")
}

/// The reason line for `mechanism`.
pub(crate) fn reason(locale: Locale, mechanism: Unsupported) -> String {
    text(locale, mechanism.key())
}

#[cfg(test)]
mod tests {
    use super::{Unsupported, detect};

    #[test]
    fn reports_web_client_dom_patching_and_boot_html_injection() {
        let rotator =
            r#"const bar = document.querySelector('[data-slot="conversation.composer.bar"]')"#;
        assert_eq!(detect(rotator), [Unsupported::DomPatching]);
        let bowl = r#"root.on('webserver/index-inject', (html) => html)"#;
        assert_eq!(detect(bowl), [Unsupported::IndexInject]);
    }

    #[test]
    fn leaves_plugins_using_hosted_anchors_supported() {
        let expand = r#"document.querySelector("[data-conversation-scroll]"); new MutationObserver(() => {})"#;
        assert!(detect(expand).is_empty());
    }
}
