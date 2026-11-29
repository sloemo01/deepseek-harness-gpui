//! Settings modal composition and navigation object model.
//!
//! This is the renderer-independent half of the oracle composition: the
//! `settings.section` list ledger, its priority/order projection, modal open
//! state, active-section fallback, and `settings.section.view` invocation data.
//! Feature crates own labels, icons, page payloads, and persistence writes.

use super::{
    Listener, Subscription,
    observable::SnapshotStore,
    slots::{Action, SettingsSectionViewProps},
};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    error::Error,
    fmt,
    rc::{Rc, Weak},
};

/// Structural budget shared by the section and section-icon ledgers. The
/// product roster is small; this cap prevents registration churn or a faulty
/// plugin from growing modal navigation state without bound.
pub const MAX_SETTINGS_LEDGER_ENTRIES: usize = 256;
/// Section ids are composition keys, not user content.
pub const MAX_SETTINGS_SECTION_ID_BYTES: usize = 256;
/// Resolved navigation labels are truncated at a Unicode boundary.
pub const MAX_SETTINGS_SECTION_LABEL_BYTES: usize = 1024;
/// The oracle Settings modal has no navigation search input or query state.
/// Integrations must not add a settings-nav filter while claiming parity.
pub const SETTINGS_NAVIGATION_SEARCH_ENABLED: bool = false;

pub const ACCOUNT_SECTION_ORDER: f64 = -10.0;
pub const GENERAL_SECTION_ORDER: f64 = 0.0;
pub const MODELS_SECTION_ORDER: f64 = 10.0;
pub const PLUGINS_SECTION_ORDER: f64 = 15.0;
pub const AGENT_PRESETS_SECTION_ORDER: f64 = 20.0;
pub const REMOTE_CONNECTION_SECTION_ORDER: f64 = 25.0;

pub const ACCOUNT_SECTION_ID: &str = "account";
pub const GENERAL_SECTION_ID: &str = "general";
pub const MODELS_SECTION_ID: &str = "models";
pub const PLUGINS_SECTION_ID: &str = "plugins";
pub const AGENT_PRESETS_SECTION_ID: &str = "agent-presets";
pub const REMOTE_CONNECTION_SECTION_ID: &str = "remote-connection";

/// Known-id navigation fallback glyphs, mechanically mirrored from
/// `SettingsRoot.tsx`; every unknown id uses the settings gear.
pub fn fallback_settings_section_icon(id: &str) -> &'static str {
    match id {
        ACCOUNT_SECTION_ID => "user-outline",
        MODELS_SECTION_ID => "data-outline",
        AGENT_PRESETS_SECTION_ID => "agent-preset-outline",
        PLUGINS_SECTION_ID => "personalization-outline",
        "archived-sessions" => "archive-outline",
        REMOTE_CONNECTION_SECTION_ID => "remote-connection-outline",
        _ => "settings-outline",
    }
}

fn check_id(id: &str) -> Result<(), SettingsCompositionError> {
    if id.len() > MAX_SETTINGS_SECTION_ID_BYTES {
        Err(SettingsCompositionError::SectionIdBudget {
            bytes: id.len(),
            budget: MAX_SETTINGS_SECTION_ID_BYTES,
        })
    } else {
        Ok(())
    }
}

fn oracle_number_order(a: f64, b: f64) -> std::cmp::Ordering {
    // JavaScript sort treats a NaN comparator result as a tie. Trusted
    // composition values are normally finite, but this keeps the ordering
    // total without inventing a NaN position.
    a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal)
}

fn bounded_label(mut label: String) -> String {
    if label.len() <= MAX_SETTINGS_SECTION_LABEL_BYTES {
        return label;
    }
    let mut end = MAX_SETTINGS_SECTION_LABEL_BYTES;
    while !label.is_char_boundary(end) {
        end -= 1;
    }
    label.truncate(end);
    label
}

/// Label forms accepted by slot registrations. Dynamic labels are zero-arity
/// thunks exactly as in the oracle; the caller's locale binding decides what
/// they resolve to, while the row cache key carries the locale revision.
#[derive(Clone)]
pub enum SettingsSectionLabel {
    Static(&'static str),
    Owned(String),
    Dynamic(Rc<dyn Fn() -> String>),
}

impl SettingsSectionLabel {
    pub fn resolve(&self) -> String {
        bounded_label(match self {
            Self::Static(label) => (*label).to_owned(),
            Self::Owned(label) => label.clone(),
            Self::Dynamic(resolve) => resolve(),
        })
    }
}

impl From<&'static str> for SettingsSectionLabel {
    fn from(value: &'static str) -> Self {
        Self::Static(value)
    }
}

