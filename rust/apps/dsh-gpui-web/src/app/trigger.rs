//! Composer `/` and `@` trigger menus over the shared trigger reducer.
//!
//! `/` lists the Host command catalog (`commands/list`) beside the client
//! `file` and `model` rows, then the Host skill catalog (`skills/list`). `@`
//! lists one workspace directory through `workspaceFiles/list` and the listed
//! sessions; the Rust Host exports neither `fileReferences/list` nor
//! `sessionReferenceResolver/candidates`, so this client filters both lists
//! itself. The `+` button opens the `/` menu without skills.

mod plugin;

use std::collections::{BTreeMap, HashMap};

use dsh_client_ui_commands::units::u144b::{
    CommandContribution, CommandUiRegistry, CommandUiSpec,
    catalog::{BuiltinCommand, CommandLocale, SlashCommandIcon},
    skill_menu::{
        COMMAND_SOURCE_NAME, SKILL_SOURCE_NAME, SkillCatalog, SkillCatalogEntry,
        slash_menu_projection,
    },
    surface::{HostDescriptor, HostInput, MenuDecision, builtin_command_name, dispatch_menu},
};
use dsh_client_ui_input_trigger::units::u141b::{
    ClientSessionContext, CommandClaim, GuardTier, InputTriggerCandidate,
    InputTriggerCandidateIcon, InputTriggerCrumb, MENU_CLOSED, MenuEvent, MenuState, PickAction,
    TokenSpan, TriggerChar, TriggerGuard, TriggerHit, TriggerPosition, detect_trigger, menu_reduce,
    seed_groups,
    view::{
        MENU_MAX_HEIGHT, MENU_TOP_MARGIN, TriggerMenuActions, TriggerMenuCopy, TriggerMenuScroll,
        TriggerMenuViewModel, anchored_max_height, project_trigger_menu, render_trigger_menu,
    },
};
use dsh_client_ui_reference::units::u147c::{
    CandidateKind, CopyKey, FileCandidateInput, PickAction as ReferencePickAction,
    PickOutcome as ReferenceOutcome, SessionCandidateInput, Translator, crumbs_for, file_candidate,
    pick_candidate, session_candidate,
};
use dsh_ui_prelude::{
    Localize,
    locale::Catalog,
    surface::{From, surface},
};
use gpui::{AnyElement, App, Context, EntityInputHandler, SharedString, Window, prelude::*, px};
use serde::Deserialize;
use serde_json::json;

use super::Hero;
use crate::transport;

