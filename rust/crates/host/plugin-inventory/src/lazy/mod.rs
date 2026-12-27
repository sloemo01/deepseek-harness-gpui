//! Proposal-only lazy-service method map.
//!
//! This module owns the machine-readable proposal for a later on-demand loader
//! decision. It is deliberately not consulted by the Loader, the Cordis bridge,
//! or `node_worker.rs`: embedding the JSON here only makes the proposal
//! parseable and testable as crate data.
//!
//! The initial policy is conservative. A method marked [`Disposition::Replayable`]
//! is replayable only when every machine-readable constraint on that rule holds;
//! all other observed activation-time use escapes to residency. Schema or rule
//! semantic changes require a new schema revision and validation pass.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Version of the `service-map.v*.json` document schema.
///
/// Version 1 is the initial proposal schema: strict fields, four method
/// dispositions, explicit replay constraints, and conservative defaults.
pub const LAZY_SERVICE_MAP_SCHEMA_VERSION: u32 = 1;

/// Embedded canonical proposal. The `.json` file is the review artifact; the
/// Rust types and validator are the machine-readable contract around it.
pub const LAZY_SERVICE_MAP_JSON: &str = include_str!("service-map.v1.json");

/// Parse and validate the embedded canonical proposal.
pub fn proposal_map() -> Result<LazyServiceMap, LazyServiceMapError> {
    parse_lazy_service_map(LAZY_SERVICE_MAP_JSON)
}

/// Parse a JSON document and validate both schema shape and the initial-policy
/// invariants of version 1.
pub fn parse_lazy_service_map(json: &str) -> Result<LazyServiceMap, LazyServiceMapError> {
    let map: LazyServiceMap = serde_json::from_str(json)?;
    validate_lazy_service_map(&map).map_err(LazyServiceMapError::Validation)?;
    Ok(map)
}

/// One validation failure at a stable document path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationIssue {
    pub path: String,
    pub message: String,
}

impl fmt::Display for ValidationIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.message)
    }
}

/// JSON parse or validation failure for a lazy-service map.
#[derive(Debug, Error)]
pub enum LazyServiceMapError {
    #[error("invalid lazy service map JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid lazy service map: {0:?}")]
    Validation(Vec<ValidationIssue>),
}

/// Top-level versioned machine-readable proposal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LazyServiceMap {
    pub schema_version: u32,
    pub id: String,
    pub status: MapStatus,
    pub revision: String,
    pub title: String,
    pub description: String,
    pub activation: ActivationStatement,
    pub source_audit: SourceAudit,
    pub semantics: Semantics,
    pub defaults: Defaults,
    pub services: Vec<ServiceRule>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MapStatus {
    Proposal,
}

/// A positive statement that this artifact is review data, not runtime wiring.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActivationStatement {
    pub mode: ActivationMode,
    pub runtime_integration: bool,
    pub do_not_use_for_runtime_decisions: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ActivationMode {
    ProposalOnly,
}

/// Read-only source audit metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SourceAudit {
    pub audited_at: String,
    pub primary_source: String,
    pub snapshot_oracle: String,
    pub note: String,
}

/// Human-reviewable definitions of the machine-readable dispositions. These
/// strings are part of the proposal because later implementers must not infer
/// different meanings from the enum names alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Semantics {
    pub replayable: String,
    pub resident: String,
    pub resident_on_use: String,
    pub unavailable: String,
}

/// Conservative fallback policy and recording invalidation inputs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Defaults {
    pub unknown_service: Disposition,
    pub unknown_method: Disposition,
    pub observed_activation_escape: ActivationEscape,
    pub recording_invalidation: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ActivationEscape {
    PromoteToResident,
}

/// How one service surface is present in the worker today.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Projection {
    /// Cordis context mechanics rather than a named injectable service.
    CoreContext,
    /// A worker projection exists for the service.
    Projected,
    /// Some methods exist while other oracle methods deliberately do not.
    PartiallyProjected,
    /// The service name may be visible in topology, but no worker projection
    /// exists; method calls cannot be answered.
    Unprojected,
}

