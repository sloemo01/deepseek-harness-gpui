//! Slash-command candidate synthesis and menu/Space/Enter decision tables.
//!
//! This is the platform-neutral half of `service.ts`: the shell supplies a
//! ready catalog and performs invocation/execution effects, while this module
//! preserves the oracle's exact routing, attachment refusal, alias, collision,
//! ordering, and token-consumption decisions.

use std::collections::HashSet;

use dsh_client_ui_input_trigger::units::u141b::{
    CandidateRequest, ClientSessionContext, CommandClaim, InputTriggerCandidate,
    InputTriggerCandidateIcon, InputTriggerPick, SubmitEnvelope, TriggerPosition,
};
use dsh_util_text_search::units::u078a::{SearchKeys, TextSearchIndex};

use super::{CommandUiRegistry, CommandUiSpec, TokenSegment, section_rows};

/// Metadata for a command's optional unstructured input.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommandInputDescriptorView {
    pub hint: String,
    pub attachments: bool,
}

/// Handler-free immutable command view returned by the Host catalog.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommandDescriptorView {
    pub definition_id: Option<String>,
    pub name: String,
    pub description: String,
    pub input: Option<CommandInputDescriptorView>,
}

impl super::Descriptor for CommandDescriptorView {
    fn name(&self) -> &str {
        &self.name
    }

    fn definition_id(&self) -> Option<&str> {
        self.definition_id.as_deref()
    }
}

/// First-party command capabilities recognized independent of scoped names.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum BuiltinCommandName {
    Goal,
    Plan,
    Feedback,
    Compact,
    Permission,
    Export,
}

impl BuiltinCommandName {
    pub fn definition_id(self) -> &'static str {
        match self {
            Self::Goal => "@deepseek-ai/dsh-command-goal",
            Self::Plan => "@deepseek-ai/dsh-plan-mode",
            Self::Feedback => "@deepseek-ai/dsh-command-feedback",
            Self::Compact => "@deepseek-ai/dsh-command-compact",
            Self::Permission => "@deepseek-ai/dsh-permission-presets",
            Self::Export => "@deepseek-ai/dsh-session-log-export",
        }
    }

    /// English and Simplified Chinese spellings recognized by command input,
    /// exactly the oracle's locale-independent alias set.
    pub fn aliases(self) -> [&'static str; 2] {
        match self {
            Self::Goal => ["goal", "目标"],
            Self::Plan => ["plan", "计划"],
            Self::Feedback => ["feedback", "反馈"],
            Self::Compact => ["compact", "压缩"],
            Self::Permission => ["permission", "权限"],
            Self::Export => ["export", "导出"],
        }
    }

    fn from_definition_id(definition_id: &str) -> Option<Self> {
        [
            Self::Goal,
            Self::Plan,
            Self::Feedback,
            Self::Compact,
            Self::Permission,
            Self::Export,
        ]
        .into_iter()
        .find(|name| name.definition_id() == definition_id)
    }
}

/// Identify a first-party definition after scoped shadowing.
pub fn builtin_command_name(descriptor: &CommandDescriptorView) -> Option<BuiltinCommandName> {
    descriptor
        .definition_id
        .as_deref()
        .and_then(BuiltinCommandName::from_definition_id)
}

/// Resolve typed spelling without overriding an exact scoped command name.
pub fn resolve_command<'a>(
    token: &str,
    descriptors: &'a [CommandDescriptorView],
) -> Option<&'a CommandDescriptorView> {
    if let Some(exact) = descriptors
        .iter()
        .find(|descriptor| descriptor.name == token)
    {
        return Some(exact);
    }
    let builtin = [
        BuiltinCommandName::Goal,
        BuiltinCommandName::Plan,
        BuiltinCommandName::Feedback,
        BuiltinCommandName::Compact,
        BuiltinCommandName::Permission,
        BuiltinCommandName::Export,
    ]
    .into_iter()
    .find(|name| name.aliases().contains(&token))?;
    descriptors
        .iter()
        .find(|descriptor| descriptor.definition_id.as_deref() == Some(builtin.definition_id()))
}

/// Localized built-in row face supplied by the shell's command dictionary.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommandRowFace {
    pub label: String,
    pub description: String,
    pub icon: Option<InputTriggerCandidateIcon>,
}

/// A host/contribution name collision discovered while synthesizing visible rows.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommandCandidateError(pub String);