impl From<String> for SettingsSectionLabel {
    fn from(value: String) -> Self {
        Self::Owned(value)
    }
}

/// One navigation row projected by the settings shell.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingsSectionRow {
    pub id: String,
    pub order: f64,
    pub label: String,
}

/// Composition failures are loud because settings contributions come from
/// trusted plugin composition, not user documents.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingsCompositionError {
    DuplicateCell { id: String, priority: f64 },
    SectionIdBudget { bytes: usize, budget: usize },
    EntryBudget { budget: usize },
    ListenerBudget { budget: usize },
}

impl fmt::Display for SettingsCompositionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateCell { id, priority } => write!(
                f,
                "list slot already has an entry with id \"{id}\" at priority {priority}"
            ),
            Self::SectionIdBudget { bytes, budget } => {
                write!(
                    f,
                    "settings section id uses {bytes} bytes; budget is {budget}"
                )
            }
            Self::EntryBudget { budget } => {
                write!(
                    f,
                    "settings section ledger exceeds its {budget}-entry budget"
                )
            }
            Self::ListenerBudget { budget } => write!(
                f,
                "settings section ledger exceeds its {budget}-listener budget"
            ),
        }
    }
}

impl Error for SettingsCompositionError {}

/// One list-slot contribution. `order` and `priority` default to zero, and a
/// missing label projects as an empty string, matching slot option defaults.
pub struct SettingsLedgerContribution<T> {
    pub id: String,
    pub order: f64,
    pub priority: f64,
    pub label: Option<SettingsSectionLabel>,
    pub payload: T,
}

impl<T> SettingsLedgerContribution<T> {
    pub fn new(id: impl Into<String>, payload: T) -> Self {
        Self {
            id: id.into(),
            order: 0.0,
            priority: 0.0,
            label: None,
            payload,
        }
    }

    pub fn order(mut self, order: f64) -> Self {
        self.order = order;
        self
    }

    pub fn priority(mut self, priority: f64) -> Self {
        self.priority = priority;
        self
    }

    pub fn label(mut self, label: impl Into<SettingsSectionLabel>) -> Self {
        self.label = Some(label.into());
        self
    }
}

struct StoredContribution<T> {
    id: String,
    order: f64,
    priority: f64,
    label: Option<SettingsSectionLabel>,
    payload: T,
    sequence: u64,
}

struct LedgerInner<T> {
    entries: BTreeMap<u64, StoredContribution<T>>,
    listeners: BTreeMap<u64, Listener>,
    version: u64,
    next_entry: u64,
    next_listener: u64,
    next_sequence: u64,
    row_cache: Option<(u64, u64, Rc<Vec<SettingsSectionRow>>)>,
}

impl<T> Default for LedgerInner<T> {
    fn default() -> Self {
        Self {
            entries: BTreeMap::new(),
            listeners: BTreeMap::new(),
            version: 0,
            next_entry: 0,
            next_listener: 0,
            next_sequence: 0,
            row_cache: None,
        }
    }
}

impl<T> LedgerInner<T> {
    fn bump(&mut self) {
        self.version += 1;
        self.row_cache = None;
    }
}

/// Exact object-layer semantics of a root-scoped list slot used by settings.
/// Clones share one foreground-owned ledger.
pub struct SettingsLedger<T> {
    inner: Rc<RefCell<LedgerInner<T>>>,
}

