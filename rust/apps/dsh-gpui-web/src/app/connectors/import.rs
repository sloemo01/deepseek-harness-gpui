//! MCP import preview and confirmation. Only the Host reads the source files.
//! A write carries the identities and digests of the preview, never a URL,
//! command, source path, or configuration supplied by the UI.
mod source_switch;

use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};

use dsh_client_ui_primitives::units::{
    u131a::render::{ModalProps, RiskConfirmationProps, UiAction, modal, risk_confirmation},
    u131b::{StateDotAppearance, StateDotState, state_dot},
    u146c::atoms::{ButtonSize, ButtonVariant, TagTone, button, checkbox, tag},
};
use dsh_ui_prelude::{
    ActiveTheme,
    hint::{Side, hint},
};
use gpui::{AnyElement, App, Context, Div, FontWeight, SharedString, Window, div, prelude::*, px};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use source_switch::SourceSwitch;

use super::{
    controller::{Controller, message},
    fmt, t,
};
use crate::transport::unary_result;

/// Known sources in the order shown in the switch.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub(super) enum SourceKind {
    Codex,
    ClaudeCode,
    KimiCode,
    Zcode,
    Antigravity,
    #[serde(other)]
    Unknown,
}

impl SourceKind {
    fn label(self) -> &'static str {
        match self {
            Self::Codex => "import.source.codex",
            Self::ClaudeCode => "import.source.claude-code",
            Self::KimiCode => "import.source.kimi-code",
            Self::Zcode => "import.source.zcode",
            Self::Antigravity => "import.source.antigravity",
            Self::Unknown => unreachable!("unknown sources are discarded when decoding the scan"),
        }
    }
}

#[derive(Clone, Deserialize)]
pub(super) struct ImportSource {
    kind: SourceKind,
    path: String,
    #[serde(flatten)]
    state: SourceState,
}

#[derive(Clone, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
enum SourceState {
    Missing,
    Unreadable { reason: ReadFailure },
    Read {
        servers: Vec<Item>,
        #[serde(default)]
        held: u32,
    },
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "lowercase")]
enum ReadFailure {
    Access,
    Syntax,
}

impl ImportSource {
    fn items(&self) -> &[Item] {
        match &self.state {
            SourceState::Read { servers, .. } => servers,
            _ => &[],
        }
    }

    fn empty_label(&self) -> Option<&'static str> {
        match &self.state {
            SourceState::Missing => Some("import.file.missing"),
            SourceState::Unreadable { reason: ReadFailure::Access } => Some("import.file.access"),
            SourceState::Unreadable { reason: ReadFailure::Syntax } => Some("import.file.syntax"),
            SourceState::Read { servers, held } if servers.is_empty() => Some(if *held > 0 {
                "import.file.held"
            } else {
                "import.file.empty"
            }),
            _ => None,
        }
    }
}

/// Inspect the source kind before its payload: a later Host may give an
/// unknown source a state or server fields this UI cannot interpret.
fn decode_sources(rows: Vec<Value>) -> serde_json::Result<Vec<ImportSource>> {
    let mut sources = Vec::with_capacity(rows.len());
    for row in rows {
        let kind = SourceKind::deserialize(row.get("kind").unwrap_or(&Value::Null))?;
        if kind != SourceKind::Unknown {
            sources.push(serde_json::from_value::<ImportSource>(row)?);
        }
    }
    sources.sort_by_key(|source| source.kind);
    Ok(sources)
}

#[derive(Clone, Deserialize)]
struct Item {
    id: String,
    digest: String,
    name: String,
    project: Option<String>,
    command: Option<String>,
    disabled: bool,
    blocked: Option<Block>,
}

/// Why a server takes no pick, as the Host names it.
#[derive(Clone, Deserialize)]
struct Block {
    kind: String,
    #[serde(default)]
    detail: String,
    #[serde(default)]
    problems: Vec<String>,
}

impl Block {
    fn tag(&self) -> &'static str {
        if self.kind == "name-taken" {
            "import.tag.nameTaken"
        } else {
            "import.tag.blocked"
        }
    }

    fn reason(&self, language: &str) -> String {
        let label = format!("import.blocked.{}", self.kind);
        let mut text = fmt(language, &label, &[("detail", &self.detail)]);
        for problem in &self.problems {
            text.push('\n');
            text.push_str(&t(language, &format!("problem.{problem}")));
        }
        text
    }
}

#[derive(Serialize, PartialEq, Eq, Debug)]
struct ImportPick {
    id: String,
    digest: String,
}

#[derive(Clone, Deserialize)]
pub(super) struct ImportResult {
    id: String,
    #[serde(flatten)]
    outcome: Outcome,
}

#[derive(Clone, Deserialize)]
#[serde(tag = "status", rename_all = "lowercase")]
enum Outcome {
    Imported,
    Skipped,
    Failed { message: String },
}

// server-form.ts: credentialRef(name, ''). JS replaces each UTF-16 code unit
// outside the uppercase ASCII identifier alphabet, not just punctuation.
fn normalized(name: &str) -> String {
    name.to_uppercase()
        .encode_utf16()
        .map(|u| match u {
            65..=90 | 48..=57 => u as u8 as char,
            _ => '_',
        })
        .collect()
}

fn items(sources: &[ImportSource]) -> impl Iterator<Item = &Item> {
    sources.iter().flat_map(ImportSource::items)
}

struct Preview {
    sources: Vec<ImportSource>,
    source_switch: SourceSwitch,
    picked: HashSet<String>,
    counts: HashMap<String, usize>,
    stale: bool,
    /// Why the Host refused the import as a whole.
    failure: Option<String>,
    importing: bool,
    // None outside the second dialog. Each attempt starts unacknowledged.
    risk: Option<bool>,
}

