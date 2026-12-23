//! Host desktop availability, file associations, and open/reveal actions over the Session Remote.
//!
//! The desktop answer is read once per page; a failed read renders no control.
//! Association answers are recorded per association class so menus can show
//! them without waiting for the Host.

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    rc::Rc,
};

use dsh_client_store::cell::SnapshotStore;
use dsh_prelude::futures::future::{AbortHandle, Abortable, LocalBoxFuture};

use super::outcome::{OpenInAppOutcome, OpenInAppPathFailure};

/// `SessionWorkspacePathApplication`: one registered handler of a Host path class.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkspacePathApplication {
    pub id: String,
    pub name: String,
    /// Whether the OS marks this handler as the class default.
    pub default: bool,
    /// Data URL of the bundle icon, or none.
    pub icon: Option<String>,
}

/// `RemoteResult<T>` flattened: `Ok(Some(value))` is an acknowledged answer,
/// `Ok(None)` a Host refusal (`result.ok === false`), `Err` a carrier
/// rejection. The oracle treats refusal and rejection identically at every
/// consumer; the distinction stays here so integrators can log carriers.
pub type RemoteAnswer<T> = Result<Option<T>, ()>;

/// CROSS-LANE FACADE: the slice of the Client Remote the path actions call
/// (`OpenInAppPathRemote`). Integrators bind this to the native
/// `remote.session` port of the session-controller lane.
pub trait OpenInAppPathRemote {
    /// Whether the Host can hand a workspace path to a native desktop.
    fn can_open_workspace_path(&self) -> LocalBoxFuture<'static, RemoteAnswer<bool>>;
    /// Current registered file handlers and their default selection.
    fn workspace_path_applications(
        &self,
        path: &str,
    ) -> LocalBoxFuture<'static, RemoteAnswer<Vec<WorkspacePathApplication>>>;
    /// Open one Host path in its default application, or reveal it in the file manager.
    fn open_workspace_path(
        &self,
        request: OpenWorkspacePathRequest,
    ) -> LocalBoxFuture<'static, RemoteAnswer<()>>;
}

/// `SessionOpenWorkspacePathRequest` wire body.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OpenWorkspacePathRequest {
    pub path: String,
    /// `'open' | 'reveal'`; absent means open in the serialized wire form.
    pub action: Option<OpenInAppPathAction>,
    /// Registered application path for an explicit open.
    pub application: Option<String>,
}

/// What a path gesture asks of the Host desktop.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OpenInAppPathAction {
    Open,
    Reveal,
}

impl OpenInAppPathAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Reveal => "reveal",
        }
    }
}

/// Name the association class of a Host path: desktops look handlers up by the
/// final name extension, so files sharing it share one answer; a name without
/// one (`Makefile`, `.env`) is its own class.
pub fn association_key(path: &str) -> String {
    let split = path.rfind(['/', '\\']).map_or(0, |index| index + 1);
    let name = &path[split..];
    match name.rfind('.') {
        Some(dot) if dot > 0 && dot < name.len() - 1 => format!("extension:{}", &name[dot..]),
        _ => format!("path:{path}"),
    }
}

/// Equal answers keep the published snapshot, so observers re-resolve only
/// when an answer changes.
fn same_applications(
    left: &[WorkspacePathApplication],
    right: &[WorkspacePathApplication],
) -> bool {
    left == right
}

type Applications = Rc<Vec<WorkspacePathApplication>>;

/// The oracle retains page-lifetime answers. Native long-running desktops need
/// the same recency behavior without unbounded growth, so the cache keeps the
/// most recent association classes; ordinary file types never reach the cap.
pub const MAX_ASSOCIATION_CLASSES: usize = 256;
/// Interning is a memory optimization, never behavior; cap distinct icon ids.
pub const MAX_INTERNED_ICONS: usize = 64;

struct Answers {
    map: HashMap<String, Applications>,
    /// Start order of the query whose answer each class holds; an earlier
    /// query never replaces a later one.
    answered_by: HashMap<String, u64>,
    /// Most-recently-answered class last. Only this bounded queue decides eviction.
    recency: VecDeque<String>,
}

impl Answers {
    /// Touch one class and evict the least recently answered classes beyond the cap.
    /// Returns whether the published map lost an entry.
    fn touch_bounded(&mut self, key: &str) -> bool {
        if let Some(index) = self.recency.iter().position(|held| held == key) {
            self.recency.remove(index);
        }
        self.recency.push_back(key.into());
        let mut evicted = false;
        while self.recency.len() > MAX_ASSOCIATION_CLASSES {
            if let Some(oldest) = self.recency.pop_front() {
                self.map.remove(&oldest);
                self.answered_by.remove(&oldest);
                evicted = true;
            }
        }
        evicted
    }
}

enum DesktopLoad {
    Unstarted,
    Loading(Rc<dsh_prelude::tokio::sync::Notify>),
    Done,
}

