//! System prompt registry, variable interpolation, section admission, and projection.
//!
//! Ported from `packages/core/system-prompt/src/{index,admission,projection}.ts`.

use std::collections::{BTreeMap, HashMap, HashSet};

use dsh_prelude::serde::{Deserialize, Serialize, Serializer};

pub mod registry;
pub mod render;

pub use registry::{
    AssembleContext, ContributionText, PromptContext, PromptSection, RegistrationDisposer,
    SectionRegistration, SystemPrompt, VariableProvider,
};
pub use render::{
    AssembledContext, AssembledSection, ContextSnapshotSection, PERSONA_PREFIX_SECTION,
    PERSONA_SUFFIX_SECTION, PromptAssembly, TOOL_ORDER_REST, context_order,
    interpolate_prompt_text, join_context_sections, render_context_sections,
    render_context_snapshot, render_prompt, section_order,
};

/// Projection key and version matching `sectionAdmissionsDefinition`.
pub const SECTION_ADMISSIONS_PROJECTION_KEY: &str = "systemSections";
pub const SECTION_ADMISSIONS_STATE_VERSION: u32 = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SystemPromptError {
    EmptySectionName,
    DuplicateSection(String),
    MultipleCompleteSections(Vec<String>),
    DuplicateContext(String),
    BlankRetirement(String),
    InvalidVariableName(String),
    DuplicateVariableInScope { name: String, scoped: bool },
    DuplicateContextInScope { name: String, scoped: bool },
    EffectRegistration(String),
    ProviderFailed(String),
}

impl std::fmt::Display for SystemPromptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptySectionName => write!(f, "assembled prompt section name must be nonempty"),
            Self::DuplicateSection(name) => {
                write!(f, "duplicate assembled prompt section \"{name}\"")
            }
            Self::MultipleCompleteSections(names) => {
                write!(
                    f,
                    "more than one complete system prompt section is active: {names:?}"
                )
            }
            Self::DuplicateContext(name) => {
                write!(f, "duplicate dynamic prompt context \"{name}\"")
            }
            Self::BlankRetirement(name) => {
                write!(
                    f,
                    "retirement for prompt section \"{name}\" requires nonempty literal text"
                )
            }
            Self::InvalidVariableName(name) => {
                write!(
                    f,
                    "invalid prompt variable name \"{name}\" (must match /^[a-z][a-z0-9_]*$/)"
                )
            }
            Self::DuplicateVariableInScope { name, scoped } => {
                if *scoped {
                    write!(
                        f,
                        "prompt variable \"{name}\" is already registered in this scope"
                    )
                } else {
                    write!(
                        f,
                        "prompt variable \"{name}\" is already registered (for a per-agent value, register through that agent's scope instead)"
                    )
                }
            }
            Self::DuplicateContextInScope { name, scoped } => {
                if *scoped {
                    write!(
                        f,
                        "prompt context \"{name}\" is already registered in this scope"
                    )
                } else {
                    write!(
                        f,
                        "prompt context \"{name}\" is already registered (for a per-agent override, register through that agent's scope instead)"
                    )
                }
            }
            Self::EffectRegistration(message) => write!(f, "{message}"),
            Self::ProviderFailed(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for SystemPromptError {}

/// Place of a section in the system prompt. The app uses whole numbers; a
/// plugin may pick any number, such as `10193.5`, to sit between two of them.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(crate = "dsh_prelude::serde", transparent)]
pub struct SectionOrder(f64);

impl From<i64> for SectionOrder {
    fn from(order: i64) -> Self {
        Self(order as f64)
    }
}

impl Ord for SectionOrder {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // Adding zero turns -0 into 0, which are the same place.
        (self.0 + 0.0).total_cmp(&(other.0 + 0.0))
    }
}

impl PartialOrd for SectionOrder {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for SectionOrder {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for SectionOrder {}

impl PartialEq<i64> for SectionOrder {
    fn eq(&self, other: &i64) -> bool {
        *self == Self::from(*other)
    }
}

impl Serialize for SectionOrder {
    /// Writes a whole number without a fraction, as the original does in the Session log.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0.fract() == 0.0 && self.0.abs() < 9_007_199_254_740_992.0 {
            serializer.serialize_i64(self.0 as i64)
        } else {
            serializer.serialize_f64(self.0)
        }
    }
}