impl<T> Clone for SettingsLedger<T> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl<T: 'static> Default for SettingsLedger<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: 'static> SettingsLedger<T> {
    pub fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new(LedgerInner::default())),
        }
    }

    /// Register one contribution. The same id may exist at different
    /// priorities (slot shadowing); the exact id+priority cell is unique.
    pub fn register(
        &self,
        contribution: SettingsLedgerContribution<T>,
    ) -> Result<SettingsLedgerRegistration<T>, SettingsCompositionError> {
        check_id(&contribution.id)?;
        let entry_id =
            {
                let mut inner = self.inner.borrow_mut();
                if inner.entries.values().any(|entry| {
                    entry.id == contribution.id && entry.priority == contribution.priority
                }) {
                    return Err(SettingsCompositionError::DuplicateCell {
                        id: contribution.id,
                        priority: contribution.priority,
                    });
                }
                if inner.entries.len() >= MAX_SETTINGS_LEDGER_ENTRIES {
                    return Err(SettingsCompositionError::EntryBudget {
                        budget: MAX_SETTINGS_LEDGER_ENTRIES,
                    });
                }
                inner.next_entry += 1;
                inner.next_sequence += 1;
                let entry_id = inner.next_entry;
                let sequence = inner.next_sequence;
                inner.entries.insert(
                    entry_id,
                    StoredContribution {
                        id: contribution.id,
                        order: contribution.order,
                        priority: contribution.priority,
                        label: contribution.label,
                        payload: contribution.payload,
                        sequence,
                    },
                );
                inner.bump();
                entry_id
            };
        self.notify();
        Ok(SettingsLedgerRegistration {
            registry: Rc::downgrade(&self.inner),
            entry_id,
        })
    }

    fn unregister(&self, entry_id: u64) {
        let removed = {
            let mut inner = self.inner.borrow_mut();
            let removed = inner.entries.remove(&entry_id).is_some();
            if removed {
                inner.bump();
            }
            removed
        };
        if removed {
            self.notify();
        }
    }

    pub fn version(&self) -> u64 {
        self.inner.borrow().version
    }

    pub fn len(&self) -> usize {
        self.inner.borrow().entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Project rows using the oracle's two-step ordering: the slot ledger is
    /// priority then order sorted (stable), and the settings navigation then
    /// stable-sorts that projection by order. The effective tie order is
    /// therefore order, priority, registration sequence.
    pub fn rows(&self, presentation_revision: u64) -> Rc<Vec<SettingsSectionRow>> {
        {
            let inner = self.inner.borrow();
            if let Some((version, revision, rows)) = &inner.row_cache
                && *version == inner.version
                && *revision == presentation_revision
            {
                return rows.clone();
            }
        }
        let rows = {
            let inner = self.inner.borrow();
            let mut entries: Vec<_> = inner.entries.values().collect();
            entries.sort_by(|left, right| {
                oracle_number_order(left.priority, right.priority)
                    .then_with(|| oracle_number_order(left.order, right.order))
                    .then_with(|| left.sequence.cmp(&right.sequence))
            });
            let mut rows: Vec<_> = entries
                .into_iter()
                .map(|entry| SettingsSectionRow {
                    id: entry.id.clone(),
                    order: entry.order,
                    label: entry
                        .label
                        .as_ref()
                        .map(SettingsSectionLabel::resolve)
                        .unwrap_or_default(),
                })
                .collect();
            rows.sort_by(|left, right| oracle_number_order(left.order, right.order));
            Rc::new(rows)
        };
        let version = self.inner.borrow().version;
        self.inner.borrow_mut().row_cache = Some((version, presentation_revision, rows.clone()));
        rows
    }

    /// Access the shadowing winner for one id. Slot election chooses the
    /// first live cell in priority order; equal id+priority cells cannot exist.
    pub fn with_winner<R>(&self, id: &str, inspect: impl FnOnce(&T) -> R) -> Option<R> {
        let inner = self.inner.borrow();
        inner
            .entries
            .values()
            .filter(|entry| entry.id == id)
            .min_by(|left, right| {
                oracle_number_order(left.priority, right.priority)
                    .then_with(|| left.sequence.cmp(&right.sequence))
            })
            .map(|entry| inspect(&entry.payload))
    }

    pub fn winning_payload(&self, id: &str) -> Option<T>
    where
        T: Clone,
    {
        self.with_winner(id, Clone::clone)
    }

    /// Subscribe to ledger mutations. Notifications are synchronous, as slot
    /// ledger invalidations are in the oracle composition.
    pub fn subscribe(&self, listener: Listener) -> Result<Subscription, SettingsCompositionError> {
        let id = {
            let mut inner = self.inner.borrow_mut();
            if inner.listeners.len() >= MAX_SETTINGS_LEDGER_ENTRIES {
                return Err(SettingsCompositionError::ListenerBudget {
                    budget: MAX_SETTINGS_LEDGER_ENTRIES,
                });
            }
            inner.next_listener += 1;
            let id = inner.next_listener;
            inner.listeners.insert(id, listener);
            id
        };
        let registry = Rc::downgrade(&self.inner);
        Ok(Subscription::new(move || {
            if let Some(inner) = registry.upgrade() {
                inner.borrow_mut().listeners.remove(&id);
            }
        }))
    }

    fn notify(&self) {
        let listeners: Vec<_> = self.inner.borrow().listeners.values().cloned().collect();
        for listener in listeners {
            listener();
        }
    }
}

