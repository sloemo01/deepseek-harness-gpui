//! What a session is told about DSH itself.
//!
//! The bundled prompt sections describe the original application: a
//! TypeScript checkout behind a web page. The texts here replace the ones that
//! name the product, its source and its interface.

use std::path::{Path, PathBuf};

const IDENTITY: &str =
    "You are an AI agent running in DSH, the native Rust rewrite of DeepSeek Harness.";

const SOURCE: &str = "DSH is written in Rust: GPUI draws its interface, and its sessions and agent loop are Rust code. It is a rewrite of DeepSeek Harness, a TypeScript and Electron application, and it keeps that application's plugin system: a Node child process runs JavaScript plugin packages, including bundled ones that provide some tools and features. Documentation and code that describe a TypeScript, Electron or Vite application are about the original; they apply to DSH only for plugins. When the runtime context names a DSH source checkout, DSH's own code is in the checkout's rust folder; its other top-level folders, such as packages and apps, hold the original, kept for reference. The checkout may be newer or older than the running application. The checkout location and current working directory are separate values and may differ; never infer the working directory from the checkout path. Use pwd to determine the current working directory. Use this checkout only to inspect or extend DSH itself.";

const INTERFACE: &str = "You are interacting with the user through DSH's own interface: its window, or the same interface opened in a web browser. When the user refers to \"this page\", \"this GUI\", or \"this app\" without naming another target, they mean this interface. It provides no implicit view or screenshot context. The interface is compiled Rust, not a web page built from client packages, so a change to its code reaches the user only after DSH is rebuilt, installed and restarted. A plugin is the way to add to DSH without rebuilding it. Do not install, quit or restart DSH unless the user asks: quitting it stops this session.";

/// DSH's own text for a bundled prompt section, or `None` for a section that
/// holds for both applications.
pub(crate) fn section_text(name: &str) -> Option<&'static str> {
    match name {
        "harness:identity" => Some(IDENTITY),
        "harness:source" => Some(SOURCE),
        "app:web-surface" => Some(INTERFACE),
        _ => None,
    }
}

/// The checkout DSH was built from, or the one `DSH_SOURCE_ROOT` names, while
/// it is on this computer. An installed copy usually has none.
pub(crate) fn source_checkout() -> Option<PathBuf> {
    let root = match std::env::var_os("DSH_SOURCE_ROOT").filter(|root| !root.is_empty()) {
        Some(root) => PathBuf::from(root),
        None => Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(3)?
            .to_path_buf(),
    };
    has_dsh_source(&root).then_some(root)
}

fn has_dsh_source(root: &Path) -> bool {
    root.join("rust/apps/dsh-gpui-web/Cargo.toml").is_file()
}

/// Runtime context for the source checkout.
pub(crate) fn source_context(checkout: Option<&Path>) -> String {
    match checkout {
        Some(root) => format!(
            "DSH source checkout: {}. DSH's own code is in: {}.",
            quoted(root),
            quoted(&root.join("rust"))
        ),
        None => "There is no DSH source checkout on this computer.".to_owned(),
    }
}

/// Runtime context for the interface. `url` is empty until a server publishes
/// the address it serves; `app` is the running macOS application.
pub(crate) fn interface_context(url: &str, app: Option<&Path>) -> String {
    let mut lines = Vec::new();
    if let Some(app) = app {
        lines.push(format!("DSH application: {}.", quoted(app)));
    }
    if !url.is_empty() {
        lines.push(format!("DSH web address: {}.", serde_json::json!(url)));
    }
    lines.join("\n")
}

/// The `.app` bundle `executable` runs from.
pub(crate) fn application_of(executable: &Path) -> Option<PathBuf> {
    let app = executable.ancestors().nth(3)?;
    (app.extension()? == "app").then(|| app.to_path_buf())
}

fn quoted(path: &Path) -> serde_json::Value {
    path.display().to_string().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rust_folder_of_a_checkout_is_named() {
        assert_eq!(
            source_context(Some(Path::new("/code/dsh"))),
            "DSH source checkout: \"/code/dsh\". DSH's own code is in: \"/code/dsh/rust\"."
        );
        assert_eq!(
            source_context(None),
            "There is no DSH source checkout on this computer."
        );
    }

    #[test]
    fn a_folder_without_the_rust_app_is_no_checkout() {
        let checkout = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(3)
            .unwrap();
        assert!(has_dsh_source(checkout));
        assert!(!has_dsh_source(&checkout.join("packages")));
    }

    #[test]
    fn the_interface_is_described_by_what_is_known() {
        let app = application_of(Path::new("/Applications/DSH.app/Contents/MacOS/dsh-native"));
        assert_eq!(app.as_deref(), Some(Path::new("/Applications/DSH.app")));
        assert_eq!(
            application_of(Path::new("/code/rust/target/release/dsh-native")),
            None
        );
        assert_eq!(interface_context("", None), "");
        assert_eq!(
            interface_context("", app.as_deref()),
            "DSH application: \"/Applications/DSH.app\"."
        );
        assert_eq!(
            interface_context("http://127.0.0.1:4567", None),
            "DSH web address: \"http://127.0.0.1:4567\"."
        );
    }
}
