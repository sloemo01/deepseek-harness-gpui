//! The `workspaceFiles` row: deployment caps, the Cordis service, and the
//! `fs/observed` projection behind `changes`.
//!
//! The Remote namespace itself is registered by the native Host composition
//! that owns the Typert dispatcher (`apps/web/src/backend.rs` is that owner for
//! both carriers today), because a Cordis activation cannot reach it. What this
//! row contributes is the service the namespace is generated from and the
//! change projection the `changes` stream needs.
//!
//! The wire contract this service must keep, verified against
//! `packages/api/workspace-files/src/index.ts` and the consuming client
//! (`crates/client/web`, `apps/dsh-gpui-web/src/transport_native.rs`): the
//! namespace is `workspaceFiles` with `read`, `readBytes`, `stat`, `list`,
//! `search` and the `changes` stream; every method's first argument is the
//! Session scope under its wire name `workspaceFileScopeId`; `changes` yields
//! `{"kind":"ready"}` then `{"kind":"change","change":...}`.

use std::sync::Arc;

use dsh_cordis::events::{EventError, EventListener};
use dsh_cordis::{Context, EVENT_PLANE_SERVICE_KEY, EventPlane, Plugin};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::futures::Stream;
use dsh_prelude::serde_json::{Map, Value};
use tokio_util::sync::CancellationToken;

use crate::units::u008b::{
    WorkspaceByteRange, WorkspaceByteReadOptions, WorkspaceChangeFeed, WorkspaceDirectoryListing,
    WorkspaceFileBytes, WorkspaceFileError, WorkspaceFileRange, WorkspaceFileScope,
    WorkspaceFileSearchRequest, WorkspaceFileSearchResult, WorkspaceFileStat, WorkspaceFileText,
    WorkspaceFileWatchFrame, WorkspaceWatch, WorkspaceWatchGuard, list_directory, resolve_page,
    resolve_window,
};

/// Plugin identity, matching the oracle package name.
pub const PLUGIN_NAME: &str = "api-workspace-files";
/// Cordis service key of the `workspaceFiles` owner, as the oracle publishes it.
pub const SERVICE_KEY: &str = "workspaceFiles";
/// Process-wide instrumented-observation event this row projects.
pub const FS_OBSERVED_EVENT: &str = "fs/observed";

/// Largest integer a JavaScript number represents exactly.
const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;

/// Deployment caps on one page, one listing, or one search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceFilesConfig {
    /// Inclusive byte cap on one page's text and on one byte window.
    pub max_bytes: u64,
    /// Inclusive byte cap on a complete-file read.
    pub max_file_bytes: u64,
    /// Default and largest page size in lines.
    pub max_lines: u64,
    /// Cap on returned directory entries.
    pub max_entries: usize,
    /// Budgets on one search's matches, listed files, deadline and process.
    pub search: SearchLimits,
}

/// Budgets on one search, matching the oracle's `search` config section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchLimits {
    /// Cap on returned matches.
    pub max_results: usize,
    /// Cap on files the search considers.
    pub max_entries: usize,
    /// Grace period between termination and kill for the search subprocess.
    pub grace_ms: u64,
    /// Deadline after which the search is refused rather than shortened.
    pub timeout_ms: u64,
    /// Cap on retained standard-error bytes.
    pub stderr_max_bytes: u64,
}

impl Default for SearchLimits {
    fn default() -> Self {
        Self {
            max_results: 512,
            max_entries: 100_000,
            grace_ms: 3_000,
            timeout_ms: 30_000,
            stderr_max_bytes: 65_536,
        }
    }
}

impl Default for WorkspaceFilesConfig {
    fn default() -> Self {
        Self {
            max_bytes: 2 * 1024 * 1024,
            max_file_bytes: 32 * 1024 * 1024,
            max_lines: 5_000,
            max_entries: 2_000,
            search: SearchLimits::default(),
        }
    }
}

