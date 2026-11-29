use super::{
    Listener, RemoteFailure, SettingsDescribeView, SettingsNamespaceView, SettingsRemote, Spawn,
    Subscription, observable::SnapshotStore,
};
use dsh_prelude::futures::{
    FutureExt,
    future::{LocalBoxFuture, Shared, ready},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

/// State of the shared Host describe read.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MirrorStatus {
    Idle,
    Loading,
    Ready,
}

/// Structural ceiling for one mirrored Host document. The ceiling is far
/// above the shipped composition and turns a faulty Host answer into a visible
/// mirror error rather than unbounded resident growth.
pub const MAX_MIRRORED_SETTINGS_NAMESPACES: usize = 256;
pub const MAX_MIRRORED_NAMESPACE_BYTES: usize = 256;
pub const SETTINGS_NAMESPACE_BUDGET_ERROR: &str =
    "settings describe namespace memory budget exceeded";

/// Last good Host document. Rows have stable identity across unrelated writes.
#[derive(Clone, Debug)]
pub struct MirroredDocument {
    pub namespaces: Vec<Rc<SettingsNamespaceView>>,
    pub writable: bool,
    pub has_document: bool,
}

impl TryFrom<SettingsDescribeView> for MirroredDocument {
    type Error = String;

    fn try_from(view: SettingsDescribeView) -> Result<Self, Self::Error> {
        if view.namespaces.len() > MAX_MIRRORED_SETTINGS_NAMESPACES
            || view
                .namespaces
                .iter()
                .any(|row| row.ns.len() > MAX_MIRRORED_NAMESPACE_BYTES)
        {
            return Err(SETTINGS_NAMESPACE_BUDGET_ERROR.to_owned());
        }
        Ok(Self {
            namespaces: view.namespaces.into_iter().map(Rc::new).collect(),
            writable: view.writable,
            has_document: view.has_document,
        })
    }
}

#[derive(Clone, Debug)]
pub struct SettingsMirrorSnapshot {
    pub status: MirrorStatus,
    pub view: Option<Rc<MirroredDocument>>,
    pub error: Option<String>,
}

type Read = Shared<LocalBoxFuture<'static, ()>>;

struct Mirror {
    store: SnapshotStore<SettingsMirrorSnapshot>,
    remote: Rc<dyn SettingsRemote>,
    spawn: Spawn,
    in_flight: RefCell<Option<Read>>,
    rerun: Cell<bool>,
    generation: Cell<u64>,
}

/// Owns the single settings.describe reader and the invalidation path.
#[derive(Clone)]
pub struct SettingsDescribeMirror(Rc<Mirror>);

/// Consumer face of the mirror; invalidation reads belong to the owning plugin.
#[derive(Clone)]
pub struct SettingsDescribeFace(SettingsDescribeMirror);

impl SettingsDescribeFace {
    pub fn get_snapshot(&self) -> Rc<SettingsMirrorSnapshot> {
        self.0.get_snapshot()
    }
    pub fn subscribe(&self, listener: Listener) -> Subscription {
        self.0.subscribe(listener)
    }
    pub fn ensure(&self) -> LocalBoxFuture<'static, ()> {
        self.0.ensure()
    }
    pub fn accept_view(&self, view: SettingsNamespaceView) {
        self.0.accept_view(view);
    }
}

impl SettingsDescribeMirror {
    /// Initialize the client mirror without making a read.
    pub fn new(remote: Rc<dyn SettingsRemote>, spawn: Spawn) -> Self {
        Self(Rc::new(Mirror {
            store: SnapshotStore::new(SettingsMirrorSnapshot {
                status: MirrorStatus::Idle,
                view: None,
                error: None,
            }),
            remote,
            spawn,
            in_flight: RefCell::new(None),
            rerun: Cell::new(false),
            generation: Cell::new(0),
        }))
    }

    pub fn face(&self) -> SettingsDescribeFace {
        SettingsDescribeFace(self.clone())
    }
    pub fn get_snapshot(&self) -> Rc<SettingsMirrorSnapshot> {
        self.0.store.read()
    }
    pub fn subscribe(&self, listener: Listener) -> Subscription {
        self.0.store.subscribe(listener)
    }