/// Initial lifecycle classification of one method.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Disposition {
    /// Registration-shaped work can be recorded and replayed, but only when
    /// every constraint in `replay.requires` holds.
    Replayable,
    /// The method installs live behavior, a callback, a service, a listener,
    /// a process, or other state that cannot be reconstructed by the initial
    /// registration replay. Observed activation use keeps the owner resident.
    Resident,
    /// The method installs no replayable registration itself, but needs the
    /// live worker/native service, object identity, or invocation context at
    /// the time it is called. It is unavailable to a sleeping stand-in and is
    /// conservative evidence for promotion during activation recording.
    ResidentOnUse,
    /// No worker projection exists (or the projected method deliberately has
    /// no worker authority), so the call is unavailable in every lifecycle.
    Unavailable,
}

/// One service surface whose methods are classified.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServiceRule {
    pub service: String,
    pub projection: Projection,
    pub methods: Vec<MethodRule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// Method-level rule. Nested object methods use dot notation
/// (`fetch.register`, `handle.read`, `manager.dispose`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MethodRule {
    pub method: String,
    pub disposition: Disposition,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replay: Option<ReplayRule>,
    pub rationale: String,
    pub evidence: Vec<String>,
}

/// Constraints under which a registration capture is a faithful stand-in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReplayRule {
    pub capture: ReplayCapture,
    pub requires: Vec<ReplayRequirement>,
    pub on_constraint_violation: ConstraintViolationOutcome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReplayCapture {
    Registration,
}

/// Version-1 replay constraints for pure tool/command registrations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReplayRequirement {
    /// The registration is on the global layer rather than an agent/preset scope.
    Global,
    /// Visibility does not depend on a runtime condition.
    Unconditional,
    /// `options.when` (or an equivalent availability predicate) is absent.
    NoWhen,
    /// The captured registration has no routing key.
    NoRoutingKey,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConstraintViolationOutcome {
    Resident,
}

/// Validate schema shape plus the semantic invariants of the initial proposal.
///
/// The validator intentionally returns all issues it can prove locally rather
/// than stopping at the first one. It does not inspect `node_worker.rs` or any
/// runtime state.
pub fn validate_lazy_service_map(map: &LazyServiceMap) -> Result<(), Vec<ValidationIssue>> {
    let mut issues = Vec::new();
    validate_header(map, &mut issues);
    validate_defaults(map, &mut issues);
    validate_services(map, &mut issues);
    validate_initial_policy(map, &mut issues);
    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}

fn issue(path: impl Into<String>, message: impl Into<String>) -> ValidationIssue {
    ValidationIssue {
        path: path.into(),
        message: message.into(),
    }
}

fn push(issues: &mut Vec<ValidationIssue>, path: impl Into<String>, message: impl Into<String>) {
    issues.push(issue(path, message));
}

fn validate_header(map: &LazyServiceMap, issues: &mut Vec<ValidationIssue>) {
    if map.schema_version != LAZY_SERVICE_MAP_SCHEMA_VERSION {
        push(
            issues,
            "schemaVersion",
            format!(
                "unsupported schema version {}; this validator supports {}. Bump LAZY_SERVICE_MAP_SCHEMA_VERSION with the schema",
                map.schema_version, LAZY_SERVICE_MAP_SCHEMA_VERSION
            ),
        );
    }
    for (path, value) in [
        ("id", map.id.as_str()),
        ("revision", map.revision.as_str()),
        ("title", map.title.as_str()),
        ("description", map.description.as_str()),
        (
            "sourceAudit.auditedAt",
            map.source_audit.audited_at.as_str(),
        ),
        (
            "sourceAudit.primarySource",
            map.source_audit.primary_source.as_str(),
        ),
        (
            "sourceAudit.snapshotOracle",
            map.source_audit.snapshot_oracle.as_str(),
        ),
        ("sourceAudit.note", map.source_audit.note.as_str()),
        ("semantics.replayable", map.semantics.replayable.as_str()),
        ("semantics.resident", map.semantics.resident.as_str()),
        (
            "semantics.residentOnUse",
            map.semantics.resident_on_use.as_str(),
        ),
        ("semantics.unavailable", map.semantics.unavailable.as_str()),
    ] {
        if value.trim().is_empty() {
            push(issues, path, "must be a non-empty string");
        }
    }
    if map.activation.mode != ActivationMode::ProposalOnly {
        push(issues, "activation.mode", "must remain proposal-only");
    }
    if map.activation.runtime_integration {
        push(
            issues,
            "activation.runtimeIntegration",
            "must be false: this proposal must not be wired into runtime behavior",
        );
    }
    if !map.activation.do_not_use_for_runtime_decisions {
        push(
            issues,
            "activation.doNotUseForRuntimeDecisions",
            "must be true until a later user-approved design activates the map",
        );
    }
}