impl WorkspaceFilesConfig {
    /// Read the row's config document, applying the oracle schema's defaults
    /// and bounds. Unknown keys are ignored, as Schemastery ignores them.
    ///
    /// # Errors
    /// Fails with the first field that is not an in-range integer.
    pub fn from_value(config: &Value) -> Result<Self, String> {
        let defaults = Self::default();
        let document = match config {
            Value::Null => Map::new(),
            Value::Object(document) => document.clone(),
            _ => return Err("workspace-files config must be an object".to_owned()),
        };
        let search = match document.get("search") {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(search)) => search.clone(),
            Some(_) => return Err("search must be an object".to_owned()),
        };
        Ok(Self {
            max_bytes: integer(
                &document,
                "maxBytes",
                defaults.max_bytes,
                1,
                MAX_SAFE_INTEGER,
            )?,
            max_file_bytes: integer(
                &document,
                "maxFileBytes",
                defaults.max_file_bytes,
                1,
                MAX_SAFE_INTEGER - 1,
            )?,
            max_lines: integer(
                &document,
                "maxLines",
                defaults.max_lines,
                1,
                MAX_SAFE_INTEGER,
            )?,
            max_entries: cap(
                &document,
                "maxEntries",
                defaults.max_entries,
                1,
                MAX_SAFE_INTEGER,
            )?,
            search: SearchLimits {
                max_results: cap(
                    &search,
                    "maxResults",
                    defaults.search.max_results,
                    1,
                    MAX_SAFE_INTEGER,
                )?,
                max_entries: cap(
                    &search,
                    "maxEntries",
                    defaults.search.max_entries,
                    1,
                    MAX_SAFE_INTEGER,
                )?,
                grace_ms: integer(
                    &search,
                    "graceMs",
                    defaults.search.grace_ms,
                    1,
                    2_147_483_647,
                )?,
                timeout_ms: integer(
                    &search,
                    "timeoutMs",
                    defaults.search.timeout_ms,
                    1,
                    2_147_483_647,
                )?,
                stderr_max_bytes: integer(
                    &search,
                    "stderrMaxBytes",
                    defaults.search.stderr_max_bytes,
                    1,
                    MAX_SAFE_INTEGER,
                )?,
            },
        })
    }
}

/// One in-range integer config field, or its default when absent.
fn integer(
    document: &Map<String, Value>,
    key: &str,
    default: u64,
    min: u64,
    max: u64,
) -> Result<u64, String> {
    let Some(value) = document.get(key) else {
        return Ok(default);
    };
    let refusal = || format!("{key} must be an integer between {min} and {max}");
    let number = value.as_f64().ok_or_else(refusal)?;
    let exact = value.as_u64().ok_or_else(refusal)?;
    if number != exact as f64 || exact < min || exact > max {
        return Err(refusal());
    }
    Ok(exact)
}

/// One integer config field bounded by a count, as this platform's `usize`.
fn cap(
    document: &Map<String, Value>,
    key: &str,
    default: usize,
    min: u64,
    max: u64,
) -> Result<usize, String> {
    let value = integer(document, key, default as u64, min, max)?;
    usize::try_from(value).map_err(|_| format!("{key} exceeds this platform's address space"))
}

/// One watched target the host opened: its canonical key, the absolute path the
/// wire publishes, and the guard that closes the backend watch.
pub struct WorkspaceWatchTarget {
    /// Canonical target key two observations of the same target share.
    pub target_key: String,
    /// Absolute path published in every change frame.
    pub absolute_path: String,
    /// Closes the backend watch when the generation ends.
    pub guard: WorkspaceWatchGuard,
}

/// Host facts the `workspaceFiles` row cannot resolve from the plugin context.
///
/// The composed filesystem owns read access, workspace containment and the
/// selected Session's root; the host also owns the OS watcher for one target.
/// The native hosts implement the same behavior today:
/// `apps/web/src/workspace_files.rs` and `apps/dsh-gpui/src/workspace_files.rs`.
#[async_trait]
pub trait WorkspaceFilesHost: Send + Sync {
    /// Header-derived scope of one Session identity, without activating it.
    fn resolve_scope(&self, session_id: &str) -> Option<WorkspaceFileScope>;
    /// Read lines `offset..=offset+limit-1` of a UTF-8 file.
    ///
    /// The service resolved the window; the host streams the file so it is never
    /// held whole, and refuses a page above `max_bytes` instead of shortening it.
    async fn read(
        &self,
        scope: &WorkspaceFileScope,
        path: &str,
        offset: u64,
        limit: u64,
    ) -> Result<WorkspaceFileText, WorkspaceFileError>;
    /// Read one byte window, or the complete file when `window` is absent.
    async fn read_bytes(
        &self,
        scope: &WorkspaceFileScope,
        path: &str,
        options: WorkspaceByteReadOptions,
        window: Option<(u64, u64)>,
    ) -> Result<WorkspaceFileBytes, WorkspaceFileError>;
    /// Report one regular file's identity and version.
    async fn stat(
        &self,
        scope: &WorkspaceFileScope,
        path: &str,
    ) -> Result<WorkspaceFileStat, WorkspaceFileError>;
    /// List one directory inside the workspace.
    async fn list(
        &self,
        scope: &WorkspaceFileScope,
        path: &str,
    ) -> Result<WorkspaceDirectoryListing, WorkspaceFileError>;
    /// Search the workspace with the packaged search provider, under `limits`.
    async fn search(
        &self,
        scope: &WorkspaceFileScope,
        request: WorkspaceFileSearchRequest,
        limits: SearchLimits,
    ) -> Result<WorkspaceFileSearchResult, WorkspaceFileError>;
    /// Current version of one watch target, or `None` when it is gone.
    fn stat_watch_target(
        &self,
        scope: &WorkspaceFileScope,
        path: &str,
    ) -> Result<Option<String>, WorkspaceFileError>;
    /// Open one target watch; `Ok(None)` means the provider cannot watch it.
    ///
    /// `invalidate` receives the canonical target key for every backend
    /// invalidation of that target, and must stay cheap: it only publishes the
    /// key to the feed.
    fn watch_target(
        &self,
        scope: &WorkspaceFileScope,
        path: &str,
        invalidate: Arc<dyn Fn(&str) + Send + Sync>,
        cancellation: &CancellationToken,
    ) -> Result<Option<WorkspaceWatchTarget>, WorkspaceFileError>;
}

