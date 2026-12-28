//! The `session-query-sqlite` plugin: the `sessionQuery` service over SQLite FTS5.
//!
//! Ported from `packages/session-query/session-query-sqlite/src/index.ts`. The
//! settings section carries the index path and the full-text limits; `openAt`
//! decides when the SQLite handle opens (`startup`, `first-search`, or `never`,
//! which disables full-text search without importing SQLite). The service owns
//! the connection for its activation and closes it at teardown.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use dsh_cordis::{Context, Plugin};
use dsh_prelude::anyhow;
use dsh_prelude::serde::Deserialize;

use crate::units::u033b::{
    Config, JournalMode, NormalizedEventRequest, NormalizedSessionRequest, SessionEventHit,
    SearchDocument, SessionQueryError, SessionSearchHit, SqliteSessionQueryIndex,
};

/// Cordis plugin name.
pub const PLUGIN_NAME: &str = "session-query-sqlite";
/// The Session store and the projection registry the service injects.
pub const INJECT: [&str; 2] = ["sessions", "sessionProjections"];
/// Service key of the published query service.
pub const SESSION_QUERY_SERVICE_NAME: &str = "sessionQuery";
/// Read-window bound of the inherited reader, from the session-query package.
pub const SESSION_QUERY_READ_WINDOW_MAX: u64 = 2_000;
/// Default concurrent persisted-log reads in one inherited batch read.
pub const SESSION_QUERY_DEFAULT_PERSISTED_INSPECT_CONCURRENCY: usize = 4;
/// Default cold prepared-Session observations the inherited reader retains.
pub const SESSION_QUERY_DEFAULT_PREPARED_SESSION_CACHE_SIZE: usize = 5;

/// SQLite module/handle opening phase; `never` disables full-text search entirely.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OpenAt {
    /// Open the handle at service activation.
    #[default]
    Startup,
    /// Open the handle at the first search.
    FirstSearch,
    /// Never open the handle; full-text calls fail with `SESSION_QUERY_SEARCH_DISABLED`.
    Never,
}

/// The plugin's settings section, with the schema defaults.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Dedicated derived-index path; `:memory:` is supported.
    pub path: PathBuf,
    /// When the SQLite handle opens.
    pub open_at: OpenAt,
    /// SQLite journal mode.
    pub journal_mode: JournalMode,
    /// Page size when a request omits `limit`.
    pub default_limit: usize,
    /// Largest accepted page size.
    pub max_limit: usize,
    /// Maximum snippet length in Unicode scalar values.
    pub snippet_chars: usize,
    /// Read-window bound of the inherited reader.
    pub read_window_max: u64,
    /// Concurrent persisted-log reads in one inherited batch read.
    pub persisted_read_concurrency: usize,
    /// Cold prepared-Session observations the inherited reader retains.
    pub prepared_session_cache_size: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            path: PathBuf::new(),
            open_at: OpenAt::Startup,
            journal_mode: JournalMode::Wal,
            default_limit: crate::units::u033b::SESSION_QUERY_SQLITE_DEFAULT_LIMIT,
            max_limit: crate::units::u033b::SESSION_QUERY_SQLITE_MAX_LIMIT,
            snippet_chars: crate::units::u033b::SESSION_QUERY_SQLITE_SNIPPET_CHARS,
            read_window_max: SESSION_QUERY_READ_WINDOW_MAX,
            persisted_read_concurrency: SESSION_QUERY_DEFAULT_PERSISTED_INSPECT_CONCURRENCY,
            prepared_session_cache_size: SESSION_QUERY_DEFAULT_PREPARED_SESSION_CACHE_SIZE,
        }
    }
}

/// Largest legal SQLite page limit; every limit field shares this ceiling.
const SQLITE_MAX_PAGE_LIMIT: usize = 2_147_483_646;