/// Page-lifetime desktop availability, association answers, and the
/// open/reveal carrier shared by every path control.
pub struct OpenInAppPathController {
    remote: Rc<dyn OpenInAppPathRemote>,
    /// Whether the Host desktop can open paths; `None` until the Host
    /// answered, `Some(false)` also after a failed read.
    pub desktop: SnapshotStore<Option<bool>>,
    /// Latest successful answer per association class; the snapshot keeps its
    /// identity until an answer changes.
    pub associations: SnapshotStore<Rc<HashMap<String, Applications>>>,
    answers: RefCell<Answers>,
    /// One icon string per application id, reused by every class that lists
    /// the application so its data URL is held once.
    icons: RefCell<HashMap<String, String>>,
    queries: Cell<u64>,
    /// The latest background refresh; a newer refresh aborts it.
    refresh: RefCell<Option<AbortHandle>>,
    desktop_loading: RefCell<DesktopLoad>,
    disposed: Cell<bool>,
}

impl OpenInAppPathController {
    pub fn new(remote: Rc<dyn OpenInAppPathRemote>) -> Rc<Self> {
        Rc::new(Self {
            remote,
            desktop: SnapshotStore::new(None),
            associations: SnapshotStore::new(Rc::new(HashMap::new())),
            answers: RefCell::new(Answers {
                map: HashMap::new(),
                answered_by: HashMap::new(),
                recency: VecDeque::new(),
            }),
            icons: RefCell::new(HashMap::new()),
            queries: Cell::new(0),
            refresh: RefCell::new(None),
            desktop_loading: RefCell::new(DesktopLoad::Unstarted),
            disposed: Cell::new(false),
        })
    }

    /// Read desktop availability once per controller life; concurrent calls
    /// share the read when the caller coalesces through `load` — mirroring the
    /// oracle, repeated calls are cheap because the answer is published on
    /// `desktop` and consumers gate on it.
    ///
    /// Swallows carrier rejections: an unreachable Host reads as no desktop,
    /// so the preview shows no path control rather than a broken one.
    pub async fn load(&self) {
        let (run, notify) = {
            let mut loading = self.desktop_loading.borrow_mut();
            match &*loading {
                DesktopLoad::Done => return,
                DesktopLoad::Loading(notify) => (false, notify.clone()),
                DesktopLoad::Unstarted => {
                    let notify = Rc::new(dsh_prelude::tokio::sync::Notify::new());
                    *loading = DesktopLoad::Loading(notify.clone());
                    (true, notify)
                }
            }
        };
        if !run {
            notify.notified().await;
            return;
        }
        let available = match (self.remote.can_open_workspace_path()).await {
            Ok(Some(value)) => value,
            _ => false,
        };
        self.desktop.set(Some(available));
        *self.desktop_loading.borrow_mut() = DesktopLoad::Done;
        notify.notify_waiters();
    }

    /// Open one Host path in its default application, or reveal it in the file
    /// manager. Carrier rejections fail the gesture like a Host refusal.
    pub async fn open_path(
        &self,
        path: &str,
        action: OpenInAppPathAction,
        application: Option<&str>,
    ) -> OpenInAppOutcome {
        let request = OpenWorkspacePathRequest {
            path: path.to_string(),
            action: match action {
                OpenInAppPathAction::Reveal => Some(OpenInAppPathAction::Reveal),
                OpenInAppPathAction::Open => None,
            },
            application: match action {
                OpenInAppPathAction::Open => application.map(str::to_owned),
                OpenInAppPathAction::Reveal => None,
            },
        };
        let ok = matches!(
            (self.remote.open_workspace_path(request)).await,
            Ok(Some(()))
        );
        if ok {
            return match action {
                OpenInAppPathAction::Reveal => OpenInAppOutcome::Revealed,
                OpenInAppPathAction::Open => OpenInAppOutcome::Opened,
            };
        }
        OpenInAppOutcome::Failed(match action {
            OpenInAppPathAction::Open => OpenInAppPathFailure::OpenError,
            OpenInAppPathAction::Reveal => OpenInAppPathFailure::RevealError,
        })
    }

    /// Query the file's current OS associations and record a successful answer
    /// for its association class. Failures remain distinct from an empty
    /// handler list and leave the recorded answer in place.
    pub async fn applications(&self, path: &str) -> Option<Applications> {
        let order = self.queries.get() + 1;
        self.queries.set(order);
        let result = (self.remote.workspace_path_applications(path)).await;
        let Ok(Some(apps)) = result else {
            // The control reports query failure and keeps file reveal available.
            return None;
        };
        self.record(association_key(path), order, &apps);
        Some(Rc::new(apps))
    }

    /// Read the recorded answer of a file's association class without querying
    /// the Host. `None` before a query of this class succeeded.
    pub fn cached_applications(&self, path: &str) -> Option<Applications> {
        self.associations.get().get(&association_key(path)).cloned()
    }