/// Menu candidates: host catalog + available contributions, built-in rows
/// localized by the caller, position filtering, usage-ordered sections for an
/// empty query, and the shared fuzzy index over name/label for a typed query.
/// Descriptions deliberately do not participate in typed-query matching.
pub fn command_candidates(
    descriptors: &[CommandDescriptorView],
    registry: &CommandUiRegistry,
    session: &ClientSessionContext,
    request: &CandidateRequest,
    mut row_face: impl FnMut(&CommandDescriptorView) -> Option<CommandRowFace>,
    add_label: &str,
    commands_label: &str,
) -> Result<Vec<InputTriggerCandidate>, CommandCandidateError> {
    let mut rows = Vec::new();
    let mut seen = HashSet::new();
    for descriptor in descriptors {
        seen.insert(descriptor.name.as_str());
        let mut row = InputTriggerCandidate::new(descriptor.name.clone());
        if let Some(face) = row_face(descriptor) {
            row.label = Some(face.label);
            row.description = Some(face.description);
            row.icon = face.icon;
        } else {
            row.description = Some(descriptor.description.clone());
        }
        if let Some(input) = &descriptor.input {
            row.hint = Some(input.hint.clone());
        }
        rows.push(row);
    }
    for contribution in registry.contributions(session) {
        if !(contribution.available)(session) {
            continue;
        }
        if seen.contains(contribution.name.as_str()) {
            return Err(CommandCandidateError(format!(
                "ui-commands: contribution /{} collides with a host command",
                contribution.name
            )));
        }
        rows.push(InputTriggerCandidate {
            name: contribution.name.clone(),
            label: contribution.label.as_ref().map(|label| label()),
            description: contribution
                .description
                .as_ref()
                .map(|description| description()),
            icon: None,
            hint: None,
            section: None,
            value: None,
            drill: false,
        });
    }
    let visible: Vec<_> = rows
        .into_iter()
        .filter(|row| request.position == TriggerPosition::Leading || row.hint.is_none())
        .collect();
    if request.query.is_empty() {
        return Ok(section_rows(&visible, add_label, commands_label));
    }
    let index = TextSearchIndex::new(visible, |row| SearchKeys {
        fuzzy: vec![Some(row.name.clone()), row.label.clone()],
        substring: Vec::new(),
    });
    Ok(index.search(&request.query).into_iter().cloned().collect())
}

/// Popup/action invocation chosen by the decision table.
#[derive(Clone)]
pub struct CommandInvocation {
    pub name: String,
    pub ui: CommandUiSpec,
    pub segment: TokenSegment,
    /// Actions consume before running; popups consume only after successful selection.
    pub consume_token_before_run: bool,
}

/// Detached Host execution chosen for a bare command with no input grammar.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommandExecutionRoute {
    pub name: String,
    pub line: String,
    pub consume: TokenSegment,
}

/// Typed attachment refusal; the shell localizes `notice.attachmentsUnsupported`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommandAttachmentRefusal {
    pub command: String,
}

/// Closed result of menu/Space/Enter adjudication.
pub enum CommandDecision {
    Miss,
    Claim(CommandClaim),
    Invoke(CommandInvocation),
    Execute(CommandExecutionRoute),
    RefuseAttachments(CommandAttachmentRefusal),
}

fn invocation(name: &str, ui: &CommandUiSpec, segment: TokenSegment) -> CommandDecision {
    CommandDecision::Invoke(CommandInvocation {
        name: name.to_owned(),
        ui: ui.clone(),
        segment,
        consume_token_before_run: matches!(ui, CommandUiSpec::Action(_)),
    })
}

fn leading_claim(descriptor: &CommandDescriptorView, shown: &str) -> CommandClaim {
    CommandClaim {
        name: descriptor.name.clone(),
        token: format!("/{shown} "),
        hint: descriptor.input.as_ref().map(|input| input.hint.clone()),
        attachments: descriptor
            .input
            .as_ref()
            .is_some_and(|input| input.attachments),
    }
}