    pub fn namespace(&self, ns: &str) -> Option<Rc<SettingsNamespaceView>> {
        self.get_snapshot()
            .view
            .as_ref()?
            .namespaces
            .iter()
            .find(|row| row.ns == ns)
            .cloned()
    }

    /// Read only from idle; join an existing read without marking another refresh.
    pub fn ensure(&self) -> LocalBoxFuture<'static, ()> {
        let existing = self.0.in_flight.borrow().clone();
        if let Some(read) = existing {
            return read.boxed_local();
        }
        if self.get_snapshot().status == MirrorStatus::Idle {
            return self.load();
        }
        ready(()).boxed_local()
    }

    /// Refresh once. If already reading, coalesce invalidations into a rerun.
    pub fn load(&self) -> LocalBoxFuture<'static, ()> {
        if let Some(read) = self.0.in_flight.borrow().clone() {
            self.0.rerun.set(true);
            return read.boxed_local();
        }
        let this = self.clone();
        let read = async move { this.run().await }.boxed_local().shared();
        self.0.in_flight.replace(Some(read.clone()));
        (self.0.spawn)(read.clone().boxed_local());
        read.boxed_local()
    }

    /// Replace matching rows in place (or append), fencing off older reads.
    /// A write answer does not invent a partial document before the first read.
    pub fn accept_view(&self, view: SettingsNamespaceView) {
        self.advance_generation();
        if self.0.in_flight.borrow().is_some() {
            self.0.rerun.set(true);
        }
        let before = self.get_snapshot();
        let Some(document) = &before.view else {
            return;
        };
        let view = Rc::new(view);
        let mut document = (**document).clone();
        let mut found = false;
        for row in &mut document.namespaces {
            if row.ns == view.ns {
                *row = view.clone();
                found = true;
            }
        }
        if !found {
            if document.namespaces.len() >= MAX_MIRRORED_SETTINGS_NAMESPACES
                || view.ns.len() > MAX_MIRRORED_NAMESPACE_BYTES
            {
                self.0.store.publish(SettingsMirrorSnapshot {
                    error: Some(SETTINGS_NAMESPACE_BUDGET_ERROR.to_owned()),
                    ..(*before).clone()
                });
                return;
            }
            document.namespaces.push(view);
        }
        self.0.store.publish(SettingsMirrorSnapshot {
            view: Some(Rc::new(document)),
            ..(*before).clone()
        });
    }

    fn advance_generation(&self) -> u64 {
        let generation = self.0.generation.get() + 1;
        self.0.generation.set(generation);
        generation
    }

    async fn run(self) {
        struct ReleaseSlot<'a>(&'a RefCell<Option<Read>>);
        impl Drop for ReleaseSlot<'_> {
            fn drop(&mut self) {
                self.0.replace(None);
            }
        }
        let _release = ReleaseSlot(&self.0.in_flight);
        loop {
            let before = self.get_snapshot();
            if before.status == MirrorStatus::Idle {
                self.0.store.publish(SettingsMirrorSnapshot {
                    status: MirrorStatus::Loading,
                    ..(*before).clone()
                });
            }
            self.0.rerun.set(false);
            let generation = self.advance_generation();
            let outcome = self
                .0
                .remote
                .describe()
                .await
                .map_err(RemoteFailure::message)
                .and_then(MirroredDocument::try_from);
            if generation == self.0.generation.get() {
                let snapshot = match outcome {
                    Ok(document) => SettingsMirrorSnapshot {
                        status: MirrorStatus::Ready,
                        view: Some(Rc::new(document)),
                        error: None,
                    },
                    Err(error) => {
                        let held = self.get_snapshot();
                        SettingsMirrorSnapshot {
                            status: if held.view.is_some() {
                                MirrorStatus::Ready
                            } else {
                                MirrorStatus::Idle
                            },
                            view: held.view.clone(),
                            error: Some(error),
                        }
                    }
                };
                self.0.store.publish(snapshot);
            }
            if !self.0.rerun.get() {
                break;
            }
        }
    }
}