/// Effective instructions contributed by one source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "dsh_prelude::serde")]
pub struct CommittedSection {
    pub name: String,
    pub order: SectionOrder,
    pub text: String,
}

/// Committed system instructions recovered from the Session log.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
pub struct SectionAdmissions {
    pub sections: Vec<CommittedSection>,
    pub complete: bool,
    pub needs_rebuild: bool,
}

/// Per-section state attached to a durable `system/message` source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "dsh_prelude::serde", tag = "state", rename_all = "kebab-case")]
pub enum SystemPromptSectionState {
    Active {
        name: String,
        order: SectionOrder,
        #[serde(rename = "contentIndex")]
        content_index: usize,
        #[serde(
            default,
            rename = "noticeIndex",
            skip_serializing_if = "Option::is_none"
        )]
        notice_index: Option<Vec<usize>>,
    },
    Retired {
        name: String,
        #[serde(rename = "noticeIndex")]
        notice_index: Vec<usize>,
    },
}

/// Structured system message produced by admission/rebuild.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
pub struct SystemMessageDraft {
    pub content: Vec<String>,
    pub sections: Vec<SystemPromptSectionState>,
    pub complete: bool,
    pub reset: bool,
}

/// Captured instruction text, distinct from a source's retirement notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderedSection {
    Active {
        name: String,
        order: SectionOrder,
        text: String,
        replacement: Option<String>,
        complete: bool,
    },
    Retired {
        name: String,
        order: SectionOrder,
        notice: String,
        complete: bool,
    },
}

impl RenderedSection {
    pub fn name(&self) -> &str {
        match self {
            Self::Active { name, .. } | Self::Retired { name, .. } => name,
        }
    }

    pub fn order(&self) -> SectionOrder {
        match self {
            Self::Active { order, .. } | Self::Retired { order, .. } => *order,
        }
    }

    pub fn is_complete(&self) -> bool {
        match self {
            Self::Active { complete, .. } | Self::Retired { complete, .. } => *complete,
        }
    }
}

/// Operation that brings committed state to the captured contributions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SystemAdmission {
    Append(Vec<SystemMessageDraft>),
    Rebuild(SystemMessageDraft),
}

fn supersession_notice(complete: bool, has_instructions: bool) -> &'static str {
    if !has_instructions {
        "From this point onward, none of the earlier system-prompt sections apply."
    } else if complete {
        "From this point onward, the following complete system prompt replaces all earlier system-prompt sections."
    } else {
        "From this point onward, the following system-prompt sections replace all earlier system-prompt sections."
    }
}

/// Reject contributions that cannot be attributed to one named source.
pub fn assert_distinct_sections(sections: &[RenderedSection]) -> Result<(), SystemPromptError> {
    let mut seen = HashSet::new();
    let mut complete_names = Vec::new();
    for section in sections {
        let name = section.name();
        if name.is_empty() {
            return Err(SystemPromptError::EmptySectionName);
        }
        if !seen.insert(name) {
            return Err(SystemPromptError::DuplicateSection(name.to_owned()));
        }
        if section.is_complete() {
            complete_names.push(name.to_owned());
        }
    }
    if complete_names.len() > 1 {
        return Err(SystemPromptError::MultipleCompleteSections(complete_names));
    }
    Ok(())
}

/// Interpolate `{{variable}}` placeholders using the supplied variable map.
pub fn interpolate_variables(template: &str, vars: &HashMap<String, String>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        if let Some(end) = after.find("}}") {
            let key = after[..end].trim();
            if let Some(val) = vars.get(key) {
                out.push_str(val);
            } else {
                out.push_str("{{");
                out.push_str(&after[..end]);
                out.push_str("}}");
            }
            rest = &after[end + 2..];
        } else {
            out.push_str("{{");
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// Sort assembled sections in ascending `order`, breaking ties by code-unit name order.
pub fn sort_sections_keyed(sections: &mut [render::AssembledSection]) {
    sections.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.name.cmp(&b.name)));
}