impl Preview {
    fn new(sources: Vec<ImportSource>, stale: bool) -> Self {
        let mut names = HashSet::new();
        let mut counts = HashMap::new();
        let mut picked = HashSet::new();
        for item in items(&sources).filter(|i| i.blocked.is_none()) {
            let name = normalized(&item.name);
            *counts.entry(name.clone()).or_default() += 1;
            if !item.disabled && item.project.is_none() && names.insert(name) {
                picked.insert(item.id.clone());
            }
        }
        Self {
            sources,
            source_switch: SourceSwitch::default(),
            picked,
            counts,
            stale,
            failure: None,
            importing: false,
            risk: None,
        }
    }

    fn selected(&self) -> impl Iterator<Item = &Item> {
        items(&self.sources).filter(|i| i.blocked.is_none() && self.picked.contains(&i.id))
    }

    fn shown(&self, chosen: Option<SourceKind>) -> Option<SourceKind> {
        self.sources
            .iter()
            .find(|source| Some(source.kind) == chosen)
            .or_else(|| self.sources.iter().find(|source| !source.items().is_empty()))
            .or_else(|| self.sources.first())
            .map(|source| source.kind)
    }

    fn select(&mut self, id: &str, checked: bool) {
        let Some(item) = items(&self.sources).find(|i| i.id == id && i.blocked.is_none()) else {
            return;
        };
        if checked {
            let name = normalized(&item.name);
            for other in items(&self.sources).filter(|i| normalized(&i.name) == name) {
                self.picked.remove(&other.id);
            }
            self.picked.insert(id.to_owned());
        } else {
            self.picked.remove(id);
        }
    }
}

#[derive(Default)]
enum Phase {
    #[default]
    Closed,
    Scanning {
        stale: bool,
    },
    Failed {
        stale: bool,
        message: String,
    },
    Preview(Preview),
    Done {
        sources: Vec<ImportSource>,
        results: Vec<ImportResult>,
    },
}

#[derive(Default)]
pub(super) struct ImportState {
    phase: Phase,
    // Every new scan, confirmation and write invalidates older callbacks.
    generation: u64,
    tab: Option<SourceKind>,
    focus: Option<gpui::FocusHandle>,
}

#[derive(Clone)]
pub(super) enum Action {
    Open,
    Close,
    Retry,
    Scanned(u64, Result<Vec<ImportSource>, String>),
    Tab(SourceKind),
    Toggle(String, bool),
    Start,
    Acknowledge(bool),
    Confirm,
    Written(u64, Result<Vec<ImportResult>, String>),
}

enum Effect {
    Scan(u64),
    Write(u64, Vec<ImportPick>),
    Navigate(String),
}

fn imported_page(sources: &[ImportSource], results: &[ImportResult]) -> Option<Effect> {
    let first = results.iter().find(|r| matches!(r.outcome, Outcome::Imported))?;
    let item = items(sources).find(|item| item.id == first.id)?;
    Some(Effect::Navigate(format!("server:mcp-server-{}", item.name)))
}

impl ImportState {
    pub(super) fn busy(&self) -> bool {
        matches!(&self.phase, Phase::Preview(p) if p.importing)
    }
    pub(super) fn is_open(&self) -> bool {
        !matches!(self.phase, Phase::Closed)
    }

    fn scan(&mut self, stale: bool) -> Option<Effect> {
        self.generation += 1;
        self.phase = Phase::Scanning { stale };
        Some(Effect::Scan(self.generation))
    }

    pub(super) fn dismiss_risk(&mut self) {
        if let Phase::Preview(preview) = &mut self.phase
            && preview.risk.take().is_some()
        {
            self.generation += 1;
        }
    }

    pub(super) fn invalidate(&mut self) {
        self.focus = None;
        self.generation += 1;
        self.phase = Phase::Closed;
        self.tab = None;
    }

    fn apply(&mut self, action: Action) -> Option<Effect> {
        match action {
            Action::Open if !self.is_open() => return self.scan(false),
            Action::Close if !self.busy() => {
                match &mut self.phase {
                    Phase::Preview(p) if p.risk.is_some() => {
                        p.risk = None;
                        self.generation += 1;
                    }
                    Phase::Done { sources, results } => {
                        let navigate = imported_page(sources, results);
                        self.invalidate();
                        return navigate;
                    }
                    _ => self.invalidate(),
                }
            }
            Action::Retry => {
                if let Phase::Failed { stale, .. } = self.phase {
                    return self.scan(stale);
                }
            }
            Action::Scanned(n, result) if n == self.generation => {
                let Phase::Scanning { stale } = self.phase else {
                    return None;
                };
                self.phase = match result {
                    Err(message) => Phase::Failed { stale, message },
                    Ok(sources) => {
                        if !sources.iter().any(|s| Some(s.kind) == self.tab) {
                            self.tab = None;
                        }
                        Phase::Preview(Preview::new(sources, stale))
                    }
                };
            }
            Action::Written(n, result) if n == self.generation && self.busy() => {
                let Phase::Preview(p) = &mut self.phase else {
                    return None;
                };
                p.importing = false;
                let results = match result {
                    Ok(results) => results,
                    Err(message) => {
                        p.failure = Some(message);
                        return None;
                    }
                };
                // Never infer success from an empty, duplicate or partial reply.
                let ids: HashSet<_> = results.iter().map(|r| r.id.as_str()).collect();
                if ids.len() != results.len()
                    || ids.len() != p.picked.len()
                    || !p.picked.iter().all(|id| ids.contains(id.as_str()))
                {
                    return self.scan(true);
                }
                if results
                    .iter()
                    .all(|r| matches!(r.outcome, Outcome::Skipped))
                {
                    return self.scan(true);
                }
                if results
                    .iter()
                    .all(|r| matches!(r.outcome, Outcome::Imported))
                {
                    let navigate = imported_page(&p.sources, &results);
                    self.invalidate();
                    return navigate;
                } else {
                    self.phase = Phase::Done {
                        sources: std::mem::take(&mut p.sources),
                        results,
                    };
                }
            }
            action => {
                let Phase::Preview(p) = &mut self.phase else {
                    return None;
                };
                if p.importing {
                    return None;
                }
                match (p.risk, action) {
                    (None, Action::Tab(tab)) if p.sources.iter().any(|source| source.kind == tab) => {
                        self.tab = Some(tab);
                    }
                    (None, Action::Toggle(id, checked)) => p.select(&id, checked),
                    (Some(_), Action::Acknowledge(value)) => p.risk = Some(value),
                    (None, Action::Start) | (Some(true), Action::Confirm)
                        if !p.picked.is_empty() =>
                    {
                        self.generation += 1;
                        if p.risk.is_none() && p.selected().any(|item| item.command.is_some()) {
                            p.risk = Some(false);
                            return None;
                        }
                        let picks = p
                            .selected()
                            .map(|i| ImportPick {
                                id: i.id.clone(),
                                digest: i.digest.clone(),
                            })
                            .collect();
                        p.risk = None;
                        p.failure = None;
                        p.stale = false;
                        p.importing = true;
                        return Some(Effect::Write(self.generation, picks));
                    }
                    _ => {}
                }
            }
        }
        None
    }
}

