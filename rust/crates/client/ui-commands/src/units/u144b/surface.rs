//! Slash-command candidate synthesis, pick/enter decision tables, and
//! execution admission mapping: the pure decision surface of the oracle
//! `CommandUiRuntime` (`packages/client/ui-commands/src/client/service.ts`).
//! RPC, composer notices, token consumption, and popup wiring stay with the
//! session adapter; every admission ordering rule is decided here.

use std::rc::Rc;

use dsh_client_ui_input_trigger::units::u141b::{
    ClientSessionContext, CommandClaim, InputTriggerCandidate, SubmitEnvelope, TriggerPosition,
};
use dsh_util_text_search::units::u078a::{SearchKeys, TextSearchIndex};

use super::{
    CommandUiRegistry, CommandUiSpec,
    catalog::{BuiltinCommand, CommandLocale, SlashCommandIcon, builtin_face, section_labels},
    directory::Descriptor,
    section_rows,
};

/// The host input declaration of one effective command descriptor.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct HostInput {
    /// Composer hint shown in the row and the claim.
    pub hint: Option<String>,
    /// Whether the command declares attachment acceptance.
    pub attachments: bool,
}

/// The effective Host command descriptor projection the decision surface reads.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct HostDescriptor {
    /// Stable plugin-owned identity; absent for definitions without identity-based client behavior.
    pub definition_id: Option<String>,
    /// Registered catalog name without the leading slash.
    pub name: String,
    /// Catalog description, kept for rows without a localized built-in face.
    pub description: Option<String>,
    /// Leading-input declaration; absent means a bare command.
    pub input: Option<HostInput>,
}

impl Descriptor for HostDescriptor {
    fn name(&self) -> &str {
        &self.name
    }

    fn definition_id(&self) -> Option<&str> {
        self.definition_id.as_deref()
    }
}

/// The localized client face of one built-in Host command row.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BuiltinFace {
    /// Localized menu row title.
    pub label: String,
    /// Localized menu row description.
    pub description: String,
    /// Oracle menu glyph identity.
    pub icon: SlashCommandIcon,
}

/// Identify a first-party definition after scoped shadowing. Identity comes
/// from `definition_id`, never from the command's registered spelling.
pub fn builtin_command_name(descriptor: &HostDescriptor) -> Option<BuiltinCommand> {
    BuiltinCommand::ALL
        .into_iter()
        .find(|command| descriptor.definition_id.as_deref() == Some(command.definition_id()))
}

/// Resolve the menu spelling of a menu-picked command in one shipped locale.
pub fn localized_claim_token(descriptor: &HostDescriptor, locale: CommandLocale) -> String {
    builtin_command_name(descriptor).map_or_else(
        || descriptor.name.clone(),
        |builtin| builtin_face(builtin, locale).token.to_string(),
    )
}

/// The shipped first-party host catalog in the oracle's Host registration
/// order. Real sessions should prefer their effective `commands/list` catalog;
/// this is the exact fallback/projection for composing and offline renderers.
pub fn shipped_host_catalog() -> Vec<HostDescriptor> {
    let input = |hint: &str, attachments: bool| {
        Some(HostInput {
            hint: Some(hint.to_string()),
            attachments,
        })
    };
    vec![
        HostDescriptor {
            definition_id: Some(BuiltinCommand::Compact.definition_id().to_string()),
            name: "compact".to_string(),
            description: Some("Compact older conversation history".to_string()),
            input: None,
        },
        HostDescriptor {
            definition_id: Some(BuiltinCommand::Export.definition_id().to_string()),
            name: "export".to_string(),
            description: Some("Download this Session log as a ZIP archive".to_string()),
            input: None,
        },
        HostDescriptor {
            definition_id: Some(BuiltinCommand::Feedback.definition_id().to_string()),
            name: "feedback".to_string(),
            description: Some("Record feedback about this session".to_string()),
            input: input("<text>", false),
        },
        HostDescriptor {
            definition_id: Some(BuiltinCommand::Goal.definition_id().to_string()),
            name: "goal".to_string(),
            description: Some("Set or view the goal for a long-running task".to_string()),
            input: input("[<objective>|clear|edit <objective>|pause|resume]", true),
        },
        HostDescriptor {
            definition_id: Some(BuiltinCommand::Permission.definition_id().to_string()),
            name: "permission".to_string(),
            description: Some(
                "Switch the permission preset (sandbox mode + approval policy)".to_string(),
            ),
            input: input("<preset>", false),
        },
        HostDescriptor {
            definition_id: Some(BuiltinCommand::Plan.definition_id().to_string()),
            name: "plan".to_string(),
            description: Some("Enter or leave plan mode".to_string()),
            input: input("[off|message]", true),
        },
    ]
}

/// Candidate synthesis failure: a client contribution shadowed a host command.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CandidateCollision(pub String);