/// The `workspaceFiles` service published as `ctx.workspaceFiles`.
pub struct WorkspaceFilesService {
    config: WorkspaceFilesConfig,
    host: Arc<dyn WorkspaceFilesHost>,
    feed: Arc<WorkspaceChangeFeed>,
}

impl WorkspaceFilesService {
    /// Assemble the service over one host port and one change feed.
    pub fn new(
        config: WorkspaceFilesConfig,
        host: Arc<dyn WorkspaceFilesHost>,
        feed: Arc<WorkspaceChangeFeed>,
    ) -> Arc<Self> {
        Arc::new(Self { config, host, feed })
    }

    /// The deployment caps this service enforces.
    pub fn config(&self) -> &WorkspaceFilesConfig {
        &self.config
    }

    /// The change feed shared by every `changes` generation.
    pub fn feed(&self) -> &Arc<WorkspaceChangeFeed> {
        &self.feed
    }

    /// The host port behind the filesystem operations.
    pub fn host(&self) -> &Arc<dyn WorkspaceFilesHost> {
        &self.host
    }

    /// Resolve the Session wire identity to its workspace root.
    ///
    /// The oracle performs this as a Gateway lookup before invoking a method, so
    /// an unknown identity fails with the same `gateway/lookup-not-found` text.
    pub fn scope(&self, session_id: &str) -> Result<WorkspaceFileScope, WorkspaceFileError> {
        self.host.resolve_scope(session_id).ok_or_else(|| {
            WorkspaceFileError::new(
                "gateway/lookup-not-found",
                "lookup provider \"workspaceFileScope\" did not resolve the requested identity",
                "",
            )
        })
    }

    /// Read one page, applying the page defaults and the line cap.
    ///
    /// # Errors
    /// Fails with `gateway/bad-request` for a non-integer window or a `limit`
    /// above `maxLines`, and with the host's page refusals.
    pub async fn read(
        &self,
        scope: &WorkspaceFileScope,
        path: &str,
        range: &WorkspaceFileRange,
    ) -> Result<WorkspaceFileText, WorkspaceFileError> {
        let (offset, limit) = resolve_page(range, self.config.max_lines)?;
        self.host.read(scope, path, offset, limit).await
    }

    /// Read a complete file or one byte window, applying the byte caps.
    ///
    /// # Errors
    /// Fails with `workspace-file/too-large` when the window exceeds `maxBytes`;
    /// a complete read is bounded by `maxFileBytes` at the host.
    pub async fn read_bytes(
        &self,
        scope: &WorkspaceFileScope,
        path: &str,
        options: &WorkspaceByteReadOptions,
    ) -> Result<WorkspaceFileBytes, WorkspaceFileError> {
        let window = match &options.range {
            Some(range) => Some(resolve_window(range, self.config.max_bytes, path)?),
            None => None,
        };
        self.host
            .read_bytes(scope, path, options.clone(), window)
            .await
    }

    /// Report one regular file's identity, version and size.
    pub async fn stat(
        &self,
        scope: &WorkspaceFileScope,
        path: &str,
    ) -> Result<WorkspaceFileStat, WorkspaceFileError> {
        self.host.stat(scope, path).await
    }