impl Settings {
    /// Validate the settings section against the same schema the TypeScript row
    /// applies at plugin load.
    pub fn validate(&self) -> Result<(), String> {
        if self.path.as_os_str().is_empty() {
            return Err("session-query-sqlite: path is required".into());
        }
        for (field, value) in [
            ("defaultLimit", self.default_limit),
            ("maxLimit", self.max_limit),
        ] {
            if value < 1 || value > SQLITE_MAX_PAGE_LIMIT {
                return Err(format!(
                    "session-query-sqlite: {field} must be an integer from 1 through {SQLITE_MAX_PAGE_LIMIT}, got {value}"
                ));
            }
        }
        if self.snippet_chars < 1 {
            return Err(format!(
                "session-query-sqlite: snippetChars must be a positive integer, got {}",
                self.snippet_chars
            ));
        }
        for (field, value) in [
            ("persistedReadConcurrency", self.persisted_read_concurrency),
            ("preparedSessionCacheSize", self.prepared_session_cache_size),
        ] {
            if value < 1 {
                return Err(format!(
                    "session-query-sqlite: {field} must be a positive integer, got {value}"
                ));
            }
        }
        Ok(())
    }

    /// The crate configuration the index opens with.
    pub fn index_config(&self) -> Config {
        Config {
            path: self.path.clone(),
            journal_mode: self.journal_mode,
            default_limit: self.default_limit,
            max_limit: self.max_limit,
            snippet_chars: self.snippet_chars,
        }
    }
}

/// The published `ctx.sessionQuery` service.
pub struct SessionQueryService {
    settings: Settings,
    /// One open attempt: a failure is retained so later calls report it again
    /// instead of re-opening a handle that already failed.
    index: OnceLock<Mutex<Result<SqliteSessionQueryIndex, SessionQueryError>>>,
}

fn disabled() -> SessionQueryError {
    SessionQueryError {
        code: "SESSION_QUERY_SEARCH_DISABLED",
        message: "session search is disabled: this deployment configures the session-query index with openAt \"never\""
            .into(),
    }
}

fn index_failed(error: String) -> SessionQueryError {
    SessionQueryError {
        code: "SESSION_QUERY_INDEX_FAILED",
        message: format!("session-search SQLite index failed to open: {error}"),
    }
}

impl SessionQueryService {
    /// Build the service from validated settings.
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            index: OnceLock::new(),
        }
    }

    /// The settings this service runs with.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Open the handle now under `startup`, or lazily under `first-search`.
    ///
    /// # Errors
    /// `SESSION_QUERY_SEARCH_DISABLED` under `openAt: "never"`;
    /// `SESSION_QUERY_INDEX_FAILED` when SQLite cannot open or validate the file.
    pub fn ensure_open(&self) -> Result<(), SessionQueryError> {
        if self.settings.open_at == OpenAt::Never {
            return Err(disabled());
        }
        let state = self.index.get_or_init(|| {
            Mutex::new(
                SqliteSessionQueryIndex::open(self.settings.index_config())
                    .map_err(|error| index_failed(error.message)),
            )
        });
        match state.lock().expect("session-query index poisoned").as_ref() {
            Ok(_) => Ok(()),
            Err(error) => Err(error.clone()),
        }
    }

    fn with_index<T>(
        &self,
        operation: impl FnOnce(&SqliteSessionQueryIndex) -> Result<T, SessionQueryError>,
    ) -> Result<T, SessionQueryError> {
        self.ensure_open()?;
        let guard = self
            .index
            .get()
            .expect("ensure_open initialized the index")
            .lock()
            .expect("session-query index poisoned");
        match guard.as_ref() {
            Ok(index) => operation(index),
            Err(error) => Err(error.clone()),
        }
    }

    /// Search one session's events.
    pub fn search_events(
        &self,
        request: &NormalizedEventRequest,
        persistence_visible: bool,
    ) -> Result<Vec<SessionEventHit>, SessionQueryError> {
        self.with_index(|index| index.search_events(request, persistence_visible))
    }

    /// Search across sessions, one best match per session.
    pub fn search_sessions(
        &self,
        request: &NormalizedSessionRequest,
        persistence_visible: bool,
    ) -> Result<Vec<SessionSearchHit>, SessionQueryError> {
        self.with_index(|index| index.search_sessions(request, persistence_visible))
    }

    /// Index one live session's documents, replacing any previous generation.
    pub fn index_live_session(
        &self,
        header: &dsh_prelude::serde_json::Value,
        fingerprint: &str,
        persisted: bool,
        generation: i64,
        documents: &[SearchDocument],
    ) -> Result<(), SessionQueryError> {
        self.ensure_open()?;
        let mut guard = self
            .index
            .get()
            .expect("ensure_open initialized the index")
            .lock()
            .expect("session-query index poisoned");
        match guard.as_mut() {
            Ok(index) => index.replace_live_session(header, fingerprint, persisted, generation, documents),
            Err(error) => Err(error.clone()),
        }
    }

    /// The persisted index's global generation.
    pub fn global_generation(&self) -> Result<i64, SessionQueryError> {
        self.with_index(|index| index.global_generation())
    }

    /// Open the handle now, returning the retained failure otherwise.
    pub fn index_state(&self) -> Result<(), SessionQueryError> {
        self.ensure_open()
    }
}