fn validate_defaults(map: &LazyServiceMap, issues: &mut Vec<ValidationIssue>) {
    if map.defaults.unknown_service != Disposition::Unavailable {
        push(
            issues,
            "defaults.unknownService",
            "must be unavailable: an unnamed projection cannot be assumed to exist",
        );
    }
    if map.defaults.unknown_method != Disposition::Resident {
        push(
            issues,
            "defaults.unknownMethod",
            "must be resident: unknown behavior is conservatively non-replayable",
        );
    }
    if map.defaults.observed_activation_escape != ActivationEscape::PromoteToResident {
        push(
            issues,
            "defaults.observedActivationEscape",
            "must be promote-to-resident in the initial policy",
        );
    }
    let mut seen = BTreeSet::new();
    for (index, input) in map.defaults.recording_invalidation.iter().enumerate() {
        let path = format!("defaults.recordingInvalidation[{index}]");
        if input.trim().is_empty() {
            push(issues, path, "must be a non-empty invalidation input");
        } else if !seen.insert(input.as_str()) {
            push(
                issues,
                path,
                format!("duplicate invalidation input {input:?}"),
            );
        }
    }
    for required in [
        "plugin-version",
        "plugin-config",
        "loader-row",
        "dsh-version",
        "map-schema-version",
    ] {
        if !seen.contains(required) {
            push(
                issues,
                "defaults.recordingInvalidation",
                format!("missing required invalidation input {required:?}"),
            );
        }
    }
}

fn validate_services(map: &LazyServiceMap, issues: &mut Vec<ValidationIssue>) {
    if map.services.is_empty() {
        push(issues, "services", "must contain at least one service rule");
    }
    let mut services = BTreeSet::new();
    for (service_index, service) in map.services.iter().enumerate() {
        let service_path = format!("services[{service_index}]");
        if !valid_name(&service.service) {
            push(
                issues,
                format!("{service_path}.service"),
                format!(
                    "invalid service name {:?}; use a non-empty dotted service identifier",
                    service.service
                ),
            );
        }
        if !services.insert(service.service.as_str()) {
            push(
                issues,
                format!("{service_path}.service"),
                format!("duplicate service rule for {:?}", service.service),
            );
        }
        if service.methods.is_empty() {
            push(
                issues,
                format!("{service_path}.methods"),
                "must contain at least one method rule",
            );
        }
        for (note_index, note) in service.notes.iter().enumerate() {
            if note.trim().is_empty() {
                push(
                    issues,
                    format!("{service_path}.notes[{note_index}]"),
                    "must be a non-empty string",
                );
            }
        }

        let mut methods = BTreeSet::new();
        let mut wildcard_count = 0usize;
        for (method_index, method) in service.methods.iter().enumerate() {
            let method_path = format!("{service_path}.methods[{method_index}]");
            validate_method(service, method, &method_path, issues);
            if method.method == "*" {
                wildcard_count += 1;
            }
            if !methods.insert(method.method.as_str()) {
                push(
                    issues,
                    format!("{method_path}.method"),
                    format!(
                        "duplicate method rule {:?} in service {:?}",
                        method.method, service.service
                    ),
                );
            }
        }
        if wildcard_count > 1 {
            push(
                issues,
                format!("{service_path}.methods"),
                "must not contain more than one '*' catch-all method rule",
            );
        }
        match service.projection {
            Projection::Unprojected => {
                if wildcard_count == 0 {
                    push(
                        issues,
                        format!("{service_path}.methods"),
                        "an unprojected service requires a '*' catch-all because future/unknown methods are unavailable too",
                    );
                }
                for (method_index, method) in service.methods.iter().enumerate() {
                    if method.disposition != Disposition::Unavailable {
                        push(
                            issues,
                            format!(
                                "services[{service_index}].methods[{method_index}].disposition"
                            ),
                            format!(
                                "method {:?} of unprojected service {:?} must be unavailable",
                                method.method, service.service
                            ),
                        );
                    }
                }
            }
            Projection::CoreContext | Projection::Projected | Projection::PartiallyProjected => {
                if wildcard_count != 0 {
                    push(
                        issues,
                        format!("{service_path}.methods"),
                        "a projected service must enumerate unavailable methods explicitly; '*' is reserved for unprojected services",
                    );
                }
            }
        }
    }
}

