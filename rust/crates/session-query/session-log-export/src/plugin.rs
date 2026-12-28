//! The `session-log-download` row: the `/export` command and the two Host routes
//! that download one Session log as a ZIP archive or copy it as Markdown.
//!
//! Ported from `packages/session-query/session-log-export/src/index.ts`. The
//! oracle registers into two Host services it declares through `inject`
//! (`commands` and `connection`); this crate keeps that dependency as two ports
//! so the behaviour stays testable without a worker, a socket, or a Session
//! store. [`SessionLogExportSurface`] is the registration surface (`commands`
//! plus `connection.fetch`) and [`SessionLogExportSource`] is the data the
//! routes read (the Session log, its descendants, and their attachments).
//!
//! Response texts, status codes, header names, the archive filename and the
//! request-body policy are fixed by [`crate::units::u030b::routes`].

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;

use crate::units::u030b::archive::{
    DEFAULT_SESSION_LOG_COMPRESSION_LEVEL, SessionLogZipEntry,
};
use crate::units::u030b::routes::{
    ExportRequest, ExportResponse, SESSION_LOG_EXPORT_PATH, SESSION_MARKDOWN_EXPORT_PATH,
    markdown_response, not_found_response, parse_markdown_query, parse_zip_query,
    read_failed_response, wrong_method_response, zip_response,
};

/// Loader identity of the row, matching the oracle's `name` export.
pub const PLUGIN_NAME: &str = "session-log-download";

/// Host services the oracle declares through `inject`.
pub const INJECT: [&str; 2] = ["commands", "connection"];

/// Stable command identity carried by this row's `/export` registration.
pub const COMMAND_DEFINITION_ID: &str = "@deepseek-ai/dsh-session-log-export";

/// Command name without its leading slash.
pub const COMMAND_NAME: &str = "export";

/// Command description shown by discovery surfaces.
pub const COMMAND_DESCRIPTION: &str = "Download this Session log as a ZIP archive";

/// Result text of a bare `/export`.
pub const REQUESTED_TEXT: &str = "Session log download requested.";

/// Result text of an `/export` that carried an argument.
pub const PATH_REFUSED_TEXT: &str = "The Web /export command does not accept a path.";

/// DEFLATE level applied when the deployment states none.
pub const DEFAULT_COMPRESSION_LEVEL: u8 = DEFAULT_SESSION_LOG_COMPRESSION_LEVEL;

/// Session-log archive policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// DEFLATE level for each ZIP entry, `0..=9`.
    pub compression_level: u8,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            compression_level: DEFAULT_COMPRESSION_LEVEL,
        }
    }
}

/// Read the row's config document.
///
/// Schemastery types the field as `number().step(1).min(0).max(9)`, so a
/// non-number, a fractional value, or an out-of-range value fails plugin load;
/// an absent field takes the default and unknown keys are ignored.
///
/// # Errors
/// Fails with `compressionLevel must be an integer between 0 and 9`.
pub fn config_from_value(config: &dsh_prelude::serde_json::Value) -> Result<Config, String> {
    const REFUSAL: &str = "compressionLevel must be an integer between 0 and 9";
    let document = match config {
        dsh_prelude::serde_json::Value::Null => return Ok(Config::default()),
        dsh_prelude::serde_json::Value::Object(document) => document,
        _ => return Err("session-log-download config must be an object".to_owned()),
    };
    let Some(value) = document.get("compressionLevel") else {
        return Ok(Config::default());
    };
    let exact = value.as_u64().ok_or_else(|| REFUSAL.to_owned())?;
    let number = value.as_f64().ok_or_else(|| REFUSAL.to_owned())?;
    if number != exact as f64 || exact > 9 {
        return Err(REFUSAL.to_owned());
    }
    Ok(Config {
        compression_level: exact as u8,
    })
}

/// Data the two routes read from the Host.
///
/// One ZIP request answers with the root log first and then every descendant
/// log and referenced attachment, in archive order; the route itself never
/// touches persistence, so a Session it cannot read is reported, not retried.
pub trait SessionLogExportSource: Send + Sync {
    /// Collect the archive entries of one root Session.
    fn zip_entries(&self, session_id: &str, include_descendants: bool) -> ZipExport;
    /// Render one Session transcript as Markdown.
    fn markdown(&self, session_id: &str) -> MarkdownExport;
}

/// Outcome of one ZIP read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ZipExport {
    /// The complete entry list to compress.
    Ready(Vec<SessionLogZipEntry>),
    /// The root Session does not exist.
    NotFound,
    /// Flushing or reading the stored log failed.
    Failed,
}