/// Live registration identity. Dropping it removes exactly that contribution.
#[must_use = "dropping this handle unregisters the settings contribution"]
pub struct SettingsLedgerRegistration<T: 'static> {
    registry: Weak<RefCell<LedgerInner<T>>>,
    entry_id: u64,
}

impl<T: 'static> Drop for SettingsLedgerRegistration<T> {
    fn drop(&mut self) {
        if let Some(inner) = self.registry.upgrade() {
            SettingsLedger { inner }.unregister(self.entry_id);
        }
    }
}

/// Modal visibility and requested section selection (`shell-store.ts`).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SettingsModalState {
    pub open: bool,
    pub active_id: Option<String>,
}

/// Observable settings dialog state with the oracle's complete mutation API.
pub struct SettingsModalStore {
    store: SnapshotStore<SettingsModalState>,
}

impl Default for SettingsModalStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SettingsModalStore {
    pub fn new() -> Self {
        Self {
            store: SnapshotStore::new(SettingsModalState::default()),
        }
    }

    pub fn get_snapshot(&self) -> Rc<SettingsModalState> {
        self.store.read()
    }

    pub fn subscribe(&self, listener: Listener) -> Subscription {
        self.store.subscribe(listener)
    }

    /// Show the shell without changing a previously requested section.
    pub fn open(&self) {
        self.update(|draft| draft.open = true);
    }

    /// Close and clear the requested section; reopening uses render-time fallback.
    pub fn close(&self) {
        self.update(|draft| {
            draft.open = false;
            draft.active_id = None;
        });
    }

    /// Select a section inside the already open panel. This deliberately does
    /// not open the modal, matching the oracle store action.
    pub fn select(&self, id: impl Into<String>) {
        let id = id.into();
        check_id(&id).unwrap_or_else(|error| panic!("{error}"));
        self.update(|draft| draft.active_id = Some(id.clone()));
    }

    /// Open the panel directly at one section.
    pub fn open_section(&self, id: impl Into<String>) {
        let id = id.into();
        check_id(&id).unwrap_or_else(|error| panic!("{error}"));
        self.update(|draft| {
            draft.active_id = Some(id.clone());
            draft.open = true;
        });
    }

    fn update(&self, mutate: impl FnOnce(&mut SettingsModalState)) {
        let before = self.store.read();
        let mut next = (*before).clone();
        mutate(&mut next);
        if next != *before {
            self.store.publish(next);
        }
    }
}

/// Render-time active-id resolution: an unregistered requested id falls back
/// to the first row, and an empty composition mounts nothing.
pub fn resolve_active_section<'a>(
    active_id: Option<&str>,
    rows: &'a [SettingsSectionRow],
) -> Option<&'a str> {
    if let Some(id) = active_id
        && rows.iter().any(|row| row.id == id)
    {
        return rows
            .iter()
            .find(|row| row.id == id)
            .map(|row| row.id.as_str());
    }
    rows.first().map(|row| row.id.as_str())
}

/// One active section winner plus the exact Factory caller props.
pub struct SettingsSectionMount<T> {
    pub payload: T,
    pub props: SettingsSectionViewProps,
}

/// Resolution of one navigation icon cell. A feature payload wins only when
/// its registration id exactly matches the section id; otherwise the shell
/// uses the oracle's known-id/gear fallback.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingsSectionIconResolution<I> {
    Contributed(I),
    Fallback(&'static str),
}

/// Complete renderer-independent modal composition. `S` is the feature-owned
/// section payload (normally an Rc factory); `I` is the independently
/// registered icon payload. The shell supplies chrome and close behavior.
pub struct SettingsModalComposition<S, I> {
    sections: SettingsLedger<S>,
    icons: SettingsLedger<I>,
    modal: SettingsModalStore,
}

impl<S: 'static, I: 'static> Default for SettingsModalComposition<S, I> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: 'static, I: 'static> SettingsModalComposition<S, I> {
    pub fn new() -> Self {
        Self {
            sections: SettingsLedger::new(),
            icons: SettingsLedger::new(),
            modal: SettingsModalStore::new(),
        }
    }