/// Menu candidates: host catalog plus contribution availability, built-in rows
/// localized through `face`, position filtering, then sections for an empty
/// query or the shared search filter over name and label for a typed one.
/// Descriptions stay unmatched, exactly as the oracle source indexes them.
///
/// * `face` resolves the localized face of one built-in row by catalog name.
/// * `add_label`/`commands_label` are the localized section headings.
pub fn candidates(
    catalog: &[HostDescriptor],
    registry: &CommandUiRegistry,
    session: &ClientSessionContext,
    query: &str,
    position: TriggerPosition,
    face: &dyn Fn(&HostDescriptor) -> Option<BuiltinFace>,
    add_label: &str,
    commands_label: &str,
) -> Result<Vec<InputTriggerCandidate>, CandidateCollision> {
    let mut rows: Vec<InputTriggerCandidate> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for descriptor in catalog {
        seen.insert(descriptor.name.clone());
        let mut row = InputTriggerCandidate::new(descriptor.name.clone());
        if let Some(face) = face(descriptor) {
            row.label = Some(face.label);
            row.description = Some(face.description);
        } else {
            row.description = descriptor.description.clone();
        }
        if let Some(input) = &descriptor.input {
            row.hint = input.hint.clone();
        }
        rows.push(row);
    }
    for contribution in registry.contributions(session) {
        if seen.contains(&contribution.name) {
            return Err(CandidateCollision(format!(
                "ui-commands: contribution /{} collides with a host command",
                contribution.name
            )));
        }
        let mut row = InputTriggerCandidate::new(contribution.name.clone());
        row.label = contribution.label.as_ref().map(|label| label());
        row.description = contribution
            .description
            .as_ref()
            .map(|description| description());
        rows.push(row);
    }
    let visible: Vec<InputTriggerCandidate> = rows
        .into_iter()
        .filter(|row| position == TriggerPosition::Leading || row.hint.is_none())
        .collect();
    if query.is_empty() {
        return Ok(section_rows(&visible, add_label, commands_label));
    }
    let index = TextSearchIndex::new(visible, |row: &InputTriggerCandidate| SearchKeys {
        fuzzy: vec![Some(row.name.clone()), row.label.clone()],
        substring: Vec::new(),
    });
    Ok(index.search(query).into_iter().cloned().collect())
}

/// A menu row plus the render metadata the serializable input-trigger model
/// cannot carry. Framework mounts render `icon` through their exact icon set.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommandCandidate {
    /// Oracle input-trigger candidate fields.
    pub row: InputTriggerCandidate,
    /// Oracle glyph identity for built-in rows and icon-bearing contributions.
    pub icon: Option<SlashCommandIcon>,
    /// First-party capability when this is a host row with a stable definition id.
    pub builtin: Option<BuiltinCommand>,
    /// Whether the row came from the Host catalog or a client contribution.
    pub host: bool,
}

fn section_details(
    rows: Vec<CommandCandidate>,
    add_label: &str,
    commands_label: &str,
) -> Vec<CommandCandidate> {
    let candidates = rows
        .iter()
        .map(|detail| detail.row.clone())
        .collect::<Vec<_>>();
    let sectioned = section_rows(&candidates, add_label, commands_label);
    let mut remaining = rows;
    sectioned
        .into_iter()
        .filter_map(|row| {
            let index = remaining
                .iter()
                .position(|detail| detail.row.name == row.name)?;
            let mut detail = remaining.remove(index);
            detail.row = row;
            Some(detail)
        })
        .collect()
}

/// Fully localized oracle menu candidates with icon metadata. This is the
/// browser/GPUI mount-facing form of `candidates`: host rows use their
/// definition-id face rather than their possibly shadowed spelling, available
/// contributions follow registration order, leading-input rows are leading-only,
/// an empty query receives Add/Commands sections in usage order, and a typed
/// query is ranked flat by the shared text-search index over only name+label.
pub fn candidates_detailed(
    catalog: &[HostDescriptor],
    registry: &CommandUiRegistry,
    session: &ClientSessionContext,
    query: &str,
    position: TriggerPosition,
    locale: CommandLocale,
) -> Result<Vec<CommandCandidate>, CandidateCollision> {
    let mut rows: Vec<CommandCandidate> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for descriptor in catalog {
        seen.insert(descriptor.name.clone());
        let mut row = InputTriggerCandidate::new(descriptor.name.clone());
        let builtin = builtin_command_name(descriptor);
        let mut icon = None;
        if let Some(builtin) = builtin {
            let face = builtin_face(builtin, locale);
            row.label = Some(face.label.to_string());
            row.description = Some(face.description.to_string());
            icon = Some(face.icon);
        } else {
            row.description = descriptor.description.clone();
        }
        if let Some(input) = &descriptor.input {
            row.hint = input.hint.clone();
        }
        rows.push(CommandCandidate {
            row,
            icon,
            builtin,
            host: true,
        });
    }
    for contribution in registry.contributions(session) {
        if seen.contains(&contribution.name) {
            return Err(CandidateCollision(format!(
                "ui-commands: contribution /{} collides with a host command",
                contribution.name
            )));
        }
        let mut row = InputTriggerCandidate::new(contribution.name.clone());
        row.label = contribution.label.as_ref().map(|label| label());
        row.description = contribution
            .description
            .as_ref()
            .map(|description| description());
        rows.push(CommandCandidate {
            row,
            icon: contribution.icon,
            builtin: None,
            host: false,
        });
    }
    let visible: Vec<CommandCandidate> = rows
        .into_iter()
        .filter(|detail| position == TriggerPosition::Leading || detail.row.hint.is_none())
        .collect();
    if query.is_empty() {
        let (add, commands) = section_labels(locale);
        return Ok(section_details(visible, add, commands));
    }
    let index = TextSearchIndex::new(visible, |detail: &CommandCandidate| SearchKeys {
        fuzzy: vec![Some(detail.row.name.clone()), detail.row.label.clone()],
        substring: Vec::new(),
    });
    Ok(index.search(query).into_iter().cloned().collect())
}