async fn call<T: serde::de::DeserializeOwned>(
    method: &'static str,
    args: Value,
) -> Result<T, String> {
    match unary_result(method, args).await {
        Ok(answer) => answer.ok_or_else(String::new),
        Err(error) => Err(message(&error)),
    }
}

async fn scan() -> Result<Vec<ImportSource>, String> {
    let rows = call("connectors/scanImports", json!({})).await?;
    decode_sources(rows).map_err(|error| error.to_string())
}

impl Controller {
    pub(super) fn import_action(&mut self, action: Action, cx: &mut Context<Self>) {
        if self.status == super::controller::Status::Unavailable {
            return;
        }
        let effect = self.imports.apply(action);
        if self.imports.is_open() {
            self.imports.focus.get_or_insert_with(|| cx.focus_handle());
        } else {
            self.imports.focus = None;
        }
        cx.notify();
        let effect = match effect {
            Some(Effect::Navigate(page)) => return self.navigate(Some(page), cx),
            Some(effect) => effect,
            None => return,
        };
        // WeakEntity prevents a closed Connectors tab from publishing a late
        // settlement. Host watchServers pushes changed rows independently.
        cx.spawn(async move |this, cx| {
            let answer = match effect {
                Effect::Scan(n) => Action::Scanned(n, scan().await),
                Effect::Write(n, picks) => Action::Written(
                    n,
                    call("connectors/importServers", json!({"picks":picks})).await,
                ),
                Effect::Navigate(_) => unreachable!("navigation is handled before spawning"),
            };
            let _ = this.update(cx, |this, cx| this.import_action(answer, cx));
        })
        .detach();
    }

    /// A button from an older rendered confirmation cannot authorize a later
    /// import even if a replacement preview contains the same command name.
    fn import_press(&self, action: Action, cx: &Context<Self>) -> UiAction {
        let this = cx.weak_entity();
        let n = self.imports.generation;
        Rc::new(move |_, cx| {
            let _ = this.update(cx, |this, cx| {
                if this.imports.generation == n {
                    this.import_action(action.clone(), cx);
                }
            });
        })
    }

