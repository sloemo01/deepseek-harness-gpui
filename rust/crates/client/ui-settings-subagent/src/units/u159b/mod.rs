//! Subagent settings page (`packages/client/ui-settings-subagent`).
//!
//! Combines delegation limits (`subagent` namespace) and model authorization
//! (`subagent-model-selection-settings` namespace) on one card with a shared
//! save/discard footer, registering into `plugins.item` at order 10.

mod default_field;
pub mod locales;
mod view;

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use dsh_ui_prelude::gpui::{AnyElement, App, Div, Rgba, Window, prelude::*};
use dsh_ui_prelude::{FocusRing, Locale};

pub const LOCALE_NAMESPACE: &str = "settings.subagent";
pub const SUBAGENT_NS: &str = "subagent";
pub const SUBAGENT_MODEL_SELECTION_NS: &str = "subagent-model-selection-settings";
pub const SLOT: &str = "plugins.item";
pub const ENTRY_ID: &str = "subagent";
pub const ORDER: i32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LimitField {
    MaxDepth,
    MaxActiveSubagents,
}

impl LimitField {
    pub const fn key(self) -> &'static str {
        match self {
            Self::MaxDepth => "maxDepth",
            Self::MaxActiveSubagents => "maxActiveSubagents",
        }
    }

    pub const fn minimum(self) -> i64 {
        match self {
            Self::MaxDepth => 0,
            Self::MaxActiveSubagents => 1,
        }
    }

    pub const fn input_id(self) -> &'static str {
        match self {
            Self::MaxDepth => "plugin-config-subagent-depth",
            Self::MaxActiveSubagents => "plugin-config-subagent-capacity",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Availability {
    #[default]
    Loading,
    Ready,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LimitFieldSnapshot {
    pub value: Option<i64>,
    pub base: Option<i64>,
    pub user_has_field: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LimitsSnapshot {
    pub availability: Availability,
    pub writable: bool,
    pub revision: Option<u64>,
    pub max_depth: LimitFieldSnapshot,
    pub max_active_subagents: LimitFieldSnapshot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitOperation {
    Set(i64),
    Unset,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LimitMutation {
    pub path: [&'static str; 1],
    pub op: LimitOperation,
    pub expected_revision: Option<u64>,
}

#[derive(Clone, Debug)]
struct Draft {
    text: String,
    clear: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LimitFieldState {
    pub text: String,
    pub overridden: bool,
    pub invalid: bool,
    pub dirty: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubagentLimitsCardState {
    pub available: bool,
    pub writable: bool,
    pub dirty: bool,
    pub invalid: bool,
    pub saving: bool,
    pub failed: bool,
    pub max_depth: LimitFieldState,
    pub max_active_subagents: LimitFieldState,
}

fn format_int(value: Option<i64>) -> String {
    value.map(|v| v.to_string()).unwrap_or_default()
}

fn ecmascript_whitespace(ch: char) -> bool {
    matches!(
        ch,
        '\u{0009}'..='\u{000d}'
            | '\u{0020}'
            | '\u{00a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
            | '\u{feff}'
    )
}

fn parse_prefixed_js_integer(text: &str, radix: u32) -> Option<f64> {
    if text.is_empty() {
        return None;
    }
    let digit_bits = radix.trailing_zeros();
    let mut significand = 0u64;
    let mut significand_bits = 0u32;
    let mut extra_bits = 0u64;
    let mut round = false;
    let mut sticky = false;
    for digit in text.chars() {
        let digit = u64::from(digit.to_digit(radix)?);
        for bit_index in (0..digit_bits).rev() {
            let bit = (digit >> bit_index) & 1;
            if significand_bits == 0 {
                if bit == 0 {
                    continue;
                }
                significand = 1;
                significand_bits = 1;
                continue;
            }
            if significand_bits < 53 {
                significand = (significand << 1) | bit;
                significand_bits += 1;
            } else {
                if extra_bits == 0 {
                    round = bit != 0;
                } else {
                    sticky |= bit != 0;
                }
                extra_bits += 1;
            }
        }
    }
    if significand_bits == 0 {
        return Some(0.);
    }
    if round && (sticky || significand & 1 != 0) {
        significand += 1;
        if significand == 1u64 << 53 {
            significand >>= 1;
            extra_bits += 1;
        }
    }
    let width = 64 - significand.leading_zeros();
    let exponent = extra_bits.checked_add(u64::from(width - 1))?;
    if exponent > 1023 {
        return Some(f64::INFINITY);
    }
    let fraction = (significand << (53 - width)) & ((1u64 << 52) - 1);
    Some(f64::from_bits(((exponent + 1023) << 52) | fraction))
}

fn parse_decimal_js_number(text: &str) -> Option<f64> {
    let (negative, unsigned) = if let Some(rest) = text.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = text.strip_prefix('+') {
        (false, rest)
    } else {
        (false, text)
    };
    if unsigned == "Infinity" {
        return Some(if negative {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        });
    }
    let bytes = unsigned.as_bytes();
    let mut index = 0;
    let mut integer_digits = 0;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
        integer_digits += 1;
    }
    let mut fraction_digits = 0;
    if index < bytes.len() && bytes[index] == b'.' {
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
            fraction_digits += 1;
        }
    }
    if integer_digits + fraction_digits == 0 {
        return None;
    }
    if index < bytes.len() && matches!(bytes[index], b'e' | b'E') {
        index += 1;
        if index < bytes.len() && matches!(bytes[index], b'+' | b'-') {
            index += 1;
        }
        let exponent_start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index == exponent_start {
            return None;
        }
    }
    if index != bytes.len() {
        return None;
    }
    text.parse().ok()
}

/// JavaScript `Number(trimmed)` for the numeric-string forms the oracle's
/// settings field accepts before its safe-integer refinement.
fn parse_js_number(text: &str) -> Option<f64> {
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        return parse_prefixed_js_integer(hex, 16);
    }
    if let Some(binary) = text.strip_prefix("0b").or_else(|| text.strip_prefix("0B")) {
        return parse_prefixed_js_integer(binary, 2);
    }
    if let Some(octal) = text.strip_prefix("0o").or_else(|| text.strip_prefix("0O")) {
        return parse_prefixed_js_integer(octal, 8);
    }
    parse_decimal_js_number(text)
}

fn parse_limit(text: &str, minimum: i64) -> Option<LimitOperation> {
    let trimmed = text.trim_matches(ecmascript_whitespace);
    if trimmed.is_empty() {
        return Some(LimitOperation::Unset);
    }
    let parsed = parse_js_number(trimmed)?;
    if !parsed.is_finite()
        || parsed.fract() != 0.0
        || parsed < minimum as f64
        || parsed > 9_007_199_254_740_991.0
        || (parsed == 0.0 && parsed.is_sign_negative())
    {
        return None;
    }
    Some(LimitOperation::Set(parsed as i64))
}

#[derive(Default)]
pub struct SubagentLimitsController {
    accepted: LimitsSnapshot,
    depth_draft: Option<Draft>,
    active_draft: Option<Draft>,
    staged_order: Vec<LimitField>,
    baseline: Option<u64>,
    saving: bool,
    failed: bool,
}

impl SubagentLimitsController {
    pub fn new(accepted: LimitsSnapshot) -> Self {
        Self {
            accepted,
            ..Self::default()
        }
    }

    pub fn publish_accepted(&mut self, snapshot: LimitsSnapshot) {
        self.accepted = snapshot;
    }

    fn has_draft(&self) -> bool {
        self.depth_draft.is_some() || self.active_draft.is_some()
    }

    fn stage(&mut self, field: LimitField, draft: Draft) {
        if !self.has_draft() {
            self.baseline = self.accepted.revision;
        }
        let already_staged = match field {
            LimitField::MaxDepth => self.depth_draft.is_some(),
            LimitField::MaxActiveSubagents => self.active_draft.is_some(),
        };
        if !already_staged {
            self.staged_order.push(field);
        }
        match field {
            LimitField::MaxDepth => self.depth_draft = Some(draft),
            LimitField::MaxActiveSubagents => self.active_draft = Some(draft),
        }
        self.failed = false;
    }

    pub fn edit(&mut self, field: LimitField, text: String) {
        self.stage(field, Draft { text, clear: false });
    }

    pub fn reset_field(&mut self, field: LimitField) {
        let base = match field {
            LimitField::MaxDepth => self.accepted.max_depth.base,
            LimitField::MaxActiveSubagents => self.accepted.max_active_subagents.base,
        };
        self.stage(
            field,
            Draft {
                text: format_int(base),
                clear: true,
            },
        );
    }

    pub fn discard(&mut self) {
        self.depth_draft = None;
        self.active_draft = None;
        self.staged_order.clear();
        self.baseline = None;
        self.failed = false;
    }

    fn plan_field(
        field: LimitField,
        snap: LimitFieldSnapshot,
        draft: Option<&Draft>,
    ) -> Option<Option<LimitOperation>> {
        let draft = draft?;
        if draft.clear {
            return snap.user_has_field.then_some(Some(LimitOperation::Unset));
        }
        (draft.text != format_int(snap.value)).then(|| parse_limit(&draft.text, field.minimum()))
    }

    fn field_state(
        field: LimitField,
        snap: LimitFieldSnapshot,
        draft: Option<&Draft>,
    ) -> LimitFieldState {
        let plan = Self::plan_field(field, snap, draft);
        let (text, overridden) = match draft {
            None => (format_int(snap.value), snap.user_has_field),
            Some(d) => (
                d.text.clone(),
                !d.clear
                    && matches!(
                        parse_limit(&d.text, field.minimum()),
                        Some(LimitOperation::Set(_))
                    ),
            ),
        };
        LimitFieldState {
            text,
            overridden,
            invalid: plan == Some(None),
            dirty: plan.is_some(),
        }
    }

    pub fn state(&self) -> SubagentLimitsCardState {
        let max_depth = Self::field_state(
            LimitField::MaxDepth,
            self.accepted.max_depth,
            self.depth_draft.as_ref(),
        );
        let max_active_subagents = Self::field_state(
            LimitField::MaxActiveSubagents,
            self.accepted.max_active_subagents,
            self.active_draft.as_ref(),
        );
        SubagentLimitsCardState {
            available: self.accepted.availability == Availability::Ready,
            writable: self.accepted.writable,
            dirty: max_depth.dirty || max_active_subagents.dirty,
            invalid: max_depth.invalid || max_active_subagents.invalid,
            saving: self.saving,
            failed: self.failed,
            max_depth,
            max_active_subagents,
        }
    }

    pub fn begin_save(&mut self) -> Option<Vec<LimitMutation>> {
        if self.saving || !self.accepted.writable {
            return None;
        }
        let mut mutations = Vec::new();
        for field in self.staged_order.clone() {
            let (snap, draft) = match field {
                LimitField::MaxDepth => (self.accepted.max_depth, self.depth_draft.as_ref()),
                LimitField::MaxActiveSubagents => (
                    self.accepted.max_active_subagents,
                    self.active_draft.as_ref(),
                ),
            };
            match Self::plan_field(field, snap, draft) {
                Some(Some(op)) => mutations.push(LimitMutation {
                    path: [field.key()],
                    op,
                    expected_revision: self.baseline,
                }),
                Some(None) => return None,
                None => {}
            }
        }
        if mutations.is_empty() {
            return None;
        }
        self.saving = true;
        self.failed = false;
        Some(mutations)
    }

    pub fn finish_save(&mut self, accepted: bool) {
        if !self.saving {
            return;
        }
        if accepted {
            self.discard();
        }
        self.saving = false;
        self.failed = !accepted;
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AllowedSubagentModel {
    pub provider: String,
    pub model: String,
}

impl AllowedSubagentModel {
    pub fn key(&self) -> String {
        format!("{}\0{}", self.provider, self.model)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogModel {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelProviderGroup {
    pub id: String,
    pub name: String,
    pub models: Vec<CatalogModel>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubagentModelCandidate {
    pub provider: String,
    pub model: String,
    pub key: String,
    pub provider_name: String,
    pub model_name: String,
    pub available: bool,
    pub selected: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CatalogStatus {
    #[default]
    Idle,
    Loading,
    Ready,
    Error,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModelSelectionSnapshot {
    pub availability: Availability,
    pub writable: bool,
    pub revision: Option<u64>,
    pub enabled: bool,
    pub allowed_models: Vec<AllowedSubagentModel>,
    pub default_model: Option<AllowedSubagentModel>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DefaultModelChange {
    Set(AllowedSubagentModel),
    Unset,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelSelectionMutation {
    pub enabled: bool,
    pub allowed_models: Vec<AllowedSubagentModel>,
    pub default_change: Option<DefaultModelChange>,
    pub expected_revision: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubagentModelSelectionCardState {
    pub available: bool,
    pub writable: bool,
    pub dirty: bool,
    pub invalid: bool,
    pub saving: bool,
    pub failed: bool,
    pub enabled: bool,
    pub candidates: Vec<SubagentModelCandidate>,
    pub default_candidates: Vec<SubagentModelCandidate>,
    pub catalog_status: CatalogStatus,
    pub catalog_partial: bool,
    pub conflicted: bool,
}

pub fn subagent_model_candidates(
    groups: &[ModelProviderGroup],
    stored: &[AllowedSubagentModel],
    selected: &BTreeSet<String>,
) -> Vec<SubagentModelCandidate> {
    let mut stored_positions: BTreeMap<String, usize> = BTreeMap::new();
    let mut stored_routes: Vec<(String, &AllowedSubagentModel)> = Vec::new();
    for route in stored {
        let key = route.key();
        if let Some(position) = stored_positions.get(&key).copied() {
            stored_routes[position].1 = route;
        } else {
            stored_positions.insert(key.clone(), stored_routes.len());
            stored_routes.push((key, route));
        }
    }

    let mut matched = BTreeSet::new();
    let mut out = Vec::new();
    for group in groups {
        for model in &group.models {
            let route = AllowedSubagentModel {
                provider: group.id.clone(),
                model: model.id.clone(),
            };
            let key = route.key();
            matched.insert(key.clone());
            out.push(SubagentModelCandidate {
                provider: route.provider,
                model: route.model,
                provider_name: group.name.clone(),
                model_name: model.name.clone(),
                available: true,
                selected: selected.contains(&key),
                key,
            });
        }
    }
    for (key, route) in stored_routes {
        if matched.contains(&key) {
            continue;
        }
        out.push(SubagentModelCandidate {
            provider: route.provider.clone(),
            model: route.model.clone(),
            provider_name: route.provider.clone(),
            model_name: route.model.clone(),
            available: false,
            selected: selected.contains(&key),
            key,
        });
    }
    out
}

fn same_routes(left: &[AllowedSubagentModel], right: &[AllowedSubagentModel]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let right_keys: BTreeSet<String> = right.iter().map(AllowedSubagentModel::key).collect();
    left.iter().all(|r| right_keys.contains(&r.key()))
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PendingModelSave {
    default_model: Option<AllowedSubagentModel>,
    enabled: bool,
    routes: Vec<AllowedSubagentModel>,
    accepted_generation: u64,
    finished: bool,
}

#[derive(Default)]
pub struct SubagentModelSelectionController {
    accepted: ModelSelectionSnapshot,
    catalog_groups: Vec<ModelProviderGroup>,
    catalog_status: CatalogStatus,
    catalog_partial: bool,
    draft_enabled: Option<bool>,
    draft_default: Option<AllowedSubagentModel>,
    draft_routes: Option<Vec<(String, AllowedSubagentModel)>>,
    draft_revision: Option<u64>,
    saving: bool,
    failed: bool,
    conflicted: bool,
    pending_save: Option<PendingModelSave>,
    accepted_generation: u64,
}

impl SubagentModelSelectionController {
    pub fn new(accepted: ModelSelectionSnapshot) -> Self {
        Self {
            accepted,
            ..Self::default()
        }
    }

    pub fn publish_accepted(&mut self, snapshot: ModelSelectionSnapshot) {
        let rev_changed = snapshot.revision != self.draft_revision;
        self.accepted = snapshot;
        self.accepted_generation = self.accepted_generation.wrapping_add(1);
        if self.pending_save.as_ref().is_some_and(|pending| {
            pending.finished && pending.accepted_generation != self.accepted_generation
        }) {
            self.settle_pending_save();
        } else if !self.saving && self.draft_routes.is_some() && rev_changed {
            if self.accepted.enabled == self.effective_enabled()
                && self.accepted.default_model.as_ref() == self.desired_default()
                && same_routes(&self.accepted.allowed_models, &self.desired_routes())
            {
                self.clear_draft();
            } else {
                self.conflicted = true;
            }
        }
    }

    pub fn set_catalog_loading(&mut self) {
        self.catalog_status = CatalogStatus::Loading;
    }

    pub fn publish_catalog(&mut self, groups: Vec<ModelProviderGroup>, partial: bool) {
        self.catalog_groups = groups;
        self.catalog_partial = partial;
        self.catalog_status = CatalogStatus::Ready;
    }

    pub fn set_catalog_error(&mut self) {
        self.catalog_status = CatalogStatus::Error;
    }

    pub fn refresh_catalog(&mut self) {
        self.catalog_status = CatalogStatus::Idle;
        self.catalog_partial = false;
    }

    pub fn reset_connection(&mut self) {
        self.saving = false;
        self.clear_draft();
        self.catalog_groups.clear();
        self.refresh_catalog();
    }

    fn effective_enabled(&self) -> bool {
        self.draft_enabled.unwrap_or(self.accepted.enabled)
    }

    fn desired_default(&self) -> Option<&AllowedSubagentModel> {
        if self.draft_routes.is_some() {
            self.draft_default.as_ref()
        } else {
            self.accepted.default_model.as_ref()
        }
    }

    fn default_candidates(&self) -> Vec<SubagentModelCandidate> {
        let desired = self.desired_default();
        let retained = self.accepted.default_model.iter().chain(desired).cloned().collect::<Vec<_>>();
        let selected = desired.into_iter().map(AllowedSubagentModel::key).collect();
        subagent_model_candidates(&self.catalog_groups, &retained, &selected)
    }

    pub fn select_default(&mut self, key: Option<&str>) {
        if self.accepted.availability != Availability::Ready || !self.accepted.writable || self.saving {
            return;
        }
        let route = if let Some(key) = key {
            let Some(candidate) = self.default_candidates().into_iter().find(|c| c.key == key) else {
                return;
            };
            if candidate.provider.is_empty() || candidate.model.is_empty() {
                return;
            }
            Some(AllowedSubagentModel { provider: candidate.provider, model: candidate.model })
        } else {
            None
        };
        self.ensure_draft();
        self.draft_default = route;
        self.failed = false;
    }

    fn desired_routes(&self) -> Vec<AllowedSubagentModel> {
        match &self.draft_routes {
            Some(routes) => routes.iter().map(|(_, route)| route.clone()).collect(),
            None => self.accepted.allowed_models.clone(),
        }
    }

    fn retained_routes(&self) -> Vec<AllowedSubagentModel> {
        let mut retained = self.accepted.allowed_models.clone();
        if let Some(routes) = &self.draft_routes {
            for (_, route) in routes {
                let key = route.key();
                if !retained.iter().any(|existing| existing.key() == key) {
                    retained.push(route.clone());
                }
            }
        }
        retained
    }

    fn candidates(&self) -> Vec<SubagentModelCandidate> {
        let selected: BTreeSet<String> = self
            .desired_routes()
            .iter()
            .map(AllowedSubagentModel::key)
            .collect();
        subagent_model_candidates(&self.catalog_groups, &self.retained_routes(), &selected)
    }

    fn ensure_draft(&mut self) {
        if self.draft_routes.is_none() {
            self.draft_revision = self.accepted.revision;
            self.draft_enabled = Some(self.accepted.enabled);
            self.draft_default = self.accepted.default_model.clone();
            self.draft_routes = Some(
                self.accepted
                    .allowed_models
                    .iter()
                    .map(|r| (r.key(), r.clone()))
                    .collect(),
            );
        }
    }

    fn settle_pending_save(&mut self) {
        let Some(pending) = self.pending_save.take() else {
            return;
        };
        self.saving = false;
        if self.accepted.enabled == pending.enabled
            && self.accepted.default_model == pending.default_model
            && same_routes(&self.accepted.allowed_models, &pending.routes)
        {
            self.clear_draft();
        } else {
            self.failed = true;
            self.conflicted = false;
        }
    }

    fn clear_draft(&mut self) {
        self.draft_enabled = None;
        self.draft_default = None;
        self.draft_routes = None;
        self.draft_revision = None;
        self.pending_save = None;
        self.conflicted = false;
        self.failed = false;
    }

    pub fn toggle_enabled(&mut self) {
        if self.accepted.availability != Availability::Ready
            || !self.accepted.writable
            || self.saving
        {
            return;
        }
        self.ensure_draft();
        let next = !self.effective_enabled();
        self.draft_enabled = Some(next);
        self.failed = false;
    }

    pub fn toggle_model(&mut self, key: &str) {
        if !self.effective_enabled() || self.saving || !self.accepted.writable {
            return;
        }
        let Some(candidate) = self
            .candidates()
            .into_iter()
            .find(|candidate| candidate.key == key)
        else {
            return;
        };
        self.ensure_draft();
        if let Some(routes) = &mut self.draft_routes {
            if let Some(position) = routes.iter().position(|(route_key, _)| route_key == key) {
                routes.remove(position);
            } else {
                routes.push((
                    key.to_string(),
                    AllowedSubagentModel {
                        provider: candidate.provider,
                        model: candidate.model,
                    },
                ));
            }
        }
        self.failed = false;
    }

    pub fn discard(&mut self) {
        if self.saving {
            return;
        }
        self.clear_draft();
    }

    pub fn state(&self) -> SubagentModelSelectionCardState {
        let enabled = self.effective_enabled();
        let desired = self.desired_routes();
        let selected: BTreeSet<String> = desired.iter().map(AllowedSubagentModel::key).collect();
        let dirty = self.draft_routes.is_some()
            && (enabled != self.accepted.enabled
                || self.desired_default() != self.accepted.default_model.as_ref()
                || !same_routes(&self.accepted.allowed_models, &desired));
        let invalid = enabled && selected.is_empty();
        let candidates = self.candidates();
        SubagentModelSelectionCardState {
            available: self.accepted.availability == Availability::Ready,
            writable: self.accepted.writable,
            dirty,
            invalid,
            saving: self.saving,
            failed: self.failed,
            enabled,
            candidates,
            default_candidates: self.default_candidates(),
            catalog_status: self.catalog_status,
            catalog_partial: self.catalog_partial,
            conflicted: self.conflicted,
        }
    }

    pub fn begin_save(&mut self) -> Option<ModelSelectionMutation> {
        let st = self.state();
        if !st.available || !st.writable || !st.dirty || st.invalid || st.conflicted || self.saving
        {
            return None;
        }
        if self.draft_routes.is_some() && self.accepted.revision != self.draft_revision {
            self.conflicted = true;
            return None;
        }
        self.saving = true;
        self.failed = false;
        let allowed_models = self.desired_routes();
        let default_model = self.desired_default().cloned();
        let default_change = (self.accepted.default_model != default_model).then(|| {
            default_model.clone().map_or(DefaultModelChange::Unset, DefaultModelChange::Set)
        });
        self.pending_save = Some(PendingModelSave {
            default_model,
            enabled: st.enabled,
            routes: allowed_models.clone(),
            accepted_generation: self.accepted_generation,
            finished: false,
        });
        Some(ModelSelectionMutation {
            enabled: st.enabled,
            allowed_models,
            default_change,
            expected_revision: self.draft_revision,
        })
    }

    pub fn finish_save(&mut self, accepted: bool) {
        if !self.saving {
            return;
        }
        if !accepted {
            self.saving = false;
            self.pending_save = None;
            self.failed = true;
            return;
        }
        let already_published = self.pending_save.as_mut().is_some_and(|pending| {
            pending.finished = true;
            pending.accepted_generation != self.accepted_generation
        });
        if already_published {
            self.settle_pending_save();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubagentCardShell {
    pub available: bool,
    pub writable: bool,
    pub dirty: bool,
    pub invalid: bool,
    pub saving: bool,
    pub failed: bool,
}

pub fn subagent_card_shell(
    limits: &SubagentLimitsCardState,
    models: &SubagentModelSelectionCardState,
) -> SubagentCardShell {
    let available = limits.available || models.available;
    let writable = (!limits.available || limits.writable) && (!models.available || models.writable);
    let dirty = (limits.available && limits.dirty) || (models.available && models.dirty);
    let invalid = (limits.available && limits.invalid)
        || (models.available && (models.invalid || (models.dirty && models.conflicted)));
    let saving = (limits.available && limits.saving) || (models.available && models.saving);
    let failed = (limits.available && limits.failed) || (models.available && models.failed);
    SubagentCardShell {
        available,
        writable,
        dirty,
        invalid,
        saving,
        failed,
    }
}

pub trait Registry {
    type Registration;
    fn register_locale(
        &mut self,
        namespace: &'static str,
        lookup: fn(Locale, &str) -> Option<&'static str>,
    ) -> Self::Registration;
    fn bind_scope(&mut self, namespace: &'static str) -> Self::Registration;
    fn while_served_any(
        &mut self,
        namespaces: &'static [&'static str],
        entry: Entry,
    ) -> Self::Registration;
}

pub struct Entry {
    pub slot: &'static str,
    pub id: &'static str,
    pub order: i32,
    pub locale: &'static str,
    pub label: fn(Locale) -> &'static str,
}

pub fn mount<R: Registry>(registry: &mut R) -> [R::Registration; 4] {
    static SERVED: [&str; 2] = [SUBAGENT_NS, SUBAGENT_MODEL_SELECTION_NS];
    [
        registry.register_locale(LOCALE_NAMESPACE, locales::lookup),
        registry.bind_scope(SUBAGENT_NS),
        registry.bind_scope(SUBAGENT_MODEL_SELECTION_NS),
        registry.while_served_any(
            &SERVED,
            Entry {
                slot: SLOT,
                id: ENTRY_ID,
                order: ORDER,
                locale: LOCALE_NAMESPACE,
                label: |locale| copy(locale, "subagentTitle"),
            },
        ),
    ]
}

fn copy(locale: Locale, key: &str) -> &'static str {
    locales::lookup(locale, key).expect("owned subagent settings copy")
}

pub fn render_summary(locale: Locale) -> &'static str {
    copy(locale, "subagentDescription")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gesture {
    EditLimit { field: LimitField, text: String },
    ResetLimit(LimitField),
    ToggleEnabled,
    ToggleModel(String),
    SelectDefault(Option<String>),
    RetryCatalog,
    Save,
    Discard,
}

pub type Dispatch = Rc<dyn Fn(Gesture, &mut Window, &mut App)>;

pub trait Input {
    fn render(
        &self,
        spec: InputSpec<'_>,
        dispatch: &Dispatch,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement;
}

pub struct InputSpec<'a> {
    pub field: LimitField,
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub text: &'a str,
    pub writable: bool,
    pub invalid: bool,
    pub border: Rgba,
    pub focused_border: Rgba,
    pub fill: Rgba,
    pub ink: Rgba,
}

fn action_button(
    id: impl Into<dsh_ui_prelude::gpui::ElementId>,
    body: Div,
    gesture: Gesture,
    dispatch: &Dispatch,
    cx: &App,
) -> dsh_ui_prelude::gpui::Stateful<Div> {
    let click = dispatch.clone();
    let key = dispatch.clone();
    let key_gesture = gesture.clone();
    body.id(id)
        .focusable()
        .tab_index(0)
        .focus_ring(cx)
        .cursor_pointer()
        .on_click(move |_, window, cx| click(gesture.clone(), window, cx))
        .on_key_down(move |event, window, cx| {
            if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                cx.stop_propagation();
                key(key_gesture.clone(), window, cx);
            }
        })
}

pub fn render_page(
    limits: &SubagentLimitsCardState,
    models: &SubagentModelSelectionCardState,
    locale: Locale,
    input: &impl Input,
    dispatch: &Dispatch,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    view::render_page(limits, models, locale, input, dispatch, window, cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_eight_locales_present() {
        for locale in [
            Locale::En,
            Locale::Zh,
            Locale::Ja,
            Locale::Es,
            Locale::Fr,
            Locale::De,
            Locale::Ru,
            Locale::Pt,
        ] {
            for key in locales::KEYS {
                assert!(locales::lookup(locale, key).is_some(), "missing {key}");
            }
        }
    }

    #[test]
    fn limits_enforce_integer_minimums() {
        let mut ctrl = SubagentLimitsController::new(LimitsSnapshot {
            availability: Availability::Ready,
            writable: true,
            revision: Some(3),
            max_depth: LimitFieldSnapshot {
                value: Some(2),
                base: Some(2),
                user_has_field: false,
            },
            max_active_subagents: LimitFieldSnapshot {
                value: Some(4),
                base: Some(4),
                user_has_field: false,
            },
        });
        ctrl.edit(LimitField::MaxActiveSubagents, "0".into());
        assert!(ctrl.state().max_active_subagents.invalid);
        assert!(ctrl.begin_save().is_none());

        ctrl.edit(LimitField::MaxActiveSubagents, "1e1".into());
        ctrl.edit(LimitField::MaxDepth, "0x10".into());
        assert!(!ctrl.state().invalid);
        let mutations = ctrl.begin_save().expect("valid mutations");
        assert_eq!(mutations.len(), 2);
        assert_eq!(mutations[0].path, ["maxActiveSubagents"]);
        assert_eq!(mutations[0].op, LimitOperation::Set(10));
        assert_eq!(mutations[1].path, ["maxDepth"]);
        assert_eq!(mutations[1].op, LimitOperation::Set(16));
    }

    #[test]
    fn limits_use_javascript_number_semantics_before_integer_validation() {
        assert_eq!(parse_limit(" 1.0 ", 0), Some(LimitOperation::Set(1)));
        assert_eq!(parse_limit("0b11", 0), Some(LimitOperation::Set(3)));
        assert_eq!(parse_limit("0o10", 0), Some(LimitOperation::Set(8)));
        assert_eq!(parse_limit("+2", 0), Some(LimitOperation::Set(2)));
        assert_eq!(parse_limit("", 0), Some(LimitOperation::Unset));
        assert_eq!(parse_limit("-0", 0), None);
        assert_eq!(parse_limit("-0.0", 0), None);
        assert_eq!(parse_limit("+0x10", 0), None);
        assert_eq!(parse_limit("1.5", 0), None);
        assert_eq!(parse_limit("9007199254740992", 0), None);
        assert_eq!(parse_limit("Infinity", 0), None);
        assert_eq!(parse_limit("\u{0085}4\u{0085}", 0), None);
        assert_eq!(
            parse_limit("\u{feff}4\u{3000}", 0),
            Some(LimitOperation::Set(4))
        );
        assert_eq!(parse_limit("0x20000000000001", 0), None);
        assert_eq!(parse_limit("0x20000000000003", 0), None);
    }

    #[test]
    fn model_selection_joins_catalog_and_detects_conflicts() {
        let mut ctrl = SubagentModelSelectionController::new(ModelSelectionSnapshot {
            availability: Availability::Ready,
            writable: true,
            revision: Some(1),
            enabled: false,
            default_model: None,
            allowed_models: vec![AllowedSubagentModel {
                provider: "legacy".into(),
                model: "old-model".into(),
            }],
        });
        ctrl.publish_catalog(
            vec![ModelProviderGroup {
                id: "deepseek".into(),
                name: "DeepSeek".into(),
                models: vec![CatalogModel {
                    id: "deepseek-chat".into(),
                    name: "DeepSeek Chat".into(),
                }],
            }],
            false,
        );
        ctrl.toggle_enabled();
        ctrl.toggle_model("deepseek\0deepseek-chat");
        let st = ctrl.state();
        assert!(st.dirty && !st.invalid && st.enabled);
        assert_eq!(st.candidates.len(), 2);
        assert!(st.candidates[0].available && st.candidates[0].selected);
        assert!(!st.candidates[1].available && st.candidates[1].selected);

        // Concurrent host revision causes conflict.
        ctrl.publish_accepted(ModelSelectionSnapshot {
            availability: Availability::Ready,
            writable: true,
            revision: Some(2),
            enabled: false,
            default_model: None,
            allowed_models: vec![],
        });
        assert!(ctrl.state().conflicted);
        assert!(ctrl.begin_save().is_none());
    }

    fn model_fixture() -> SubagentModelSelectionController {
        let mut ctrl = SubagentModelSelectionController::new(ModelSelectionSnapshot {
            availability: Availability::Ready,
            writable: true,
            revision: Some(7),
            enabled: true,
            default_model: None,
            allowed_models: vec![
                AllowedSubagentModel {
                    provider: "zeta".into(),
                    model: "z".into(),
                },
                AllowedSubagentModel {
                    provider: "alpha".into(),
                    model: "a".into(),
                },
            ],
        });
        ctrl.publish_catalog(
            vec![
                ModelProviderGroup {
                    id: "alpha".into(),
                    name: "Alpha".into(),
                    models: vec![CatalogModel {
                        id: "a".into(),
                        name: "Alpha A".into(),
                    }],
                },
                ModelProviderGroup {
                    id: "ceta".into(),
                    name: "Ceta".into(),
                    models: vec![CatalogModel {
                        id: "c".into(),
                        name: "Ceta C".into(),
                    }],
                },
                ModelProviderGroup {
                    id: "zeta".into(),
                    name: "Zeta".into(),
                    models: vec![CatalogModel {
                        id: "z".into(),
                        name: "Zeta Z".into(),
                    }],
                },
            ],
            false,
        );
        ctrl
    }

    #[test]
    fn model_draft_preserves_map_insertion_order_and_opaque_candidate_routes() {
        let mut ctrl = model_fixture();
        ctrl.toggle_model("ceta\0c");
        ctrl.toggle_model("zeta\0z");
        ctrl.toggle_model("zeta\0z");
        let mutation = ctrl.begin_save().expect("ordered model mutation");
        let order: Vec<_> = mutation
            .allowed_models
            .iter()
            .map(|route| (route.provider.as_str(), route.model.as_str()))
            .collect();
        assert_eq!(order, vec![("alpha", "a"), ("ceta", "c"), ("zeta", "z")]);

        let before = ctrl.state().candidates.len();
        ctrl.toggle_model("unknown\0route");
        assert_eq!(ctrl.state().candidates.len(), before);
    }

    #[test]
    fn default_route_is_independent_retained_and_unset_explicitly() {
        let mut ctrl = model_fixture();
        ctrl.toggle_enabled();
        ctrl.select_default(Some("unknown\0route"));
        assert!(!ctrl.state().default_candidates.iter().any(|row| row.selected));
        ctrl.select_default(Some("ceta\0c"));
        ctrl.publish_catalog(vec![], true);
        let state = ctrl.state();
        assert!(!state.enabled && state.dirty && !state.invalid);
        let chosen = state.default_candidates.iter().find(|row| row.selected).unwrap();
        assert_eq!(chosen.key, "ceta\0c");
        assert!(!chosen.available);
        let change = ctrl.begin_save().unwrap();
        assert_eq!(change.expected_revision, Some(7));
        let route = AllowedSubagentModel { provider: "ceta".into(), model: "c".into() };
        assert_eq!(change.default_change, Some(DefaultModelChange::Set(route.clone())));
        assert!(!change.allowed_models.contains(&route));
        ctrl.select_default(None); // still saving
        ctrl.finish_save(true);
        ctrl.publish_accepted(ModelSelectionSnapshot {
            enabled: false,
            default_model: Some(route),
            revision: Some(8),
            ..ctrl.accepted.clone()
        });
        assert!(!ctrl.state().dirty && !ctrl.state().failed);
        ctrl.select_default(None);
        assert!(ctrl.state().dirty);
        assert_eq!(ctrl.begin_save().unwrap().default_change, Some(DefaultModelChange::Unset));
        ctrl.finish_save(true);
        ctrl.publish_accepted(ModelSelectionSnapshot { revision: Some(9), ..ctrl.accepted.clone() });
        assert!(ctrl.state().failed && ctrl.state().dirty);
        ctrl.discard();
        assert!(ctrl.state().default_candidates[0].selected);
    }

    #[test]
    fn default_route_guards_readonly_conflicts_and_unchanged_saves() {
        let mut ctrl = model_fixture();
        ctrl.accepted.writable = false;
        ctrl.select_default(Some("ceta\0c"));
        assert!(!ctrl.state().dirty);
        ctrl.accepted.writable = true;
        ctrl.select_default(Some("ceta\0c"));
        ctrl.publish_accepted(ModelSelectionSnapshot {
            revision: Some(8),
            default_model: Some(AllowedSubagentModel { provider: "alpha".into(), model: "a".into() }),
            ..ctrl.accepted.clone()
        });
        assert!(ctrl.state().conflicted && ctrl.begin_save().is_none());
        ctrl.discard();
        ctrl.toggle_enabled();
        assert_eq!(ctrl.begin_save().unwrap().default_change, None);
    }

    #[test]
    fn model_toggle_requires_enabled_and_retains_draft_only_routes() {
        let mut ctrl = model_fixture();
        ctrl.publish_accepted(ModelSelectionSnapshot {
            availability: Availability::Ready,
            writable: true,
            revision: Some(7),
            enabled: false,
            default_model: None,
            allowed_models: vec![],
        });
        ctrl.toggle_model("alpha\0a");
        assert!(!ctrl.state().dirty);

        ctrl.toggle_enabled();
        ctrl.toggle_model("alpha\0a");
        assert!(ctrl.state().dirty);
        ctrl.publish_catalog(vec![], false);
        let state = ctrl.state();
        let alpha = state
            .candidates
            .iter()
            .find(|candidate| candidate.key == "alpha\0a")
            .expect("draft-only route remains removable/visible");
        assert!(!alpha.available);
        assert!(alpha.selected);
    }

    #[test]
    fn model_save_waits_for_authoritative_readback_before_landing() {
        let mut ctrl = model_fixture();
        ctrl.toggle_model("ceta\0c");
        let mutation = ctrl.begin_save().expect("dirty model draft saves");
        ctrl.finish_save(true);
        assert!(ctrl.state().dirty);
        assert!(ctrl.state().saving);
        assert!(!ctrl.state().failed);

        ctrl.publish_accepted(ModelSelectionSnapshot {
            availability: Availability::Ready,
            writable: true,
            revision: Some(8),
            enabled: mutation.enabled,
            default_model: None,
            allowed_models: mutation.allowed_models.clone(),
        });
        assert!(!ctrl.state().dirty);
        assert!(!ctrl.state().saving);
        assert!(!ctrl.state().failed);
        assert!(!ctrl.state().conflicted);

        let mut ctrl = model_fixture();
        ctrl.toggle_model("ceta\0c");
        ctrl.begin_save().expect("second dirty model draft saves");
        ctrl.finish_save(true);
        ctrl.publish_accepted(ModelSelectionSnapshot {
            availability: Availability::Ready,
            writable: true,
            revision: Some(8),
            enabled: true,
            default_model: None,
            allowed_models: vec![],
        });
        assert!(ctrl.state().dirty);
        assert!(ctrl.state().failed);
        assert!(!ctrl.state().conflicted);

        let mut ctrl = model_fixture();
        ctrl.toggle_model("ceta\0c");
        let mutation = ctrl.begin_save().expect("third dirty model draft saves");
        ctrl.publish_accepted(ModelSelectionSnapshot {
            availability: Availability::Ready,
            writable: true,
            revision: Some(8),
            enabled: mutation.enabled,
            default_model: None,
            allowed_models: mutation.allowed_models,
        });
        ctrl.finish_save(true);
        assert!(!ctrl.state().dirty);
        assert!(!ctrl.state().failed);
    }

    #[test]
    fn model_reset_connection_discards_draft_and_catalog_like_oracle() {
        let mut ctrl = model_fixture();
        ctrl.toggle_model("ceta\0c");
        assert!(ctrl.state().dirty);
        ctrl.reset_connection();
        let state = ctrl.state();
        assert!(!state.dirty);
        assert!(!state.conflicted);
        assert_eq!(state.catalog_status, CatalogStatus::Idle);
        assert_eq!(state.candidates.len(), 2);
        assert!(
            state
                .candidates
                .iter()
                .all(|candidate| !candidate.available)
        );
    }
}