/// The UI behavior kind of one invoked contribution or decoration.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InvokeKind {
    /// Open the session's popup-select shell.
    Popup,
    /// Consume the token, then run the client-side action.
    Action,
}

impl InvokeKind {
    fn of(ui: &CommandUiSpec) -> Self {
        match ui {
            CommandUiSpec::PopupSelect(_) => InvokeKind::Popup,
            CommandUiSpec::Action(_) => InvokeKind::Action,
        }
    }
}

/// One admitted menu-pick decision, in oracle effect order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MenuDecision {
    /// Invoke the contribution or decoration behavior with the menu span segment.
    Invoke {
        /// Command name without the leading slash.
        name: String,
        /// Behavior kind.
        kind: InvokeKind,
    },
    /// Enter argument mode with this claim; the wiring builds submit over `line_prefix`.
    Claim {
        /// The composer-visible claim.
        claim: CommandClaim,
        /// `/<catalog-name> ` prefix the submit transaction executes.
        line_prefix: String,
    },
    /// Consume the menu span, then detached-execute this line.
    DetachedExecute {
        /// The submitted command line.
        line: String,
    },
}

/// One admitted enter decision, in oracle effect order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EnterDecision {
    /// Invoke the contribution or decoration behavior with the bare-token segment.
    Invoke {
        /// Command name without the leading slash.
        name: String,
        /// Behavior kind.
        kind: InvokeKind,
        /// The bare token as typed, including the leading slash.
        token: String,
    },
    /// Enter argument mode with this claim; the wiring builds submit over `line_prefix`.
    Claim {
        /// The composer-visible claim.
        claim: CommandClaim,
        /// `/<catalog-name> ` prefix the submit transaction executes.
        line_prefix: String,
    },
    /// Consume the bare token, then detached-execute this canonical line.
    DetachedExecute {
        /// The canonical command line (`/<catalog-name>` plus the typed suffix).
        line: String,
        /// The bare token as typed, including the leading slash.
        token: String,
    },
}

/// Enter refusal: the composer surfaces one notice and the draft stays in place.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EnterRefusal {
    /// The submission carries attachments the resolved route never accepts.
    AttachmentsUnsupported {
        /// The typed command spelling without the leading slash.
        command: String,
    },
}

/// Build the leading-input claim. The composer keeps the claimed token in the
/// draft and reads arguments after it, so the token is the spelling the draft
/// carries: the locale's token for a menu pick, the typed spelling for Space
/// and Enter. The execute transaction always sends the catalog name.
pub fn leading_claim(descriptor: &HostDescriptor, shown: &str) -> (CommandClaim, String) {
    let claim = CommandClaim {
        name: descriptor.name.clone(),
        token: format!("/{shown} "),
        hint: descriptor
            .input
            .as_ref()
            .and_then(|input| input.hint.clone()),
        attachments: descriptor
            .input
            .as_ref()
            .is_some_and(|input| input.attachments),
    };
    (claim, format!("/{} ", descriptor.name))
}

/// Select the input spelling for a menu-picked command: the localized token
/// for a known built-in definition, otherwise its registered name.
pub fn claim_token(
    descriptor: &HostDescriptor,
    builtin: Option<&str>,
    localized: &dyn Fn(&str) -> String,
) -> String {
    match builtin {
        Some(name) => localized(name),
        None => descriptor.name.clone(),
    }
}

/// Decision table, menu column: contribution/decorated-host → popup or action;
/// host input → claim; host bare → detached execute. A resolution miss means
/// the snapshot swapped between menu and pick.
///
/// * `resolve` resolves one typed or row name against the ready directory,
///   exact names before localized aliases.
/// * `spelling` is the menu-pick claim spelling (`claim_token` output).
pub fn dispatch_menu(
    name: &str,
    registry: &CommandUiRegistry,
    session: &ClientSessionContext,
    resolve: &dyn Fn(&str) -> Option<Rc<HostDescriptor>>,
    spelling: &dyn Fn(&HostDescriptor) -> String,
) -> Option<MenuDecision> {
    if let Some(contribution) = registry.contribution(name)
        && (contribution.available)(session)
    {
        return Some(MenuDecision::Invoke {
            name: name.to_string(),
            kind: InvokeKind::of(&contribution.ui),
        });
    }
    let descriptor = resolve(name)?;
    if let Some(decoration) = registry.decoration(name)
        && (decoration.available)(session)
    {
        return Some(MenuDecision::Invoke {
            name: name.to_string(),
            kind: InvokeKind::of(&decoration.ui),
        });
    }
    if descriptor.input.is_some() {
        let shown = spelling(&descriptor);
        let (claim, line_prefix) = leading_claim(&descriptor, &shown);
        return Some(MenuDecision::Claim { claim, line_prefix });
    }
    Some(MenuDecision::DetachedExecute {
        line: format!("/{name}"),
    })
}