    pub fn sections(&self) -> &SettingsLedger<S> {
        &self.sections
    }

    pub fn icons(&self) -> &SettingsLedger<I> {
        &self.icons
    }

    pub fn modal(&self) -> &SettingsModalStore {
        &self.modal
    }

    pub fn rows(&self, presentation_revision: u64) -> Rc<Vec<SettingsSectionRow>> {
        self.sections.rows(presentation_revision)
    }

    pub fn active_id(&self, presentation_revision: u64) -> Option<String> {
        let rows = self.rows(presentation_revision);
        resolve_active_section(self.modal.get_snapshot().active_id.as_deref(), &rows)
            .map(str::to_owned)
    }

    /// Resolve the one section the open modal would mount. A duplicated nav id
    /// is mounted through slot shadowing: the lowest-priority live contribution
    /// wins, while duplicate rows remain visible exactly as the oracle ledger
    /// projection exposes them. A closed modal mounts nothing even when a
    /// dormant `select` action has stored a requested id.
    pub fn active_mount(
        &self,
        presentation_revision: u64,
        close: Action,
    ) -> Option<SettingsSectionMount<S>>
    where
        S: Clone,
    {
        if !self.modal.get_snapshot().open {
            return None;
        }
        let id = self.active_id(presentation_revision)?;
        let payload = self.sections.winning_payload(&id)?;
        Some(SettingsSectionMount {
            payload,
            props: SettingsSectionViewProps { id, close },
        })
    }

