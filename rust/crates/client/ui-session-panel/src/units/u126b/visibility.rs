//! Session panel visibility (`visibility.ts`): persisted docking preference,
//! transient at-most-one overlay, dock probes, and exact publication semantics.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use dsh_client_store::cell::SnapshotStore;
use dsh_prelude::serde_json::{self, Value};

/// localStorage key of the docking preference.
pub const PINNED_STORAGE_KEY: &str = "dsh.sessionPanel.pinned";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SessionPanelPresentation {
    Docked,
    Overlay,
    Hidden,
}

impl SessionPanelPresentation {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Docked => "docked",
            Self::Overlay => "overlay",
            Self::Hidden => "hidden",
        }
    }

    pub const fn is_hidden(self) -> bool {
        matches!(self, Self::Hidden)
    }
}

/// Shared visibility snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionPanelVisibility {
    pub pinned: bool,
    pub overlay: Option<String>,
}

/// Decide how the panel shows for one Session.
pub fn presentation_of(
    fits: bool,
    visibility: &SessionPanelVisibility,
    session_id: &str,
) -> SessionPanelPresentation {
    if fits {
        return if visibility.pinned {
            SessionPanelPresentation::Docked
        } else {
            SessionPanelPresentation::Hidden
        };
    }
    if visibility.overlay.as_deref() == Some(session_id) {
        SessionPanelPresentation::Overlay
    } else {
        SessionPanelPresentation::Hidden
    }
}

type Listeners = Rc<RefCell<BTreeMap<u64, Rc<dyn Fn()>>>>;

fn publish(listeners: &Listeners) {
    for listener in listeners.borrow().values() {
        listener();
    }
}

fn subscribe(listeners: &Listeners, listener: Rc<dyn Fn()>) -> impl FnOnce() {
    let id = {
        let mut all = listeners.borrow_mut();
        let id = all.keys().next_back().map_or(0, |id| id + 1);
        all.insert(id, listener);
        id
    };
    let listeners = Rc::clone(listeners);
    move || {
        listeners.borrow_mut().remove(&id);
    }
}

/// Observable combined visibility. Its `Rc` snapshot identity is stable until
/// either member changes, matching the oracle's `useSyncExternalStore` face.
pub struct VisibilityObservable {
    pinned: SnapshotStore<bool>,
    overlay: SnapshotStore<Option<String>>,
    current: Rc<RefCell<Rc<SessionPanelVisibility>>>,
    listeners: Listeners,
}

impl Clone for VisibilityObservable {
    fn clone(&self) -> Self {
        Self {
            pinned: self.pinned.clone(),
            overlay: self.overlay.clone(),
            current: Rc::clone(&self.current),
            listeners: Rc::clone(&self.listeners),
        }
    }
}

impl VisibilityObservable {
    pub fn get_snapshot(&self) -> Rc<SessionPanelVisibility> {
        let pinned = self.pinned.get();
        let overlay = self.overlay.get();
        let mut current = self.current.borrow_mut();
        if current.pinned != pinned || current.overlay != overlay {
            *current = Rc::new(SessionPanelVisibility { pinned, overlay });
        }
        Rc::clone(&current)
    }

    pub fn subscribe(&self, listener: Rc<dyn Fn()>) -> impl FnOnce() {
        subscribe(&self.listeners, listener)
    }
}

/// Visibility shared by every Session's toggle and panel, and whether each
/// mounted panel and each Session has room to dock. A probe at least 1px wide
/// has room; a Session has room while any of its probes does. Detaching the
/// last probe withdraws the Session, and the open overlay closes as soon as
/// its Session either gains room or no Chat View shows it any longer.
pub struct SessionPanelState {
    pinned: SnapshotStore<bool>,
    overlay: SnapshotStore<Option<String>>,
    room: SnapshotStore<Rc<BTreeMap<String, bool>>>,
    fits: SnapshotStore<Rc<BTreeMap<String, bool>>>,
    owners: BTreeMap<String, String>,
    visibility_current: Rc<RefCell<Rc<SessionPanelVisibility>>>,
    visibility_listeners: Listeners,
    persist_pinned: Option<Rc<dyn Fn(&str)>>,
    disposed: bool,
}