/// Sort sections in ascending `order`, breaking ties by code-unit (lexicographic) `name` order.
pub fn sort_sections(sections: &mut [RenderedSection]) {
    sections.sort_by(|a, b| {
        a.order()
            .cmp(&b.order())
            .then_with(|| a.name().cmp(b.name()))
    });
}

#[derive(Default)]
struct DraftParts {
    content: Vec<String>,
    sections: Vec<SystemPromptSectionState>,
}

impl DraftParts {
    /// Each contribution occupies one trimmed text block.
    fn text(&mut self, text: &str) -> usize {
        self.content.push(text.trim().to_owned());
        self.content.len() - 1
    }

    /// Add `section`, after `notice` when it is an active section and the notice is not blank.
    fn section(&mut self, section: &RenderedSection, notice: Option<&str>) {
        let state = match section {
            RenderedSection::Active {
                name, order, text, ..
            } => {
                let notice_index = notice
                    .filter(|notice| !notice.trim().is_empty())
                    .map(|notice| vec![self.text(notice)]);
                SystemPromptSectionState::Active {
                    name: name.clone(),
                    order: *order,
                    content_index: self.text(text),
                    notice_index,
                }
            }
            RenderedSection::Retired { name, notice, .. } => SystemPromptSectionState::Retired {
                name: name.clone(),
                notice_index: vec![self.text(notice)],
            },
        };
        self.sections.push(state);
    }

    fn draft(self, complete: bool, reset: bool) -> SystemMessageDraft {
        SystemMessageDraft {
            content: self.content,
            sections: self.sections,
            complete,
            reset,
        }
    }
}

fn has_text(section: &RenderedSection) -> bool {
    matches!(section, RenderedSection::Active { text, .. } if !text.trim().is_empty())
}

/// A whole-prompt replacement; the full presentation decides its supersession notice.
fn replace_system_prompt(
    state: &SectionAdmissions,
    presentation: &[RenderedSection],
    contributions: &[&RenderedSection],
    complete: bool,
) -> SystemMessageDraft {
    let mut parts = DraftParts::default();
    if !state.sections.is_empty() {
        parts.text(supersession_notice(
            complete,
            presentation.iter().any(has_text),
        ));
    }
    for section in contributions {
        let retired = matches!(section, RenderedSection::Retired { .. });
        if retired || complete || has_text(section) {
            parts.section(section, None);
        }
    }
    parts.draft(complete, true)
}

/// Compare captured source values with committed state to produce append deltas or a rebuild.
pub fn assemble_system_admission(
    state: &SectionAdmissions,
    sections: &[RenderedSection],
) -> Result<SystemAdmission, SystemPromptError> {
    assert_distinct_sections(sections)?;
    let previous: HashMap<&str, &CommittedSection> = state
        .sections
        .iter()
        .map(|s| (s.name.as_str(), s))
        .collect();
    let eligible: Vec<&RenderedSection> = sections
        .iter()
        .filter(|s| {
            !matches!(s, RenderedSection::Retired { .. }) || previous.contains_key(s.name())
        })
        .collect();

    let complete = sections.iter().any(RenderedSection::is_complete);
    if state.needs_rebuild {
        // Prior notices disappear with the old system nodes.
        let mut parts = DraftParts::default();
        for section in eligible {
            if matches!(section, RenderedSection::Active { .. })
                && (complete || has_text(section) || previous.contains_key(section.name()))
            {
                parts.section(section, None);
            }
        }
        return Ok(SystemAdmission::Rebuild(parts.draft(complete, true)));
    }
    if complete != state.complete {
        return Ok(SystemAdmission::Append(vec![replace_system_prompt(
            state, sections, &eligible, complete,
        )]));
    }

    let updates: Vec<&RenderedSection> = eligible
        .into_iter()
        .filter(|section| match section {
            RenderedSection::Retired { .. } => true,
            RenderedSection::Active {
                name, order, text, ..
            } => match previous.get(name.as_str()) {
                None => complete || has_text(section),
                Some(committed) => committed.text != text.trim() || committed.order != *order,
            },
        })
        .collect();
    if updates.is_empty() {
        return Ok(SystemAdmission::Append(Vec::new()));
    }
    if complete {
        return Ok(SystemAdmission::Append(vec![replace_system_prompt(
            state, sections, &updates, true,
        )]));
    }

    let mut parts = DraftParts::default();
    for section in updates {
        let notice = match section {
            RenderedSection::Active {
                name,
                text,
                replacement,
                ..
            } if previous
                .get(name.as_str())
                .is_some_and(|committed| committed.text != text.trim()) =>
            {
                Some(replacement.clone().unwrap_or_else(|| {
                    if has_text(section) {
                        format!("The following replaces the earlier instructions from {name}.")
                    } else {
                        format!("The earlier instructions from {name} no longer apply.")
                    }
                }))
            }
            // New sections and order-only updates need no replacement notice.
            _ => None,
        };
        parts.section(section, notice.as_deref());
    }
    Ok(SystemAdmission::Append(vec![parts.draft(false, false)]))
}

