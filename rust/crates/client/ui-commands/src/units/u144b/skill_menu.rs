//! Human-invocable skill rows inside the slash-command menu surface.
//!
//! The oracle keeps commands and skills in two independently filtered trigger
//! sources. This module owns the serializable skill-catalog shape, the exact
//! name-only candidate projection, source ordering metadata, and the pick
//! payload; catalog fetching, cache invalidation, and reference previews stay
//! with the skill source adapter.

use dsh_client_ui_input_trigger::units::u141b::{
    ClientSessionContext, InputTriggerCandidate, MenuGroup, MenuGroupStatus, PickOutcome,
    TriggerPosition,
};
use dsh_prelude::serde::{Deserialize, Serialize};
use dsh_util_text_search::units::u078a::{SearchKeys, TextSearchIndex};

use super::{
    CommandUiRegistry,
    catalog::CommandLocale,
    surface::{CandidateCollision, CommandCandidate, HostDescriptor, candidates_detailed},
};

/// Oracle input-trigger source name of the command catalog.
pub const COMMAND_SOURCE_NAME: &str = "command";
/// Oracle input-trigger source name of the skill catalog.
pub const SKILL_SOURCE_NAME: &str = "skill";
/// The command source's effective oracle menu order.
pub const COMMAND_SOURCE_ORDER: i32 = 0;
/// The skill source's oracle menu order; it follows the command source.
pub const SKILL_SOURCE_ORDER: i32 = 2;

/// One user-invocable skill published by `skills/list`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
pub struct SkillCatalogEntry {
    /// Absolute SKILL.md path when supplied by a filesystem provider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Kebab-case identifier referenced as `/name`.
    pub name: String,
    /// Short routing description.
    pub description: String,
    /// Optional extra routing guidance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when_to_use: Option<String>,
    /// Whether the same skill is also advertised to the model.
    pub model_invocable: bool,
}

/// Human-invocable skill catalog payload of `skills/list`.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
pub struct SkillCatalog {
    /// Entries in Host/provider order.
    pub skills: Vec<SkillCatalogEntry>,
}

/// One skill row plus the exact plain-text payload its pick inserts.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SkillCandidate {
    /// Serializable input-trigger row. Oracle skill rows carry no label,
    /// icon, hint, section, value, or drill affordance.
    pub row: InputTriggerCandidate,
    /// Literal replacement text (`/name `) inserted by a settling pick.
    pub insertion: String,
}

/// The exact text payload returned by the oracle skill source's `onPick`.
pub fn skill_insertion_text(name: &str) -> String {
    format!("/{name} ")
}

/// The input-trigger outcome of picking a skill: plain text, with completion
/// closed. Skills never claim command mode and never enter host command
/// execution client-side; the Host pre-step boundary expands the literal line.
pub fn skill_pick_outcome(name: &str) -> PickOutcome {
    PickOutcome::Text {
        text: skill_insertion_text(name),
        continue_completion: false,
    }
}

/// Project a settled skill catalog into menu rows. The oracle indexes only
/// skill names through the shared text-search ranker; descriptions affect
/// display but never matching. User-only entries prefix their description
/// with the already-localized user-only marker supplied by the skill plugin.
pub fn skill_candidates(
    catalog: &[SkillCatalogEntry],
    query: &str,
    user_only_label: &str,
) -> Vec<SkillCandidate> {
    let index = TextSearchIndex::new(catalog.to_vec(), |skill| SearchKeys {
        fuzzy: vec![Some(skill.name.clone())],
        substring: Vec::new(),
    });
    index
        .search(query)
        .into_iter()
        .map(|skill| {
            let description = if skill.model_invocable {
                skill.description.clone()
            } else {
                format!("{user_only_label} · {}", skill.description)
            };
            let mut row = InputTriggerCandidate::new(skill.name.clone());
            row.description = Some(description);
            SkillCandidate {
                row,
                insertion: skill_insertion_text(&skill.name),
            }
        })
        .collect()
}

/// The two-source slash menu after both catalogs settle. Field order is menu
/// order: command rows first, then skill rows. Each side is filtered by its
/// own source semantics, never by the other source's matches.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SlashMenuProjection {
    /// Detailed command-source rows in oracle command order/rank.
    pub commands: Vec<CommandCandidate>,
    /// Skill-source rows in oracle skill order/rank.
    pub skills: Vec<SkillCandidate>,
}