/// The host leading-input claim a token names in the hot catalog. Popup and
/// action kinds never claim; a contribution name never reaches the host claim.
pub fn claim_of(
    token: &str,
    registry: &CommandUiRegistry,
    resolve: &dyn Fn(&str) -> Option<Rc<HostDescriptor>>,
) -> Option<(CommandClaim, String)> {
    let typed = token.strip_prefix('/')?;
    if registry.contribution(typed).is_some() {
        return None;
    }
    let descriptor = resolve(typed)?;
    descriptor.input.as_ref()?;
    Some(leading_claim(&descriptor, typed))
}

/// Decision table, space column: hot-key sync check; only host leading-input claims.
pub fn match_space(
    token: &str,
    registry: &CommandUiRegistry,
    resolve: &dyn Fn(&str) -> Option<Rc<HostDescriptor>>,
) -> Option<(CommandClaim, String)> {
    claim_of(token, registry, resolve)
}

/// Decision table, enter column. The caller strong-waits the session's catalog
/// before invoking this; a warmup failure rejects upstream. Contributions and
/// bare host commands act on the bare token only; leading-input claims are
/// args-tolerant. An enter submission carrying attachments resolves only
/// through a command declaring attachment acceptance; every other submitting
/// route refuses so the draft and attachments stay in place.
pub fn match_enter(
    line: &str,
    envelope: SubmitEnvelope,
    registry: &CommandUiRegistry,
    session: &ClientSessionContext,
    resolve: &dyn Fn(&str) -> Option<Rc<HostDescriptor>>,
) -> Result<Option<EnterDecision>, EnterRefusal> {
    let trimmed = line.trim();
    let Some(rest) = trimmed.strip_prefix('/') else {
        return Ok(None);
    };
    let ws = trimmed.find(char::is_whitespace);
    let token = match ws {
        Some(at) => &trimmed[..at],
        None => trimmed,
    };
    let bare = ws.is_none();
    let typed_name = &rest[..token.len() - 1];
    if typed_name.is_empty() {
        return Ok(None);
    }
    let refuse = |command: &str| EnterRefusal::AttachmentsUnsupported {
        command: command.to_string(),
    };
    if let Some(contribution) = registry.contribution(typed_name)
        && (contribution.available)(session)
    {
        if !bare {
            return Ok(None);
        }
        let kind = InvokeKind::of(&contribution.ui);
        if envelope.attachments > 0 && kind != InvokeKind::Action {
            return Err(refuse(typed_name));
        }
        return Ok(Some(EnterDecision::Invoke {
            name: typed_name.to_string(),
            kind,
            token: token.to_string(),
        }));
    }
    let Some(descriptor) = resolve(typed_name) else {
        return Ok(None);
    };
    let name = descriptor.name.clone();
    let canonical = format!("/{}{}", name, &trimmed[token.len()..]);
    if bare
        && let Some(decoration) = registry.decoration(&name)
        && (decoration.available)(session)
    {
        let kind = InvokeKind::of(&decoration.ui);
        if envelope.attachments > 0 && kind != InvokeKind::Action {
            return Err(refuse(typed_name));
        }
        return Ok(Some(EnterDecision::Invoke {
            name,
            kind,
            token: token.to_string(),
        }));
    }
    if let Some(input) = &descriptor.input {
        if envelope.attachments > 0 && !input.attachments {
            return Err(refuse(typed_name));
        }
        let (claim, line_prefix) = leading_claim(&descriptor, typed_name);
        return Ok(Some(EnterDecision::Claim { claim, line_prefix }));
    }
    if !bare {
        return Ok(None);
    }
    if envelope.attachments > 0 {
        return Err(refuse(typed_name));
    }
    Ok(Some(EnterDecision::DetachedExecute {
        line: canonical,
        token: token.to_string(),
    }))
}

/// Recover the command name from a line the Host confirmed as executed.
pub fn submitted_command_name(line: &str) -> String {
    let trimmed = line.trim();
    let token = match trimmed.find(char::is_whitespace) {
        Some(at) => &trimmed[..at],
        None => trimmed,
    };
    token.strip_prefix('/').unwrap_or(token).to_string()
}

/// The command-execute admission outcome visible to the composer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AdmitOutcome {
    /// Admitted; the host lifecycle renders as a flow node.
    Success,
    /// Admission feedback text the composer surfaces, keeping draft and attachments.
    Error(String),
}