/// Decision table, menu column: contribution/decorated-host → popup or action;
/// host input → claim; host bare → consume the menu span and detached execute.
pub fn dispatch_menu_pick(
    pick: &InputTriggerPick,
    descriptors: &[CommandDescriptorView],
    registry: &CommandUiRegistry,
    menu_claim_spelling: impl Fn(&CommandDescriptorView) -> String,
) -> CommandDecision {
    let name = pick.candidate.name.as_str();
    if let Some(contribution) = registry.contribution(name)
        && (contribution.available)(&pick.session)
    {
        return invocation(
            name,
            &contribution.ui,
            TokenSegment::Menu(pick.span.clone()),
        );
    }
    let Some(descriptor) = resolve_command(name, descriptors) else {
        return CommandDecision::Miss;
    };
    if let Some(decoration) = registry.decoration(&descriptor.name)
        && (decoration.available)(&pick.session)
    {
        return invocation(
            &descriptor.name,
            &decoration.ui,
            TokenSegment::Menu(pick.span.clone()),
        );
    }
    if descriptor.input.is_some() {
        return CommandDecision::Claim(leading_claim(descriptor, &menu_claim_spelling(descriptor)));
    }
    CommandDecision::Execute(CommandExecutionRoute {
        name: descriptor.name.clone(),
        line: format!("/{}", descriptor.name),
        consume: TokenSegment::Menu(pick.span.clone()),
    })
}

/// Decision table, Space column: only host leading-input commands claim, and
/// a registered contribution name blocks same-named host claiming.
pub fn adjudicate_space(
    session: &ClientSessionContext,
    token: &str,
    descriptors: &[CommandDescriptorView],
    registry: &CommandUiRegistry,
) -> Option<CommandClaim> {
    let _ = session;
    let typed = token.strip_prefix('/')?;
    if registry.contribution(typed).is_some() {
        return None;
    }
    let descriptor = resolve_command(typed, descriptors)?;
    descriptor.input.as_ref()?;
    Some(leading_claim(descriptor, typed))
}

/// Decision table, Enter column over an already ready catalog. The caller owns
/// the strong directory wait; this function performs no silent downgrade.
pub fn adjudicate_enter(
    session: &ClientSessionContext,
    line: &str,
    envelope: SubmitEnvelope,
    descriptors: &[CommandDescriptorView],
    registry: &CommandUiRegistry,
) -> CommandDecision {
    let trimmed = line.trim();
    if !trimmed.starts_with('/') {
        return CommandDecision::Miss;
    }
    let separator = trimmed
        .char_indices()
        .find(|(_, ch)| ch.is_whitespace())
        .map(|(index, _)| index);
    let token = separator.map_or(trimmed, |index| &trimmed[..index]);
    let bare = separator.is_none();
    let typed_name = &token[1..];
    if typed_name.is_empty() {
        return CommandDecision::Miss;
    }
    let refuse = || {
        CommandDecision::RefuseAttachments(CommandAttachmentRefusal {
            command: typed_name.to_owned(),
        })
    };

    if let Some(contribution) = registry.contribution(typed_name)
        && (contribution.available)(session)
    {
        if !bare {
            return CommandDecision::Miss;
        }
        if envelope.attachments > 0 && !matches!(contribution.ui, CommandUiSpec::Action(_)) {
            return refuse();
        }
        return invocation(
            typed_name,
            &contribution.ui,
            TokenSegment::Enter(token.to_owned()),
        );
    }

    let Some(descriptor) = resolve_command(typed_name, descriptors) else {
        return CommandDecision::Miss;
    };
    let canonical = format!("/{}{}", descriptor.name, &trimmed[token.len()..]);
    if bare
        && let Some(decoration) = registry.decoration(&descriptor.name)
        && (decoration.available)(session)
    {
        if envelope.attachments > 0 && !matches!(decoration.ui, CommandUiSpec::Action(_)) {
            return refuse();
        }
        return invocation(
            &descriptor.name,
            &decoration.ui,
            TokenSegment::Enter(token.to_owned()),
        );
    }
    if let Some(input) = &descriptor.input {
        if envelope.attachments > 0 && !input.attachments {
            return refuse();
        }
        return CommandDecision::Claim(leading_claim(descriptor, typed_name));
    }
    if !bare {
        return CommandDecision::Miss;
    }
    if envelope.attachments > 0 {
        return refuse();
    }
    CommandDecision::Execute(CommandExecutionRoute {
        name: descriptor.name.clone(),
        line: canonical,
        consume: TokenSegment::Enter(token.to_owned()),
    })
}