const REFERENCE_SOURCE: &str = "reference";
const SKETCH_SOURCE: &str = "codex-sketch";
const SKETCH_NAMES: [&str; 2] = ["sketch", "草图"];
const IMAGE_SOURCE: &str = "codex-image";
const IMAGE_NAMES: [&str; 2] = ["image", "生图"];
const MAX_FILE_ROWS: usize = 24;
const MAX_SESSION_ROWS: usize = 8;
/// Gap between the menu's bottom edge and the composer card.
const MENU_GAP: f32 = dsh_ui_prelude::menu_style::ANCHOR;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireInput {
    hint: Option<String>,
    #[serde(default)]
    attachments: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireCommand {
    definition_id: Option<String>,
    name: String,
    description: Option<String>,
    input: Option<WireInput>,
}

pub(super) struct CommandSubmission {
    line: String,
    accepts_files: bool,
    downloads_session: bool,
}

async fn fetch_commands(session: &str) -> Result<Vec<WireCommand>, String> {
    transport::unary("commands/list", json!({ "agentId": session })).await
}

fn slash_name(draft: &str) -> Option<&str> {
    draft
        .trim_start()
        .strip_prefix('/')?
        .split_whitespace()
        .next()
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum WireKind {
    File,
    Directory,
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct WireEntry {
    name: String,
    #[serde(rename = "type")]
    kind: WireKind,
}

#[derive(Deserialize)]
struct WireDirectory {
    entries: Vec<WireEntry>,
}

/// Composer trigger state owned by the hero.
pub(super) struct Trigger {
    /// Source and original composer of an in-flight session reference drop.
    pub(super) reference_drop: std::cell::RefCell<Option<super::side_chat::ReferenceDrop>>,
    state: MenuState,
    plugins: plugin::Catalog,
    pub(super) menu_scroll: TriggerMenuScroll,
    /// `+` opened the menu without a typed token; skills stay hidden.
    plus: bool,
    /// Draft text whose menu the user dismissed with Escape.
    dismissed: Option<String>,
    catalog_session: Option<String>,
    catalog_loading: bool,
    /// What is being read is already out of date.
    catalog_forgotten: bool,
    commands: Vec<HostDescriptor>,
    skills: Vec<SkillCatalogEntry>,
    registry: CommandUiRegistry,
    /// Directory listings keyed by workspace-relative directory.
    listings: HashMap<String, Vec<(String, CandidateKind)>>,
    listing_pending: Option<String>,
    /// Command claimed by a menu pick, with its submitted line prefix.
    pub(super) claim: Option<(CommandClaim, String)>,
}

fn contribution(
    name: &str,
    ns: &'static str,
    label: &'static str,
    description: Option<&'static str>,
    icon: SlashCommandIcon,
    cx: &App,
) -> CommandContribution {
    let label = cx.t(ns, label).to_string();
    let description = description.map(|key| cx.t(ns, key).to_string());
    CommandContribution {
        name: name.to_owned(),
        label: Some(std::rc::Rc::new(move || label.clone())),
        description: description
            .map(|text| std::rc::Rc::new(move || text.clone()) as std::rc::Rc<dyn Fn() -> String>),
        icon: Some(icon),
        available: std::rc::Rc::new(|_| true),
        ui: CommandUiSpec::Action(std::rc::Rc::new(|_| {})),
    }
}

impl Trigger {
    pub(super) fn new(cx: &App) -> Self {
        let mut registry = CommandUiRegistry::default();
        let _ = registry.register(contribution(
            "file",
            "conversation",
            "input.file",
            None,
            SlashCommandIcon::PaperclipOutline,
            cx,
        ));
        let _ = registry.register(contribution(
            "model",
            "model",
            "command.label",
            Some("command.description"),
            SlashCommandIcon::DataOutline,
            cx,
        ));
        Self {
            reference_drop: Default::default(),
            state: MENU_CLOSED,
            plugins: Default::default(),
            menu_scroll: TriggerMenuScroll::default(),
            plus: false,
            dismissed: None,
            catalog_session: None,
            catalog_loading: false,
            catalog_forgotten: false,
            commands: Vec::new(),
            skills: Vec::new(),
            registry,
            listings: HashMap::new(),
            listing_pending: None,
            claim: None,
        }
    }

    pub(super) fn open(&self) -> bool {
        self.state.open
    }

    /// Whether the menu was opened with the plus button.
    pub(super) fn from_plus(&self) -> bool {
        self.plus
    }

    /// Read the commands and skills again the next time they are needed.
    pub(super) fn forget_catalog(&mut self) {
        self.catalog_session = None;
        self.catalog_forgotten = self.catalog_loading;
    }

    /// Forget per-session catalogs and listings after switching sessions.
    pub(super) fn reset(&mut self) {
        self.state = MENU_CLOSED;
        self.plus = false;
        self.dismissed = None;
        self.catalog_session = None;
        self.listings.clear();
        self.listing_pending = None;
        self.claim = None;
    }

    fn close(&mut self) {
        self.state = menu_reduce(&self.state, MenuEvent::Close);
        self.plus = false;
    }
}

fn locale(cx: &App) -> dsh_ui_prelude::Locale {
    cx.global::<Catalog>().locale()
}

fn command_locale(cx: &App) -> CommandLocale {
    CommandLocale::from_language_tag(locale(cx).code())
}

fn glyph(icon: SlashCommandIcon) -> &'static str {
    match icon {
        SlashCommandIcon::PermissionFullAccess => "permission-full-access",
        other => other.product_asset().unwrap_or("command-outline"),
    }
}

/// Split an `@` query into its listed directory and the name prefix.
fn split_query(query: &str) -> (&str, &str) {
    match query.rfind('/') {
        Some(at) => (query[..at].trim_matches('/'), &query[at + 1..]),
        None => ("", query),
    }
}

fn base64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |acc, (i, byte)| {
            acc | (u32::from(*byte) << (16 - 8 * i))
        });
        for i in 0..=chunk.len() {
            out.push(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    out
}

/// Canonical `@[label](dsh-session:…)` mention the Host session-reference
/// preparation parses.
pub(super) fn session_mention(session_id: &str, label: &str) -> String {
    let payload = serde_json::to_string(session_id).unwrap_or_default();
    let label = label.replace('\\', "\\\\").replace(']', "\\]");
    format!("@[{label}](dsh-session:{})", base64url(payload.as_bytes()))
}

/// Byte range a stale trigger span may replace in `draft`. Menu spans are
/// recorded before async candidates return; text edited in the meantime can
/// move them outside the draft or into a UTF-8 continuation byte.
fn replacement_bounds(draft: &str, span: std::ops::Range<usize>) -> std::ops::Range<usize> {
    let len = draft.len();
    let start = draft.floor_char_boundary(span.start.min(len));
    let end = draft.ceil_char_boundary(span.end.min(len)).max(start);
    start..end
}

impl Hero {
    /// The caret of the draft, or its end while the editor still shows another text.
    fn draft_caret(&self, cx: &App) -> usize {
        let editor = self.composer.read(cx).editor();
        let draft = editor.read(cx).draft();
        if draft.text() == self.turn.draft { draft.caret() } else { self.turn.draft.len() }
    }

    /// The selection of the draft, or its end while the editor still shows another text.
    fn draft_selection(&self, cx: &App) -> std::ops::Range<usize> {
        let editor = self.composer.read(cx).editor();
        let draft = editor.read(cx).draft();
        let end = self.turn.draft.len();
        if draft.text() == self.turn.draft { draft.selection() } else { end..end }
    }

    /// Re-detect the trigger token at the caret after a draft change.
    pub(super) fn track_trigger(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((claim, _)) = &self.trigger.claim
            && !self.turn.draft.starts_with(&claim.token)
        {
            self.trigger.claim = None;
        }
        self.turn.pending_plus_menu = false;
        if self.trigger.dismissed.as_deref() == Some(self.turn.draft.as_str()) {
            return;
        }
        self.trigger.dismissed = None;
        self.trigger.plus = false;
        let tier = if self.trigger.claim.is_some() {
            GuardTier::Claimed
        } else {
            GuardTier::Plain
        };
        let hit = detect_trigger(
            &self.turn.draft,
            self.draft_caret(cx),
            TriggerGuard { tier },
        );
        let Some(session) = self.turn.session.clone() else {
            if hit.is_some() && self.selected_workspace.is_some() {
                self.ensure_composer_session(window, cx);
            }
            return;
        };
        self.open_hit(hit, session, window, cx);
    }

    /// `+` toggles the `/` menu without typing a token.
    pub(super) fn toggle_plus_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.turn.session.clone() else {
            if self.selected_workspace.is_some() {
                self.turn.pending_plus_menu = !self.turn.pending_plus_menu;
                if self.turn.pending_plus_menu {
                    self.ensure_composer_session(window, cx);
                }
                // The button turns now; the menu comes with the chat.
                self.sync_composer(window, cx);
                cx.notify();
            }
            return;
        };
        if self.trigger.state.open && self.trigger.plus {
            self.dismiss_trigger(window, cx);
            return;
        }
        // A menu that typing opened gives way.
        self.trigger.close();
        self.trigger.dismissed = None;
        let span = self.draft_selection(cx);
        // Behind other text, a command that takes an argument cannot run.
        let position = if self.turn.draft[..span.start].trim().is_empty() {
            TriggerPosition::Leading
        } else {
            TriggerPosition::Inline
        };
        let hit = TriggerHit {
            trigger: TriggerChar::Slash,
            query: String::new(),
            quoted: false,
            position,
            span: TokenSpan {
                start: span.start,
                end: span.end,
                draft_rev: 0,
            },
        };
        self.trigger.plus = true;
        self.open_hit(Some(hit), session, window, cx);
        self.sync_composer(window, cx);
        cx.notify();
    }

    /// Leave the place over the composer to another menu or to a recording.
    pub(super) fn yield_trigger(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.trigger.state.open {
            self.dismiss_trigger(window, cx);
        }
    }

    /// Close the menu; the same draft text does not reopen it.
    fn dismiss_trigger(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.trigger.close();
        self.trigger.dismissed = Some(self.turn.draft.clone());
        self.sync_composer(window, cx);
        cx.notify();
    }

    fn open_hit(
        &mut self,
        hit: Option<TriggerHit>,
        session: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A subagent takes no commands or references.
        let Some(hit) = hit.filter(|_| self.subagents.address_of(&session).is_none()) else {
            self.trigger.close();
            return;
        };
        let previous = self.trigger.state.hit.as_ref().map(|hit| hit.trigger);
        if !self.trigger.state.open || previous != Some(hit.trigger) {
            self.trigger.menu_scroll = TriggerMenuScroll::default();
            // Files may have come or gone since the menu was last open.
            self.trigger.listings.clear();
            let sources: Vec<(String, bool)> = match hit.trigger {
                TriggerChar::Slash if self.trigger.plus => vec![(COMMAND_SOURCE_NAME.into(), true)],
                TriggerChar::Slash => vec![
                    (COMMAND_SOURCE_NAME.into(), true),
                    (SKILL_SOURCE_NAME.into(), true),
                ],
                TriggerChar::At => {
                    vec![
                        (SKETCH_SOURCE.into(), false),
                        (IMAGE_SOURCE.into(), false),
                        (REFERENCE_SOURCE.into(), false),
                        (plugin::SOURCE.into(), false),
                    ]
                }
            };
            self.trigger.state = seed_groups(&MENU_CLOSED, &sources);
        }
        self.trigger.state = menu_reduce(&self.trigger.state, MenuEvent::Hit(Some(hit.clone())));
        match hit.trigger {
            TriggerChar::Slash => {
                // The skills come after the commands.
                let read = self.trigger.plus || !self.trigger.catalog_loading;
                if read && self.trigger.catalog_session.as_deref() == Some(session.as_str()) {
                    self.settle_slash(&hit, &session, cx);
                } else {
                    // Nearly every chat has the same commands: those read last
                    // stand in for the moment until this one's arrive.
                    if self.trigger.plus && !self.trigger.commands.is_empty() {
                        self.settle_slash(&hit, &session, cx);
                    }
                    self.load_catalog(session, window, cx);
                }
            }
            TriggerChar::At => {
                self.settle_creations(&hit, cx);
                self.settle_reference(&hit, &session, window, cx);
                self.plugin_candidates(&hit, window, cx);
            }
        }
    }

    fn settle_slash(&mut self, hit: &TriggerHit, session: &str, cx: &App) {
        let context = ClientSessionContext {
            session_id: session.to_owned(),
        };
        let skills: &[SkillCatalogEntry] = if self.trigger.plus {
            &[]
        } else {
            &self.trigger.skills
        };
        let Ok(projection) = slash_menu_projection(
            &self.trigger.commands,
            &self.trigger.registry,
            &context,
            skills,
            &hit.query,
            hit.position,
            command_locale(cx),
            &cx.t("skill", "menu.userOnly"),
        ) else {
            self.trigger.close();
            return;
        };
        let generation = self.trigger.state.generation;
        let commands = projection
            .commands
            .into_iter()
            .map(|detail| {
                let mut row = detail.row;
                row.icon = detail
                    .icon
                    .map(|icon| InputTriggerCandidateIcon::Glyph(glyph(icon)));
                row
            })
            .collect();
        self.trigger.state = menu_reduce(
            &self.trigger.state,
            MenuEvent::SourceSettled {
                generation,
                source: COMMAND_SOURCE_NAME.into(),
                items: commands,
            },
        );
        if !self.trigger.plus {
            self.trigger.state = menu_reduce(
                &self.trigger.state,
                MenuEvent::SourceSettled {
                    generation,
                    source: SKILL_SOURCE_NAME.into(),
                    items: projection
                        .skills
                        .into_iter()
                        .map(|skill| skill.row)
                        .collect(),
                },
            );
        }
    }

    /// Read the commands of the open chat before a menu asks for them.
    pub(super) fn prepare_catalog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(session) = self.turn.session.clone()
            && self.trigger.catalog_session.as_deref() != Some(session.as_str())
            && self.subagents.address_of(&session).is_none()
        {
            self.load_catalog(session, window, cx);
        }
    }

    fn load_catalog(&mut self, session: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.trigger.catalog_loading {
            return;
        }
        self.trigger.catalog_loading = true;
        cx.spawn_in(window, async move |owner, cx| {
            let skills = cx.spawn({
                let session = session.clone();
                async move |_| {
                    transport::unary::<SkillCatalog>("skills/list", json!({ "sessionId": session })).await
                }
            });
            let commands = fetch_commands(&session).await;
            let _ = owner.update_in(cx, |hero, window, cx| hero.take_commands(&session, commands, window, cx));
            let skills = skills.await;
            let _ = owner.update_in(cx, |hero, window, cx| hero.take_skills(session, skills, window, cx));
        })
        .detach();
    }

    /// The menu of the plus button lists no skills and shows its rows now.
    fn take_commands(
        &mut self,
        session: &str,
        commands: Result<Vec<WireCommand>, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.turn.session.as_deref() != Some(session) {
            return;
        }
        match commands {
            Ok(commands) => {
                self.trigger.catalog_session = (!self.trigger.catalog_forgotten).then(|| session.to_owned());
                self.trigger.commands = commands
                    .into_iter()
                    .map(|command| HostDescriptor {
                        definition_id: command.definition_id,
                        name: command.name,
                        description: command.description,
                        input: command.input.map(|input| HostInput {
                            hint: input.hint,
                            attachments: input.attachments,
                        }),
                    })
                    .collect();
            }
            Err(error) => log::warn!("commands/list: {error}"),
        }
        if self.trigger.plus {
            self.settle_open_slash(session, window, cx);
        }
    }

    fn take_skills(
        &mut self,
        session: String,
        skills: Result<SkillCatalog, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.trigger.catalog_loading = false;
        let forgotten = std::mem::take(&mut self.trigger.catalog_forgotten);
        if forgotten || self.turn.session.as_deref() != Some(session.as_str()) {
            // An open menu found this load running and waits for the next one.
            if let Some(open) = self.turn.session.clone()
                && self.trigger.state.open
                && self.trigger.catalog_session.is_none()
            {
                self.load_catalog(open, window, cx);
            }
            return;
        }
        match skills {
            Ok(catalog) => self.trigger.skills = catalog.skills,
            Err(error) => log::warn!("skills/list: {error}"),
        }
        if !self.trigger.plus {
            self.settle_open_slash(&session, window, cx);
        }
    }

    fn settle_open_slash(&mut self, session: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(hit) = self.trigger.state.hit.clone()
            && self.trigger.state.open
            && hit.trigger == TriggerChar::Slash
        {
            self.settle_slash(&hit, session, cx);
        }
        self.sync_composer(window, cx);
        cx.notify();
    }

    /// The `@sketch` and `@image` rows, which start such a request in the draft
    /// (sketch-trigger.js:3-18).
    fn settle_creations(&mut self, hit: &TriggerHit, cx: &App) {
        let choices = &self.turn.codex_picker.choices;
        let pictures = choices.image_shortcut
            && (choices.image_generation == Some(true) || choices.image_editing == Some(true));
        let rows = [
            (SKETCH_SOURCE, choices.agent_sketches(), SKETCH_NAMES, "triggerSketchName", "triggerSketchHint", "edit-outline"),
            (IMAGE_SOURCE, pictures, IMAGE_NAMES, "triggerImageName", "triggerImageHint", "link-image"),
        ];
        let generation = self.trigger.state.generation;
        for (source, enabled, names, name, hint, glyph) in rows {
            let mut items = Vec::new();
            if enabled && !hit.quoted && starts_name(&names, &hit.query) {
                let mut row = InputTriggerCandidate::new(super::codex::t(cx, name));
                row.description = Some(super::codex::t(cx, hint).to_owned());
                row.icon = Some(InputTriggerCandidateIcon::Glyph(glyph));
                items.push(row);
            }
            self.trigger.state = menu_reduce(
                &self.trigger.state,
                MenuEvent::SourceSettled { generation, source: source.into(), items },
            );
        }
    }

    fn settle_reference(
        &mut self,
        hit: &TriggerHit,
        session: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (directory, prefix) = split_query(&hit.query);
        let Some(listing) = self.trigger.listings.get(directory) else {
            self.list_directory(directory.to_owned(), session.to_owned(), window, cx);
            return;
        };
        let t = Translator::new(locale(cx));
        let drilled = hit.query.contains('/');
        let with_location = crumbs_for(&hit.query, hit.quoted, drilled, &t).is_none();
        let needle = prefix.to_lowercase();
        let mut items: Vec<InputTriggerCandidate> = listing
            .iter()
            .filter(|(name, _)| name.to_lowercase().starts_with(&needle))
            .take(MAX_FILE_ROWS)
            .flat_map(|(name, kind)| {
                let path = if directory.is_empty() {
                    name.clone()
                } else {
                    format!("{directory}/{name}")
                };
                file_candidate(
                    &FileCandidateInput {
                        path: &path,
                        kind: *kind,
                    },
                    hit.quoted,
                    with_location,
                    &t,
                )
            })
            .map(|row| candidate(row))
            .collect();
        if !hit.quoted && !drilled {
            let current_cwd = self.sessions.cwd_of(session);
            let now = crate::platform::date_now() as i64;
            let section = t.t(CopyKey::SectionSessions);
            let mut rows: Vec<_> = self
                .sessions
                .items
                .iter()
                .filter(|row| row.session_id.as_ref() != session)
                .filter_map(|row| {
                    let id = row.session_id.to_string();
                    let title = self.sessions.title_of(&id)?.to_string();
                    title
                        .to_lowercase()
                        .contains(&needle)
                        .then_some((row, id, title))
                })
                .collect();
            rows.sort_by_key(|(row, _, _)| std::cmp::Reverse(row.updated_at));
            for (row, id, title) in rows.into_iter().take(MAX_SESSION_ROWS) {
                let mention = session_mention(&id, &title);
                let cwd = row.cwd.as_deref();
                items.push(candidate(session_candidate(
                    &SessionCandidateInput {
                        mention: &mention,
                        cwd,
                        same_workspace: cwd.is_some() && cwd == current_cwd.as_deref(),
                    },
                    &title,
                    row.updated_at,
                    now,
                    None,
                    &section,
                    &t,
                )));
            }
        }
        let generation = self.trigger.state.generation;
        self.trigger.state = menu_reduce(
            &self.trigger.state,
            MenuEvent::SourceSettled {
                generation,
                source: REFERENCE_SOURCE.into(),
                items,
            },
        );
    }

    fn list_directory(
        &mut self,
        directory: String,
        session: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.trigger.listing_pending.as_deref() == Some(directory.as_str()) {
            return;
        }
        self.trigger.listing_pending = Some(directory.clone());
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<WireDirectory>(
                "workspaceFiles/list",
                json!({ "workspaceFileScopeId": session, "path": directory }),
            )
            .await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                if hero.trigger.listing_pending.as_deref() == Some(directory.as_str()) {
                    hero.trigger.listing_pending = None;
                }
                if hero.turn.session.as_deref() != Some(session.as_str()) {
                    return;
                }
                let failed = result.is_err();
                let entries = match result {
                    Ok(page) => page
                        .entries
                        .into_iter()
                        .filter_map(|entry| {
                            let kind = match entry.kind {
                                WireKind::File => CandidateKind::File,
                                WireKind::Directory => CandidateKind::Directory,
                                WireKind::Other => return None,
                            };
                            Some((entry.name, kind))
                        })
                        .collect(),
                    Err(error) => {
                        log::warn!("workspaceFiles/list: {error}");
                        Vec::new()
                    }
                };
                let mut entries: Vec<(String, CandidateKind)> = entries;
                entries.sort_by(|(a, a_kind), (b, b_kind)| {
                    (*b_kind == CandidateKind::Directory)
                        .cmp(&(*a_kind == CandidateKind::Directory))
                        .then_with(|| a.to_lowercase().cmp(&b.to_lowercase()))
                });
                hero.trigger.listings.insert(directory.clone(), entries);
                if let Some(hit) = hero.trigger.state.hit.clone()
                    && hero.trigger.state.open
                    && hit.trigger == TriggerChar::At
                {
                    hero.settle_reference(&hit, &session, window, cx);
                }
                // The next key reads a folder that failed again.
                if failed {
                    hero.trigger.listings.remove(&directory);
                }
                hero.sync_composer(window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Keyboard navigation forwarded by the composer while the menu is open.
    pub(super) fn trigger_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        match key {
            "up" => {
                self.trigger.state = menu_reduce(&self.trigger.state, MenuEvent::Move { dir: -1 })
            }
            "down" => {
                self.trigger.state = menu_reduce(&self.trigger.state, MenuEvent::Move { dir: 1 })
            }
            "enter" | "tab" => {
                if let Some(highlight) = self.trigger.state.highlight.clone() {
                    let drill = key == "tab" && self.highlighted_drills();
                    let action = if drill {
                        PickAction::Drill
                    } else {
                        PickAction::Pick
                    };
                    self.pick_trigger(highlight.source, highlight.index, action, window, cx);
                    return;
                }
            }
            "escape" => {
                self.trigger.close();
                self.trigger.dismissed = Some(self.turn.draft.clone());
            }
            _ => {}
        }
        self.sync_composer(window, cx);
        cx.notify();
    }

    fn highlighted_drills(&self) -> bool {
        let Some(highlight) = &self.trigger.state.highlight else {
            return false;
        };
        self.trigger
            .state
            .groups
            .iter()
            .find(|group| group.source == highlight.source)
            .and_then(|group| group.items.get(highlight.index))
            .is_some_and(|item| item.drill)
    }

    fn hover_trigger(
        &mut self,
        source: String,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next = menu_reduce(&self.trigger.state, MenuEvent::Hover { source, index });
        if next != self.trigger.state {
            self.trigger.state = next;
            self.sync_composer(window, cx);
            cx.notify();
        }
    }

    fn pick_trigger(
        &mut self,
        source: String,
        index: usize,
        action: PickAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(hit) = self.trigger.state.hit.clone() else {
            return;
        };
        let Some(item) = self
            .trigger
            .state
            .groups
            .iter()
            .find(|group| group.source == source)
            .and_then(|group| group.items.get(index))
            .cloned()
        else {
            return;
        };
        let span = hit.span.start..hit.span.end.min(self.turn.draft.len());
        self.trigger.close();
        match source.as_str() {
            COMMAND_SOURCE_NAME => self.pick_command(&item.name, span, window, cx),
            SKILL_SOURCE_NAME => self.replace_draft(span, &format!("/{} ", item.name), window, cx),
            plugin::SOURCE => {
                if let Some(reference) = item.value {
                    self.replace_draft(span, &format!("{reference} "), window, cx);
                }
            }
            SKETCH_SOURCE => self.replace_draft(span, "@sketch ", window, cx),
            IMAGE_SOURCE => {
                self.replace_draft(span, super::codex::t(cx, "imageInlinePrompt"), window, cx);
            }
            _ => {
                let action = match action {
                    PickAction::Pick => ReferencePickAction::Pick,
                    PickAction::Drill => ReferencePickAction::Drill,
                };
                match pick_candidate(item.value.as_deref(), action, None, |_| {}) {
                    Ok(ReferenceOutcome::Drill { text }) => {
                        self.replace_draft(span, &text, window, cx);
                    }
                    Ok(ReferenceOutcome::Insert(insert)) => {
                        self.replace_draft(span, &format!("{} ", insert.reference), window, cx);
                    }
                    Ok(ReferenceOutcome::Ignored) => {}
                    Err(error) => log::warn!("reference pick: {error}"),
                }
            }
        }
        self.sync_composer(window, cx);
        cx.notify();
    }

    fn pick_crumb(
        &mut self,
        source: String,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(hit) = self.trigger.state.hit.clone() else {
            return;
        };
        let t = Translator::new(locale(cx));
        let Some(crumb) = crumbs_for(&hit.query, hit.quoted, hit.query.contains('/'), &t)
            .and_then(|crumbs| crumbs.into_iter().nth(index))
        else {
            return;
        };
        let _ = source;
        let span = hit.span.start..hit.span.end.min(self.turn.draft.len());
        if let Ok(ReferenceOutcome::Drill { text }) =
            pick_candidate(Some(&crumb.value), ReferencePickAction::Drill, None, |_| {})
        {
            self.replace_draft(span, &text, window, cx);
        }
        self.sync_composer(window, cx);
        cx.notify();
    }

    pub(super) fn pick_command(
        &mut self,
        name: &str,
        span: std::ops::Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match name {
            "file" => {
                self.replace_draft(span, "", window, cx);
                self.choose_composer_files(window, cx);
                return;
            }
            "feedback"
                if self.trigger.commands.iter().any(|descriptor| {
                    descriptor.name == name
                        && builtin_command_name(descriptor) == Some(BuiltinCommand::Feedback)
                }) =>
            {
                self.replace_draft(span, "", window, cx);
                self.open_feedback(window, cx);
                return;
            }
            "model" => {
                self.replace_draft(span, "", window, cx);
                self.open_model_menu(window, cx);
                return;
            }
            _ => {}
        }
        let Some(session) = self.turn.session.clone() else {
            return;
        };
        let commands = self.trigger.commands.clone();
        let downloads_session = commands.iter().any(|descriptor| {
            descriptor.name == name
                && builtin_command_name(descriptor) == Some(BuiltinCommand::Export)
        });
        let locale = command_locale(cx);
        let decision = dispatch_menu(
            name,
            &self.trigger.registry,
            &ClientSessionContext {
                session_id: session.clone(),
            },
            &|name| {
                commands
                    .iter()
                    .find(|command| command.name == name)
                    .cloned()
                    .map(std::rc::Rc::new)
            },
            &|descriptor| {
                dsh_client_ui_commands::units::u144b::surface::localized_claim_token(
                    descriptor, locale,
                )
            },
        );
        match decision {
            Some(MenuDecision::Claim { claim, line_prefix }) => {
                let token = claim.token.clone();
                self.trigger.claim = Some((claim, line_prefix));
                self.replace_draft(span, &token, window, cx);
            }
            Some(MenuDecision::DetachedExecute { line }) => {
                self.replace_draft(span, "", window, cx);
                self.execute_command(session, line, Vec::new(), downloads_session, window, cx);
            }
            Some(MenuDecision::Invoke { .. }) | None => {}
        }
    }

    /// The file menu's "Add to chat": appends the file's mention to the draft.
    pub(super) fn add_file_to_chat(
        &mut self,
        path: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let relative = self
            .turn
            .session
            .as_deref()
            .and_then(|id| {
                self.sessions
                    .items
                    .iter()
                    .find(|row| row.session_id.as_ref() == id)
            })
            .and_then(|row| row.cwd.clone())
            .and_then(|cwd| {
                path.strip_prefix(&format!("{}/", cwd.trim_end_matches('/')))
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| path.to_owned());
        let t = Translator::new(locale(cx));
        let rows = file_candidate(
            &FileCandidateInput {
                path: &relative,
                kind: CandidateKind::File,
            },
            false,
            false,
            &t,
        );
        let Some(value) = rows.first().map(|row| row.value.clone()) else {
            return;
        };
        if let Ok(ReferenceOutcome::Insert(insert)) = pick_candidate(
            Some(value.as_str()),
            ReferencePickAction::Pick,
            None,
            |_| {},
        ) {
            let mut draft = self.turn.draft.clone();
            if !draft.is_empty() && !draft.ends_with(char::is_whitespace) {
                draft.push(' ');
            }
            draft.push_str(&insert.reference);
            draft.push(' ');
            self.turn.draft = draft;
            self.turn.draft_revision += 1;
            self.track_trigger(window, cx);
            self.sync_composer(window, cx);
        }
    }

    fn replace_draft(
        &mut self,
        span: std::ops::Range<usize>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = self.composer.read(cx).editor();
        let draft = editor.update(cx, |editor, cx| {
            let bounds = replacement_bounds(editor.draft().text(), span);
            let range = editor.draft().range_to_utf16(bounds);
            editor.replace_text_in_range(Some(range), text, window, cx);
            editor.draft().text().to_owned()
        });
        super::quotes::reanchor(&mut self.turn.quotes, &self.turn.draft, &draft);
        self.turn.draft = draft;
        self.turn.draft_revision += 1;
        self.track_trigger(window, cx);
    }

    /// The command line a submitted draft runs, when it names a Host command.
    pub(super) fn command_line(&self, draft: &str) -> Option<CommandSubmission> {
        let draft = draft.trim_start();
        if let Some((claim, prefix)) = &self.trigger.claim
            && let Some(rest) = draft.strip_prefix(claim.token.trim_end())
        {
            return Some(CommandSubmission {
                line: format!("{}{}", prefix.trim_end(), rest)
                    .trim_end()
                    .to_owned(),
                accepts_files: claim.attachments,
                downloads_session: false,
            });
        }
        let name = slash_name(draft)?;
        if self.trigger.catalog_session != self.turn.session {
            return None;
        }
        self.trigger
            .commands
            .iter()
            .find(|command| command.name == name)
            .map(|command| CommandSubmission {
                line: draft.trim_end().to_owned(),
                accepts_files: command
                    .input
                    .as_ref()
                    .is_some_and(|input| input.attachments),
                downloads_session: builtin_command_name(command) == Some(BuiltinCommand::Export),
            })
    }

    pub(super) async fn resolve_uncached_command(
        session: &str,
        text: &str,
    ) -> Result<Option<CommandSubmission>, String> {
        let Some(name) = slash_name(text) else {
            return Ok(None);
        };
        Ok(fetch_commands(session)
            .await?
            .into_iter()
            .find(|command| command.name == name)
            .map(|command| CommandSubmission {
                line: text.trim().to_owned(),
                accepts_files: command.input.is_some_and(|input| input.attachments),
                downloads_session: command.definition_id.as_deref()
                    == Some(BuiltinCommand::Export.definition_id()),
            }))
    }

    pub(super) fn needs_command_catalog(&self, session: &str, text: &str) -> bool {
        self.trigger.catalog_session.as_deref() != Some(session) && slash_name(text).is_some()
    }

    pub(super) fn submit_command(
        &mut self,
        session: String,
        command: CommandSubmission,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let attachments = self.turn.submitted_attachments();
        if !attachments.is_empty() && !command.accepts_files {
            let name = slash_name(&command.line).unwrap_or_default();
            let message = cx.t_with(
                "command",
                "notice.attachmentsUnsupported",
                &[("command", name)],
            );
            self.show_composer_toast(message, window, cx);
            return;
        }
        self.execute_command(
            session,
            command.line,
            attachments,
            command.downloads_session,
            window,
            cx,
        );
    }

    fn execute_command(
        &mut self,
        session: String,
        line: String,
        attachments: Vec<serde_json::Value>,
        downloads_session: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let submitted_files = !attachments.is_empty();
        if submitted_files {
            self.turn.submitting_files = true;
        } else {
            self.trigger.claim = None;
            self.turn.clear_submitted_draft();
            self.sync_quote_chips(cx);
        }
        cx.spawn_in(window, async move |owner, cx| {
            let result = transport::unary::<serde_json::Value>(
                "commands/execute",
                json!({ "agentId": session, "line": line, "submittedAttachments": attachments }),
            )
            .await;
            let _ = owner.update_in(cx, |hero, window, cx| {
                if downloads_session
                    && result.as_ref().is_ok_and(|value| {
                        value
                            .pointer("/result/kind")
                            .and_then(serde_json::Value::as_str)
                            == Some("success")
                    })
                {
                    hero.download_session_log_for(&session, window, cx);
                }
                if hero.turn.session.as_deref() != Some(session.as_str()) {
                    return;
                }
                if submitted_files {
                    hero.turn.submitting_files = false;
                }
                // Oracle Timeline `command/executed`: a successful `/timeline` opens the tab.
                if line
                    .trim_start()
                    .strip_prefix('/')
                    .and_then(|rest| rest.split_whitespace().next())
                    == Some("timeline")
                    && result.as_ref().is_ok_and(|value| {
                        value
                            .pointer("/result/kind")
                            .and_then(serde_json::Value::as_str)
                            == Some("success")
                    })
                {
                    hero.open_timeline_tab(window, cx);
                }
                let failure = match result {
                    Ok(value)
                        if submitted_files
                            && (value.is_null()
                                || value
                                    .pointer("/result/kind")
                                    .and_then(serde_json::Value::as_str)
                                    == Some("error")) =>
                    {
                        Some(
                            value
                                .pointer("/result/text")
                                .and_then(serde_json::Value::as_str)
                                .unwrap_or(&line)
                                .to_owned(),
                        )
                    }
                    Ok(value) if value.get("isError").and_then(|v| v.as_bool()) == Some(true) => {
                        value
                            .get("text")
                            .and_then(|v| v.as_str())
                            .map(str::to_owned)
                    }
                    Ok(_) => None,
                    Err(error) => Some(error),
                };
                if let Some(text) = failure {
                    log::warn!("commands/execute: {text}");
                    hero.show_composer_toast(text.into(), window, cx);
                } else if submitted_files {
                    hero.turn.attachments.clear();
                    hero.trigger.claim = None;
                    hero.turn.clear_submitted_draft();
                    hero.sync_quote_chips(cx);
                }
                hero.sync_composer(window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Projected menu for this render, with the anchored list height.
    pub(super) fn trigger_view(&self, cx: &App) -> (TriggerMenuViewModel, TriggerMenuCopy) {
        let copy = TriggerMenuCopy::new(cx);
        let mut headers = BTreeMap::new();
        if let Some(hit) = &self.trigger.state.hit
            && hit.trigger == TriggerChar::At
        {
            let t = Translator::new(locale(cx));
            if let Some(crumbs) = crumbs_for(&hit.query, hit.quoted, hit.query.contains('/'), &t) {
                headers.insert(
                    REFERENCE_SOURCE.to_owned(),
                    crumbs
                        .into_iter()
                        .map(|crumb| InputTriggerCrumb {
                            label: crumb.label,
                            value: crumb.value,
                            current: crumb.current,
                        })
                        .collect(),
                );
            }
        }
        let model = project_trigger_menu(&self.trigger.state, &headers, &copy, |source| {
            cx.t("slash.menu", source).to_string()
        });
        (model, copy)
    }
}

/// Whether what is typed after `@` starts one of a row's names.
fn starts_name(names: &[&str], query: &str) -> bool {
    let query = query.to_lowercase();
    names.iter().any(|name| name.starts_with(&query))
}

fn candidate(row: dsh_client_ui_reference::units::u147c::CandidateRow) -> InputTriggerCandidate {
    use dsh_client_ui_reference::units::u147c::RowIcon;
    let mut item = InputTriggerCandidate::new(row.name);
    item.description = row.description;
    item.icon = Some(match row.icon {
        RowIcon::File => InputTriggerCandidateIcon::File,
        RowIcon::Folder => InputTriggerCandidateIcon::Folder,
        RowIcon::Session => InputTriggerCandidateIcon::Session,
    });
    item.section = Some(row.section);
    item.value = Some(row.value);
    item.drill = row.drill;
    item
}

/// Render the menu above the composer card for the overlay slot.
pub(super) fn overlay(
    model: &TriggerMenuViewModel,
    copy: &TriggerMenuCopy,
    plus: bool,
    hero: gpui::WeakEntity<Hero>,
    scroll: TriggerMenuScroll,
) -> Option<AnyElement> {
    if !model.open {
        return None;
    }
    let pick_owner = hero.clone();
    let dismiss_owner = hero.clone();
    let crumb_owner = hero.clone();
    let actions = TriggerMenuActions::new(
        move |source, index, action, window, cx| {
            let _ = pick_owner.update(cx, |hero, cx| {
                hero.pick_trigger(source, index, action, window, cx)
            });
        },
        move |source, index, window, cx| {
            let _ = crumb_owner.update(cx, |hero, cx| hero.pick_crumb(source, index, window, cx));
        },
        move |source, index, window, cx| {
            let _ = hero.update(cx, |hero, cx| hero.hover_trigger(source, index, window, cx));
        },
    );
    let model = model.clone();
    let copy = copy.clone();
    Some(
        gpui::canvas(
            move |bounds, window, cx| {
                let bottom = bounds.origin.y - px(MENU_GAP);
                let max_height =
                    anchored_max_height(f32::from(bottom), MENU_MAX_HEIGHT, MENU_TOP_MARGIN);
                let menu = render_trigger_menu(&model, &copy, actions, max_height, scroll, cx)?;
                // From the plus button, or a little up from the text.
                let from = if plus { From::Pointer } else { From::Offset(0.0, 10.0) };
                let mut menu = surface("trigger-menu", from, menu).into_any_element();
                let size = menu.layout_as_root(
                    gpui::size(
                        gpui::AvailableSpace::Definite(bounds.size.width),
                        gpui::AvailableSpace::MinContent,
                    ),
                    window,
                    cx,
                );
                let origin = gpui::point(bounds.origin.x, bottom - size.height);
                crate::diagnostics::set_trigger_menu_bounds(gpui::Bounds { origin, size });
                menu.prepaint_at(origin, window, cx);
                Some((menu, gpui::Bounds { origin, size }))
            },
            move |card, menu, window, cx| {
                let Some((mut menu, surface)) = menu else {
                    return;
                };
                menu.paint(window, cx);
                window.on_mouse_event(move |event: &gpui::MouseDownEvent, phase, window, cx| {
                    if phase == gpui::DispatchPhase::Capture
                        && !surface.contains(&event.position)
                        && !card.contains(&event.position)
                    {
                        let _ =
                            dismiss_owner.update(cx, |hero, cx| hero.dismiss_trigger(window, cx));
                    }
                });
            },
        )
        .absolute()
        .left(px(0.0))
        .right(px(0.0))
        .top(px(0.0))
        .bottom(px(0.0))
        .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::{
        COMMAND_SOURCE_NAME, HostDescriptor, IMAGE_NAMES, SKETCH_NAMES, SkillCatalog, WireCommand,
        replacement_bounds, starts_name,
    };
    use crate::app::Hero;

    fn hero(cx: &mut gpui::TestAppContext) -> (gpui::Entity<Hero>, &mut gpui::VisualTestContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        cx.add_window_view(|window, cx| Hero::new(window, cx))
    }

    #[gpui::test]
    fn accepting_a_mention_preserves_draft_undo(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            dsh_ui_prelude::Theme::init(cx, dsh_ui_prelude::Appearance::Dark);
            dsh_ui_prelude::Catalog::init(cx, dsh_ui_prelude::Locale::En);
            dsh_ui_prelude::components::InputModality::init(cx);
        });
        let (hero, cx) = cx.add_window_view(|window, cx| Hero::new_before_host(window, cx));
        cx.simulate_resize(gpui::size(gpui::px(900.0), gpui::px(700.0)));
        cx.run_until_parked();
        hero.update_in(cx, |hero, window, cx| hero.focus_composer(window, cx));
        let prefix = "préface ";
        let typed = "préface @rea";
        let completed = "préface @/workspace/readme.md ";
        cx.simulate_input(prefix);
        cx.simulate_input("@rea");
        let original_quotes = hero.update_in(cx, |hero, window, cx| {
            assert_eq!(hero.turn.draft, typed);
            super::super::quotes::insert(&mut hero.turn.quotes, typed.len(), "quoted text".into());
            let quotes = hero.turn.quotes.clone();
            hero.replace_draft(prefix.len()..typed.len(), "@/workspace/readme.md ", window, cx);
            let editor = hero.composer.read(cx).editor();
            assert_eq!(editor.read(cx).draft().caret(), completed.len());
            quotes
        });
        let draft = |cx: &mut gpui::VisualTestContext| hero.read_with(cx, |hero, _| hero.turn.draft.clone());
        assert_eq!(draft(cx), completed);
        cx.simulate_keystrokes("cmd-z");
        assert_eq!(draft(cx), typed, "undo should remove only the accepted mention");
        assert_eq!(hero.read_with(cx, |hero, _| hero.turn.quotes.clone()), original_quotes);
        cx.simulate_keystrokes("cmd-z");
        assert_eq!(draft(cx), "préface @re", "undo should still reach the earlier typing");
    }

    #[gpui::test]
    fn the_plus_menu_opens_with_the_commands_of_the_chat_before(cx: &mut gpui::TestAppContext) {
        let (hero, cx) = hero(cx);
        let named = |name: &str| WireCommand {
            definition_id: None,
            name: name.into(),
            description: None,
            input: None,
        };
        let names = |hero: &Hero| {
            let group = &hero.trigger.state.groups[0];
            assert_eq!(group.source, COMMAND_SOURCE_NAME);
            (
                group.status == dsh_client_ui_input_trigger::units::u141b::MenuGroupStatus::Ready,
                group.items.iter().filter(|item| item.name.starts_with("test-")).map(|item| item.name.clone()).collect::<Vec<_>>(),
            )
        };
        cx.update(|window, cx| {
            hero.update(cx, |hero, cx| {
                hero.turn.session = Some("new".into());
                hero.trigger.commands = vec![HostDescriptor { name: "test-known".into(), ..Default::default() }];
                hero.toggle_plus_menu(window, cx);
                assert!(hero.trigger.open());
                assert_eq!(names(hero), (true, vec!["test-known".to_owned()]), "no grey rows first");
                hero.take_commands("other", Ok(vec![named("test-other")]), window, cx);
                assert_eq!(names(hero).1, ["test-known"], "the answer for a chat left meanwhile");
                hero.take_commands("new", Ok(vec![named("test-own")]), window, cx);
                assert_eq!(names(hero), (true, vec!["test-own".to_owned()]));
            })
        });
    }

    #[gpui::test]
    fn plus_replaces_a_typed_menu_and_hides_commands_with_arguments_behind_text(cx: &mut gpui::TestAppContext) {
        let (hero, cx) = hero(cx);
        hero.update_in(cx, |hero, window, cx| {
            hero.turn.session = Some("chat".into());
            hero.trigger.catalog_session = Some("chat".into());
            hero.trigger.commands = vec![
                HostDescriptor { name: "test-bare".into(), ..Default::default() },
                HostDescriptor {
                    name: "test-argued".into(),
                    input: Some(super::HostInput { hint: Some("what".into()), attachments: false }),
                    ..Default::default()
                },
            ];
            let offered = |hero: &Hero| {
                let items = hero.trigger.state.groups.iter().flat_map(|group| &group.items);
                items.filter(|item| item.name.starts_with("test-")).count()
            };
            hero.turn.draft = "/test".into();
            hero.track_trigger(window, cx);
            assert!(hero.trigger.open() && !hero.trigger.from_plus(), "typed");
            hero.toggle_plus_menu(window, cx);
            assert!(hero.trigger.open() && hero.trigger.from_plus(), "one press changes menus");
            hero.toggle_plus_menu(window, cx);
            assert!(!hero.trigger.open(), "the second press closes");
            hero.track_trigger(window, cx);
            assert!(!hero.trigger.open(), "the typed menu stays away until the next key");

            hero.turn.draft = "fix the bug".into();
            hero.toggle_plus_menu(window, cx);
            assert_eq!(offered(hero), 1, "no command that takes an argument behind text");
            hero.toggle_plus_menu(window, cx);
            hero.turn.draft = String::new();
            hero.toggle_plus_menu(window, cx);
            assert_eq!(offered(hero), 2);
        });
    }

    #[gpui::test]
    fn lists_that_went_out_of_date_while_they_were_read_are_read_again(cx: &mut gpui::TestAppContext) {
        let (hero, cx) = hero(cx);
        hero.update_in(cx, |hero, window, cx| {
            hero.turn.session = Some("chat".into());
            for forgotten in [true, false] {
                hero.trigger.catalog_loading = true;
                if forgotten {
                    hero.trigger.forget_catalog();
                }
                hero.take_commands("chat", Ok(Vec::new()), window, cx);
                hero.take_skills("chat".into(), Ok(SkillCatalog::default()), window, cx);
                assert_eq!(hero.trigger.catalog_session.is_none(), forgotten);
                assert!(!hero.trigger.catalog_loading && !hero.trigger.catalog_forgotten);
            }
        });
    }

    #[gpui::test]
    fn the_plus_button_turns_while_the_chat_is_made(cx: &mut gpui::TestAppContext) {
        let (hero, cx) = hero(cx);
        cx.update(|window, cx| {
            hero.update(cx, |hero, cx| {
                hero.selected_workspace = Some("w".into());
                hero.toggle_plus_menu(window, cx);
                assert!(hero.turn.pending_plus_menu && !hero.trigger.open());
                let facts = hero.composer.read(cx).facts().clone();
                assert!(facts.command_menu_coming);
                assert!(!facts.command_menu_open, "Enter still sends the draft");
                hero.toggle_plus_menu(window, cx);
                assert!(!hero.turn.pending_plus_menu, "a second press takes it back");
                assert!(!hero.composer.read(cx).facts().command_menu_coming);
            })
        });
    }

    #[test]
    fn the_image_row_follows_what_is_typed() {
        let image = |query| starts_name(&IMAGE_NAMES, query);
        assert!(image("") && image("IM") && image("生"));
        assert!(!image("images") && !image("src"));
        assert!(starts_name(&SKETCH_NAMES, "SK") && starts_name(&SKETCH_NAMES, "草"));
        assert!(!starts_name(&SKETCH_NAMES, "sketches"));
    }

    #[test]
    fn replacement_bounds_clamp_and_snap_stale_spans() {
        assert_eq!(replacement_bounds("你好的", 1..2), 0..3);
        assert_eq!(replacement_bounds("a😀b", 2..3), 1..5);
        assert_eq!(replacement_bounds("ab", 1..99), 1..2);
        assert_eq!(replacement_bounds("ab", 2..1), 2..2);
    }
}
