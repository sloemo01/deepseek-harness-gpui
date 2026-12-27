//! rc.4 official-bundles catalog (title and description only). Only these exact
//! names can cross the installation boundary, never an arbitrary card spec.
use super::*;
use std::sync::OnceLock;

pub(super) const TAB: &str = "@deepseek-ai/dsh-client-ui-connectors";

#[derive(Deserialize)]
pub(super) struct Connector {
    pub name: String,
    pub title: LocalizedText,
    pub description: LocalizedText,
}

pub(super) fn catalog() -> &'static [Connector] {
    static CONNECTORS: OnceLock<Vec<Connector>> = OnceLock::new();
    CONNECTORS.get_or_init(|| {
        serde_json::from_str(include_str!("connectors.json")).expect("embedded connector catalog")
    })
}

pub(super) fn hidden(name: &str) -> bool {
    matches!(
        name.strip_prefix("@deepseek-ai/dsh-"),
        Some(
            "base"
                | "web-app"
                | "desktop-host"
                | "headless"
                | "sdk-app"
                | "sdk-preset"
                | "acp-app"
                | "sdk-minimal"
                | "cua-mcp"
                | "experimental-tool-worktree"
                | "client-ui-exec-host"
        )
    )
}

pub(super) enum Target<'a> {
    Install(&'static Connector),
    Enable(&'a Bundle, bool),
}

pub(super) fn target<'a>(bundles: &'a [Bundle], name: &str) -> Option<Target<'a>> {
    let bundle = bundles.iter().find(|b| b.name == name);
    match catalog().iter().find(|c| c.name == name) {
        None => bundle
            .filter(|b| b.eligible())
            .map(|b| Target::Enable(b, false)),
        Some(c) => match bundle.filter(|b| b.installed) {
            None => Some(Target::Install(c)),
            Some(b) if !b.missing && !b.read_only && !b.error => Some(Target::Enable(b, true)),
            _ => None,
        },
    }
}

/// The profile owner must validate the installed identity before committing.
#[derive(Debug, PartialEq, Eq)]
pub struct InstallRequest {
    pub spec: String,
    pub options: Value,
}

impl Connector {
    pub(super) fn request(&self, version: &str, approved: Option<Vec<String>>) -> InstallRequest {
        let mut options =
            json!({"saveExact":true, "expected":{"name":self.name,"version":version}});
        if let Some(names) = approved {
            options["approvedBuilds"] = json!(names);
        }
        InstallRequest {
            spec: format!("{}@{version}", self.name),
            options,
        }
    }
}

pub struct InstallResult {
    pub change: ChangeResult,
    pub package_result_kind: Option<String>,
    pub pending_builds: Vec<String>,
}

impl InstallResult {
    pub(super) fn blocked(&self) -> Option<&[String]> {
        (self.package_result_kind.as_deref() == Some("build-blocked")
            && !self.pending_builds.is_empty())
        .then_some(&self.pending_builds)
    }
}

pub(super) fn recorded_builds(previous: Option<&Decision>, id: &CardId) -> Option<Vec<String>> {
    let decision =
        previous.filter(|d| d.phase == "failed" && d.action == ACTION && &d.card_id == id)?;
    let names: Vec<String> =
        serde_json::from_value(decision.data.as_ref()?.get("pendingBuilds")?.clone()).ok()?;
    (!names.is_empty()).then_some(names)
}