/// The `session-query-sqlite` plugin.
pub struct SessionQuerySqlitePlugin {
    settings: Settings,
}

impl SessionQuerySqlitePlugin {
    /// Validate the settings section.
    pub fn new(settings: Settings) -> Result<Self, String> {
        settings.validate()?;
        Ok(Self { settings })
    }
}

#[dsh_prelude::async_trait]
impl Plugin for SessionQuerySqlitePlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
        let service = Arc::new(SessionQueryService::new(self.settings.clone()));
        if self.settings.open_at == OpenAt::Startup {
            service.ensure_open().map_err(|error| anyhow::anyhow!("{error}"))?;
        }
        ctx.provide(SESSION_QUERY_SERVICE_NAME, service)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;

    use crate::units::u033b::{
        FTS_HIGHLIGHT_END, FTS_HIGHLIGHT_START, MetadataFilter, SessionFilter,
        SESSION_QUERY_SQLITE_APPLICATION_ID, SESSION_QUERY_SQLITE_SCHEMA_VERSION, make_snippet,
    };

    /// The schema `packages/session-query/session-query-sqlite/src/schema.ts`
    /// writes, reproduced verbatim so the fixture is the TypeScript database and
    /// not this crate's own `open_search_database` output.
    const TYPESCRIPT_SCHEMA: &str = "
      PRAGMA application_id = 1146308689;
      CREATE TABLE IF NOT EXISTS search_state (
        singleton         INTEGER PRIMARY KEY CHECK (singleton = 1),
        global_generation INTEGER NOT NULL
      ) STRICT;
      INSERT OR IGNORE INTO search_state (singleton, global_generation) VALUES (1, 0);
      CREATE TABLE IF NOT EXISTS persisted_sessions (
        id             TEXT PRIMARY KEY,
        version        INTEGER NOT NULL,
        created_at     INTEGER NOT NULL,
        cwd            TEXT,
        parent_session TEXT,
        seed_length    INTEGER,
        delegation_depth INTEGER,
        agent_preset  TEXT,
        revision       TEXT NOT NULL,
        generation     INTEGER NOT NULL
      ) STRICT;
      CREATE VIRTUAL TABLE IF NOT EXISTS persisted_docs USING fts5(
        text,
        session_id UNINDEXED,
        seq UNINDEXED,
        type UNINDEXED,
        time UNINDEXED,
        surface UNINDEXED,
        codepoint_length UNINDEXED,
        tokenize = 'unicode61'
      );
      PRAGMA user_version = 8;
    ";

    struct Fixture {
        directory: PathBuf,
        path: PathBuf,
    }

    impl Fixture {
        /// A database written exactly as the TypeScript service writes it.
        fn written_by_typescript(name: &str) -> Self {
            let directory = std::env::temp_dir().join(format!(
                "dsh-session-query-fixture-{}-{name}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&directory);
            std::fs::create_dir_all(&directory).unwrap();
            let path = directory.join("session-search.sqlite");
            let connection = rusqlite::Connection::open(&path).unwrap();
            connection.execute_batch(TYPESCRIPT_SCHEMA).unwrap();
            connection
                .execute(
                    "INSERT INTO persisted_sessions (id,version,created_at,cwd,parent_session,seed_length,delegation_depth,agent_preset,revision,generation) VALUES (?,?,?,?,?,?,?,?,?,?)",
                    rusqlite::params!["session-1", 4, 1_700_000_000_000i64, "/work", rusqlite::types::Null, rusqlite::types::Null, 0i64, rusqlite::types::Null, "rev-1", 1i64],
                )
                .unwrap();
            for (seq, text, type_name, surface) in [
                (1i64, "the quick brown fox jumps", "user/message", "user"),
                (2i64, "a slow brown bear walks", "assistant/message", "assistant"),
                (3i64, "unrelated tail event", "tool/result", "tool"),
            ] {
                connection
                    .execute(
                        "INSERT INTO persisted_docs (text,session_id,seq,type,time,surface,codepoint_length) VALUES (?,?,?,?,?,?,?)",
                        rusqlite::params![
                            text,
                            "session-1",
                            seq,
                            type_name,
                            1_700_000_000_000i64 + seq,
                            surface,
                            text.chars().count() as i64
                        ],
                    )
                    .unwrap();
            }
            drop(connection);
            Self { directory, path }
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.directory);
        }
    }

    /// One live session written through the service's own connection: the live
    /// tables are connection-local, exactly as in the TypeScript service.
    fn seed_live(service: &SessionQueryService, id: &str, seq: i64, text: &str) {
        service
            .index_live_session(
                &json!({"id": id, "version": 4, "createdAt": 1_700_000_001_000i64, "cwd": "/work/live"}),
                "fingerprint",
                true,
                2,
                &[SearchDocument {
                    session_id: id.into(),
                    seq,
                    type_name: "user/message".into(),
                    time: 1_700_000_001_001,
                    surface: "user".into(),
                    text: text.into(),
                }],
            )
            .unwrap();
    }

    fn settings(path: PathBuf) -> Settings {
        Settings {
            path,
            open_at: OpenAt::Startup,
            ..Settings::default()
        }
    }

    #[test]
    fn a_database_written_by_typescript_opens_without_being_reset() {
        let fixture = Fixture::written_by_typescript("opens");
        let index = SqliteSessionQueryIndex::open(settings(fixture.path.clone()).index_config())
            .expect("the TypeScript database is a recognized derived index");
        let generation = index.global_generation().unwrap();
        assert_eq!(generation, 0);
        drop(index);
        let connection = rusqlite::Connection::open(&fixture.path).unwrap();
        let application_id: i64 = connection
            .query_row("PRAGMA application_id", [], |row| row.get(0))
            .unwrap();
        let version: i64 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(application_id, SESSION_QUERY_SQLITE_APPLICATION_ID);
        assert_eq!(version, SESSION_QUERY_SQLITE_SCHEMA_VERSION);
        let rows: i64 = connection
            .query_row("SELECT count(*) FROM persisted_docs", [], |row| row.get(0))
            .unwrap();
        assert_eq!(rows, 3, "the TypeScript rows survive the open");
    }

    #[test]
    fn session_search_reads_typescript_rows_and_marks_the_snippet() {
        let fixture = Fixture::written_by_typescript("sessions");
        let service = SessionQueryService::new(settings(fixture.path.clone()));
        let request = NormalizedSessionRequest {
            query: "brown".into(),
            session_filters: Vec::new(),
            event_filters: Vec::new(),
            limit: 20,
            cursor: None,
        };
        seed_live(&service, "session-live", 1, "brown study notes");
        let hits = service.search_sessions(&request, true).expect("search runs");
        assert_eq!(hits.len(), 2, "one best match per session");
        let persisted = hits
            .iter()
            .find(|hit| hit.header.session_id == "session-1")
            .expect("the persisted session is indexed");
        assert!(!persisted.live);
        assert!(persisted.persisted);
        assert_eq!(persisted.header.cwd.as_deref(), Some("/work"));
        assert_eq!(
            persisted.best_match.seq, 2,
            "the shorter of two equally matching documents ranks first"
        );
        assert!(persisted.best_match.snippet.contains("brown"));
        assert!(
            !persisted.best_match.snippet.contains(FTS_HIGHLIGHT_START),
            "markers never reach the model"
        );
        let live = hits
            .iter()
            .find(|hit| hit.header.session_id == "session-live")
            .expect("the live session is indexed");
        assert!(live.live);
        assert_eq!(live.header.cwd.as_deref(), Some("/work/live"));
    }

    #[test]
    fn event_search_scopes_to_one_session_and_honours_metadata_filters() {
        let fixture = Fixture::written_by_typescript("events");
        let service = SessionQueryService::new(settings(fixture.path.clone()));
        let request = NormalizedEventRequest {
            session_id: "session-1".into(),
            query: "brown".into(),
            filters: vec![MetadataFilter::Seq {
                min: Some(1),
                max: Some(1),
            }],
            limit: 20,
            cursor: None,
        };
        let hits = service.search_events(&request, true).expect("search runs");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].seq, 1);
        assert_eq!(hits[0].type_name, "user/message");
        let unfiltered = NormalizedEventRequest {
            session_id: "session-1".into(),
            query: "brown".into(),
            filters: Vec::new(),
            limit: 20,
            cursor: None,
        };
        let hits = service.search_events(&unfiltered, true).expect("search runs");
        assert_eq!(hits.len(), 2);
        // Persisted rows are invisible without a mounted persistence service.
        assert!(
            service
                .search_events(&unfiltered, false)
                .expect("search runs")
                .is_empty()
        );
    }

    #[test]
    fn a_session_availability_filter_narrows_the_page() {
        let fixture = Fixture::written_by_typescript("availability");
        let service = SessionQueryService::new(settings(fixture.path.clone()));
        seed_live(&service, "session-live", 1, "brown study notes");
        let request = NormalizedSessionRequest {
            query: "brown".into(),
            session_filters: vec![SessionFilter::Availability {
                values: vec!["live".into()],
            }],
            event_filters: Vec::new(),
            limit: 20,
            cursor: None,
        };
        let hits = service.search_sessions(&request, true).expect("search runs");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].header.session_id, "session-live");
    }

    #[test]
    fn open_at_never_refuses_full_text_search_without_touching_sqlite() {
        let directory = std::env::temp_dir().join(format!(
            "dsh-session-query-disabled-{}",
            std::process::id()
        ));
        let path = directory.join("never.sqlite");
        let service = SessionQueryService::new(Settings {
            open_at: OpenAt::Never,
            ..settings(path.clone())
        });
        let error = service.ensure_open().unwrap_err();
        assert_eq!(error.code, "SESSION_QUERY_SEARCH_DISABLED");
        assert!(!path.exists(), "no database is created under openAt: never");
    }

    #[test]
    fn a_foreign_database_is_refused_without_a_reset() {
        let directory = std::env::temp_dir().join(format!(
            "dsh-session-query-foreign-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("foreign.sqlite");
        let connection = rusqlite::Connection::open(&path).unwrap();
        connection
            .execute_batch("CREATE TABLE unrelated (id TEXT PRIMARY KEY);")
            .unwrap();
        drop(connection);
        let service = SessionQueryService::new(settings(path.clone()));
        let error = service.ensure_open().unwrap_err();
        assert_eq!(error.code, "SESSION_QUERY_INDEX_FAILED");
        assert!(
            error.message.contains("not an empty or recognized derived index"),
            "{}",
            error.message
        );
        let connection = rusqlite::Connection::open(&path).unwrap();
        let tables: i64 = connection
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'unrelated'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tables, 1, "a refused database keeps its tables");
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn a_live_generation_shadows_the_persisted_rows_it_replaces() {
        let fixture = Fixture::written_by_typescript("shadow");
        let service = SessionQueryService::new(settings(fixture.path.clone()));
        let request = NormalizedSessionRequest {
            query: "brown".into(),
            session_filters: Vec::new(),
            event_filters: Vec::new(),
            limit: 20,
            cursor: None,
        };
        let before = service.search_sessions(&request, true).unwrap();
        assert!(before.iter().any(|hit| hit.header.session_id == "session-1"));
        service
            .index_live_session(
                &json!({"id": "session-1", "version": 4, "createdAt": 1_700_000_000_000i64, "cwd": "/work"}),
                "fingerprint-moved",
                true,
                3,
                &[SearchDocument {
                    session_id: "session-1".into(),
                    seq: 9,
                    type_name: "user/message".into(),
                    time: 1_700_000_000_009,
                    surface: "user".into(),
                    text: "moved brown note".into(),
                }],
            )
            .unwrap();
        let after = service.search_sessions(&request, true).unwrap();
        let session = after
            .iter()
            .find(|hit| hit.header.session_id == "session-1")
            .expect("the session is still indexed");
        assert!(session.live, "the live generation shadows the persisted rows");
        assert_eq!(session.best_match.seq, 9);
    }

    #[test]
    fn settings_outside_the_schema_are_refused_at_load() {
        let initiator_path = PathBuf::from(":memory:");
        for (field, settings) in [
            ("path", Settings::default()),
            (
                "defaultLimit",
                Settings {
                    default_limit: 0,
                    ..settings(initiator_path.clone())
                },
            ),
            (
                "maxLimit",
                Settings {
                    max_limit: 0,
                    ..settings(initiator_path.clone())
                },
            ),
            (
                "snippetChars",
                Settings {
                    snippet_chars: 0,
                    ..settings(initiator_path.clone())
                },
            ),
            (
                "persistedReadConcurrency",
                Settings {
                    persisted_read_concurrency: 0,
                    ..settings(initiator_path.clone())
                },
            ),
            (
                "preparedSessionCacheSize",
                Settings {
                    prepared_session_cache_size: 0,
                    ..settings(initiator_path.clone())
                },
            ),
        ] {
            let error = settings.validate().unwrap_err();
            assert!(error.contains(field), "{error}");
            assert!(SessionQuerySqlitePlugin::new(settings).is_err());
        }
        let parsed: Settings = dsh_prelude::serde_json::from_value(json!({
            "path": ":memory:",
            "openAt": "first-search",
            "journalMode": "delete",
            "defaultLimit": 10,
            "maxLimit": 50
        }))
        .unwrap();
        assert_eq!(parsed.open_at, OpenAt::FirstSearch);
        assert_eq!(parsed.journal_mode, JournalMode::Delete);
        assert!(parsed.validate().is_ok());
    }

    #[test]
    fn snippets_follow_the_typescript_window() {
        // Short text is returned clean, with markers stripped and whitespace collapsed.
        assert_eq!(make_snippet("a  brown\tfox", 40), "a brown fox");
        // A long text is windowed around the first match with ellipses on both sides.
        let marked = format!(
            "{}{}{}",
            "x".repeat(300),
            FTS_HIGHLIGHT_START,
            format!("brown{}", FTS_HIGHLIGHT_END)
        );
        let snippet = make_snippet(&marked, 20);
        assert!(snippet.contains("brown"), "{snippet}");
        // The match sits at the end of the source: only the leading window is elided.
        assert!(snippet.starts_with('…'), "{snippet}");
        assert!(!snippet.ends_with('…'), "{snippet}");
        assert_eq!(snippet.chars().count(), 20);
        let middle = format!(
            "{}{FTS_HIGHLIGHT_START}brown{FTS_HIGHLIGHT_END}{}",
            "x".repeat(300),
            "y".repeat(300)
        );
        let middled = make_snippet(&middle, 21);
        assert!(middled.starts_with('…') && middled.ends_with('…'), "{middled}");
        assert!(middled.contains("brown"), "{middled}");
        assert_eq!(make_snippet("abcdef", 1), "…");
    }
}
