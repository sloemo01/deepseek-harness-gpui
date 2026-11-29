mod sandbox;
mod window;

use async_trait::async_trait;
use dsh_fs_fs::units::u113a::tool_facade::{
    Tool, ToolContext, ToolError, ToolSchema, canonical_tool_schema,
};
use dsh_fs_fs::{
    EditRequest, EntryKind, FileSystem, FsError, FsErrorCode, FsTarget, FsVersion, WriteIntent,
};
use dsh_fs_fs_observation_policy::units::u112a::{Observations, WriteGuard};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
pub use window::{ReadCaps, ReadResult};

#[derive(Clone, Copy)]
pub enum Operation {
    Read(ReadCaps),
    Write,
    Edit,
}

#[derive(Clone)]
pub enum ObservationPolicy {
    Disabled,
    Agentless,
    Session(Arc<Observations>),
}

#[derive(Clone)]
pub struct FsTool {
    operation: Operation,
    provider: Arc<dyn FileSystem>,
    observations: ObservationPolicy,
    sandbox: FsSandboxController,
}

#[derive(Deserialize)]
struct ReadArgs {
    file_path: String,
    offset: Option<f64>,
    limit: Option<f64>,
}
#[derive(Deserialize)]
struct WriteArgs {
    file_path: String,
    content: String,
    sandbox_permissions: Option<String>,
    justification: Option<String>,
}
#[derive(Deserialize)]
struct EditArgs {
    file_path: String,
    old_string: String,
    new_string: String,
    #[serde(default)]
    replace_all: bool,
    sandbox_permissions: Option<String>,
    justification: Option<String>,
}

fn parse<T: serde::de::DeserializeOwned>(input: Value) -> Result<T, ToolError> {
    serde_json::from_value(input).map_err(|error| ToolError::invalid_args(error.to_string()))
}

fn positive(value: Option<f64>, fallback: usize, field: &str) -> Result<usize, ToolError> {
    match value {
        None => Ok(fallback),
        Some(value) if value >= 1.0 && value < usize::MAX as f64 && value.fract() == 0.0 => {
            Ok(value as usize)
        }
        _ => Err(ToolError::invalid_args(format!(
            "{field} must be a positive integer"
        ))),
    }
}

fn remediated(error: FsError, path: &Path) -> ToolError {
    let message = match error.code {
        FsErrorCode::NotObserved => format!(
            "cannot modify \"{}\": file has not been read — read the file, then retry",
            path.display()
        ),
        FsErrorCode::StaleVersion => format!("{error} — re-read the file, then retry"),
        _ => return error.into(),
    };
    ToolError::new("FsError", error.code.as_str(), message)
}

impl FsTool {
    pub fn new(
        operation: Operation,
        provider: Arc<dyn FileSystem>,
        observations: ObservationPolicy,
    ) -> Self {
        if provider.sandbox_mode().is_some() {
            panic!(
                "tool-fs: the mounted filesystem confines but no FsSandboxController was composed"
            )
        }
        Self::with_sandbox(
            operation,
            provider,
            observations,
            FsSandboxController::unconfined(),
        )
    }

    pub fn with_sandbox(
        operation: Operation,
        provider: Arc<dyn FileSystem>,
        observations: ObservationPolicy,
        sandbox: FsSandboxController,
    ) -> Self {
        if provider.sandbox_mode().is_some() != sandbox.confined() {
            panic!(
                "tool-fs: filesystem sandbox capability and escalation controller composition disagree"
            )
        }
        Self {
            operation,
            provider,
            observations,
            sandbox,
        }
    }

    fn target(&self, cwd: &Path, input: &str) -> Result<FsTarget, ToolError> {
        if input.trim().is_empty() {
            return Err(ToolError::invalid_args(
                "file_path must be a non-empty string",
            ));
        }
        let path = Path::new(input);
        let path = if path.starts_with("~") {
            path.to_path_buf()
        } else {
            cwd.join(path)
        };
        self.provider.resolve(&path).map_err(Into::into)
    }