fn validate_method(
    service: &ServiceRule,
    method: &MethodRule,
    method_path: &str,
    issues: &mut Vec<ValidationIssue>,
) {
    if !valid_method_name(&method.method) {
        push(
            issues,
            format!("{method_path}.method"),
            format!(
                "invalid method name {:?}; use a non-empty dotted method identifier or '*'",
                method.method
            ),
        );
    }
    if method.rationale.trim().is_empty() {
        push(
            issues,
            format!("{method_path}.rationale"),
            "must explain why this disposition was chosen",
        );
    }
    if method.evidence.is_empty() {
        push(
            issues,
            format!("{method_path}.evidence"),
            "must cite at least one stable source anchor",
        );
    }
    for (evidence_index, evidence) in method.evidence.iter().enumerate() {
        if evidence.trim().is_empty() {
            push(
                issues,
                format!("{method_path}.evidence[{evidence_index}]"),
                "must be a non-empty source anchor",
            );
        }
    }

    let pair = format!("{}.{}", service.service, method.method);
    match method.disposition {
        Disposition::Replayable => {
            if pair != "tools.register" && pair != "commands.register" {
                push(
                    issues,
                    format!("{method_path}.disposition"),
                    format!(
                        "schema v1 allows replayable rules only for tools.register and commands.register, not {pair}"
                    ),
                );
            }
            let Some(replay) = &method.replay else {
                push(
                    issues,
                    format!("{method_path}.replay"),
                    "a replayable method requires explicit replay constraints",
                );
                return;
            };
            validate_replay(replay, method_path, issues);
        }
        Disposition::Resident | Disposition::ResidentOnUse | Disposition::Unavailable => {
            if method.replay.is_some() {
                push(
                    issues,
                    format!("{method_path}.replay"),
                    format!(
                        "must be omitted unless disposition is replayable (service {:?})",
                        service.service
                    ),
                );
            }
        }
    }
}

fn validate_replay(replay: &ReplayRule, method_path: &str, issues: &mut Vec<ValidationIssue>) {
    if replay.capture != ReplayCapture::Registration {
        push(
            issues,
            format!("{method_path}.replay.capture"),
            "schema v1 supports only registration captures",
        );
    }
    if replay.on_constraint_violation != ConstraintViolationOutcome::Resident {
        push(
            issues,
            format!("{method_path}.replay.onConstraintViolation"),
            "schema v1 requires constraint violations to make the owner resident",
        );
    }
    let mut seen = BTreeSet::new();
    for (index, requirement) in replay.requires.iter().enumerate() {
        if !seen.insert(*requirement) {
            push(
                issues,
                format!("{method_path}.replay.requires[{index}]"),
                format!("duplicate replay requirement {requirement:?}"),
            );
        }
    }
    for required in [
        ReplayRequirement::Global,
        ReplayRequirement::Unconditional,
        ReplayRequirement::NoWhen,
        ReplayRequirement::NoRoutingKey,
    ] {
        if !seen.contains(&required) {
            push(
                issues,
                format!("{method_path}.replay.requires"),
                format!("missing required pure-registration constraint {required:?}"),
            );
        }
    }
}