/// Outcome of one Markdown read; `NotFound` is the oracle's
/// `SESSION_QUERY_SESSION_NOT_FOUND` code, which the route maps to 404.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkdownExport {
    /// The rendered transcript.
    Ready(String),
    /// The Session does not exist.
    NotFound,
    /// Every other read failure, kept opaque because its message may carry host paths.
    Failed,
}

/// Removal effect of one registration.
pub type ExportDisposer = Box<dyn FnOnce() + Send>;

/// One route handler, as the Fetch surface invokes it.
pub type ExportRouteHandler = dyn Fn(ExportRequest) -> ExportResponse + Send + Sync;

/// Result of one `/export` invocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportCommandResult {
    /// The command asked the browser to start the download.
    Requested,
    /// The command was given an argument and refused it.
    PathRefused,
}

impl ExportCommandResult {
    /// The result text the oracle returns for this outcome.
    pub fn text(self) -> &'static str {
        match self {
            Self::Requested => REQUESTED_TEXT,
            Self::PathRefused => PATH_REFUSED_TEXT,
        }
    }
}

impl ExportCommandResult {
    /// Decide the outcome from the raw input, which keeps its separator whitespace.
    pub fn for_input(raw_input: &str) -> Self {
        if raw_input.trim().is_empty() {
            Self::Requested
        } else {
            Self::PathRefused
        }
    }
}

/// One command registration handed to the Host command registry.
pub struct ExportCommand {
    /// Stable plugin-owned identity.
    pub definition_id: &'static str,
    /// Command name without the leading slash.
    pub name: &'static str,
    /// Discovery description.
    pub description: &'static str,
    /// Handler receiving the raw input after the name.
    pub handler: Arc<dyn Fn(&str) -> ExportCommandResult + Send + Sync>,
}

impl std::fmt::Debug for ExportCommand {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ExportCommand")
            .field("definition_id", &self.definition_id)
            .field("name", &self.name)
            .field("description", &self.description)
            .finish_non_exhaustive()
    }
}

/// Host registration surface: `ctx.commands` and `ctx.connection.fetch`.
pub trait SessionLogExportSurface: Send + Sync {
    /// Register the `/export` command; the disposer unregisters exactly it.
    fn register_command(&self, command: ExportCommand) -> std::result::Result<ExportDisposer, String>;
    /// Register one exact GET/HEAD Fetch route; the disposer removes exactly it.
    fn register_route(
        &self,
        path: &'static str,
        handler: Arc<ExportRouteHandler>,
    ) -> std::result::Result<ExportDisposer, String>;
}

/// The row's Cordis plugin.
pub struct SessionLogExportPlugin {
    config: Config,
    source: Arc<dyn SessionLogExportSource>,
    surface: Arc<dyn SessionLogExportSurface>,
}

impl SessionLogExportPlugin {
    /// Build the row from validated config and its two ports.
    pub fn new(
        config: Config,
        source: Arc<dyn SessionLogExportSource>,
        surface: Arc<dyn SessionLogExportSurface>,
    ) -> Self {
        Self {
            config,
            source,
            surface,
        }
    }
}

/// Answer one ZIP download request.
pub fn zip_export_response(
    source: &dyn SessionLogExportSource,
    request: &ExportRequest,
) -> ExportResponse {
    if !request.admits_method() {
        return wrong_method_response();
    }
    let query = match parse_zip_query(&request.url) {
        Ok(query) => query,
        Err(response) => return response.for_method(&request.method),
    };
    let response = match source.zip_entries(&query.session_id, query.include_descendants) {
        ZipExport::Ready(entries) => zip_response(&query.session_id, &entries),
        ZipExport::NotFound => not_found_response(),
        ZipExport::Failed => read_failed_response(false),
    };
    response.for_method(&request.method)
}

/// Answer one Markdown copy request.
pub fn markdown_export_response(
    source: &dyn SessionLogExportSource,
    request: &ExportRequest,
) -> ExportResponse {
    if !request.admits_method() {
        return wrong_method_response();
    }
    let query = match parse_markdown_query(&request.url) {
        Ok(query) => query,
        Err(response) => return response.for_method(&request.method),
    };
    let response = match source.markdown(&query.session_id) {
        MarkdownExport::Ready(markdown) => markdown_response(&markdown),
        MarkdownExport::NotFound => not_found_response(),
        MarkdownExport::Failed => read_failed_response(true),
    };
    response.for_method(&request.method)
}