    pub(super) fn import_modal(&self, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let focus = self.imports.focus.as_ref()?;
        let language = self.language.clone();
        let close = self.import_press(Action::Close, cx);
        let p = cx.theme().palette;
        let height = f32::from(window.viewport_size().height);
        let mut props = ModalProps {
            title: t(&language, "import.action"),
            width: Some(480.),
            max_height: Some((height - 48.).min(800.)),
            close_label: Some(t(&language, "close")),
            ..Default::default()
        };
        // The whole content scrolls only in a window too short for the card.
        let body = |content: AnyElement| {
            div()
                .id("connector-import-content")
                .min_h_0()
                .overflow_y_scroll()
                .text_size(px(13.))
                .line_height(px(18.))
                .child(content)
                .into_any_element()
        };
        let cancel = |label, busy, cx: &App| {
            button(
                "connector-import-close",
                t(&language, label),
                ButtonVariant::Outline,
                ButtonSize::Md,
                None,
                busy,
                Some(close.clone()),
                cx,
            )
        };
        let mut footer = div().flex().flex_1().min_w_0().flex_wrap().items_center().justify_end().gap(px(8.));
        let mut warning = None;
        let content = match &self.imports.phase {
            Phase::Closed => return None,
            Phase::Scanning { .. } => {
                footer = footer.child(cancel("form.cancel", false, cx));
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .line_height(px(20.))
                    .text_color(p.alias_label_tertiary)
                    .child(mark(StateDotState::Ongoing, "connector-import-scan", cx))
                    .child(t(&language, "import.scanning"))
                    .into_any_element()
            }
            Phase::Failed { message, .. } => {
                footer = footer.child(cancel("close", false, cx));
                notice(
                    fmt(&language, "import.scanFailed", &[("message", message)]),
                    cx,
                )
                .child(button(
                    "connector-import-retry",
                    t(&language, "retry"),
                    ButtonVariant::Ghost,
                    ButtonSize::Sm,
                    None,
                    false,
                    Some(self.import_press(Action::Retry, cx)),
                    cx,
                ))
                .into_any_element()
            }
            Phase::Preview(preview) => {
                if preview.counts.is_empty() {
                    footer = footer.child(cancel("close", false, cx));
                } else {
                    props.description = Some(t(&language, "import.intro"));
                    let count = preview.selected().count();
                    let picked = fmt(
                        &language,
                        "import.picked",
                        &[("count", &count.to_string())],
                    );
                    let label = t(&language, "import.confirm");
                    let actions = div()
                        .debug_selector(|| "connector-import-actions".into())
                        .flex()
                        .min_w_0()
                        .flex_wrap()
                        .justify_end()
                        .gap(px(8.))
                        .child(cancel("form.cancel", preview.importing, cx))
                        .child(button(
                            "connector-import-start",
                            if preview.importing {
                                t(&language, "import.importing")
                            } else {
                                label.clone()
                            },
                            ButtonVariant::Primary,
                            ButtonSize::Md,
                            preview
                                .importing
                                .then(|| mark(StateDotState::Ongoing, "connector-import-run", cx)),
                            preview.importing || count == 0,
                            Some(self.import_press(Action::Start, cx)),
                            cx,
                        ));
                    footer = footer
                        .child(
                            div()
                                .mr_auto()
                                .text_size(px(13.))
                                .line_height(px(20.))
                                .text_color(p.alias_label_secondary)
                                .debug_selector(|| "connector-import-picked".into())
                                .child(picked),
                        )
                        .child(actions);
                    warning = preview
                        .risk
                        .map(|checked| self.import_risk(preview, checked, label, &close, cx));
                }
                self.import_preview(preview, height, cx)
            }
            Phase::Done { sources, results } => {
                footer = footer.child(button(
                    "connector-import-done",
                    t(&language, "import.done"),
                    ButtonVariant::Primary,
                    ButtonSize::Md,
                    None,
                    false,
                    Some(close.clone()),
                    cx,
                ));
                outcomes(sources, results, &language, cx)
            }
        };
        let panel = modal(
            &props,
            Some(body(content)),
            Some(footer.into_any_element()),
            close.clone(),
            cx,
        );
        let target = focus.clone();
        let this = cx.weak_entity();
        Some(
            div()
                .id("connector-import-layer")
                .absolute()
                .inset_0()
                .occlude()
                .track_focus(focus)
                .on_key_down(move |event, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        close(window, cx);
                    }
                })
                .child(
                    gpui::canvas(
                        move |_, window, cx| {
                            if !target.contains_focused(window, cx) {
                                window.on_next_frame(move |window, cx| {
                                    if let Some(this) = this.upgrade()
                                        && this.read(cx).imports.is_open()
                                        && !target.contains_focused(window, cx)
                                    {
                                        target.focus(window);
                                    }
                                });
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute(),
                )
                .child(panel)
                // The question stands over the list it asks about.
                .children(warning.map(|warning| {
                    div()
                        .id("connector-import-risk")
                        .absolute()
                        .inset_0()
                        .child(warning)
                }))
                .into_any_element(),
        )
    }

    /// The question about the picked local commands.
    fn import_risk(
        &self,
        preview: &Preview,
        acknowledged: bool,
        confirm: String,
        close: &UiAction,
        cx: &Context<Self>,
    ) -> AnyElement {
        let language = &self.language;
        let commands: Vec<_> = preview
            .selected()
            .filter_map(|item| item.command.as_deref())
            .collect();
        let pick = |one, many| t(language, if commands.len() == 1 { one } else { many });
        let toggle = self.import_press(Action::Acknowledge(!acknowledged), cx);
        let names = commands.join(&t(language, "import.riskSeparator"));
        risk_confirmation(
            &RiskConfirmationProps {
                title: pick("stdio.title", "import.riskTitle"),
                description: fmt(language, "import.risk", &[("commands", &names)]),
                acknowledge_label: pick("stdio.acknowledge", "import.acknowledge"),
                cancel_label: t(language, "form.cancel"),
                close_label: t(language, "close"),
                confirm_label: confirm,
                acknowledged,
                disabled: false,
            },
            Rc::new(move |_, window, cx| toggle(window, cx)),
            close.clone(),
            self.import_press(Action::Confirm, cx),
            cx,
        )
        .into_any_element()
    }

    /// The notices and the source switch. Lists share one place, so switching
    /// does not change the dialog's height.
    fn import_preview(&self, preview: &Preview, height: f32, cx: &Context<Self>) -> AnyElement {
        let language = &self.language;
        let Some(shown) = preview.shown(self.imports.tab) else {
            return div()
                .text_color(cx.theme().palette.alias_label_tertiary)
                .child(t(language, "import.file.empty"))
                .into_any_element();
        };
        let owner = cx.weak_entity();
        let generation = self.imports.generation;
        let choose = Rc::new(move |kind, _: &mut Window, cx: &mut App| {
            let _ = owner.update(cx, |this, cx| {
                if this.imports.generation == generation {
                    this.import_action(Action::Tab(kind), cx);
                }
            });
        });
        let switch = preview.source_switch.view(
            preview.sources.iter().map(|source| source.kind),
            shown,
            preview.importing,
            language,
            choose,
            cx,
        );
        // A grid row gives lists that scroll no height, so they share one
        // place in a flex row instead, each as wide as the card.
        let mut panels = div().flex().flex_none().items_start();
        for (index, source) in preview.sources.iter().enumerate() {
            let list = self
                .import_source(source, preview, cx)
                .max_h(px((height * 0.5).min(388.)));
            let kind = source.kind;
            panels = panels.child(
                div()
                    .flex_none()
                    .w_full()
                    .debug_selector(move || kind.label().into())
                    .when(index > 0, |place| place.ml(gpui::relative(-1.)))
                    .child(if source.kind == shown { list } else { list.invisible() }),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .when(preview.stale, |body| {
                body.child(notice(t(language, "import.stale"), cx))
            })
            .children(preview.failure.as_ref().map(|message| {
                notice(fmt(language, "import.refused", &[("message", message)]), cx)
            }))
            .child(switch)
            .child(panels)
            .into_any_element()
    }

    /// One file's servers: those outside the projects, then those of each project.
    fn import_source(
        &self,
        source: &ImportSource,
        preview: &Preview,
        cx: &Context<Self>,
    ) -> gpui::Stateful<Div> {
        let language = &self.language;
        let p = cx.theme().palette;
        // The padding, which the margin takes back, is the room of a focus ring.
        let mut list = div()
            .id(SharedString::from(format!("{}-panel", source.kind.label())))
            .flex()
            .flex_col()
            .gap(px(16.))
            .min_w_0()
            .m(px(-4.))
            .p(px(4.))
            .overflow_y_scroll();
        if let Some(reason) = source.empty_label() {
            return list.text_color(p.alias_label_tertiary).child(fmt(
                language,
                reason,
                &[("path", &source.path)],
            ));
        }
        let mut groups: Vec<(Option<&str>, Vec<&Item>)> = Vec::new();
        for item in source.items() {
            let project = item.project.as_deref();
            if let Some((_, group)) = groups.iter_mut().find(|(name, _)| *name == project) {
                group.push(item);
            } else {
                groups.push((project, vec![item]));
            }
        }
        for (project, group) in groups {
            let title = project.map(|path| {
                let name = path
                    .rsplit(['/', '\\'])
                    .find(|s| !s.is_empty())
                    .unwrap_or(path);
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.alias_label_secondary)
                    .child(fmt(language, "import.project", &[("project", name)]))
            });
            let rows = group
                .into_iter()
                .map(|item| self.import_row(item, preview, cx));
            list = list.child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .children(title)
                    .child(div().flex().flex_col().gap(px(12.)).children(rows)),
            );
        }
        list
    }

    /// One server: its pick, and the tags that say why it has none or starts without.
    fn import_row(&self, item: &Item, preview: &Preview, cx: &Context<Self>) -> Div {
        let language = &self.language;
        let checked = preview.picked.contains(&item.id);
        let toggle = self.import_press(Action::Toggle(item.id.clone(), !checked), cx);
        let mut tags = vec![];
        if let Some(block) = &item.blocked {
            tags.push((block.tag(), block.reason(language)));
        } else {
            if item.disabled {
                tags.push(("import.tag.disabled", t(language, "import.disabled")));
            }
            if preview
                .counts
                .get(&normalized(&item.name))
                .is_some_and(|count| *count > 1)
            {
                tags.push(("import.tag.sameName", t(language, "import.sameName")));
            }
        }
        let badges = (!tags.is_empty()).then(|| {
            div()
                .flex()
                .flex_wrap()
                .min_w_0()
                .gap_x(px(6.))
                .gap_y(px(4.))
                .ml(px(24.))
                .pt(px(0.5))
                .children(tags.into_iter().map(|(label, detail)| {
                    let id = SharedString::from(format!("connector-import-{}-{label}", item.id));
                    div()
                        .id(id.clone())
                        .relative()
                        .cursor_pointer()
                        .child(tag(TagTone::Neutral, t(language, label), cx))
                        .child(hint(id, detail, Side::Top).max_width(280.).live())
                }))
        });
        div()
            .flex()
            .flex_wrap()
            .items_start()
            .justify_between()
            .gap_y(px(4.))
            .child(
                checkbox(
                    SharedString::from(format!("connector-import-pick-{}", item.id)),
                    checked,
                    div()
                        .min_w_0()
                        .font_weight(FontWeight::MEDIUM)
                        .child(item.name.clone()),
                    preview.importing || item.blocked.is_some(),
                    false,
                    Rc::new(move |_, window, cx| toggle(window, cx)),
                    cx,
                )
                .min_w_0()
                .items_start(),
            )
            .children(badges)
    }
}

fn mark(state: StateDotState, id: impl Into<gpui::ElementId>, cx: &App) -> AnyElement {
    let reduced = crate::platform::reduced_motion();
    state_dot(state, None, StateDotAppearance::Dot, reduced, id, cx)
}

fn notice(text: String, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .text_color(cx.theme().palette.alias_label_secondary)
        .child(div().flex_shrink().min_w_0().child(text))
}

/// What became of each picked server, in the lists' order.
fn outcomes(
    sources: &[ImportSource],
    results: &[ImportResult],
    language: &str,
    cx: &App,
) -> AnyElement {
    let p = cx.theme().palette;
    let rows = items(sources).filter_map(|item| {
        let result = results.iter().find(|result| result.id == item.id)?;
        let (state, text) = match &result.outcome {
            Outcome::Imported => (StateDotState::Done, t(language, "import.outcome.imported")),
            Outcome::Skipped => (StateDotState::Idle, t(language, "import.outcome.skipped")),
            Outcome::Failed { message } => (
                StateDotState::Error,
                fmt(language, "import.outcome.failed", &[("message", message)]),
            ),
        };
        let id = SharedString::from(format!("connector-import-result-{}", item.id));
        Some(
            div()
                .flex_none()
                .flex()
                .items_start()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .h(px(20.))
                        .child(mark(state, id, cx)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(14.))
                                .line_height(px(20.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.alias_label_primary)
                                .child(item.name.clone()),
                        )
                        .child(div().text_color(p.alias_label_secondary).child(text)),
                ),
        )
    });
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .children(rows)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sources() -> Vec<ImportSource> {
        serde_json::from_value(json!([
            {"kind":"codex","path":"fixture-a","state":"read","servers":[
                {"name":"a-b","id":"a","digest":"1","disabled":false},
                {"name":"off","id":"b","digest":"2","disabled":true},
                {"name":"blocked","id":"c","digest":"3","disabled":false,"blocked":{"kind":"draft","problems":["name-taken"]}}
            ]},
            {"kind":"claude-code","path":"fixture-b","state":"read","servers":[
                {"name":"A_B","id":"d","digest":"4","disabled":false,"command":"local fixture"},
                {"name":"project","id":"e","digest":"5","disabled":false,"project":"fixture-project"},
                {"name":"remote","id":"f","digest":"6","disabled":false}
            ]}
        ])).unwrap()
    }