    fn observe(&self, target: &FsTarget, version: Option<FsVersion>) {
        if let ObservationPolicy::Session(observations) = &self.observations {
            observations.observe(target, version);
        }
    }

    fn run(
        &self,
        input: Value,
        context: &ToolContext,
        sandbox_policy: Option<&dsh_sandbox_sandbox::units::u110b::SandboxExecutionPolicy>,
    ) -> Result<Value, ToolError> {
        context.check_cancelled()?;
        match self.operation {
            Operation::Read(caps) => {
                let args: ReadArgs = parse(input)?;
                let offset = positive(args.offset, 1, "offset")?;
                let limit = positive(args.limit, caps.limit, "limit")?;
                if limit > caps.limit {
                    return Err(ToolError::invalid_args(format!(
                        "limit must be less than or equal to {}",
                        caps.limit
                    )));
                }
                let target = self.target(&context.cwd, &args.file_path)?;
                let Some(info) = self.provider.stat(&target)? else {
                    self.observe(&target, None);
                    return Err(FsError::at(
                        FsErrorCode::NotFound,
                        "read",
                        &target.display_path,
                        "not found",
                    )
                    .into());
                };
                if info.kind != EntryKind::File {
                    return Err(FsError::at(
                        FsErrorCode::NotRegularFile,
                        "read",
                        &target.display_path,
                        "not a regular file",
                    )
                    .into());
                }
                let data = self.provider.read_bytes(&target, caps.max_file_bytes)?;
                let result = window::build(&data, &target, offset, limit, caps, context)?;
                self.observe(&target, Some(info.version));
                serde_json::to_value(result).map_err(|error| {
                    ToolError::new("ToolError", "TOOL_RESULT_INVALID", error.to_string())
                })
            }
            Operation::Write => {
                let args: WriteArgs = parse(input)?;
                let target = self.target(&context.cwd, &args.file_path)?;
                let guard = match &self.observations {
                    ObservationPolicy::Disabled => None,
                    ObservationPolicy::Agentless => Some(WriteGuard::CreateIfAbsent),
                    ObservationPolicy::Session(observations) => {
                        Some(observations.write_intent(&target))
                    }
                };
                let intent = guard.as_ref().map(|guard| match guard {
                    WriteGuard::CreateIfAbsent => WriteIntent::CreateIfAbsent,
                    WriteGuard::ReplaceIfVersion(version) => WriteIntent::ReplaceIfVersion(version),
                });
                context.check_cancelled()?;
                let outcome = self
                    .provider
                    .write_text_with_policy(&target, &args.content, intent, sandbox_policy)
                    .map_err(|error| {
                        remediated(
                            self.sandbox.map_error(error, sandbox_policy),
                            &target.display_path,
                        )
                    })?;
                self.observe(&target, Some(outcome.version));
                Ok(
                    json!({"path":display_path(&target.key), "operation": if outcome.created { "create" } else { "update" },
                    "before":outcome.before, "after":outcome.after}),
                )
            }
            Operation::Edit => {
                let args: EditArgs = parse(input)?;
                if args.old_string.is_empty() {
                    return Err(ToolError::invalid_args(
                        "old_string must be a non-empty string",
                    ));
                }
                if args.old_string == args.new_string {
                    return Err(ToolError::invalid_args(
                        "old_string and new_string must differ",
                    ));
                }
                let target = self.target(&context.cwd, &args.file_path)?;
                let guard = match &self.observations {
                    ObservationPolicy::Disabled => None,
                    ObservationPolicy::Agentless => {
                        return Err(remediated(
                            FsError::new(FsErrorCode::NotObserved, "no session"),
                            &target.display_path,
                        ));
                    }
                    ObservationPolicy::Session(observations) => Some(
                        observations
                            .edit_intent(&target)
                            .map_err(|error| remediated(error, &target.display_path))?,
                    ),
                };
                context.check_cancelled()?;
                let outcome = self
                    .provider
                    .edit_text_with_policy(
                        &target,
                        EditRequest {
                            old: &args.old_string,
                            new: &args.new_string,
                            replace_all: args.replace_all,
                        },
                        guard.as_ref(),
                        sandbox_policy,
                    )
                    .map_err(|error| {
                        remediated(
                            self.sandbox.map_error(error, sandbox_policy),
                            &target.display_path,
                        )
                    })?;
                self.observe(&target, Some(outcome.version));
                Ok(
                    json!({"path":display_path(&target.key), "before":outcome.before, "after":outcome.after}),
                )
            }
        }
    }
}