    /// Re-query a file's associations in the background. One refresh runs at a
    /// time: a newer refresh or [`dispose`](Self::dispose) cancels it.
    pub async fn refresh_applications(self: &Rc<Self>, path: &str) {
        if self.disposed.get() {
            return;
        }
        if let Some(previous) = self.refresh.borrow_mut().take() {
            previous.abort();
        }
        let (handle, registration) = AbortHandle::new_pair();
        *self.refresh.borrow_mut() = Some(handle);
        let query = self.clone();
        let path = path.to_string();
        let _ = Abortable::new(
            async move {
                query.applications(&path).await;
            },
            registration,
        )
        .await;
    }

    /// Cancel background refreshes and refuse new ones; recorded answers stay
    /// readable.
    pub fn dispose(&self) {
        self.disposed.set(true);
        if let Some(refresh) = self.refresh.borrow_mut().take() {
            refresh.abort();
        }
    }

    fn record(&self, key: String, order: u64, applications: &[WorkspacePathApplication]) {
        {
            let mut answers = self.answers.borrow_mut();
            if answers.answered_by.get(&key).copied().unwrap_or(0) > order {
                return;
            }
            // The order is recorded even when the answer repeats, so a slower
            // query started before this one can never overwrite its class.
            answers.answered_by.insert(key.clone(), order);
            let evicted = answers.touch_bounded(&key);
            if let Some(previous) = answers.map.get(&key) {
                if same_applications(previous, applications) && !evicted {
                    return;
                }
            }
        };
        // Intern one icon string per application id so identical data URLs are
        // held once across every class that lists the application. Distinct-id
        // interning is bounded; beyond the cap the row keeps its own string.
        let mut icons = self.icons.borrow_mut();
        let interned: Vec<WorkspacePathApplication> = applications
            .iter()
            .map(|app| {
                let Some(icon) = app.icon.clone() else {
                    return app.clone();
                };
                match icons.get(&app.id) {
                    Some(held) if *held == icon => WorkspacePathApplication {
                        icon: Some(held.clone()),
                        ..app.clone()
                    },
                    _ => {
                        if icons.len() < MAX_INTERNED_ICONS || icons.contains_key(&app.id) {
                            icons.insert(app.id.clone(), icon);
                        }
                        app.clone()
                    }
                }
            })
            .collect();
        drop(icons);
        let mut answers = self.answers.borrow_mut();
        answers.map.insert(key, Rc::new(interned));
        self.associations.set(Rc::new(answers.map.clone()));
        debug_assert!(answers.map.len() <= MAX_ASSOCIATION_CLASSES);
        debug_assert!(self.icons.borrow().len() <= MAX_INTERNED_ICONS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct AnswerRemote;

    impl OpenInAppPathRemote for AnswerRemote {
        fn can_open_workspace_path(&self) -> LocalBoxFuture<'static, RemoteAnswer<bool>> {
            Box::pin(async { Ok(Some(true)) })
        }

        fn workspace_path_applications(
            &self,
            _path: &str,
        ) -> LocalBoxFuture<'static, RemoteAnswer<Vec<WorkspacePathApplication>>> {
            Box::pin(async {
                Ok(Some(vec![WorkspacePathApplication {
                    id: "textedit".into(),
                    name: "TextEdit".into(),
                    default: true,
                    icon: Some("data:image/png;base64,AAAA".into()),
                }]))
            })
        }

        fn open_workspace_path(
            &self,
            _request: OpenWorkspacePathRequest,
        ) -> LocalBoxFuture<'static, RemoteAnswer<()>> {
            Box::pin(async { Ok(Some(())) })
        }
    }

    #[test]
    fn association_answers_are_bounded_to_the_most_recent_classes() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let controller = OpenInAppPathController::new(Rc::new(AnswerRemote));
                for index in 0..(MAX_ASSOCIATION_CLASSES + 8) {
                    let path = format!("/tmp/file-{index}.x{index}");
                    assert!(controller.applications(&path).await.is_some());
                }
                let snapshot = controller.associations.get();
                assert_eq!(snapshot.len(), MAX_ASSOCIATION_CLASSES);
                assert!(!snapshot.contains_key("extension:.x0"));
                assert!(
                    snapshot.contains_key(&format!("extension:.x{}", MAX_ASSOCIATION_CLASSES + 7))
                );
                assert!(controller.icons.borrow().len() <= MAX_INTERNED_ICONS);
            });
    }

    #[test]
    fn answers_evict_only_after_the_cap() {
        let mut answers = Answers {
            map: HashMap::new(),
            answered_by: HashMap::new(),
            recency: VecDeque::new(),
        };
        for index in 0..MAX_ASSOCIATION_CLASSES {
            answers.map.insert(format!("k{index}"), Rc::new(Vec::new()));
            assert!(!answers.touch_bounded(&format!("k{index}")));
        }
        answers.map.insert("extra".into(), Rc::new(Vec::new()));
        assert!(answers.touch_bounded("extra"));
        assert_eq!(answers.map.len(), MAX_ASSOCIATION_CLASSES);
        assert!(!answers.map.contains_key("k0"));
        assert!(answers.map.contains_key("extra"));
    }
}