/// Semantic invariants requested for the initial method-level proposal. These
/// checks are deliberately separate from name/shape validation so a failure
/// message names the policy rather than looking like a JSON syntax problem.
fn validate_initial_policy(map: &LazyServiceMap, issues: &mut Vec<ValidationIssue>) {
    for (service_name, method_name) in [
        ("ctx", "provide"),
        ("ctx", "inject"),
        ("ctx", "effect"),
        ("ctx", "plugin"),
        ("ctx", "on"),
        ("ctx", "once"),
        ("events", "on"),
        ("events", "once"),
        ("subprocess", "resolveExecutable"),
        ("subprocess", "spawn"),
        ("sessionProjections", "register"),
        ("sessionProjections", "onChanged"),
        ("sessionProjections", "onEventChanged"),
        ("systemPrompt", "onChanged"),
        ("agentPresets", "register"),
        ("authorization", "registerFlow"),
    ] {
        require_method_disposition(
            map,
            service_name,
            method_name,
            Disposition::Resident,
            issues,
        );
    }

    for service_name in [
        "agents",
        "sessions",
        "subagents",
        "credentials",
        "sessionPersistence",
    ] {
        let Some(service) = find_service(map, service_name) else {
            continue;
        };
        for method in &service.methods {
            // `agents` also exposes nested live-object hooks such as
            // `agent.ctx.on`; those follow the hook rule above and are exempt
            // from the otherwise uniform direct-service resident-on-use rule.
            if service_name == "agents" && method.method.contains('.') {
                continue;
            }
            if method.disposition != Disposition::ResidentOnUse {
                push(
                    issues,
                    format!("services.{service_name}.{}", method.method),
                    format!(
                        "initial policy requires {service_name} methods to be resident-on-use, found {:?}",
                        method.disposition
                    ),
                );
            }
        }
    }

    for (service_name, method_name) in [("tools", "register"), ("commands", "register")] {
        require_method_disposition(
            map,
            service_name,
            method_name,
            Disposition::Replayable,
            issues,
        );
    }
}

fn find_service<'a>(map: &'a LazyServiceMap, service_name: &str) -> Option<&'a ServiceRule> {
    map.services
        .iter()
        .find(|service| service.service == service_name)
}

fn require_method_disposition(
    map: &LazyServiceMap,
    service_name: &str,
    method_name: &str,
    expected: Disposition,
    issues: &mut Vec<ValidationIssue>,
) {
    let Some(service) = find_service(map, service_name) else {
        return;
    };
    let Some(method) = service
        .methods
        .iter()
        .find(|method| method.method == method_name)
    else {
        return;
    };
    if method.disposition != expected {
        push(
            issues,
            format!("services.{service_name}.{method_name}"),
            format!(
                "initial policy requires {expected:?}, found {:?}",
                method.disposition
            ),
        );
    }
}

fn valid_name(value: &str) -> bool {
    !value.is_empty()
        && value
            .split('.')
            .all(|part| valid_identifier_part(part, false))
}

fn valid_method_name(value: &str) -> bool {
    value == "*"
        || (!value.is_empty()
            && value
                .split('.')
                .all(|part| valid_identifier_part(part, true)))
}

fn valid_identifier_part(part: &str, allow_hyphen: bool) -> bool {
    let mut chars = part.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first == '_' || first == '$' || first.is_ascii_alphabetic())
        && chars.all(|ch| {
            ch == '_' || ch == '$' || ch.is_ascii_alphanumeric() || (allow_hyphen && ch == '-')
        })
}

#[cfg(test)]
mod tests;