/// Compose the complete slash surface from the effective command catalog,
/// client command registry, and settled skill catalog. `query` is the text
/// after `/`; command position filtering applies only to command rows because
/// the oracle skill source has no leading-input concept.
pub fn slash_menu_projection(
    catalog: &[HostDescriptor],
    registry: &CommandUiRegistry,
    session: &ClientSessionContext,
    skills: &[SkillCatalogEntry],
    query: &str,
    position: TriggerPosition,
    locale: CommandLocale,
    user_only_label: &str,
) -> Result<SlashMenuProjection, CandidateCollision> {
    Ok(SlashMenuProjection {
        commands: candidates_detailed(catalog, registry, session, query, position, locale)?,
        skills: skill_candidates(skills, query, user_only_label),
    })
}

/// Project the settled surface as oracle input-trigger groups. Both groups
/// use their source-default title behavior: sectioned empty-query command
/// rows suppress the command heading visually, while unsectioned typed rows
/// and the skill group render localized `slash.menu` source titles. Empty
/// ready groups remain in the roster; the trigger view drops them exactly as
/// the browser reducer does.
pub fn slash_menu_groups(projection: &SlashMenuProjection) -> Vec<MenuGroup> {
    vec![
        MenuGroup {
            source: COMMAND_SOURCE_NAME.to_string(),
            show_group_title: true,
            status: MenuGroupStatus::Ready,
            items: projection
                .commands
                .iter()
                .map(|detail| detail.row.clone())
                .collect(),
        },
        MenuGroup {
            source: SKILL_SOURCE_NAME.to_string(),
            show_group_title: true,
            status: MenuGroupStatus::Ready,
            items: projection
                .skills
                .iter()
                .map(|detail| detail.row.clone())
                .collect(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u144b::surface::{HostInput, shipped_host_catalog};

    fn skill(name: &str, description: &str, model_invocable: bool) -> SkillCatalogEntry {
        SkillCatalogEntry {
            path: None,
            name: name.into(),
            description: description.into(),
            when_to_use: None,
            model_invocable,
        }
    }

    fn session() -> ClientSessionContext {
        ClientSessionContext {
            session_id: "session".into(),
        }
    }

    #[test]
    fn wire_catalog_uses_exact_skill_list_shape() {
        let catalog: SkillCatalog = dsh_prelude::serde_json::from_str(
            r#"{"skills":[{"path":"/skills/dsh-doc/SKILL.md","name":"dsh-doc","description":"DSH facts","whenToUse":"Use for DSH questions","modelInvocable":true},{"name":"office","description":"Office files","modelInvocable":false}]}"#,
        )
        .unwrap();
        assert_eq!(catalog.skills.len(), 2);
        assert_eq!(
            catalog.skills[0].path.as_deref(),
            Some("/skills/dsh-doc/SKILL.md")
        );
        assert_eq!(
            catalog.skills[0].when_to_use.as_deref(),
            Some("Use for DSH questions")
        );
        assert!(catalog.skills[0].model_invocable);
        assert!(!catalog.skills[1].model_invocable);
    }

    #[test]
    fn skill_rows_are_name_only_ranked_plain_text_invocations_without_icons() {
        let catalog = vec![
            skill("commit-helper", "commit flow", true),
            skill("code-review", "review flow", true),
            skill("deploy", "deploy flow", false),
        ];
        let rows = skill_candidates(&catalog, "co", "user-only");
        assert_eq!(
            rows.iter()
                .map(|row| row.row.name.as_str())
                .collect::<Vec<_>>(),
            ["commit-helper", "code-review"]
        );
        assert_eq!(
            skill_candidates(&catalog, "de", "user-only")
                .iter()
                .map(|row| row.row.name.as_str())
                .collect::<Vec<_>>(),
            ["deploy", "code-review"]
        );
        assert_eq!(
            skill_candidates(&catalog, "REV", "user-only")
                .iter()
                .map(|row| row.row.name.as_str())
                .collect::<Vec<_>>(),
            ["code-review"]
        );
        assert!(skill_candidates(&catalog, "flow", "user-only").is_empty());

        let deploy = skill_candidates(&catalog, "deploy", "user-only")
            .into_iter()
            .next()
            .unwrap();
        assert_eq!(deploy.row.label, None);
        assert_eq!(
            deploy.row.description.as_deref(),
            Some("user-only · deploy flow")
        );
        assert_eq!(deploy.row.icon, None);
        assert_eq!(deploy.row.hint, None);
        assert_eq!(deploy.row.section, None);
        assert_eq!(deploy.row.value, None);
        assert!(!deploy.row.drill);
        assert_eq!(deploy.insertion, "/deploy ");
        assert_eq!(
            skill_pick_outcome("deploy"),
            PickOutcome::Text {
                text: "/deploy ".into(),
                continue_completion: false,
            }
        );
    }

    #[test]
    fn empty_projection_orders_command_sections_before_skill_source_rows() {
        let commands = shipped_host_catalog();
        let registry = CommandUiRegistry::default();
        let skills = vec![
            skill("dsh-doc", "DSH facts", true),
            skill("office", "Office files", true),
        ];
        let projection = slash_menu_projection(
            &commands,
            &registry,
            &session(),
            &skills,
            "",
            TriggerPosition::Leading,
            CommandLocale::En,
            "user-only",
        )
        .unwrap();
        assert_eq!(
            projection
                .commands
                .iter()
                .map(|row| row.row.name.as_str())
                .collect::<Vec<_>>(),
            [
                "goal",
                "plan",
                "feedback",
                "compact",
                "permission",
                "export"
            ]
        );
        assert_eq!(
            projection
                .skills
                .iter()
                .map(|row| row.row.name.as_str())
                .collect::<Vec<_>>(),
            ["dsh-doc", "office"]
        );
        let groups = slash_menu_groups(&projection);
        assert_eq!(
            groups
                .iter()
                .map(|group| group.source.as_str())
                .collect::<Vec<_>>(),
            [COMMAND_SOURCE_NAME, SKILL_SOURCE_NAME]
        );
        assert!(groups.iter().all(|group| group.show_group_title));
        assert_eq!(groups[1].items.len(), 2);
        assert!(
            groups[1]
                .items
                .iter()
                .all(|row| row.section.is_none() && row.icon.is_none() && row.hint.is_none())
        );
    }

    #[test]
    fn typed_projection_filters_sources_independently_and_keeps_positions() {
        let commands = shipped_host_catalog();
        let registry = CommandUiRegistry::default();
        let skills = vec![skill("dsh-doc", "DSH facts", true)];
        let projection = slash_menu_projection(
            &commands,
            &registry,
            &session(),
            &skills,
            "doc",
            TriggerPosition::Inline,
            CommandLocale::En,
            "user-only",
        )
        .unwrap();
        assert!(projection.commands.is_empty());
        assert_eq!(projection.skills.len(), 1);
        let groups = slash_menu_groups(&projection);
        assert!(groups[0].items.is_empty());
        assert_eq!(groups[1].items[0].name, "dsh-doc");
    }

    #[test]
    fn skill_rows_stay_available_inline_where_input_commands_disappear() {
        let commands = vec![HostDescriptor {
            name: "goal".into(),
            description: Some("goal".into()),
            input: Some(HostInput {
                hint: Some("hint".into()),
                attachments: false,
            }),
            ..HostDescriptor::default()
        }];
        let registry = CommandUiRegistry::default();
        let skills = vec![skill("dsh-doc", "DSH facts", true)];
        let projection = slash_menu_projection(
            &commands,
            &registry,
            &session(),
            &skills,
            "",
            TriggerPosition::Inline,
            CommandLocale::En,
            "user-only",
        )
        .unwrap();
        assert!(projection.commands.is_empty());
        assert_eq!(projection.skills.len(), 1);
    }

    #[test]
    fn source_order_constants_match_the_oracle_roster() {
        assert!(COMMAND_SOURCE_ORDER < SKILL_SOURCE_ORDER);
        assert_eq!(COMMAND_SOURCE_ORDER, 0);
        assert_eq!(SKILL_SOURCE_ORDER, 2);
    }
}