/// Restore-column claim resolution over an already ready catalog. Nothing is
/// invoked or executed, matching `matchClaim` in the oracle.
pub fn adjudicate_restore_claim(
    session: &ClientSessionContext,
    token: &str,
    descriptors: &[CommandDescriptorView],
    registry: &CommandUiRegistry,
) -> Option<CommandClaim> {
    adjudicate_space(session, token, descriptors, registry)
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use dsh_client_ui_input_trigger::units::u141b::{
        PickAction, PickVia, TokenSpan, TriggerPosition,
    };

    use super::*;
    use crate::units::u144b::{CommandContribution, CommandDecoration};

    fn descriptor(name: &str) -> CommandDescriptorView {
        CommandDescriptorView {
            definition_id: None,
            name: name.into(),
            description: format!("{name} description"),
            input: None,
        }
    }

    fn input_descriptor(name: &str, attachments: bool) -> CommandDescriptorView {
        let mut descriptor = descriptor(name);
        descriptor.input = Some(CommandInputDescriptorView {
            hint: "args".into(),
            attachments,
        });
        descriptor
    }

    fn session() -> ClientSessionContext {
        ClientSessionContext {
            session_id: "s".into(),
        }
    }

    fn contribution(name: &str) -> CommandContribution {
        CommandContribution {
            name: name.into(),
            label: None,
            description: None,
            available: Rc::new(|_| true),
            ui: CommandUiSpec::Action(Rc::new(|_| {})),
        }
    }

    fn request(query: &str, position: TriggerPosition) -> CandidateRequest {
        CandidateRequest {
            query: query.into(),
            quoted: false,
            position,
            drilled: false,
        }
    }

    #[test]
    fn candidates_preserve_contribution_registration_order_and_search_only_name_label() {
        let mut registry = CommandUiRegistry::default();
        let mut zed = contribution("zed");
        zed.label = Some(Rc::new(|| "Alpha label".to_string()));
        let mut alpha = contribution("alpha");
        alpha.description = Some(Rc::new(|| "unique-description".to_string()));
        registry.register(zed).unwrap();
        registry.register(alpha).unwrap();
        let rows = command_candidates(
            &[],
            &registry,
            &session(),
            &request("", TriggerPosition::Leading),
            |_| None,
            "Add",
            "Commands",
        )
        .unwrap();
        assert_eq!(
            rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(),
            ["zed", "alpha"]
        );
        let rows = command_candidates(
            &[],
            &registry,
            &session(),
            &request("alpha lab", TriggerPosition::Leading),
            |_| None,
            "Add",
            "Commands",
        )
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "zed");
        assert!(
            command_candidates(
                &[],
                &registry,
                &session(),
                &request("unique-description", TriggerPosition::Leading),
                |_| None,
                "Add",
                "Commands",
            )
            .unwrap()
            .is_empty()
        );
    }

    #[test]
    fn candidates_filter_hinted_rows_inline_and_report_available_collision() {
        let mut registry = CommandUiRegistry::default();
        registry.register(contribution("host")).unwrap();
        let descriptors = vec![input_descriptor("host", false)];
        let error = command_candidates(
            &descriptors,
            &registry,
            &session(),
            &request("", TriggerPosition::Leading),
            |_| None,
            "Add",
            "Commands",
        )
        .unwrap_err();
        assert!(error.0.contains("collides"));

        let registry = CommandUiRegistry::default();
        let rows = command_candidates(
            &[input_descriptor("args", false), descriptor("bare")],
            &registry,
            &session(),
            &request("", TriggerPosition::Inline),
            |_| None,
            "Add",
            "Commands",
        )
        .unwrap();
        assert_eq!(
            rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(),
            ["bare"]
        );
    }

    #[test]
    fn exact_scoped_name_shadows_builtin_alias() {
        let mut shadow = descriptor("计划");
        shadow.description = "scoped shadow".into();
        let mut plan = descriptor("workspace-plan");
        plan.definition_id = Some(BuiltinCommandName::Plan.definition_id().into());
        let descriptors = vec![plan, shadow];
        assert_eq!(
            resolve_command("计划", &descriptors).unwrap().description,
            "scoped shadow"
        );
        assert_eq!(
            resolve_command("plan", &descriptors).unwrap().name,
            "workspace-plan"
        );
    }

    #[test]
    fn menu_routes_contribution_input_claim_and_bare_execute() {
        let mut registry = CommandUiRegistry::default();
        registry.register(contribution("custom")).unwrap();
        let descriptors = vec![input_descriptor("ask", false), descriptor("run")];
        let pick = |name: &str| InputTriggerPick {
            candidate: InputTriggerCandidate::new(name),
            session: session(),
            position: TriggerPosition::Leading,
            via: PickVia::Menu,
            action: PickAction::Pick,
            span: TokenSpan {
                start: 0,
                end: name.len() + 1,
                draft_rev: 0,
            },
        };
        match dispatch_menu_pick(&pick("custom"), &descriptors, &registry, |_| "ask".into()) {
            CommandDecision::Invoke(route) => {
                assert_eq!(route.name, "custom");
                assert!(route.consume_token_before_run);
            }
            _ => panic!("contribution must invoke"),
        }
        match dispatch_menu_pick(&pick("ask"), &descriptors, &registry, |_| {
            "localized".into()
        }) {
            CommandDecision::Claim(claim) => {
                assert_eq!(claim.name, "ask");
                assert_eq!(claim.token, "/localized ");
                assert!(!claim.attachments);
            }
            _ => panic!("input command must claim"),
        }
        match dispatch_menu_pick(&pick("run"), &descriptors, &registry, |_| "run".into()) {
            CommandDecision::Execute(route) => {
                assert_eq!(route.line, "/run");
                assert!(matches!(route.consume, TokenSegment::Menu(_)));
            }
            _ => panic!("bare host command must execute"),
        }
    }

    #[test]
    fn enter_enforces_bareness_attachment_acceptance_and_canonical_execution() {
        let registry = CommandUiRegistry::default();
        let descriptors = vec![
            input_descriptor("ask", false),
            input_descriptor("upload", true),
            descriptor("run"),
        ];
        let no_attachments = SubmitEnvelope { attachments: 0 };
        let one_attachment = SubmitEnvelope { attachments: 1 };
        match adjudicate_enter(
            &session(),
            "/ask value",
            no_attachments,
            &descriptors,
            &registry,
        ) {
            CommandDecision::Claim(claim) => assert_eq!(claim.token, "/ask "),
            _ => panic!("argued input command must claim"),
        }
        assert!(matches!(
            adjudicate_enter(
                &session(),
                "/ask value",
                one_attachment,
                &descriptors,
                &registry
            ),
            CommandDecision::RefuseAttachments(_)
        ));
        match adjudicate_enter(
            &session(),
            "/upload file",
            one_attachment,
            &descriptors,
            &registry,
        ) {
            CommandDecision::Claim(claim) => assert!(claim.attachments),
            _ => panic!("accepting input command must claim"),
        }
        assert!(matches!(
            adjudicate_enter(
                &session(),
                "/run extra",
                no_attachments,
                &descriptors,
                &registry
            ),
            CommandDecision::Miss
        ));
        match adjudicate_enter(&session(), "/run", no_attachments, &descriptors, &registry) {
            CommandDecision::Execute(route) => assert_eq!(route.line, "/run"),
            _ => panic!("bare command must execute"),
        }
    }

    #[test]
    fn bare_enter_prefers_available_decoration_and_actions_consume_before_run() {
        let mut registry = CommandUiRegistry::default();
        registry
            .decorate(CommandDecoration {
                name: "run".into(),
                available: Rc::new(|_| true),
                ui: CommandUiSpec::Action(Rc::new(|_| {})),
            })
            .unwrap();
        let descriptors = vec![descriptor("run")];
        match adjudicate_enter(
            &session(),
            "/run",
            SubmitEnvelope { attachments: 1 },
            &descriptors,
            &registry,
        ) {
            CommandDecision::Invoke(route) => {
                assert_eq!(route.name, "run");
                assert!(route.consume_token_before_run);
            }
            _ => panic!("decoration must replace bare host execution"),
        }
    }

    #[test]
    fn contribution_name_blocks_space_claim_but_restore_uses_same_resolution() {
        let mut registry = CommandUiRegistry::default();
        registry.register(contribution("ask")).unwrap();
        let descriptors = vec![input_descriptor("ask", false)];
        assert!(adjudicate_space(&session(), "/ask", &descriptors, &registry).is_none());
        registry.unregister("ask");
        let claim = adjudicate_restore_claim(&session(), "/ask", &descriptors, &registry).unwrap();
        assert_eq!(claim.token, "/ask ");
    }
}