impl Default for SessionPanelState {
    fn default() -> Self {
        Self::restore(None, None)
    }
}

impl SessionPanelState {
    /// Restore the persisted value. Exactly JSON `false` unpins; every other
    /// value, including invalid JSON and JSON strings, keeps the default true.
    pub fn restore(stored: Option<&Value>, persist_pinned: Option<Rc<dyn Fn(&str)>>) -> Self {
        let pinned = !matches!(stored, Some(Value::Bool(false)));
        let initial = Rc::new(SessionPanelVisibility {
            pinned,
            overlay: None,
        });
        Self {
            pinned: SnapshotStore::new(pinned),
            overlay: SnapshotStore::new(None),
            room: SnapshotStore::new(Rc::new(BTreeMap::new())),
            fits: SnapshotStore::new(Rc::new(BTreeMap::new())),
            owners: BTreeMap::new(),
            visibility_current: Rc::new(RefCell::new(initial)),
            visibility_listeners: Rc::default(),
            persist_pinned,
            disposed: false,
        }
    }

    /// Compatibility constructor for hosts that expose only the decoded boolean.
    pub fn restore_pinned(stored_false: bool) -> Self {
        Self::restore(Some(&Value::Bool(!stored_false)), None)
    }

    pub fn visibility(&self) -> VisibilityObservable {
        VisibilityObservable {
            pinned: self.pinned.clone(),
            overlay: self.overlay.clone(),
            current: Rc::clone(&self.visibility_current),
            listeners: Rc::clone(&self.visibility_listeners),
        }
    }

    pub fn visibility_snapshot(&self) -> SessionPanelVisibility {
        SessionPanelVisibility {
            pinned: self.pinned.get(),
            overlay: self.overlay.get(),
        }
    }

    /// Whether each Session with a mounted panel has room to dock it.
    pub fn dockable(&self) -> Rc<BTreeMap<String, bool>> {
        self.room.get()
    }

    /// Whether each attached probe's gutter holds the docked panel.
    pub fn probes(&self) -> Rc<BTreeMap<String, bool>> {
        self.fits.get()
    }

    pub fn subscribe_dockable(&self, listener: Rc<dyn Fn()>) -> impl FnOnce() {
        self.room.subscribe(listener)
    }

    pub fn subscribe_probes(&self, listener: Rc<dyn Fn()>) -> impl FnOnce() {
        self.fits.subscribe(listener)
    }

    /// Attach a probe. It enters without room, exactly as a browser probe does
    /// before the first resize observation (or permanently when no observer exists).
    pub fn attach_probe(&mut self, session_id: &str, probe: &str) {
        if self
            .owners
            .get(probe)
            .is_some_and(|owner| owner != session_id)
        {
            self.detach_probe(probe);
        }
        self.report(Some(session_id), probe, Some(false));
    }

    /// Record one probe width; widths at least 1px have room.
    pub fn set_probe_width(&mut self, probe: &str, width: f32) {
        if !self.owners.contains_key(probe) {
            return;
        }
        self.report(None, probe, Some(width >= 1.0));
    }

    /// Withdraw a probe. Repeated detachment is a no-op, as in the browser ref lifecycle.
    pub fn detach_probe(&mut self, probe: &str) {
        self.report(None, probe, None);
    }

    /// Show or hide the panel from a Session's toggle. With room to dock this
    /// flips and persists the docking preference and closes any overlay;
    /// otherwise it opens or closes the Session's overlay. No effect while no
    /// Chat View shows the Session.
    pub fn toggle(&mut self, session_id: &str) {
        let Some(dockable) = self.room.get().get(session_id).copied() else {
            return;
        };
        if dockable {
            let pinned = !self.pinned.get();
            self.pinned.set(pinned);
            if let Some(persist) = &self.persist_pinned {
                persist(&serde_json::to_string(&pinned).unwrap_or_else(|_| "true".into()));
            }
            self.set_overlay(None);
        } else {
            let close = self.overlay.get().as_deref() == Some(session_id);
            self.set_overlay((!close).then(|| session_id.to_owned()));
        }
        publish(&self.visibility_listeners);
    }