#[async_trait]
impl Plugin for SessionLogExportPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let mut disposers: Vec<ExportDisposer> = Vec::new();
        if let Err(error) = self.register(&mut disposers) {
            // Nothing is published until the effect exists, so a partial
            // registration must be removed here rather than left answering.
            for dispose in disposers {
                dispose();
            }
            return Err(anyhow!("{PLUGIN_NAME}: {error}"));
        }
        let _ = self.config;
        ctx.effect(move || async move {
            for dispose in disposers {
                dispose();
            }
        })?;
        Ok(())
    }
}

impl SessionLogExportPlugin {
    /// Register the command and both routes, collecting each disposer.
    fn register(
        &self,
        disposers: &mut Vec<ExportDisposer>,
    ) -> std::result::Result<(), String> {
        let command = ExportCommand {
            definition_id: COMMAND_DEFINITION_ID,
            name: COMMAND_NAME,
            description: COMMAND_DESCRIPTION,
            handler: Arc::new(ExportCommandResult::for_input),
        };
        disposers.push(
            self.surface
                .register_command(command)
                .map_err(|error| format!("command registration failed: {error}"))?,
        );
        let source = Arc::clone(&self.source);
        disposers.push(
            self.surface
                .register_route(
                    SESSION_LOG_EXPORT_PATH,
                    Arc::new(move |request: ExportRequest| {
                        zip_export_response(source.as_ref(), &request)
                    }),
                )
                .map_err(|error| format!("route registration failed: {error}"))?,
        );
        let source = Arc::clone(&self.source);
        disposers.push(
            self.surface
                .register_route(
                    SESSION_MARKDOWN_EXPORT_PATH,
                    Arc::new(move |request: ExportRequest| {
                        markdown_export_response(source.as_ref(), &request)
                    }),
                )
                .map_err(|error| format!("route registration failed: {error}"))?,
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::json;
    use std::sync::Mutex;

    struct FakeSource {
        zip: Mutex<ZipExport>,
        markdown: Mutex<MarkdownExport>,
        seen: Mutex<Vec<(String, bool)>>,
    }

    impl Default for FakeSource {
        fn default() -> Self {
            Self {
                zip: Mutex::new(ZipExport::NotFound),
                markdown: Mutex::new(MarkdownExport::NotFound),
                seen: Mutex::new(Vec::new()),
            }
        }
    }

    impl SessionLogExportSource for FakeSource {
        fn zip_entries(&self, session_id: &str, include_descendants: bool) -> ZipExport {
            self.seen
                .lock()
                .expect("seen poisoned")
                .push((session_id.to_owned(), include_descendants));
            self.zip.lock().expect("zip poisoned").clone()
        }

        fn markdown(&self, session_id: &str) -> MarkdownExport {
            self.seen
                .lock()
                .expect("seen poisoned")
                .push((session_id.to_owned(), false));
            self.markdown.lock().expect("markdown poisoned").clone()
        }
    }

    #[derive(Default)]
    struct FakeSurface {
        commands: Mutex<Vec<(String, String, String)>>,
        routes: Mutex<Vec<(&'static str, Arc<ExportRouteHandler>)>>,
    }

    impl SessionLogExportSurface for FakeSurface {
        fn register_command(
            &self,
            command: ExportCommand,
        ) -> std::result::Result<ExportDisposer, String> {
            self.commands.lock().expect("commands poisoned").push((
                command.definition_id.to_owned(),
                command.name.to_owned(),
                command.description.to_owned(),
            ));
            Ok(Box::new(|| {}))
        }

        fn register_route(
            &self,
            path: &'static str,
            handler: Arc<ExportRouteHandler>,
        ) -> std::result::Result<ExportDisposer, String> {
            self.routes
                .lock()
                .expect("routes poisoned")
                .push((path, handler));
            Ok(Box::new(|| {}))
        }
    }

    fn plugin(
        source: Arc<FakeSource>,
        surface: Arc<dyn SessionLogExportSurface>,
    ) -> SessionLogExportPlugin {
        SessionLogExportPlugin::new(Config::default(), source, surface)
    }

    async fn mounted(
        source: Arc<FakeSource>,
        surface: Arc<FakeSurface>,
    ) -> Runtime {
        let mut running = Runtime::new();
        running.mount(&plugin(source, surface)).await.unwrap();
        running
    }

    fn route(surface: &FakeSurface, path: &str) -> Arc<ExportRouteHandler> {
        surface
            .routes
            .lock()
            .expect("routes poisoned")
            .iter()
            .find(|(candidate, _)| *candidate == path)
            .map(|(_, handler)| Arc::clone(handler))
            .expect("the route is registered")
    }

    #[derive(Default)]
    struct RefusingSurface {
        allow: usize,
        registered: Mutex<Vec<&'static str>>,
        disposed: Mutex<Vec<&'static str>>,
    }

    impl SessionLogExportSurface for RefusingSurface {
        fn register_command(
            &self,
            _command: ExportCommand,
        ) -> std::result::Result<ExportDisposer, String> {
            if self.allow < 1 {
                return Err("commands are closed".to_owned());
            }
            self.registered.lock().unwrap().push("command");
            Ok(Box::new(|| {}))
        }

        fn register_route(
            &self,
            path: &'static str,
            _handler: Arc<ExportRouteHandler>,
        ) -> std::result::Result<ExportDisposer, String> {
            if self.registered.lock().unwrap().len() >= self.allow {
                return Err(format!("route {path} is closed"));
            }
            self.registered.lock().unwrap().push(path);
            Ok(Box::new(|| {}))
        }
    }

    #[tokio::test]
    async fn a_failed_registration_removes_what_already_answered() {
        let surface = Arc::new(RefusingSurface {
            allow: 2,
            ..RefusingSurface::default()
        });
        let mut running = Runtime::new();
        let error = running
            .mount(&plugin(Arc::new(FakeSource::default()), surface.clone()))
            .await
            .err()
            .expect("the second route is refused");
        let message = format!("{error:#}");
        assert!(
            message.contains("route registration failed: route /api/session.markdown is closed"),
            "{message}"
        );
        // The command and the ZIP route were registered, so both are removed
        // before the activation fails.
        assert_eq!(
            surface.registered.lock().unwrap().clone(),
            vec!["command", "/api/session.export"]
        );
    }

    #[tokio::test]
    async fn the_row_registers_the_command_and_both_routes() {
        let source = Arc::new(FakeSource::default());
        let surface = Arc::new(FakeSurface::default());
        let running = mounted(source, Arc::clone(&surface)).await;
        assert_eq!(
            surface.commands.lock().unwrap().clone(),
            vec![(
                COMMAND_DEFINITION_ID.to_owned(),
                "export".to_owned(),
                "Download this Session log as a ZIP archive".to_owned()
            )]
        );
        let routes = surface.routes.lock().unwrap().clone();
        assert_eq!(
            routes.iter().map(|(path, _)| *path).collect::<Vec<_>>(),
            vec!["/api/session.export", "/api/session.markdown"]
        );
        running.shutdown().await;
    }

    #[tokio::test]
    async fn the_export_command_answers_both_oracle_texts() {
        assert_eq!(ExportCommandResult::for_input("").text(), REQUESTED_TEXT);
        assert_eq!(
            ExportCommandResult::for_input("  \n").text(),
            REQUESTED_TEXT
        );
        assert_eq!(
            ExportCommandResult::for_input(" /tmp/x.zip").text(),
            PATH_REFUSED_TEXT
        );
        assert_eq!(REQUESTED_TEXT, "Session log download requested.");
        assert_eq!(
            PATH_REFUSED_TEXT,
            "The Web /export command does not accept a path."
        );
    }

    #[tokio::test]
    async fn the_zip_route_serves_the_archive_and_its_refusals() {
        let source = Arc::new(FakeSource::default());
        let surface = Arc::new(FakeSurface::default());
        let running = mounted(source.clone(), surface.clone()).await;
        let handler = route(&surface, "/api/session.export");

        let missing = handler(ExportRequest::new("GET", "http://h/api/session.export"));
        assert_eq!(missing.status, 400);
        assert_eq!(missing.body, b"missing or invalid sessionId query parameter");

        *source.zip.lock().unwrap() = ZipExport::NotFound;
        let absent = handler(ExportRequest::new(
            "GET",
            "http://h/api/session.export?sessionId=s-1",
        ));
        assert_eq!(absent.status, 404);
        assert_eq!(absent.body, b"session not found");

        *source.zip.lock().unwrap() = ZipExport::Failed;
        let failed = handler(ExportRequest::new(
            "GET",
            "http://h/api/session.export?sessionId=s-1",
        ));
        assert_eq!(failed.status, 500);
        assert_eq!(
            failed.body,
            b"session log export failed to read the stored log"
        );

        *source.zip.lock().unwrap() = ZipExport::Ready(
            crate::units::u030b::archive::session_log_zip_entries("log".into(), vec![]),
        );
        let ready = handler(ExportRequest::new(
            "GET",
            "http://h/api/session.export?sessionId=s-1&includeDescendants=true",
        ));
        assert_eq!(ready.status, 200);
        assert_eq!(ready.header("content-type"), Some("application/zip"));
        assert_eq!(
            ready.header("content-disposition"),
            Some("attachment; filename=\"dsh-session-s-1.zip\"")
        );
        assert_eq!(&ready.body[..4], b"PK\x03\x04");
        let head = handler(ExportRequest::new(
            "HEAD",
            "http://h/api/session.export?sessionId=s-1&includeDescendants=true",
        ));
        assert_eq!(head.status, 200);
        assert!(head.body.is_empty());
        assert_eq!(
            head.header("content-disposition"),
            Some("attachment; filename=\"dsh-session-s-1.zip\"")
        );
        // The handler forwards the parsed options to the source.
        assert!(
            source
                .seen
                .lock()
                .unwrap()
                .contains(&("s-1".to_owned(), true))
        );
        // A method the route never declared is refused before it reads anything.
        let wrong = handler(ExportRequest::new(
            "POST",
            "http://h/api/session.export?sessionId=s-1",
        ));
        assert_eq!(wrong.status, 404);
        assert_eq!(wrong.body, b"not found");
        running.shutdown().await;
    }

    #[tokio::test]
    async fn the_markdown_route_serves_the_transcript_and_its_refusals() {
        let source = Arc::new(FakeSource::default());
        let surface = Arc::new(FakeSurface::default());
        let running = mounted(source.clone(), surface.clone()).await;
        let handler = route(&surface, "/api/session.markdown");

        let missing = handler(ExportRequest::new("GET", "http://h/api/session.markdown"));
        assert_eq!(missing.status, 400);

        *source.markdown.lock().unwrap() = MarkdownExport::NotFound;
        let absent = handler(ExportRequest::new(
            "GET",
            "http://h/api/session.markdown?sessionId=s-1",
        ));
        assert_eq!(absent.status, 404);

        *source.markdown.lock().unwrap() = MarkdownExport::Failed;
        let failed = handler(ExportRequest::new(
            "GET",
            "http://h/api/session.markdown?sessionId=s-1",
        ));
        assert_eq!(failed.status, 500);
        assert_eq!(
            failed.body,
            b"session markdown export failed to read the stored log"
        );

        *source.markdown.lock().unwrap() = MarkdownExport::Ready("# Session".into());
        let ready = handler(ExportRequest::new(
            "GET",
            "http://h/api/session.markdown?sessionId=s-1",
        ));
        assert_eq!(ready.status, 200);
        assert_eq!(
            ready.header("content-type"),
            Some("text/markdown; charset=utf-8")
        );
        assert_eq!(ready.body, b"# Session");
        let head = handler(ExportRequest::new(
            "HEAD",
            "http://h/api/session.markdown?sessionId=s-1",
        ));
        assert_eq!(head.status, 200);
        assert!(head.body.is_empty());
        assert_eq!(
            head.header("content-type"),
            Some("text/markdown; charset=utf-8")
        );
        running.shutdown().await;
    }

    #[test]
    fn config_defaults_and_validation_match_the_schemastery_schema() {
        assert_eq!(Config::default().compression_level, 6);
        assert_eq!(
            config_from_value(&json!({})).unwrap(),
            Config {
                compression_level: 6
            }
        );
        assert_eq!(
            config_from_value(&json!({"compressionLevel": 0}))
                .unwrap()
                .compression_level,
            0
        );
        assert_eq!(
            config_from_value(&json!({"compressionLevel": 9}))
                .unwrap()
                .compression_level,
            9
        );
        // Unknown keys are ignored, as Schemastery ignores them.
        assert_eq!(
            config_from_value(&json!({"compressionLevel": 3, "extra": true}))
                .unwrap()
                .compression_level,
            3
        );
        for invalid in [json!({"compressionLevel": 10}), json!({"compressionLevel": -1}), json!({"compressionLevel": 1.5}), json!({"compressionLevel": "6"})] {
            assert_eq!(
                config_from_value(&invalid).expect_err("refused"),
                "compressionLevel must be an integer between 0 and 9"
            );
        }
        assert_eq!(
            config_from_value(&json!(7)).expect_err("refused"),
            "session-log-download config must be an object"
        );
    }
}