    /// List one directory inside the workspace, cut to the entry cap.
    pub async fn list(
        &self,
        scope: &WorkspaceFileScope,
        path: &str,
    ) -> Result<WorkspaceDirectoryListing, WorkspaceFileError> {
        let listing = self.host.list(scope, path).await?;
        Ok(list_directory(
            &listing.path,
            listing.entries,
            self.config.max_entries,
        ))
    }

    /// Search the workspace under this deployment's search budgets.
    ///
    /// The query is trimmed here and a blank one is refused, so the host never
    /// receives a search that would list the whole workspace.
    pub async fn search(
        &self,
        scope: &WorkspaceFileScope,
        request: WorkspaceFileSearchRequest,
    ) -> Result<WorkspaceFileSearchResult, WorkspaceFileError> {
        let query = request.query.trim();
        if query.is_empty() {
            return Err(WorkspaceFileError::new(
                "gateway/bad-request",
                "query must not be blank",
                "",
            ));
        }
        let request = WorkspaceFileSearchRequest {
            query: query.to_owned(),
            ..request
        };
        self.host.search(scope, request, self.config.search).await
    }

    /// Open one `changes` generation: `ready` once the target watch is active,
    /// then current metadata for every invalidation of that target.
    ///
    /// The stream owns the backend watcher and its feed registration, so ending
    /// it — by cancellation, by the plugin's disposal, or by dropping it — closes
    /// both.
    ///
    /// # Errors
    /// Fails with `workspace-file/watch-unsupported` when the provider cannot
    /// watch this target.
    pub fn changes(
        &self,
        scope: &WorkspaceFileScope,
        path: &str,
        cancellation: CancellationToken,
    ) -> Result<
        std::pin::Pin<
            Box<
                dyn Stream<Item = Result<WorkspaceFileWatchFrame, WorkspaceFileError>>
                    + Send
                    + 'static,
            >,
        >,
        WorkspaceFileError,
    > {
        if cancellation.is_cancelled() {
            // No watcher is opened for a generation that is already over.
            return Err(WorkspaceFileError::new(
                "gateway/cancelled",
                "operation was aborted",
                path,
            ));
        }
        let feed = Arc::clone(&self.feed);
        let invalidate: Arc<dyn Fn(&str) + Send + Sync> =
            Arc::new(move |target_key: &str| feed.observe(target_key));
        let target = self
            .host
            .watch_target(scope, path, invalidate, &cancellation)?
            .ok_or_else(|| {
                WorkspaceFileError::watch_unsupported(path, "filesystem watch unavailable")
            })?;
        let host = Arc::clone(&self.host);
        let stat_scope = scope.clone();
        let stat_path = path.to_owned();
        let stat = Arc::new(move || host.stat_watch_target(&stat_scope, &stat_path));
        Ok(self.feed.follow(
            target.target_key,
            target.absolute_path,
            WorkspaceWatch::new(target.guard, stat),
            cancellation,
        ))
    }
}

/// The row's Cordis plugin.
pub struct WorkspaceFilesPlugin {
    config: WorkspaceFilesConfig,
    host: Arc<dyn WorkspaceFilesHost>,
}

impl WorkspaceFilesPlugin {
    /// Build the row from validated config and the host port.
    pub fn new(config: WorkspaceFilesConfig, host: Arc<dyn WorkspaceFilesHost>) -> Self {
        Self { config, host }
    }
}

#[async_trait]
impl Plugin for WorkspaceFilesPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let plane = ctx
            .get::<EventPlane>(EVENT_PLANE_SERVICE_KEY)
            .ok_or_else(|| anyhow!("{PLUGIN_NAME}: cordis event plane service is unavailable"))?;
        let feed = WorkspaceChangeFeed::new();
        // The projection: every observation reaches every open generation, and
        // each generation filters by target when it publishes a frame.
        plane.event::<Vec<Value>>(FS_OBSERVED_EVENT).on(
            ctx,
            false,
            ObservedListener {
                feed: Arc::clone(&feed),
            },
        )?;
        let service = WorkspaceFilesService::new(
            self.config.clone(),
            Arc::clone(&self.host),
            Arc::clone(&feed),
        );
        ctx.provide(SERVICE_KEY, service)?;
        ctx.effect(move || async move {
            feed.close();
        })?;
        Ok(())
    }
}