    fn preview(state: &ImportState) -> &Preview {
        let Phase::Preview(p) = &state.phase else {
            panic!("expected preview")
        };
        p
    }

    fn opened() -> ImportState {
        let mut state = ImportState::default();
        let Some(Effect::Scan(n)) = state.apply(Action::Open) else {
            panic!()
        };
        state.apply(Action::Scanned(n, Ok(sources())));
        state
    }

    fn results(first: &str, second: &str) -> Vec<ImportResult> {
        serde_json::from_value(json!([{"id":"a", "status":first,"message":"failure"},{"id":"f","status":second,"message":"failure"}])).unwrap()
    }

    fn new_scan() -> Vec<Value> {
        serde_json::from_value(json!([
            {"kind":"antigravity","path":"fixture-e","state":"read","servers":[
                {"id":"e","digest":"5","name":"Ag","disabled":false}
            ],"held":1},
            {"kind":"future-tool","state":"future-state","arbitrary":true},
            {"kind":"zcode","path":"fixture-d","state":"read","servers":[
                {"id":"d","digest":"4","name":"Zc","disabled":true}
            ],"held":0},
            {"kind":"codex","path":"fixture-a","state":"read","servers":[],"held":2},
            {"kind":"kimi-code","path":"fixture-c","state":"read","servers":[
                {"id":"c","digest":"3","name":"Km","disabled":false},
                {"id":"cn","digest":"6","name":"Taken","disabled":false,
                 "blocked":{"kind":"name-taken","detail":"existing"}},
                {"id":"ce","digest":"7","name":"Remote environment","disabled":false,
                 "blocked":{"kind":"environment","detail":"fixture-environment"}},
                {"id":"cx","digest":"8","name":"External runner","disabled":false,
                 "blocked":{"kind":"entry","detail":"executor"}}
            ],"held":0},
            {"kind":"claude-code","path":"fixture-b","state":"read","servers":[]}
        ])).unwrap()
    }