/// The host command result projection admission mapping reads.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HostCommandResult {
    /// Whether the handler result kind is `error`.
    pub is_error: bool,
    /// Handler result text.
    pub text: String,
}

/// Map one completed `command.execute` admission. An unmatched line reports an
/// error outcome; an admitted command reports plain success because the host
/// executor durably logged the lifecycle. A handler error result reports an
/// error outcome only when the submission carried attachments, so the composer
/// keeps draft and attachments for correction. The returned name is the
/// `command/executed` acknowledgment payload when the outcome was admitted.
pub fn admit_outcome(
    line: &str,
    result: Option<&HostCommandResult>,
    attachments: usize,
) -> (AdmitOutcome, Option<String>) {
    let Some(result) = result else {
        return (
            AdmitOutcome::Error(format!("unknown or malformed command: {line}")),
            None,
        );
    };
    let name = submitted_command_name(line);
    if attachments > 0 && result.is_error {
        return (AdmitOutcome::Error(result.text.clone()), Some(name));
    }
    (AdmitOutcome::Success, Some(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u144b::{CommandContribution, CommandDecoration, directory::resolve_command};

    fn host(name: &str) -> HostDescriptor {
        HostDescriptor {
            definition_id: None,
            name: name.into(),
            description: Some(format!("{name} description")),
            input: None,
        }
    }

    fn host_input(name: &str, attachments: bool) -> HostDescriptor {
        HostDescriptor {
            input: Some(HostInput {
                hint: Some("hint".into()),
                attachments,
            }),
            ..host(name)
        }
    }

    fn registry() -> CommandUiRegistry {
        CommandUiRegistry::default()
    }

    fn session() -> ClientSessionContext {
        ClientSessionContext {
            session_id: "s".into(),
        }
    }

    fn resolve_of(descriptors: Vec<HostDescriptor>) -> impl Fn(&str) -> Option<Rc<HostDescriptor>> {
        let descriptors: Vec<Rc<HostDescriptor>> = descriptors.into_iter().map(Rc::new).collect();
        move |name| resolve_command(name, &descriptors).cloned()
    }

    fn action_contribution(name: &str) -> CommandContribution {
        CommandContribution {
            name: name.into(),
            label: None,
            description: None,
            icon: None,
            available: Rc::new(|_| true),
            ui: CommandUiSpec::Action(Rc::new(|_| {})),
        }
    }

    #[test]
    fn empty_query_sections_and_catalog_first() {
        let rows = candidates(
            &[host("compact"), host("export"), host("other")],
            &registry(),
            &session(),
            "",
            TriggerPosition::Leading,
            &|_| None,
            "Add",
            "Commands",
        )
        .unwrap();
        assert_eq!(
            rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(),
            ["compact", "export", "other"]
        );
        assert_eq!(rows[0].section.as_deref(), Some("Commands"));
    }

    #[test]
    fn typed_query_matches_name_and_label_but_not_description() {
        let mut rows = candidates(
            &[host("export")],
            &registry(),
            &session(),
            "download",
            TriggerPosition::Leading,
            &|name| {
                (name.name == "export").then(|| BuiltinFace {
                    label: "Download logs".into(),
                    description: "unrelated".into(),
                    icon: SlashCommandIcon::DownloadOutline,
                })
            },
            "Add",
            "Commands",
        )
        .unwrap();
        assert_eq!(rows.len(), 1);
        rows = candidates(
            &[host("export")],
            &registry(),
            &session(),
            "unrelated",
            TriggerPosition::Leading,
            &|_| None,
            "Add",
            "Commands",
        )
        .unwrap();
        assert!(rows.is_empty());
    }

    #[test]
    fn contribution_collision_fails_loud() {
        let mut registry = registry();
        registry.register(action_contribution("compact")).unwrap();
        let outcome = candidates(
            &[host("compact")],
            &registry,
            &session(),
            "",
            TriggerPosition::Leading,
            &|_| None,
            "Add",
            "Commands",
        );
        assert!(matches!(outcome, Err(CandidateCollision(_))));
    }

    #[test]
    fn inline_position_drops_hint_rows() {
        let rows = candidates(
            &[host_input("goal", false), host("compact")],
            &registry(),
            &session(),
            "",
            TriggerPosition::Inline,
            &|_| None,
            "Add",
            "Commands",
        )
        .unwrap();
        assert_eq!(
            rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(),
            ["compact"]
        );
    }

    #[test]
    fn bare_enter_invokes_contribution_but_argued_never_does() {
        let mut registry = registry();
        registry.register(action_contribution("review")).unwrap();
        let resolve = resolve_of(vec![]);
        let outcome = match_enter(
            "/review",
            SubmitEnvelope::default(),
            &registry,
            &session(),
            &resolve,
        )
        .unwrap();
        assert_eq!(
            outcome,
            Some(EnterDecision::Invoke {
                name: "review".into(),
                kind: InvokeKind::Action,
                token: "/review".into(),
            })
        );
        assert_eq!(
            match_enter(
                "/review now",
                SubmitEnvelope::default(),
                &registry,
                &session(),
                &resolve
            )
            .unwrap(),
            None
        );
    }

    #[test]
    fn bare_enter_on_input_command_claims_with_typed_spelling() {
        let resolve = resolve_of(vec![host_input("goal", false)]);
        let outcome = match_enter(
            "/goal anything",
            SubmitEnvelope::default(),
            &registry(),
            &session(),
            &resolve,
        )
        .unwrap();
        match outcome {
            Some(EnterDecision::Claim { claim, line_prefix }) => {
                assert_eq!(claim.name, "goal");
                assert_eq!(claim.token, "/goal ");
                assert_eq!(line_prefix, "/goal ");
                assert!(!claim.attachments);
            }
            other => panic!("expected claim, got {other:?}"),
        }
    }

    #[test]
    fn bare_enter_on_plain_host_command_executes_canonical_line() {
        let resolve = resolve_of(vec![host("compact")]);
        let outcome = match_enter(
            "/compact",
            SubmitEnvelope::default(),
            &registry(),
            &session(),
            &resolve,
        )
        .unwrap();
        assert_eq!(
            outcome,
            Some(EnterDecision::DetachedExecute {
                line: "/compact".into(),
                token: "/compact".into(),
            })
        );
    }

    #[test]
    fn attachments_refuse_unaccepting_routes_but_action_runs() {
        let resolve = resolve_of(vec![host("compact"), host_input("goal", false)]);
        let envelope = SubmitEnvelope { attachments: 1 };
        let registry = registry();
        assert!(matches!(
            match_enter("/compact", envelope, &registry, &session(), &resolve),
            Err(EnterRefusal::AttachmentsUnsupported { .. })
        ));
        assert!(matches!(
            match_enter("/goal", envelope, &registry, &session(), &resolve),
            Err(EnterRefusal::AttachmentsUnsupported { .. })
        ));
        let mut registry = CommandUiRegistry::default();
        registry.register(action_contribution("review")).unwrap();
        let outcome = match_enter(
            "/review",
            envelope,
            &registry,
            &session(),
            &resolve_of(vec![]),
        )
        .unwrap();
        assert!(matches!(outcome, Some(EnterDecision::Invoke { .. })));
    }

    #[test]
    fn decoration_replaces_bare_enter_but_never_argued() {
        let mut registry = registry();
        registry
            .decorate(CommandDecoration {
                name: "compact".into(),
                available: Rc::new(|_| true),
                ui: CommandUiSpec::Action(Rc::new(|_| {})),
            })
            .unwrap();
        let resolve = resolve_of(vec![host("compact")]);
        let outcome = match_enter(
            "/compact",
            SubmitEnvelope::default(),
            &registry,
            &session(),
            &resolve,
        )
        .unwrap();
        assert!(matches!(
            outcome,
            Some(EnterDecision::Invoke {
                kind: InvokeKind::Action,
                ..
            })
        ));
        let argued = match_enter(
            "/compact now",
            SubmitEnvelope::default(),
            &registry,
            &session(),
            &resolve,
        )
        .unwrap();
        assert_eq!(argued, None);
    }

    #[test]
    fn menu_dispatch_prefers_contribution_then_decoration_then_claim() {
        let mut registry = registry();
        registry.register(action_contribution("review")).unwrap();
        registry
            .decorate(CommandDecoration {
                name: "compact".into(),
                available: Rc::new(|_| true),
                ui: CommandUiSpec::Action(Rc::new(|_| {})),
            })
            .unwrap();
        let resolve = resolve_of(vec![host("compact"), host_input("goal", false)]);
        assert!(matches!(
            dispatch_menu("review", &registry, &session(), &resolve, &|d| d
                .name
                .clone()),
            Some(MenuDecision::Invoke {
                kind: InvokeKind::Action,
                ..
            })
        ));
        assert!(matches!(
            dispatch_menu("compact", &registry, &session(), &resolve, &|d| d
                .name
                .clone()),
            Some(MenuDecision::Invoke { .. })
        ));
        match dispatch_menu("goal", &registry, &session(), &resolve, &|d| d.name.clone()) {
            Some(MenuDecision::Claim { claim, line_prefix }) => {
                assert_eq!(claim.token, "/goal ");
                assert_eq!(line_prefix, "/goal ");
            }
            other => panic!("expected claim, got {other:?}"),
        }
        assert_eq!(
            dispatch_menu("missing", &registry, &session(), &resolve, &|d| d
                .name
                .clone()),
            None
        );
    }

    #[test]
    fn space_claim_never_fires_for_contributions_or_bare_commands() {
        let mut registry = registry();
        registry.register(action_contribution("review")).unwrap();
        let resolve = resolve_of(vec![host("compact"), host_input("goal", false)]);
        assert!(match_space("goal", &registry, &resolve).is_none());
        assert!(match_space("/review", &registry, &resolve).is_none());
        assert!(match_space("/compact", &registry, &resolve).is_none());
        assert!(match_space("/goal", &registry, &resolve).is_some());
    }

    fn icon_contribution(
        name: &str,
        label: &'static str,
        description: Option<&'static str>,
        icon: SlashCommandIcon,
    ) -> CommandContribution {
        CommandContribution {
            name: name.into(),
            label: Some(Rc::new(move || label.to_string())),
            description: description
                .map(|text| Rc::new(move || text.to_string()) as Rc<dyn Fn() -> String>),
            icon: Some(icon),
            available: Rc::new(|_| true),
            ui: CommandUiSpec::Action(Rc::new(|_| {})),
        }
    }

    #[test]
    fn shipped_catalog_is_oracle_exact() {
        let catalog = shipped_host_catalog();
        assert_eq!(
            catalog
                .iter()
                .map(|row| row.name.as_str())
                .collect::<Vec<_>>(),
            [
                "compact",
                "export",
                "feedback",
                "goal",
                "permission",
                "plan"
            ]
        );
        let goal = catalog.iter().find(|row| row.name == "goal").unwrap();
        assert_eq!(
            goal.definition_id.as_deref(),
            Some("@deepseek-ai/dsh-command-goal")
        );
        assert_eq!(
            goal.input.as_ref().unwrap().hint.as_deref(),
            Some("[<objective>|clear|edit <objective>|pause|resume]")
        );
        assert!(goal.input.as_ref().unwrap().attachments);
        let permission = catalog.iter().find(|row| row.name == "permission").unwrap();
        assert_eq!(
            permission.input.as_ref().unwrap().hint.as_deref(),
            Some("<preset>")
        );
        assert!(!permission.input.as_ref().unwrap().attachments);
        assert!(
            catalog
                .iter()
                .find(|row| row.name == "compact")
                .unwrap()
                .input
                .is_none()
        );
        assert!(
            catalog
                .iter()
                .find(|row| row.name == "export")
                .unwrap()
                .input
                .is_none()
        );
    }

    #[test]
    fn detailed_empty_query_lists_oracle_sections_faces_and_icons() {
        let mut catalog = shipped_host_catalog();
        catalog.push(host("deploy"));
        let mut registry = registry();
        registry
            .register(icon_contribution(
                "model",
                "模型",
                Some("选择本会话使用的模型"),
                SlashCommandIcon::DataOutline,
            ))
            .unwrap();
        registry
            .register(icon_contribution(
                "file",
                "File",
                None,
                SlashCommandIcon::PaperclipOutline,
            ))
            .unwrap();
        let rows = candidates_detailed(
            &catalog,
            &registry,
            &session(),
            "",
            TriggerPosition::Leading,
            CommandLocale::En,
        )
        .unwrap();
        assert_eq!(
            rows.iter()
                .map(|row| row.row.name.as_str())
                .collect::<Vec<_>>(),
            [
                "file",
                "goal",
                "plan",
                "feedback",
                "compact",
                "permission",
                "model",
                "export",
                "deploy",
            ]
        );
        assert_eq!(
            rows.iter()
                .map(|row| row.row.section.as_deref())
                .collect::<Vec<_>>(),
            [
                Some("Add"),
                Some("Add"),
                Some("Add"),
                Some("Add"),
                Some("Commands"),
                Some("Commands"),
                Some("Commands"),
                Some("Commands"),
                Some("Commands"),
            ]
        );
        let goal = rows.iter().find(|row| row.row.name == "goal").unwrap();
        assert_eq!(goal.row.label.as_deref(), Some("Goal"));
        assert_eq!(
            goal.row.description.as_deref(),
            Some("Set or view the goal for a long-running task")
        );
        assert_eq!(goal.icon, Some(SlashCommandIcon::GoalOutline));
        assert_eq!(goal.builtin, Some(BuiltinCommand::Goal));
        assert_eq!(
            goal.row.hint.as_deref(),
            Some("[<objective>|clear|edit <objective>|pause|resume]")
        );
        let permission = rows
            .iter()
            .find(|row| row.row.name == "permission")
            .unwrap();
        assert_eq!(
            permission.icon,
            Some(SlashCommandIcon::PermissionFullAccess)
        );
        let model = rows.iter().find(|row| row.row.name == "model").unwrap();
        assert_eq!(model.icon, Some(SlashCommandIcon::DataOutline));
        let deploy = rows.iter().find(|row| row.row.name == "deploy").unwrap();
        assert_eq!(deploy.row.label, None);
        assert_eq!(
            deploy.row.description.as_deref(),
            Some("deploy description")
        );
        assert_eq!(deploy.icon, None);
    }

    #[test]
    fn detailed_typed_query_is_flat_and_matches_only_name_or_label() {
        let mut catalog = shipped_host_catalog();
        catalog.push(host("deploy"));
        let mut registry = registry();
        registry
            .register(icon_contribution(
                "model",
                "模型",
                Some("选择本会话使用的模型"),
                SlashCommandIcon::DataOutline,
            ))
            .unwrap();
        let names = |query: &str| {
            candidates_detailed(
                &catalog,
                &registry,
                &session(),
                query,
                TriggerPosition::Leading,
                CommandLocale::Zh,
            )
            .unwrap()
            .into_iter()
            .map(|detail| detail.row.name)
            .collect::<Vec<_>>()
        };
        assert_eq!(names("模型"), ["model"]);
        assert_eq!(names("ex"), ["export"]);
        assert_eq!(names("pl"), ["plan", "deploy"]);
        assert!(names("历史").is_empty(), "descriptions never match");
        let rows = candidates_detailed(
            &catalog,
            &registry,
            &session(),
            "pl",
            TriggerPosition::Leading,
            CommandLocale::Zh,
        )
        .unwrap();
        assert!(rows.iter().all(|detail| detail.row.section.is_none()));
    }

    #[test]
    fn same_spelling_shadow_without_definition_id_keeps_plain_catalog_face() {
        let shadow = HostDescriptor {
            definition_id: None,
            name: "goal".into(),
            description: Some("scoped goal override".into()),
            input: Some(HostInput {
                hint: Some("x".into()),
                attachments: false,
            }),
        };
        let rows = candidates_detailed(
            &[shadow],
            &registry(),
            &session(),
            "",
            TriggerPosition::Leading,
            CommandLocale::En,
        )
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].row.label, None);
        assert_eq!(
            rows[0].row.description.as_deref(),
            Some("scoped goal override")
        );
        assert_eq!(rows[0].icon, None);
        assert_eq!(rows[0].builtin, None);
    }

    #[test]
    fn localized_claim_token_comes_from_definition_identity_not_spelling() {
        let catalog = shipped_host_catalog();
        let plan = catalog.iter().find(|row| row.name == "plan").unwrap();
        assert_eq!(localized_claim_token(plan, CommandLocale::Zh), "计划");
        assert_eq!(localized_claim_token(plan, CommandLocale::En), "plan");
        let shadow = HostDescriptor {
            name: "plan".into(),
            ..HostDescriptor::default()
        };
        assert_eq!(localized_claim_token(&shadow, CommandLocale::Zh), "plan");
    }

    #[test]
    fn localized_builtin_spellings_drive_space_and_enter_with_catalog_lines() {
        let resolve = resolve_of(shipped_host_catalog());
        let space = match_space("/计划", &registry(), &resolve).unwrap();
        assert_eq!(space.0.name, "plan");
        assert_eq!(space.0.token, "/计划 ");
        assert_eq!(space.0.hint.as_deref(), Some("[off|message]"));
        assert!(space.0.attachments);
        assert_eq!(space.1, "/plan ");

        let outcome = match_enter(
            "/目标 ship it",
            SubmitEnvelope::default(),
            &registry(),
            &session(),
            &resolve,
        )
        .unwrap();
        match outcome {
            Some(EnterDecision::Claim { claim, line_prefix }) => {
                assert_eq!(claim.name, "goal");
                assert_eq!(claim.token, "/目标 ");
                assert!(claim.attachments);
                assert_eq!(line_prefix, "/goal ");
            }
            other => panic!("expected localized goal claim, got {other:?}"),
        }

        let compact = match_enter(
            "/压缩",
            SubmitEnvelope::default(),
            &registry(),
            &session(),
            &resolve,
        )
        .unwrap();
        assert_eq!(
            compact,
            Some(EnterDecision::DetachedExecute {
                line: "/compact".into(),
                token: "/压缩".into(),
            })
        );
    }

    #[test]
    fn exact_scoped_shadowing_blocks_builtin_alias_resolution() {
        let shadow = HostDescriptor {
            definition_id: None,
            name: "目标".into(),
            description: Some("scoped".into()),
            input: None,
        };
        let canonical = shipped_host_catalog()
            .into_iter()
            .find(|row| row.name == "goal")
            .unwrap();
        let resolve = resolve_of(vec![shadow, canonical]);
        assert!(match_space("/目标", &registry(), &resolve).is_none());
        assert_eq!(
            match_enter(
                "/目标",
                SubmitEnvelope::default(),
                &registry(),
                &session(),
                &resolve
            )
            .unwrap(),
            Some(EnterDecision::DetachedExecute {
                line: "/目标".into(),
                token: "/目标".into(),
            })
        );
    }

    #[test]
    fn admission_mapping_matches_oracle() {
        assert_eq!(submitted_command_name("  /export now "), "export");
        let error = HostCommandResult {
            is_error: true,
            text: "boom".into(),
        };
        assert_eq!(
            admit_outcome("/missing", None, 0).0,
            AdmitOutcome::Error("unknown or malformed command: /missing".into())
        );
        assert_eq!(
            admit_outcome("/compact", Some(&error), 0).0,
            AdmitOutcome::Success
        );
        assert_eq!(
            admit_outcome("/compact", Some(&error), 2).0,
            AdmitOutcome::Error("boom".into())
        );
        let success = HostCommandResult {
            is_error: false,
            text: String::new(),
        };
        assert_eq!(
            admit_outcome("/export", Some(&success), 1),
            (AdmitOutcome::Success, Some("export".into()))
        );
    }
}