fn display_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[async_trait]
impl Tool for FsTool {
    fn schema(&self) -> ToolSchema {
        let field = |description| json!({"type":"string", "description":description});
        let (name, description, properties, required) = match self.operation {
            Operation::Read(caps) => (
                "read",
                "Read a UTF-8 text file and return line-numbered content.",
                json!({
                    "file_path":field("Path to read, resolved by the filesystem backend."),
                    "offset":{"type":"number", "description":"1-based first line to return. Defaults to 1."},
                    "limit":{"type":"number", "description":format!("Maximum number of lines to return. Defaults to {}.", caps.limit)}
                }),
                vec!["file_path"],
            ),
            Operation::Write => (
                "write",
                "Create or fully replace a UTF-8 text file.",
                json!({
                    "file_path":field("Path to write, resolved by the filesystem backend. Provide `file_path` before `content` in the arguments."),
                    "content":field("Full UTF-8 text content to write.")
                }),
                vec!["file_path", "content"],
            ),
            Operation::Edit => (
                "edit",
                "Edit an existing UTF-8 text file by replacing literal text.",
                json!({
                    "file_path":field("Path to edit, resolved by the filesystem backend. Provide `file_path` before `old_string` and `new_string` in the arguments."),
                    "old_string":field("Literal text to replace."),
                    "new_string":field("Literal replacement text. Use an empty string to delete the match."),
                    "replace_all":{"type":"boolean", "description":"Replace all matches. Defaults to false; when false, old_string must appear exactly once."}
                }),
                vec!["file_path", "old_string", "new_string"],
            ),
        };
        let mut properties = properties;
        if matches!(self.operation, Operation::Write | Operation::Edit)
            && !self.sandbox.escalation_modes().is_empty()
        {
            let object = properties.as_object_mut().expect("tool properties object");
            for (key, value) in self
                .sandbox
                .schema_fields()
                .as_object()
                .expect("escalation schema fields object")
            {
                object.insert(key.clone(), value.clone());
            }
        }
        canonical_tool_schema(
            name,
            description,
            json!({"type":"object","properties":properties,"required":required}),
        )
    }

    fn output_schema(&self) -> Value {
        let (properties, required) = match self.operation {
            Operation::Read(_) => (
                json!({
                    "path":{"type":"string"}, "offset":{"type":"integer"}, "totalLines":{"type":"integer"},
                    "lines":{"type":"array", "items": {"type":"object","additionalProperties":false,
                        "required":["number","text"],"properties":{"number":{"type":"integer"},"text":{"type":"string"}}}}
                }),
                vec!["path", "offset", "totalLines", "lines"],
            ),
            Operation::Write => (
                json!({
                    "path":{"type":"string"}, "operation":{"type":"string","enum":["create","update"]},
                    "before":{"oneOf":[{"type":"string"},{"type":"null"}]}, "after":{"type":"string"},
                }),
                vec!["path", "operation", "before", "after"],
            ),
            Operation::Edit => (
                json!({"path":{"type":"string"},"before":{"type":"string"},"after":{"type":"string"}}),
                vec!["path", "before", "after"],
            ),
        };
        json!({"type":"object","additionalProperties":false,"properties":properties,"required":required})
    }