    #[test]
    fn five_sources_keep_order_and_skip_unknown_payloads() {
        let sources = decode_sources(new_scan()).unwrap();
        assert_eq!(sources.iter().map(|source| source.kind).collect::<Vec<_>>(), [
            SourceKind::Codex, SourceKind::ClaudeCode, SourceKind::KimiCode, SourceKind::Zcode, SourceKind::Antigravity,
        ]);
        assert_eq!(sources[0].empty_label(), Some("import.file.held"));
        assert_eq!(sources[1].empty_label(), Some("import.file.empty"));
        assert_eq!(sources[4].empty_label(), None, "held doesn't hide offered servers");

        let kimi = sources[2].items();
        let [taken, environment, executor] = [1, 2, 3].map(|index| kimi[index].blocked.as_ref().unwrap());
        assert_eq!(t("en", taken.tag()), "Name taken");
        assert_eq!(taken.reason("en"), "Its name conflicts with the existing server “existing”.");
        assert_eq!(t("en", environment.tag()), "Can’t import");
        assert_eq!(environment.reason("en"), "It runs in the environment fixture-environment, not directly on this computer.");
        assert_eq!(executor.reason("en"), "The executor setting is missing or can’t be used.");

        let mut state = ImportState::default();
        let Some(Effect::Scan(n)) = state.apply(Action::Open) else { panic!() };
        state.apply(Action::Scanned(n, Ok(sources)));
        assert_eq!(preview(&state).shown(state.tab), Some(SourceKind::KimiCode));
        assert_eq!(preview(&state).selected().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["c", "e"]);
        state.apply(Action::Tab(SourceKind::Unknown));
        assert_eq!(preview(&state).shown(state.tab), Some(SourceKind::KimiCode));
        state.apply(Action::Tab(SourceKind::Zcode));
        assert_eq!(preview(&state).shown(state.tab), Some(SourceKind::Zcode));
        assert!(decode_sources(vec![json!({"kind":"codex","state":"future-state"})]).is_err());
    }

    #[test]
    fn old_scan_without_held_still_offers_its_two_sources_and_picks() {
        let sources = decode_sources(vec![
            json!({"kind":"codex","path":"fixture-a","state":"read","servers":[]}),
            json!({"kind":"claude-code","path":"fixture-b","state":"read","servers":[
                {"id":"b","digest":"1","name":"Claude fixture","disabled":false}
            ]}),
        ]).unwrap();
        assert_eq!(sources[0].empty_label(), Some("import.file.empty"));
        let preview = Preview::new(sources, false);
        assert_eq!(preview.shown(None), Some(SourceKind::ClaudeCode));
        assert_eq!(preview.selected().count(), 1);
        let empty = Preview::new(decode_sources(vec![json!({"kind":"future-only"})]).unwrap(), false);
        assert_eq!(empty.shown(None), None);
    }

    #[test]
    fn import_button_and_picked_count_have_separate_copy() {
        assert_eq!(t("en", "import.confirm"), "Import");
        assert_eq!(fmt("en", "import.picked", &[("count", "2")]), "2 selected");
        assert_eq!(t("en", "import.file.held"), "Every MCP server here is already imported.");
    }