    /// Resolve the icon winner for a navigation cell, or the shell's known-id
    /// glyph fallback when no matching icon contribution exists. The returned
    /// payload remains responsible for consuming the owner props (`size` and
    /// `active`) when the renderer invokes it.
    pub fn resolve_icon(&self, id: &str) -> SettingsSectionIconResolution<I>
    where
        I: Clone,
    {
        self.icons
            .winning_payload(id)
            .map(SettingsSectionIconResolution::Contributed)
            .unwrap_or(SettingsSectionIconResolution::Fallback(
                fallback_settings_section_icon(id),
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn canonical_product_order_matches_oracle_registration_order() {
        let ledger = SettingsLedger::new();
        let registrations = vec![
            ledger
                .register(
                    SettingsLedgerContribution::new(REMOTE_CONNECTION_SECTION_ID, "remote")
                        .order(REMOTE_CONNECTION_SECTION_ORDER)
                        .label("Remote connection"),
                )
                .unwrap(),
            ledger
                .register(
                    SettingsLedgerContribution::new(AGENT_PRESETS_SECTION_ID, "presets")
                        .order(AGENT_PRESETS_SECTION_ORDER)
                        .label("Agent presets"),
                )
                .unwrap(),
            ledger
                .register(
                    SettingsLedgerContribution::new(PLUGINS_SECTION_ID, "plugins")
                        .order(PLUGINS_SECTION_ORDER)
                        .label("Plugins"),
                )
                .unwrap(),
            ledger
                .register(
                    SettingsLedgerContribution::new(MODELS_SECTION_ID, "models")
                        .order(MODELS_SECTION_ORDER)
                        .label("Models"),
                )
                .unwrap(),
            ledger
                .register(
                    SettingsLedgerContribution::new(GENERAL_SECTION_ID, "general")
                        .order(GENERAL_SECTION_ORDER)
                        .label("General"),
                )
                .unwrap(),
            ledger
                .register(
                    SettingsLedgerContribution::new(ACCOUNT_SECTION_ID, "account")
                        .order(ACCOUNT_SECTION_ORDER)
                        .label("Account"),
                )
                .unwrap(),
        ];
        let projected = ledger.rows(0);
        let ids: Vec<_> = projected.iter().map(|row| row.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                ACCOUNT_SECTION_ID,
                GENERAL_SECTION_ID,
                MODELS_SECTION_ID,
                PLUGINS_SECTION_ID,
                AGENT_PRESETS_SECTION_ID,
                REMOTE_CONNECTION_SECTION_ID,
            ]
        );
        drop(registrations);
        assert!(ledger.rows(0).is_empty());
    }

    #[test]
    fn list_slot_ordering_shadowing_and_duplicates_match_the_oracle() {
        let ledger = SettingsLedger::new();
        let _shadowed = ledger
            .register(
                SettingsLedgerContribution::new("dup", "shadowed")
                    .priority(10.0)
                    .label("shadowed"),
            )
            .unwrap();
        let _winner = ledger
            .register(
                SettingsLedgerContribution::new("dup", "winner")
                    .priority(-1.0)
                    .label("winner"),
            )
            .unwrap();
        let _late = ledger
            .register(SettingsLedgerContribution::new("same", "late").priority(10.0))
            .unwrap();
        let _early = ledger
            .register(
                SettingsLedgerContribution::new("first", "first")
                    .order(-1.0)
                    .priority(99.0),
            )
            .unwrap();
        let duplicate =
            ledger.register(SettingsLedgerContribution::new("dup", "illegal").priority(10.0));
        assert_eq!(
            duplicate.err(),
            Some(SettingsCompositionError::DuplicateCell {
                id: "dup".into(),
                priority: 10.0,
            })
        );
        assert_eq!(ledger.winning_payload("dup"), Some("winner"));
        let rows = ledger.rows(0);
        let ids: Vec<_> = rows.iter().map(|row| row.id.as_str()).collect();
        assert_eq!(ids, ["first", "dup", "dup", "same"]);
        assert_eq!(rows[1].label, "winner");
        assert_eq!(rows[2].label, "shadowed");
    }

    #[test]
    fn modal_store_matches_shell_store_actions_and_only_publishes_changes() {
        let store = SettingsModalStore::new();
        let notifications = Rc::new(Cell::new(0));
        let _watch = store.subscribe({
            let notifications = notifications.clone();
            Rc::new(move || notifications.set(notifications.get() + 1))
        });
        assert_eq!(
            store.get_snapshot().as_ref(),
            &SettingsModalState::default()
        );
        store.open();
        store.open();
        assert!(store.get_snapshot().open);
        assert_eq!(notifications.get(), 1);
        store.select("models");
        assert!(store.get_snapshot().open);
        assert_eq!(store.get_snapshot().active_id.as_deref(), Some("models"));
        store.close();
        assert_eq!(
            store.get_snapshot().as_ref(),
            &SettingsModalState::default()
        );
        store.select("plugins");
        assert!(!store.get_snapshot().open);
        assert_eq!(store.get_snapshot().active_id.as_deref(), Some("plugins"));
        store.open_section(GENERAL_SECTION_ID);
        assert!(store.get_snapshot().open);
        assert_eq!(
            store.get_snapshot().active_id.as_deref(),
            Some(GENERAL_SECTION_ID)
        );
        assert_eq!(notifications.get(), 5);
    }

    #[test]
    fn active_section_falls_back_and_mounts_the_shadowing_winner() {
        let composition = SettingsModalComposition::<String, String>::new();
        assert!(composition.active_id(0).is_none());
        let close_calls = Rc::new(Cell::new(0));
        let close: Action = Rc::new({
            let close_calls = close_calls.clone();
            move || close_calls.set(close_calls.get() + 1)
        });
        let _general = composition
            .sections()
            .register(
                SettingsLedgerContribution::new(GENERAL_SECTION_ID, "general-payload".to_owned())
                    .order(GENERAL_SECTION_ORDER),
            )
            .unwrap();
        let _models_shadowed = composition
            .sections()
            .register(
                SettingsLedgerContribution::new(MODELS_SECTION_ID, "shadowed".to_owned())
                    .order(MODELS_SECTION_ORDER)
                    .priority(5.0),
            )
            .unwrap();
        let _models = composition
            .sections()
            .register(
                SettingsLedgerContribution::new(MODELS_SECTION_ID, "models-payload".to_owned())
                    .order(MODELS_SECTION_ORDER)
                    .priority(-5.0),
            )
            .unwrap();
        assert_eq!(
            composition.active_id(0).as_deref(),
            Some(GENERAL_SECTION_ID)
        );
        composition.modal().select("removed");
        assert_eq!(
            composition.active_id(0).as_deref(),
            Some(GENERAL_SECTION_ID)
        );
        composition.modal().select(MODELS_SECTION_ID);
        assert!(composition.active_mount(0, close.clone()).is_none());
        composition.modal().open();
        let mount = composition.active_mount(0, close).unwrap();
        assert_eq!(mount.payload, "models-payload");
        assert_eq!(mount.props.id, MODELS_SECTION_ID);
        (mount.props.close)();
        assert_eq!(close_calls.get(), 1);
    }

    #[test]
    fn row_snapshots_are_cached_by_ledger_and_presentation_revision() {
        let ledger = SettingsLedger::new();
        let locale = Rc::new(Cell::new("General"));
        let _registration = ledger
            .register(
                SettingsLedgerContribution::new(GENERAL_SECTION_ID, ()).label(
                    SettingsSectionLabel::Dynamic(Rc::new({
                        let locale = locale.clone();
                        move || locale.get().to_owned()
                    })),
                ),
            )
            .unwrap();
        let first = ledger.rows(1);
        assert!(Rc::ptr_eq(&first, &ledger.rows(1)));
        locale.set("通用");
        let localized = ledger.rows(2);
        assert!(!Rc::ptr_eq(&first, &localized));
        assert_eq!(localized[0].label, "通用");
        assert!(Rc::ptr_eq(&localized, &ledger.rows(2)));
    }

    #[test]
    fn labels_obey_the_byte_budget_at_unicode_boundaries() {
        let label = SettingsSectionLabel::Owned(format!("{}é", "a".repeat(1023)));
        let resolved = label.resolve();
        assert_eq!(resolved.len(), 1023);
        assert!(resolved.ends_with('a'));
    }

    #[test]
    fn fallback_icons_match_settings_root() {
        assert_eq!(
            fallback_settings_section_icon(ACCOUNT_SECTION_ID),
            "user-outline"
        );
        assert_eq!(
            fallback_settings_section_icon(MODELS_SECTION_ID),
            "data-outline"
        );
        assert_eq!(
            fallback_settings_section_icon(AGENT_PRESETS_SECTION_ID),
            "agent-preset-outline"
        );
        assert_eq!(
            fallback_settings_section_icon(PLUGINS_SECTION_ID),
            "personalization-outline"
        );
        assert_eq!(
            fallback_settings_section_icon("archived-sessions"),
            "archive-outline"
        );
        assert_eq!(
            fallback_settings_section_icon(REMOTE_CONNECTION_SECTION_ID),
            "remote-connection-outline"
        );
        assert_eq!(
            fallback_settings_section_icon("unknown"),
            "settings-outline"
        );
    }

    #[test]
    fn every_canonical_section_resolves_as_the_single_active_mount() {
        let composition = SettingsModalComposition::<String, String>::new();
        let sections = [
            (ACCOUNT_SECTION_ID, ACCOUNT_SECTION_ORDER),
            (GENERAL_SECTION_ID, GENERAL_SECTION_ORDER),
            (MODELS_SECTION_ID, MODELS_SECTION_ORDER),
            (PLUGINS_SECTION_ID, PLUGINS_SECTION_ORDER),
            (AGENT_PRESETS_SECTION_ID, AGENT_PRESETS_SECTION_ORDER),
            (
                REMOTE_CONNECTION_SECTION_ID,
                REMOTE_CONNECTION_SECTION_ORDER,
            ),
        ];
        let _registrations: Vec<_> = sections
            .iter()
            .map(|(id, order)| {
                composition
                    .sections()
                    .register(
                        SettingsLedgerContribution::new(*id, format!("{id}-payload"))
                            .order(*order)
                            .label(*id),
                    )
                    .unwrap()
            })
            .collect();
        let close: Action = Rc::new(|| {});
        for (id, _) in sections {
            composition.modal().open_section(id);
            let mount = composition.active_mount(0, close.clone()).unwrap();
            assert_eq!(mount.props.id, id);
            assert_eq!(mount.payload, format!("{id}-payload"));
        }
    }

    #[test]
    fn exact_id_icon_contributions_shadow_fallbacks_by_priority() {
        let composition = SettingsModalComposition::<(), String>::new();
        let _fallback_use = composition
            .icons()
            .register(SettingsLedgerContribution::new(
                MODELS_SECTION_ID,
                "contributed".to_owned(),
            ))
            .unwrap();
        assert_eq!(
            composition.resolve_icon(MODELS_SECTION_ID),
            SettingsSectionIconResolution::Contributed("contributed".to_owned())
        );
        assert_eq!(
            composition.resolve_icon(GENERAL_SECTION_ID),
            SettingsSectionIconResolution::Fallback("settings-outline")
        );
    }

    #[test]
    fn oracle_settings_navigation_has_no_search_surface() {
        assert!(!SETTINGS_NAVIGATION_SEARCH_ENABLED);
        let state = SettingsModalState::default();
        assert!(state.active_id.is_none());
    }
}