    async fn execute(&self, input: Value, context: &ToolContext) -> Result<Value, ToolError> {
        let sandbox_policy = match self.operation {
            Operation::Read(_) => None,
            Operation::Write => {
                // Validate the tool arguments before policy resolution, exactly
                // as the oracle does; a malformed mutation must never request approval.
                let args: WriteArgs = parse(input.clone())?;
                if args.file_path.trim().is_empty() {
                    return Err(ToolError::invalid_args(
                        "file_path must be a non-empty string",
                    ));
                }
                self.sandbox
                    .resolve_policy(
                        "write",
                        FsEscalationArgs {
                            sandbox_permissions: args.sandbox_permissions.as_deref(),
                            justification: args.justification.as_deref(),
                        },
                        context,
                    )
                    .await?
            }
            Operation::Edit => {
                let args: EditArgs = parse(input.clone())?;
                if args.file_path.trim().is_empty() {
                    return Err(ToolError::invalid_args(
                        "file_path must be a non-empty string",
                    ));
                }
                if args.old_string.is_empty() {
                    return Err(ToolError::invalid_args(
                        "old_string must be a non-empty string",
                    ));
                }
                if args.old_string == args.new_string {
                    return Err(ToolError::invalid_args(
                        "old_string and new_string must differ",
                    ));
                }
                self.sandbox
                    .resolve_policy(
                        "edit",
                        FsEscalationArgs {
                            sandbox_permissions: args.sandbox_permissions.as_deref(),
                            justification: args.justification.as_deref(),
                        },
                        context,
                    )
                    .await?
            }
        };
        let tool = self.clone();
        let context = context.clone();
        tokio::task::spawn_blocking(move || tool.run(input, &context, sandbox_policy.as_ref()))
            .await
            .map_err(|error| ToolError::new("FsError", "FS_IO_ERROR", error.to_string()))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_fs_fs_local::LocalFileSystem;

    #[tokio::test]
    async fn composes_observation_guards_and_bounded_read_results() {
        let dir = tempfile::tempdir().unwrap();
        let cwd = dir.path().canonicalize().unwrap();
        let context = ToolContext {
            cwd: cwd.clone(),
            cancellation: Default::default(),
            ..Default::default()
        };
        let provider = Arc::new(LocalFileSystem::new(&cwd, 1024).unwrap());
        let obs = ObservationPolicy::Session(Arc::new(Observations::default()));
        let write = FsTool::new(Operation::Write, provider.clone(), obs.clone());
        let edit = FsTool::new(Operation::Edit, provider.clone(), obs.clone());
        let args = json!({"file_path":"test.txt","old_string":"hello","new_string":"bye"});
        assert_eq!(
            edit.execute(args.clone(), &context).await.unwrap_err().code,
            "FS_NOT_OBSERVED"
        );
        assert_eq!(
            write
                .execute(
                    json!({"file_path":"test.txt","content":"hello\r\nworld"}),
                    &context
                )
                .await
                .unwrap()["operation"],
            "create"
        );
        assert_eq!(
            edit.execute(args, &context).await.unwrap()["after"],
            "bye\nworld"
        );
        let read = FsTool::new(
            Operation::Read(ReadCaps {
                limit: 2,
                max_line_length: 15,
                max_bytes: 3,
                max_file_bytes: 100,
            }),
            provider,
            obs,
        );
        let result = read
            .execute(json!({"file_path":"test.txt"}), &context)
            .await
            .unwrap();
        assert_eq!(result["totalLines"], 2);
        assert_eq!(result["lines"], json!([{"number":1,"text":"bye"}]));
        assert_eq!(
            read.execute(json!({"file_path":"test.txt","offset":3}), &context)
                .await
                .unwrap_err()
                .code,
            "FS_NOT_FOUND"
        );
        write
            .execute(json!({"file_path":"test.txt","content":""}), &context)
            .await
            .unwrap();
        assert_eq!(
            read.execute(json!({"file_path":"test.txt"}), &context)
                .await
                .unwrap()["lines"],
            json!([])
        );
    }

    #[tokio::test]
    async fn confining_write_edit_matrix_advertises_escalation_and_maps_denials() {
        use dsh_fs_fs_sandbox::units::u113a::SandboxedFileSystem;
        use dsh_sandbox_sandbox::units::u110b::{Policy, SandboxMode};

        let dir = tempfile::tempdir().unwrap();
        let cwd = dir.path().canonicalize().unwrap();
        let workspace = cwd.join("workspace");
        std::fs::create_dir(&workspace).unwrap();
        let local = Arc::new(LocalFileSystem::new(&cwd, 1024).unwrap());
        let fallback = Policy {
            mode: SandboxMode::ReadOnly,
            workspace_root: workspace.clone(),
            additional_writable_roots: Vec::new(),
        };
        let provider: Arc<dyn FileSystem> = Arc::new(SandboxedFileSystem {
            provider: local,
            policy: fallback.clone(),
        });
        let standing = dsh_sandbox_sandbox::units::u110b::SandboxExecutionPolicy {
            mode: SandboxMode::ReadOnly,
            workspace_root: workspace.to_string_lossy().into_owned(),
            additional_writable_roots: None,
            session_id: Some("session-1".into()),
        };
        let controller = || {
            FsSandboxController::confining(
                Arc::new(StaticSandboxPolicyResolver(standing.clone())),
                None,
            )
        };
        let write = FsTool::with_sandbox(
            Operation::Write,
            provider.clone(),
            ObservationPolicy::Disabled,
            controller(),
        );
        let edit = FsTool::with_sandbox(
            Operation::Edit,
            provider.clone(),
            ObservationPolicy::Disabled,
            controller(),
        );
        let read = FsTool::with_sandbox(
            Operation::Read(ReadCaps {
                limit: 2000,
                max_line_length: 2000,
                max_bytes: 50 * 1024,
                max_file_bytes: 10 * 1024 * 1024,
            }),
            provider,
            ObservationPolicy::Disabled,
            controller(),
        );
        for tool in [&write, &edit] {
            let properties = &tool.schema().parameters["properties"];
            assert_eq!(
                properties["sandbox_permissions"]["enum"],
                json!(["workspace-write", "danger-full-access"])
            );
            assert!(properties["justification"].is_object());
        }
        assert!(
            read.schema().parameters["properties"]
                .get("sandbox_permissions")
                .is_none()
        );
        let context = ToolContext {
            cwd: cwd.clone(),
            cancellation: Default::default(),
            ..Default::default()
        };
        let denied = write
            .execute(
                json!({"file_path":"outside.txt","content":"blocked"}),
                &context,
            )
            .await
            .unwrap_err();
        assert_eq!(denied.code, "FS_SANDBOX_DENIED");
        assert_eq!(
            denied.message,
            concat!(
                "[sandbox: file access denied under read-only mode]
",
                "[sandbox: escalation available — retry this exact operation once with sandbox_permissions (the narrowest wider mode that suffices) + justification; the approval prompt asks the user]"
            )
        );

        let plain_provider: Arc<dyn FileSystem> =
            Arc::new(LocalFileSystem::new(&cwd, 1024).unwrap());
        let plain = FsTool::new(
            Operation::Write,
            plain_provider,
            ObservationPolicy::Disabled,
        );
        assert!(
            plain.schema().parameters["properties"]
                .get("sandbox_permissions")
                .is_none()
        );
        let unavailable = plain
            .execute(
                json!({"file_path":"a.txt","content":"x","justification":"why"}),
                &context,
            )
            .await
            .unwrap_err();
        assert_eq!(unavailable.code, "INVALID_ARGS");
        assert!(
            unavailable
                .message
                .contains("not available in this composition")
        );
    }
}

pub mod diff;
pub mod executor;
pub mod image;
pub mod patch;
pub mod text;

pub use diff::*;
pub use executor::*;
pub use image::*;
pub use patch::*;
pub use sandbox::*;
pub use text::*;