    #[test]
    fn a_blocked_server_names_its_reason_and_every_command_can_be_picked() {
        let sources = serde_json::from_value(json!([{"kind":"codex","path":"fixture","state":"read","servers":[
            {"id":"a","digest":"1","name":"demo","disabled":false,"command":"tool --api-key=A -c 'x y'"},
            {"id":"b","digest":"2","name":"two","disabled":false,"blocked":{"kind":"transport","detail":"sse"}},
            {"id":"c","digest":"3","name":"three","disabled":false,"blocked":{"kind":"draft","problems":["name-taken"]}}
        ]}]))
        .unwrap();
        let preview = Preview::new(sources, false);
        let selected: Vec<_> = preview.selected().collect();
        assert_eq!(selected.len(), 1);
        assert_eq!(
            selected[0].command.as_deref(),
            Some("tool --api-key=A -c 'x y'")
        );
        let reasons: Vec<_> = items(&preview.sources)
            .filter_map(|item| item.blocked.as_ref())
            .map(|block| block.reason("en"))
            .collect();
        assert!(reasons[0].contains("sse"));
        let draft = format!(
            "{}\n{}",
            t("en", "import.blocked.draft"),
            t("en", "problem.name-taken")
        );
        assert_eq!(reasons[1], draft);
        // Every reason the Host can name has a text of its own.
        for kind in [
            "app-entry",
            "template",
            "directory",
            "transport",
            "environment",
            "entry",
            "name-taken",
            "draft",
        ] {
            let key = format!("import.blocked.{kind}");
            assert_ne!(t("en", &key), key);
        }
    }

    #[test]
    fn preview_defaults_and_cross_tab_replacement() {
        let mut state = opened();
        let ids = |s: &ImportState| {
            preview(s)
                .selected()
                .map(|i| i.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&state), ["a", "f"]);
        state.apply(Action::Toggle("c".into(), true));
        state.apply(Action::Toggle("b".into(), true));
        state.apply(Action::Tab(SourceKind::ClaudeCode));
        state.apply(Action::Toggle("d".into(), true));
        state.apply(Action::Toggle("e".into(), true));
        assert_eq!(ids(&state), ["b", "d", "e", "f"]);
        assert_eq!(normalized("A_B"), normalized("a-b"));
        assert_eq!(normalized("a😀"), normalized("a__"));
    }

    #[test]
    fn risk_requires_fresh_acknowledgement_and_freezes_the_named_commands() {
        let mut state = opened();
        state.apply(Action::Toggle("d".into(), true));
        assert!(state.apply(Action::Start).is_none());
        let first = state.generation;
        assert!(state.apply(Action::Confirm).is_none());
        state.apply(Action::Acknowledge(true));
        state.apply(Action::Close);
        state.apply(Action::Start);
        assert_ne!(state.generation, first);
        assert_eq!(preview(&state).risk, Some(false));
        state.apply(Action::Toggle("d".into(), false));
        state.apply(Action::Acknowledge(true));
        let Some(Effect::Write(n, picks)) = state.apply(Action::Confirm) else {
            panic!()
        };
        assert_eq!(
            json!({"picks":picks}),
            json!({"picks":[{"id":"d","digest":"4"},{"id":"f","digest":"6"}]})
        );
        assert!(state.apply(Action::Start).is_none());
        state.apply(Action::Close);
        assert!(state.busy());
        state.apply(Action::Written(n, Err("declined".into())));
        assert_eq!(preview(&state).failure.as_deref(), Some("declined"));
        assert!(state.apply(Action::Start).is_none());
        assert_eq!(preview(&state).risk, Some(false));
    }

    #[test]
    fn close_reopen_or_capability_loss_discards_late_scans() {
        let mut state = ImportState::default();
        let Some(Effect::Scan(old)) = state.apply(Action::Open) else {
            panic!()
        };
        state.apply(Action::Close);
        let Some(Effect::Scan(current)) = state.apply(Action::Open) else {
            panic!()
        };
        state.apply(Action::Scanned(old, Ok(sources())));
        assert!(matches!(state.phase, Phase::Scanning { .. }));
        state.invalidate();
        state.apply(Action::Scanned(current, Ok(sources())));
        assert!(!state.is_open());
    }

    #[test]
    fn skipped_rescans_and_retry_retains_warning_but_resets_selection() {
        let mut state = opened();
        let Some(Effect::Write(n, _)) = state.apply(Action::Start) else {
            panic!()
        };
        let Some(Effect::Scan(scan)) =
            state.apply(Action::Written(n, Ok(results("skipped", "skipped"))))
        else {
            panic!()
        };
        state.apply(Action::Scanned(scan, Err("busy".into())));
        assert!(matches!(&state.phase, Phase::Failed { message, .. } if message == "busy"));
        let Some(Effect::Scan(scan)) = state.apply(Action::Retry) else {
            panic!()
        };
        let mut next = sources();
        next.remove(0);
        state.apply(Action::Scanned(scan, Ok(next)));
        assert!(preview(&state).stale);
        assert!(preview(&state).picked.contains("d"));
        assert!(state.apply(Action::Start).is_none());
        assert_eq!(preview(&state).risk, Some(false));
    }

    #[test]
    fn mixed_results_stay_visible_and_select_the_first_success_when_closed() {
        let mut state = opened();
        let Some(Effect::Write(n, _)) = state.apply(Action::Start) else {
            panic!()
        };
        assert!(state.apply(Action::Written(n, Ok(results("failed", "imported")))).is_none());
        assert!(matches!(state.phase, Phase::Done { .. }));
        assert!(matches!(state.apply(Action::Close), Some(Effect::Navigate(page)) if page == "server:mcp-server-remote"));
        assert!(!state.is_open());

        let mut state = opened();
        let Some(Effect::Write(n, _)) = state.apply(Action::Start) else {
            panic!()
        };
        let mut written = results("imported", "imported");
        written.reverse();
        assert!(matches!(state.apply(Action::Written(n, Ok(written))),
            Some(Effect::Navigate(page)) if page == "server:mcp-server-remote"));
        assert!(!state.is_open());

        let mut state = opened();
        let Some(Effect::Write(n, _)) = state.apply(Action::Start) else { panic!() };
        assert!(state.apply(Action::Written(n, Ok(results("failed", "failed")))).is_none());
        assert!(state.apply(Action::Close).is_none());
        assert!(!state.is_open());

        let mut state = opened();
        let Some(Effect::Write(n, _)) = state.apply(Action::Start) else {
            panic!()
        };
        assert!(matches!(
            state.apply(Action::Written(n, Ok(vec![]))),
            Some(Effect::Scan(_))
        ));
    }

