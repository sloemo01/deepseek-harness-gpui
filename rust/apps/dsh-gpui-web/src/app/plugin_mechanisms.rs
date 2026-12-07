//! Plugin mechanisms the native shell cannot host, detected from the
//! installed package files so the plugin page reports them instead of the
//! plugin silently doing nothing.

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

/// Mechanisms the installed desktop-profile package `name` relies on, read once
/// per package and version.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn installed(name: &str, version: Option<&str>) -> Vec<Unsupported> {
    use std::cell::RefCell;
    use std::collections::HashMap;
    thread_local! {
        static SCANNED: RefCell<HashMap<(String, Option<String>), Vec<Unsupported>>> = RefCell::default();
    }
    let key = (name.to_owned(), version.map(str::to_owned));
    if let Some(found) = SCANNED.with_borrow(|scanned| scanned.get(&key).cloned()) {
        return found;
    }
    let root = profile_dir().join("node_modules").join(name);
    let mut found = Vec::new();
    scan(&root, 0, &mut found);
    found.sort();
    found.dedup();
    if !found.is_empty() {
        log::warn!("plugin {name}: unsupported in the native app: {found:?}");
    }
    SCANNED.with_borrow_mut(|scanned| scanned.insert(key, found.clone()));
    found
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn installed(_name: &str, _version: Option<&str>) -> Vec<Unsupported> {
    Vec::new()
}

/// The desktop profile the native Host boots, resolved as the Host resolves it.
#[cfg(not(target_arch = "wasm32"))]
fn profile_dir() -> std::path::PathBuf {
    let env = |key| {
        std::env::var_os(key)
            .filter(|value| !value.is_empty())
            .map(std::path::PathBuf::from)
    };
    env("DSH_DESKTOP_PROJECT_DIR").unwrap_or_else(|| {
        env("DSH_HOME")
            .or_else(|| env("HOME").map(|home| home.join(".dsh")))
            .unwrap_or_default()
            .join("profiles")
            .join("desktop")
    })
}

/// Scan the package's JavaScript files, skipping its own dependencies.
#[cfg(not(target_arch = "wasm32"))]
fn scan(dir: &std::path::Path, depth: usize, found: &mut Vec<Unsupported>) {
    const MAX_DEPTH: usize = 4;
    const MAX_FILE_BYTES: u64 = 4 << 20;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if depth < MAX_DEPTH
                && entry.file_name() != "node_modules"
                && entry.file_name() != ".git"
            {
                scan(&path, depth + 1, found);
            }
        } else if kind.is_file()
            && path
                .extension()
                .is_some_and(|ext| ext == "js" || ext == "mjs" || ext == "cjs")
            && entry
                .metadata()
                .is_ok_and(|meta| meta.len() <= MAX_FILE_BYTES)
            && let Ok(source) = std::fs::read_to_string(&path)
        {
            found.extend(detect(&source));
        }
    }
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