/// Fold a `compaction/summary` or `system/message` event into `SectionAdmissions`.
pub fn fold_section_admissions(
    state: &SectionAdmissions,
    event_type: &str,
    draft: Option<&SystemMessageDraft>,
) -> SectionAdmissions {
    if event_type == "compaction/summary" {
        if state.needs_rebuild {
            return state.clone();
        }
        return SectionAdmissions {
            sections: state.sections.clone(),
            complete: state.complete,
            needs_rebuild: true,
        };
    }
    if event_type != "system/message" {
        return state.clone();
    }
    let Some(msg) = draft else {
        return SectionAdmissions {
            sections: Vec::new(),
            complete: false,
            needs_rebuild: true,
        };
    };
    if !msg.reset && msg.sections.is_empty() {
        return state.clone();
    }
    let mut map: BTreeMap<String, CommittedSection> = if msg.reset {
        BTreeMap::new()
    } else {
        state
            .sections
            .iter()
            .map(|s| (s.name.clone(), s.clone()))
            .collect()
    };
    for sec in &msg.sections {
        match sec {
            SystemPromptSectionState::Retired { name, .. } => {
                map.remove(name);
            }
            SystemPromptSectionState::Active {
                name,
                order,
                content_index,
                ..
            } => {
                if let Some(text) = msg.content.get(*content_index) {
                    map.insert(
                        name.clone(),
                        CommittedSection {
                            name: name.clone(),
                            order: *order,
                            text: text.clone(),
                        },
                    );
                }
            }
        }
    }
    SectionAdmissions {
        sections: map.into_values().collect(),
        complete: msg.complete,
        needs_rebuild: if msg.reset {
            false
        } else {
            state.needs_rebuild
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// dsh-deep-ptc-mode puts a section at `10193.5`.
    #[test]
    fn a_section_can_sit_between_two_whole_numbers() {
        use dsh_prelude::serde_json::{from_value, json, to_value};

        let section = |name: &str, order| json!({"name": name, "order": order, "text": name});
        let raw = [section("after", json!(10194)), section("between", json!(10193.5)), section("before", json!(10193))];
        let mut sections: Vec<AssembledSection> = raw.iter().map(|value| from_value(value.clone()).unwrap()).collect();
        sort_sections_keyed(&mut sections);
        let names: Vec<_> = sections.iter().map(|section| section.name.as_str()).collect();
        assert_eq!(names, ["before", "between", "after"]);
        let orders: Vec<_> = sections.iter().map(|section| to_value(section.order).unwrap().to_string()).collect();
        assert_eq!(orders, ["10193", "10193.5", "10194"]);
        assert_eq!(from_value::<SectionOrder>(json!(-0.0)).unwrap(), 0);
    }

    #[test]
    fn admission_append_noop_and_compaction_rebuild() {
        let s0 = SectionAdmissions::default();
        let sections = vec![RenderedSection::Active {
            name: "base".into(),
            order: 10.into(),
            text: "  Hello {{user}}  ".into(),
            replacement: None,
            complete: false,
        }];
        let mut vars = HashMap::new();
        vars.insert("user".into(), "Nehal".into());
        let interpolated = vec![RenderedSection::Active {
            name: "base".into(),
            order: 10.into(),
            text: interpolate_variables("  Hello {{user}}  ", &vars),
            replacement: None,
            complete: false,
        }];

        let adm = assemble_system_admission(&s0, &interpolated).unwrap();
        let SystemAdmission::Append(msgs) = adm else {
            panic!("expected append");
        };
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].content, vec!["Hello Nehal"]);

        let s1 = fold_section_admissions(&s0, "system/message", Some(&msgs[0]));
        assert_eq!(s1.sections.len(), 1);
        assert!(!s1.needs_rebuild);

        // Identical assembly emits nothing.
        let adm2 = assemble_system_admission(&s1, &interpolated).unwrap();
        assert_eq!(adm2, SystemAdmission::Append(Vec::new()));

        // Compaction marks needs_rebuild, next admission returns Rebuild.
        let s2 = fold_section_admissions(&s1, "compaction/summary", None);
        assert!(s2.needs_rebuild);
        let adm3 = assemble_system_admission(&s2, &sections).unwrap();
        let SystemAdmission::Rebuild(rebuilt) = adm3 else {
            panic!("expected rebuild");
        };
        assert!(rebuilt.reset);
        let s3 = fold_section_admissions(&s2, "system/message", Some(&rebuilt));
        assert!(!s3.needs_rebuild);
    }

    fn active(name: &str, text: &str, replacement: Option<&str>) -> RenderedSection {
        RenderedSection::Active {
            name: name.into(),
            order: 10.into(),
            text: text.into(),
            replacement: replacement.map(str::to_owned),
            complete: false,
        }
    }

    /// The one appended draft and the state after it.
    fn append(
        state: &SectionAdmissions,
        sections: &[RenderedSection],
    ) -> (SystemMessageDraft, SectionAdmissions) {
        let SystemAdmission::Append(mut drafts) =
            assemble_system_admission(state, sections).unwrap()
        else {
            panic!("expected append");
        };
        assert_eq!(drafts.len(), 1);
        let draft = drafts.remove(0);
        let next = fold_section_admissions(state, "system/message", Some(&draft));
        (draft, next)
    }

    #[test]
    fn a_changed_section_says_what_it_replaces() {
        let (first, state) = append(
            &SectionAdmissions::default(),
            &[
                active("tools:sdk", "one", None),
                active("plan:status", "on", Some("")),
            ],
        );
        assert_eq!(first.content, ["one", "on"]);
        let (second, state) = append(
            &state,
            &[
                active("tools:sdk", "two", None),
                active("plan:status", "off", Some("")),
            ],
        );
        assert_eq!(
            second.content,
            [
                "The following replaces the earlier instructions from tools:sdk.",
                "two",
                "off"
            ]
        );
        let (third, _) = append(
            &state,
            &[
                active("tools:sdk", "two", None),
                active("plan:status", "off", Some("")),
                active("mcp:docs", "new", Some("unused for a new section")),
            ],
        );
        assert_eq!(third.content, ["new"]);
    }

    #[test]
    fn a_cleared_section_is_recorded_once() {
        let (_, state) = append(
            &SectionAdmissions::default(),
            &[active("tools:sdk", "one", None)],
        );
        let cleared = [active("tools:sdk", "  ", None)];
        let (draft, state) = append(&state, &cleared);
        assert_eq!(
            draft.content,
            [
                "The earlier instructions from tools:sdk no longer apply.",
                ""
            ]
        );
        assert_eq!(state.sections[0].text, "");
        assert_eq!(
            assemble_system_admission(&state, &cleared).unwrap(),
            SystemAdmission::Append(Vec::new())
        );
    }

    #[test]
    fn a_first_complete_prompt_supersedes_nothing() {
        let whole = |text: &str| RenderedSection::Active {
            name: "persona".into(),
            order: 0.into(),
            text: text.into(),
            replacement: None,
            complete: true,
        };
        let (first, state) = append(&SectionAdmissions::default(), &[whole("one")]);
        assert_eq!(first.content, ["one"]);
        let (second, _) = append(&state, &[whole("two")]);
        assert_eq!(second.content.len(), 2);
        assert!(second.content[0].contains("complete system prompt replaces"));
    }
}