    #[test]
    fn unreadable_and_missing_sources_offer_no_write() {
        let mut state = ImportState::default();
        let Some(Effect::Scan(n)) = state.apply(Action::Open) else {
            panic!()
        };
        state.apply(Action::Scanned(
            n,
            Ok(serde_json::from_value(json!([
                {"kind":"codex","path":"fixture-a","state":"missing"},
                {"kind":"claude-code","path":"fixture-b","state":"unreadable","reason":"syntax"}
            ]))
            .unwrap()),
        ));
        assert!(preview(&state).counts.is_empty());
        assert!(state.apply(Action::Start).is_none());
    }

    struct Dialog(gpui::Entity<Controller>);
    impl gpui::Render for Dialog {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let modal = self.0.update(cx, |controller, cx| controller.import_modal(window, cx));
            div().size_full().children(modal)
        }
    }

    #[gpui::test]
    fn five_buttons_share_one_line_and_the_narrow_source_strip_reveals_the_shown_tab(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::init(cx, dsh_ui_prelude::Appearance::Dark, dsh_ui_prelude::Locale::En)
        });
        let (dialog, cx) = cx.add_window_view(|_, cx| {
            let controller = cx.new(|cx| {
                let mut state = Controller::empty("en");
                let preview = Preview::new(decode_sources(new_scan()).unwrap(), false);
                state.imports.phase = Phase::Preview(preview);
                state.imports.tab = Some(SourceKind::Antigravity);
                state.imports.focus = Some(cx.focus_handle());
                state
            });
            Dialog(controller)
        });
        cx.simulate_resize(gpui::size(px(900.), px(700.)));
        cx.run_until_parked();
        let buttons = [
            "segment-import.source.codex", "segment-import.source.claude-code", "segment-import.source.kimi-code",
            "segment-import.source.zcode", "segment-import.source.antigravity",
        ];
        let bounds = buttons.map(|name| cx.debug_bounds(name).expect(name));
        for pair in bounds.windows(2) {
            assert_eq!(pair[0].top(), pair[1].top());
            assert!(pair[0].right() <= pair[1].left());
        }
        let picked = cx.debug_bounds("connector-import-picked").unwrap();
        let actions = cx.debug_bounds("connector-import-actions").unwrap();
        assert!((picked.center().y - actions.center().y).abs() <= px(1.));
        assert!(picked.right() <= actions.left());

        cx.simulate_resize(gpui::size(px(280.), px(700.)));
        cx.run_until_parked();
        let offset = dialog.update(cx, |dialog, cx| preview(&dialog.0.read(cx).imports).source_switch.offset());
        assert!(offset < px(0.), "the selected tab remains visible after the track narrows");
        let track = cx.debug_bounds("connectors-import-source").unwrap();
        let last = cx.debug_bounds(buttons[4]).unwrap();
        assert!(last.left() >= track.left() && last.right() <= track.right());
        let picked = cx.debug_bounds("connector-import-picked").unwrap();
        let actions = cx.debug_bounds("connector-import-actions").unwrap();
        assert!(picked.bottom() <= actions.top(), "the action group wraps together below the count");
    }

    /// Both lists take the same place, as tall as the longer one, and a list
    /// too long for the card scrolls inside it.
    #[gpui::test]
    fn the_dialog_lists_the_servers_it_would_import(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::init(
                cx,
                dsh_ui_prelude::Appearance::Dark,
                dsh_ui_prelude::Locale::En,
            )
        });
        let (dialog, cx) = cx.add_window_view(|_, cx| {
            let controller = cx.new(|cx| {
                let mut state = Controller::empty("en");
                state.imports = opened();
                state.imports.focus = Some(cx.focus_handle());
                state
            });
            cx.observe(&controller, |_, _, cx| cx.notify()).detach();
            Dialog(controller)
        });
        cx.simulate_resize(gpui::size(px(900.), px(700.)));
        cx.run_until_parked();
        let places = |cx: &mut gpui::VisualTestContext| {
            ["import.source.codex", "import.source.claude-code"]
                .map(|name| cx.debug_bounds(name).expect(name))
        };
        let [codex, claude] = places(cx);
        // Three rows of 18 and 12 between them, then a project with its title.
        assert!(codex.size.height >= px(78.), "{codex:?}");
        assert!(claude.size.height > codex.size.height, "{claude:?}");
        assert_eq!(codex.origin, claude.origin);
        assert_eq!(codex.size.width, claude.size.width);
        assert!(codex.size.width > px(400.));

        let long: Vec<_> = (0..60)
            .map(|n| json!({"name": format!("server-{n}"), "id": format!("s{n}"), "digest": "1", "disabled": false}))
            .collect();
        let long = serde_json::from_value(json!([{"kind":"codex","path":"fixture","state":"read","servers":long}])).unwrap();
        dialog.update(cx, |dialog, cx| {
            dialog.0.update(cx, |controller, cx| {
                controller.imports.phase = Phase::Preview(Preview::new(long, false));
                cx.notify();
            })
        });
        cx.run_until_parked();
        let height = cx.debug_bounds("import.source.codex").unwrap().size.height;
        assert!(height > px(300.) && height <= px(350.), "{height:?}");
    }
}