/// The `fs/observed` projection listener.
///
/// The event's producers are JavaScript plugins running through the bridge, so
/// the payload is the emit argument list: `[FsTarget, FsObservation, actor?]`.
/// Only the target key matters here; a payload without one is not this row's
/// observation and is ignored, because raising would abort the emitter.
struct ObservedListener {
    feed: Arc<WorkspaceChangeFeed>,
}

impl EventListener<Vec<Value>> for ObservedListener {
    fn call(&self, input: &Vec<Value>) -> std::result::Result<(), EventError> {
        if let Some(key) = input.first().and_then(observed_target_key) {
            self.feed.observe(&key);
        }
        Ok(())
    }
}

/// The canonical target key of one emitted `FsTarget` value.
fn observed_target_key(target: &Value) -> Option<String> {
    match target {
        Value::Object(fields) => fields
            .get("targetKey")
            .and_then(Value::as_str)
            .filter(|key| !key.is_empty())
            .map(str::to_owned),
        Value::String(key) if !key.is_empty() => Some(key.clone()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u008b::{WorkspaceDirectoryEntry, WorkspaceEntryType};
    use dsh_cordis::{EventPlaneProvider, Runtime};
    use dsh_prelude::futures::StreamExt;
    use dsh_prelude::serde_json::json;
    use dsh_prelude::tokio::sync::Mutex;

    struct FakeHost {
        root: String,
        reads: Mutex<Vec<String>>,
        unwatchable: bool,
        entries: usize,
    }

    impl FakeHost {
        fn new() -> Arc<Self> {
            Self::with_entries(0)
        }

        fn with_entries(entries: usize) -> Arc<Self> {
            Arc::new(Self {
                root: "/workspace".into(),
                reads: Mutex::new(Vec::new()),
                unwatchable: false,
                entries,
            })
        }

        fn unwatchable() -> Arc<Self> {
            Arc::new(Self {
                root: "/workspace".into(),
                reads: Mutex::new(Vec::new()),
                unwatchable: true,
                entries: 0,
            })
        }
    }

    #[async_trait]
    impl WorkspaceFilesHost for FakeHost {
        fn resolve_scope(&self, session_id: &str) -> Option<WorkspaceFileScope> {
            (session_id == "s-1").then(|| WorkspaceFileScope {
                session_id: session_id.to_owned(),
                workspace_root: self.root.clone(),
            })
        }
        async fn read(
            &self,
            scope: &WorkspaceFileScope,
            path: &str,
            offset: u64,
            limit: u64,
        ) -> Result<WorkspaceFileText, WorkspaceFileError> {
            self.reads
                .lock()
                .await
                .push(format!("{path}:{offset}:{limit}"));
            if path == "binary" {
                return Err(WorkspaceFileError::not_text(path, "contains NUL bytes"));
            }
            Ok(WorkspaceFileText {
                stat: WorkspaceFileStat {
                    absolute_path: format!("{}/{}", scope.workspace_root, path),
                    version: "v1".into(),
                    bytes: Some(3),
                },
                offset,
                text: "abc".into(),
                lines: 1,
                eof: true,
            })
        }
        async fn read_bytes(
            &self,
            scope: &WorkspaceFileScope,
            path: &str,
            _options: WorkspaceByteReadOptions,
            window: Option<(u64, u64)>,
        ) -> Result<WorkspaceFileBytes, WorkspaceFileError> {
            let offset = window.map(|(offset, _)| offset).unwrap_or(0);
            Ok(WorkspaceFileBytes {
                stat: WorkspaceFileStat {
                    absolute_path: format!("{}/{}", scope.workspace_root, path),
                    version: "v1".into(),
                    bytes: Some(1),
                },
                offset,
                data: vec![7],
                eof: window.is_none(),
            })
        }
        async fn stat(
            &self,
            scope: &WorkspaceFileScope,
            path: &str,
        ) -> Result<WorkspaceFileStat, WorkspaceFileError> {
            Ok(WorkspaceFileStat {
                absolute_path: format!("{}/{}", scope.workspace_root, path),
                version: "v1".into(),
                bytes: None,
            })
        }
        async fn list(
            &self,
            _scope: &WorkspaceFileScope,
            path: &str,
        ) -> Result<WorkspaceDirectoryListing, WorkspaceFileError> {
            let entries = (0..self.entries)
                .map(|index| WorkspaceDirectoryEntry {
                    name: format!("e{index}"),
                    kind: WorkspaceEntryType::File,
                    size: Some(index as u64),
                })
                .collect();
            Ok(WorkspaceDirectoryListing {
                path: path.to_owned(),
                entries,
                truncated: false,
            })
        }
        async fn search(
            &self,
            _scope: &WorkspaceFileScope,
            request: WorkspaceFileSearchRequest,
            limits: SearchLimits,
        ) -> Result<WorkspaceFileSearchResult, WorkspaceFileError> {
            Ok(WorkspaceFileSearchResult {
                matches: Vec::new(),
                truncated: limits.max_results == 0,
                incomplete: request.query.is_empty(),
            })
        }
        fn stat_watch_target(
            &self,
            _scope: &WorkspaceFileScope,
            _path: &str,
        ) -> Result<Option<String>, WorkspaceFileError> {
            Ok(Some("v9".into()))
        }
        fn watch_target(
            &self,
            scope: &WorkspaceFileScope,
            path: &str,
            _invalidate: Arc<dyn Fn(&str) + Send + Sync>,
            _cancellation: &CancellationToken,
        ) -> Result<Option<WorkspaceWatchTarget>, WorkspaceFileError> {
            if self.unwatchable {
                return Ok(None);
            }
            let absolute = format!("{}/{}", scope.workspace_root, path);
            Ok(Some(WorkspaceWatchTarget {
                target_key: absolute.clone(),
                absolute_path: absolute,
                guard: WorkspaceWatchGuard::new(|| {}),
            }))
        }
    }

    /// A runtime carrying the event plane and the row.
    async fn mounted(host: Arc<FakeHost>) -> (Runtime, Arc<EventPlane>) {
        let plane = Arc::new(EventPlane::new());
        let mut runtime = Runtime::new();
        runtime
            .mount(&EventPlaneProvider::new(Arc::clone(&plane)))
            .await
            .unwrap();
        runtime
            .mount(&WorkspaceFilesPlugin::new(
                WorkspaceFilesConfig::default(),
                host,
            ))
            .await
            .unwrap();
        (runtime, plane)
    }

    #[tokio::test]
    async fn the_service_is_published_and_unregistered_on_shutdown() {
        let host = FakeHost::new();
        let (runtime, plane) = mounted(host).await;
        assert!(runtime.get::<WorkspaceFilesService>(SERVICE_KEY).is_some());
        assert_eq!(
            plane
                .event::<Vec<Value>>(FS_OBSERVED_EVENT)
                .listener_count(),
            1
        );
        runtime.shutdown().await;
        assert_eq!(
            plane
                .event::<Vec<Value>>(FS_OBSERVED_EVENT)
                .listener_count(),
            0
        );
    }

    #[tokio::test]
    async fn the_plugin_fails_loudly_without_the_event_plane() {
        let mut runtime = Runtime::new();
        let error = runtime
            .mount(&WorkspaceFilesPlugin::new(
                WorkspaceFilesConfig::default(),
                FakeHost::new(),
            ))
            .await
            .err()
            .expect("missing plane is refused");
        assert!(format!("{error:#}").contains("cordis event plane service is unavailable"));
    }

    #[tokio::test]
    async fn an_observation_emitted_on_the_plane_reaches_the_open_generation() {
        let host = FakeHost::new();
        let (runtime, plane) = mounted(host).await;
        let service = runtime
            .get::<WorkspaceFilesService>(SERVICE_KEY)
            .expect("service");
        let scope = service.scope("s-1").unwrap();
        let mut frames = service
            .changes(&scope, "a.txt", CancellationToken::new())
            .unwrap();
        assert_eq!(
            frames.next().await.unwrap().unwrap(),
            WorkspaceFileWatchFrame::Ready
        );
        plane
            .event::<Vec<Value>>(FS_OBSERVED_EVENT)
            .emit(&vec![
                json!({"targetKey": "/workspace/a.txt", "displayPath": "/workspace/a.txt"}),
            ])
            .unwrap();
        let frame = frames.next().await.unwrap().unwrap();
        assert_eq!(
            dsh_prelude::serde_json::to_value(frame).unwrap(),
            json!({"kind": "change", "change": {"absolutePath": "/workspace/a.txt", "version": "v9"}})
        );
        drop(frames);
        assert_eq!(service.feed().generation_count(), 0);
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn an_observation_of_another_target_is_not_published() {
        let host = FakeHost::new();
        let (runtime, plane) = mounted(host).await;
        let service = runtime
            .get::<WorkspaceFilesService>(SERVICE_KEY)
            .expect("service");
        let scope = service.scope("s-1").unwrap();
        let cancellation = CancellationToken::new();
        let mut frames = service
            .changes(&scope, "a.txt", cancellation.clone())
            .unwrap();
        frames.next().await.unwrap().unwrap();
        plane
            .event::<Vec<Value>>(FS_OBSERVED_EVENT)
            .emit(&vec![json!({"targetKey": "/workspace/other.txt"})])
            .unwrap();
        assert_eq!(service.feed().generation_count(), 1);
        cancellation.cancel();
        assert!(frames.next().await.is_none());
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn an_unwatchable_target_fails_the_generation_before_ready() {
        let service = WorkspaceFilesService::new(
            WorkspaceFilesConfig::default(),
            FakeHost::unwatchable(),
            WorkspaceChangeFeed::new(),
        );
        let scope = service.scope("s-1").unwrap();
        let error = service
            .changes(&scope, "a.txt", CancellationToken::new())
            .err()
            .expect("unwatchable");
        assert_eq!(error.code, "workspace-file/watch-unsupported");
        assert_eq!(error.path, "a.txt");
    }

    #[tokio::test]
    async fn an_unknown_session_fails_the_oracle_lookup_text() {
        let service = WorkspaceFilesService::new(
            WorkspaceFilesConfig::default(),
            FakeHost::new(),
            WorkspaceChangeFeed::new(),
        );
        let error = service.scope("unknown").err().expect("unknown session");
        assert_eq!(error.code, "gateway/lookup-not-found");
        assert_eq!(
            error.detail,
            "lookup provider \"workspaceFileScope\" did not resolve the requested identity"
        );
        assert!(error.details().is_empty());
    }

    #[tokio::test]
    async fn the_service_resolves_the_page_before_the_host_reads() {
        let host = FakeHost::new();
        let service = WorkspaceFilesService::new(
            WorkspaceFilesConfig::default(),
            host.clone(),
            WorkspaceChangeFeed::new(),
        );
        let scope = service.scope("s-1").unwrap();
        // Omitted fields take the deployment defaults; the host sees both numbers.
        let page = service
            .read(
                &scope,
                "a.txt",
                &WorkspaceFileRange {
                    offset: None,
                    limit: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(page.offset, 1);
        assert_eq!(page.text, "abc");
        let page = service
            .read(
                &scope,
                "a.txt",
                &WorkspaceFileRange {
                    offset: Some(2),
                    limit: Some(1),
                },
            )
            .await
            .unwrap();
        assert_eq!(page.offset, 2);
        assert_eq!(
            host.reads.lock().await.as_slice(),
            ["a.txt:1:5000", "a.txt:2:1"]
        );
        let error = service
            .read(
                &scope,
                "a.txt",
                &WorkspaceFileRange {
                    offset: None,
                    limit: Some(5_001),
                },
            )
            .await
            .err()
            .expect("limit above maxLines");
        assert_eq!(error.code, "gateway/bad-request");
        assert_eq!(error.detail, "limit must be at most 5000");
        let error = service
            .read(
                &scope,
                "binary",
                &WorkspaceFileRange {
                    offset: None,
                    limit: None,
                },
            )
            .await
            .err()
            .expect("binary");
        assert_eq!(error.code, "workspace-file/not-text");
        assert_eq!(error.details()["path"], "binary");
    }

    #[tokio::test]
    async fn the_service_resolves_the_byte_window_before_the_host_reads() {
        let host = FakeHost::new();
        let config = WorkspaceFilesConfig {
            max_bytes: 16,
            ..WorkspaceFilesConfig::default()
        };
        let service = WorkspaceFilesService::new(config, host, WorkspaceChangeFeed::new());
        let scope = service.scope("s-1").unwrap();
        let bytes = service
            .read_bytes(
                &scope,
                "a.bin",
                &WorkspaceByteReadOptions {
                    range: Some(WorkspaceByteRange {
                        offset: Some(4),
                        length: None,
                    }),
                    base_file: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(bytes.offset, 4);
        assert!(
            !bytes.eof,
            "a bounded window is not EOF until it reaches the file's end"
        );
        let complete = service
            .read_bytes(
                &scope,
                "a.bin",
                &WorkspaceByteReadOptions {
                    range: None,
                    base_file: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(complete.offset, 0);
        assert!(complete.eof);
        let error = service
            .read_bytes(
                &scope,
                "a.bin",
                &WorkspaceByteReadOptions {
                    range: Some(WorkspaceByteRange {
                        offset: None,
                        length: Some(17),
                    }),
                    base_file: None,
                },
            )
            .await
            .err()
            .expect("window above the cap");
        assert_eq!(error.code, "workspace-file/too-large");
        assert_eq!(error.detail, "17 bytes of \"a.bin\" exceed the 16 byte cap");
        assert_eq!(error.details()["limit"], 16);
    }

    #[tokio::test]
    async fn a_blank_query_is_refused_before_the_host_searches() {
        let host = FakeHost::new();
        let service = WorkspaceFilesService::new(
            WorkspaceFilesConfig::default(),
            host,
            WorkspaceChangeFeed::new(),
        );
        let scope = service.scope("s-1").unwrap();
        let error = service
            .search(
                &scope,
                WorkspaceFileSearchRequest {
                    query: "   ".into(),
                    excluded_paths: Vec::new(),
                    include_hidden: false,
                    respect_gitignore: true,
                },
            )
            .await
            .err()
            .expect("blank query");
        assert_eq!(error.code, "gateway/bad-request");
        assert_eq!(error.detail, "query must not be blank");
        assert!(error.details().is_empty());
    }

    #[tokio::test]
    async fn an_already_cancelled_generation_opens_no_watcher() {
        let service = WorkspaceFilesService::new(
            WorkspaceFilesConfig::default(),
            FakeHost::new(),
            WorkspaceChangeFeed::new(),
        );
        let scope = service.scope("s-1").unwrap();
        let cancellation = CancellationToken::new();
        cancellation.cancel();
        let error = service
            .changes(&scope, "a.txt", cancellation)
            .err()
            .expect("cancelled generation");
        assert_eq!(error.code, "gateway/cancelled");
        assert_eq!(error.detail, "operation was aborted");
        assert_eq!(service.feed().generation_count(), 0);
    }

    #[tokio::test]
    async fn the_service_cuts_the_listing_at_the_entry_cap() {
        let host = FakeHost::with_entries(3);
        let config = WorkspaceFilesConfig {
            max_entries: 2,
            ..WorkspaceFilesConfig::default()
        };
        let service = WorkspaceFilesService::new(config, host, WorkspaceChangeFeed::new());
        let scope = service.scope("s-1").unwrap();
        let listing = service.list(&scope, "src").await.unwrap();
        assert_eq!(listing.path, "src");
        assert_eq!(listing.entries.len(), 2);
        assert!(listing.truncated, "the cap dropped the third entry");
    }

    #[test]
    fn config_defaults_match_the_oracle_schema() {
        let config = WorkspaceFilesConfig::from_value(&Value::Null).unwrap();
        assert_eq!(config.max_bytes, 2 * 1024 * 1024);
        assert_eq!(config.max_file_bytes, 32 * 1024 * 1024);
        assert_eq!(config.max_lines, 5_000);
        assert_eq!(config.max_entries, 2_000);
        assert_eq!(config.search, SearchLimits::default());
    }

    #[test]
    fn config_refuses_out_of_range_and_non_integer_fields() {
        let cases = [
            (
                json!({"maxBytes": 0u64}),
                "maxBytes must be an integer between 1 and 9007199254740991",
            ),
            (
                json!({"maxFileBytes": 9007199254740991u64}),
                "maxFileBytes must be an integer between 1 and 9007199254740990",
            ),
            (
                json!({"maxLines": 1.5f64}),
                "maxLines must be an integer between 1 and 9007199254740991",
            ),
            (
                json!({"search": {"graceMs": 2_147_483_648u64}}),
                "graceMs must be an integer between 1 and 2147483647",
            ),
            (
                json!({"search": {"timeoutMs": -1i64}}),
                "timeoutMs must be an integer between 1 and 2147483647",
            ),
            (
                json!({"search": {"maxResults": 0u64}}),
                "maxResults must be an integer between 1 and 9007199254740991",
            ),
            (json!({"search": []}), "search must be an object"),
        ];
        for (document, message) in cases {
            let error = WorkspaceFilesConfig::from_value(&document).unwrap_err();
            assert_eq!(error, message, "{document}");
        }
    }

    #[test]
    fn observations_are_recognized_only_by_their_target_key() {
        assert_eq!(
            observed_target_key(&json!({"targetKey": "/a", "displayPath": "/display"})).as_deref(),
            Some("/a")
        );
        assert_eq!(observed_target_key(&json!({"displayPath": "/a"})), None);
        assert_eq!(observed_target_key(&json!({"targetKey": ""})), None);
        assert_eq!(observed_target_key(&json!("/a")).as_deref(), Some("/a"));
        assert_eq!(observed_target_key(&json!(7)), None);
    }
}