    /// Close a Session's overlay; another Session's overlay stays open.
    pub fn close_overlay(&mut self, session_id: &str) {
        if self.overlay.get().as_deref() == Some(session_id) {
            self.set_overlay(None);
            publish(&self.visibility_listeners);
        }
    }

    /// Stop following the open overlay and withdraw every attached probe.
    /// The overlay snapshot intentionally remains as it was, matching dispose.
    pub fn dispose(&mut self) {
        if self.disposed {
            return;
        }
        self.disposed = true;
        let probes = self.owners.keys().cloned().collect::<Vec<_>>();
        for probe in probes {
            self.report(None, &probe, None);
        }
    }

    fn set_overlay(&mut self, overlay: Option<String>) {
        if self.overlay.get() != overlay {
            self.overlay.set(overlay);
        }
    }

    /// Record one probe's room, or its withdrawal, publishing only what changed.
    fn report(&mut self, session_override: Option<&str>, probe: &str, dockable: Option<bool>) {
        let old_owner = self.owners.get(probe).cloned();
        let session_id = session_override.map(str::to_owned).or(old_owner.clone());
        let Some(session_id) = session_id else {
            return;
        };

        let old_fits = self.fits.get();
        if old_fits.get(probe).copied() != dockable {
            let mut next = (*old_fits).clone();
            match dockable {
                Some(value) => {
                    next.insert(probe.to_owned(), value);
                    self.owners.insert(probe.to_owned(), session_id.clone());
                }
                None => {
                    next.remove(probe);
                    self.owners.remove(probe);
                }
            }
            self.fits.set(Rc::new(next));
        }

        let fits = self.fits.get();
        let mut any = None;
        for (id, owner) in &self.owners {
            if owner == &session_id {
                any = Some(any == Some(true) || fits.get(id).copied() == Some(true));
            }
        }
        let old_room = self.room.get();
        if old_room.get(&session_id).copied() == any {
            return;
        }
        let mut next = (*old_room).clone();
        match any {
            Some(value) => {
                next.insert(session_id.clone(), value);
            }
            None => {
                next.remove(&session_id);
            }
        }
        self.room.set(Rc::new(next));

        // `setOverlay` follows only the open overlay's room. Disposal first stops
        // following, so withdrawing probes during dispose must not close it.
        if !self.disposed
            && self.overlay.get().as_deref() == Some(session_id.as_str())
            && any != Some(false)
        {
            self.set_overlay(None);
            publish(&self.visibility_listeners);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_with_two() -> SessionPanelState {
        let mut state = SessionPanelState::default();
        state.attach_probe("a", "pa");
        state.attach_probe("b", "pb");
        state
    }

    #[test]
    fn presentation_matrix() {
        let a = "a";
        for (fits, pinned, overlay, expected) in [
            (true, true, None, SessionPanelPresentation::Docked),
            (true, true, Some(a), SessionPanelPresentation::Docked),
            (true, false, None, SessionPanelPresentation::Hidden),
            (false, true, Some(a), SessionPanelPresentation::Overlay),
            (false, false, Some(a), SessionPanelPresentation::Overlay),
            (false, true, None, SessionPanelPresentation::Hidden),
        ] {
            let visibility = SessionPanelVisibility {
                pinned,
                overlay: overlay.map(str::to_owned),
            };
            assert_eq!(presentation_of(fits, &visibility, a), expected);
        }
    }

    #[test]
    fn any_probe_gives_room_and_last_detach_withdraws_session() {
        let mut state = SessionPanelState::default();
        state.attach_probe("a", "main");
        state.set_probe_width("main", 1.0);
        state.attach_probe("a", "embedded");
        assert_eq!(state.dockable().get("a"), Some(&true));
        state.detach_probe("main");
        assert_eq!(state.dockable().get("a"), Some(&false));
        state.set_probe_width("embedded", 1.0);
        assert_eq!(state.dockable().get("a"), Some(&true));
        state.detach_probe("embedded");
        assert!(!state.dockable().contains_key("a"));
        let before = state.probes();
        state.detach_probe("embedded");
        assert!(Rc::ptr_eq(&before, &state.probes()));
    }

    #[test]
    fn publishes_only_flips() {
        let mut state = SessionPanelState::default();
        state.attach_probe("a", "main");
        state.set_probe_width("main", 1.0);
        let probes = state.probes();
        let dockable = state.dockable();
        state.set_probe_width("main", 1.0);
        assert!(Rc::ptr_eq(&probes, &state.probes()));
        assert!(Rc::ptr_eq(&dockable, &state.dockable()));
    }

    #[test]
    fn reattaching_a_probe_moves_the_toggle_to_the_new_session() {
        let mut state = SessionPanelState::default();
        state.attach_probe("a", "main");
        state.toggle("a");
        state.attach_probe("b", "main");
        assert_eq!(state.visibility_snapshot().overlay, None);
        assert!(!state.dockable().contains_key("a"));
        assert_eq!(state.dockable().get("b"), Some(&false));
        state.toggle("b");
        assert_eq!(state.visibility_snapshot().overlay.as_deref(), Some("b"));
    }

    #[test]
    fn toggle_opens_at_most_one_overlay_without_touching_pin() {
        let mut state = state_with_two();
        state.toggle("a");
        state.toggle("b");
        let visibility = state.visibility_snapshot();
        assert!(visibility.pinned);
        assert_eq!(visibility.overlay.as_deref(), Some("b"));
        state.close_overlay("a");
        assert_eq!(state.visibility_snapshot().overlay.as_deref(), Some("b"));
        state.toggle("b");
        assert_eq!(state.visibility_snapshot().overlay, None);
    }

    #[test]
    fn room_closes_overlay_once_without_reopening() {
        let mut state = state_with_two();
        state.toggle("a");
        state.set_probe_width("pa", 1.0);
        assert_eq!(state.visibility_snapshot().overlay, None);
        state.set_probe_width("pa", 0.0);
        assert_eq!(
            presentation_of(false, &state.visibility_snapshot(), "a"),
            SessionPanelPresentation::Hidden
        );
    }

    #[test]
    fn losing_chat_view_closes_overlay_but_dispose_does_not() {
        let mut state = state_with_two();
        state.toggle("a");
        state.detach_probe("pa");
        assert_eq!(state.visibility_snapshot().overlay, None);
        state.toggle("b");
        state.dispose();
        assert!(!state.dockable().contains_key("b"));
        assert_eq!(state.visibility_snapshot().overlay.as_deref(), Some("b"));
    }

    #[test]
    fn docked_toggle_persists_canonical_json_boolean() {
        let persisted = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&persisted);
        let mut state = SessionPanelState::restore(
            Some(&Value::Bool(true)),
            Some(Rc::new(move |value| {
                sink.borrow_mut().push(value.to_owned())
            })),
        );
        state.attach_probe("a", "pa");
        state.set_probe_width("pa", 1.0);
        state.toggle("a");
        assert!(!state.visibility_snapshot().pinned);
        assert_eq!(persisted.borrow().as_slice(), ["false"]);
    }

    #[test]
    fn only_exact_false_unpins() {
        assert!(
            SessionPanelState::restore(Some(&Value::String("yes".into())), None)
                .visibility_snapshot()
                .pinned
        );
        assert!(
            !SessionPanelState::restore(Some(&Value::Bool(false)), None)
                .visibility_snapshot()
                .pinned
        );
    }

    #[test]
    fn visibility_snapshot_identity_is_stable() {
        let state = state_with_two();
        let observable = state.visibility();
        let first = observable.get_snapshot();
        assert!(Rc::ptr_eq(&first, &observable.get_snapshot()));
    }
}
