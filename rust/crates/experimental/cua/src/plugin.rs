//! Cordis plugin half of `packages/experimental/cua`.
//!
//! The row itself registers nothing: its TypeScript `apply()` is an empty host
//! marker, and the platform providers (`cua-macos`, `cua-windows`) call the
//! shared `installCua` library function. This module is that function's native
//! form: it owns the shared configuration, the `cuaAccess` permission service,
//! the exclusive `computerUse` provider registration, the guidance composition,
//! and the configuration-bound native request mapping every platform reuses.
//!
//! Not ported here, and reported by `ds-reports/port-b14.md`: the model-facing
//! `cua` tool schema (generated from the oracle's zod request union, which has no
//! Rust document), the `cua_run_code` program runtime (`cuaPrograms`), screenshot
//! attachment admission, and agent-scoped native connections.

use std::collections::BTreeSet;
use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_prelude::{
    anyhow::{Result, anyhow, bail},
    serde_json::{Map, Value, json},
};

pub use crate::units::u045a::CuaStartupCapabilities;
use crate::units::u045b::validate_application_id;
pub use crate::units::u045b::{CuaApplicationGrant, CuaApplicationId, CuaPermissionStore};
use crate::units::u045c::CuaScreenshotTarget;
use crate::units::u045c::NativeClientConfig;
use crate::units::u045c::protocol::validate_request;

/// Cordis plugin name used by loader diagnostics.
pub const NAME: &str = "cua";

/// Service key of the permission service the row publishes.
pub const ACCESS_SERVICE_KEY: &str = "cuaAccess";

/// Service key of the exclusive computer-use provider registry.
pub const COMPUTER_USE_SERVICE_KEY: &str = "computerUse";

/// Provider name this row claims in the computer-use registry.
pub const PROVIDER_NAME: &str = "dsh-cua";

/// Prompt section the tool registration publishes.
pub const PROMPT_SECTION_NAME: &str = "computer-use:dsh-cua";

/// Centrally owned prompt placement of the computer-use instructions.
pub const PROMPT_SECTION_ORDER_NAME: &str = "TOOL_COMPUTER_USE";

/// Notice admitted when no CUA instructions remain.
pub const PROMPT_RETIREMENT: &str = "The CUA instructions no longer apply.";

/// Model-facing description of the raw tool.
pub const TOOL_DESCRIPTION: &str = "Inspect desktop access, select an application and window, read AX state, capture screenshots or dispatch input. Use appHandle from getApp; verify actions by reading fresh state.";

/// The TS refusal when no attachment store exists for a screenshot.
pub const SCREENSHOT_NEEDS_ATTACHMENTS: &str = "CUA screenshots require an attachment store";

/// Methods that accept the explicit system-input option.
pub const SYSTEM_INPUT_METHODS: [&str; 6] = [
    "mouseMove",
    "toggleMouse",
    "click",
    "drag",
    "pressKey",
    "sendKeyEvent",
];

pub use crate::units::u045b::{
    CuaApplicationGrant as ApplicationGrant, CuaApplicationId as ApplicationId,
};

/// Fixed request-image target for screenshots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CuaScreenshotTargetConfig {
    pub long_edge: u32,
    pub max_bytes: u64,
}

/// Which tool form the platform instructions are for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuidanceKind {
    Raw,
    Standalone,
}

/// Shared configuration of every native CUA provider.
#[derive(Clone, Debug, PartialEq)]
pub struct CuaConfig {
    pub require_system_input_approval: bool,
    /// Preset receiving raw `cua`; `None` is the oracle's `false` (register globally).
    pub agent_preset: Option<String>,
    pub standalone_run_code: Value,
    pub screenshot_target: Option<CuaScreenshotTargetConfig>,
    pub allowed_apps: Vec<ApplicationGrant>,
    pub helper_path: Option<String>,
    pub build_timeout_ms: u64,
    pub timeout_ms: u64,
    pub connect_timeout_ms: u64,
    pub screenshot_timeout_ms: u64,
    pub ax_timeout_ms: u64,
    pub max_app_matches: u64,
    pub max_clipboard_bytes: u64,
    pub paste_read_timeout_ms: u64,
    pub max_request_bytes: u64,
    pub drag_duration_ms: u64,
    pub max_click_hold_ms: u64,
    pub drag_steps: u64,
    pub max_response_bytes: u64,
    pub text_event_interval_ms: f64,
    pub grace_ms: u64,
    pub max_elements: u64,
    pub max_depth: u64,
}

impl Default for CuaConfig {
    fn default() -> Self {
        Self {
            require_system_input_approval: true,
            agent_preset: Some("ptc".into()),
            standalone_run_code: json!({}),
            screenshot_target: None,
            allowed_apps: Vec::new(),
            helper_path: None,
            build_timeout_ms: 300_000,
            timeout_ms: 30_000,
            connect_timeout_ms: 5_000,
            screenshot_timeout_ms: 5_000,
            ax_timeout_ms: 3_000,
            max_app_matches: 20,
            max_clipboard_bytes: 32 * 1024 * 1024,
            paste_read_timeout_ms: 1_000,
            max_request_bytes: 1024 * 1024,
            drag_duration_ms: 400,
            max_click_hold_ms: 5_000,
            drag_steps: 20,
            max_response_bytes: 32 * 1024 * 1024,
            text_event_interval_ms: 0.25,
            grace_ms: 3_000,
            max_elements: 2_000,
            max_depth: 25,
        }
    }
}

/// Platform overrides of the shared schema; `cua-macos` raises both AX defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CuaConfigDefaults {
    pub max_elements: u64,
    pub max_depth: u64,
}

impl Default for CuaConfigDefaults {
    fn default() -> Self {
        Self {
            max_elements: 2_000,
            max_depth: 25,
        }
    }
}

impl CuaConfig {
    /// Parse one row's `config` object with the shared schema defaults.
    ///
    /// # Errors
    /// `$.<field> <schemastery message>` for a wrong type or a bound violation.
    pub fn from_value(value: &Value) -> Result<Self> {
        Self::from_value_with(value, CuaConfigDefaults::default())
    }

    /// Parse the shared fields with a platform provider's AX defaults.
    pub fn from_value_with(value: &Value, defaults: CuaConfigDefaults) -> Result<Self> {
        let base = Self::default();
        let agent_preset = match value.get("agentPreset") {
            None | Some(Value::Null) => base.agent_preset.clone(),
            Some(Value::Bool(false)) => None,
            Some(Value::String(name)) if !name.is_empty() => Some(name.clone()),
            Some(Value::String(_)) => bail!("$.agentPreset expected string >= 1 but got \"\""),
            Some(other) => bail!(
                "$.agentPreset expected string or false but got {}",
                display_json(other)
            ),
        };
        let screenshot_target = match value.get("screenshotTarget") {
            None | Some(Value::Null) => None,
            Some(target) => Some(parse_screenshot_target(target)?),
        };
        let allowed_apps = match value.get("allowedApps") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(items)) => items
                .iter()
                .enumerate()
                .map(|(index, item)| parse_grant(item, index))
                .collect::<Result<Vec<_>>>()?,
            Some(other) => bail!(
                "$.allowedApps expected array but got {}",
                display_json(other)
            ),
        };
        let standalone_run_code = match value.get("standaloneRunCode") {
            None | Some(Value::Null) => json!({}),
            Some(Value::Object(map)) => Value::Object(map.clone()),
            Some(other) => bail!(
                "$.standaloneRunCode expected object but got {}",
                display_json(other)
            ),
        };
        let config = Self {
            require_system_input_approval: boolean(
                value,
                "requireSystemInputApproval",
                base.require_system_input_approval,
            )?,
            agent_preset,
            standalone_run_code,
            screenshot_target,
            allowed_apps,
            helper_path: optional_string(value, "helperPath")?,
            build_timeout_ms: natural(
                value,
                "buildTimeoutMs",
                base.build_timeout_ms,
                1,
                i32::MAX as u64,
            )?,
            timeout_ms: natural(value, "timeoutMs", base.timeout_ms, 1, i32::MAX as u64)?,
            connect_timeout_ms: natural(
                value,
                "connectTimeoutMs",
                base.connect_timeout_ms,
                1,
                i32::MAX as u64,
            )?,
            screenshot_timeout_ms: natural(
                value,
                "screenshotTimeoutMs",
                base.screenshot_timeout_ms,
                1,
                i32::MAX as u64,
            )?,
            ax_timeout_ms: natural(value, "axTimeoutMs", base.ax_timeout_ms, 1, i32::MAX as u64)?,
            max_app_matches: natural(value, "maxAppMatches", base.max_app_matches, 1, 1_000)?,
            max_clipboard_bytes: natural(
                value,
                "maxClipboardBytes",
                base.max_clipboard_bytes,
                1024,
                u64::MAX,
            )?,
            paste_read_timeout_ms: natural(
                value,
                "pasteReadTimeoutMs",
                base.paste_read_timeout_ms,
                1,
                i32::MAX as u64,
            )?,
            max_request_bytes: natural(
                value,
                "maxRequestBytes",
                base.max_request_bytes,
                1024,
                u64::MAX,
            )?,
            drag_duration_ms: natural(value, "dragDurationMs", base.drag_duration_ms, 1, 5_000)?,
            max_click_hold_ms: natural(
                value,
                "maxClickHoldMs",
                base.max_click_hold_ms,
                0,
                i32::MAX as u64,
            )?,
            drag_steps: natural(value, "dragSteps", base.drag_steps, 1, 240)?,
            max_response_bytes: natural(
                value,
                "maxResponseBytes",
                base.max_response_bytes,
                1024,
                u64::MAX,
            )?,
            text_event_interval_ms: bounded_number(
                value,
                "textEventIntervalMs",
                base.text_event_interval_ms,
                0.0,
                1_000.0,
            )?,
            grace_ms: natural(value, "graceMs", base.grace_ms, 1, i32::MAX as u64)?,
            max_elements: natural(value, "maxElements", defaults.max_elements, 1, 10_000)?,
            max_depth: natural(value, "maxDepth", defaults.max_depth, 1, 100)?,
        };
        Ok(config)
    }

    /// Native client bounds shared by every platform channel.
    pub fn native_client_config(
        &self,
        helper_path: impl Into<String>,
        cwd: impl Into<String>,
    ) -> NativeClientConfig {
        NativeClientConfig {
            helper_path: helper_path.into(),
            cwd: cwd.into(),
            timeout_ms: self.timeout_ms,
            connect_timeout_ms: self.connect_timeout_ms,
            screenshot_timeout_ms: self.screenshot_timeout_ms,
            ax_timeout_ms: self.ax_timeout_ms,
            max_request_bytes: self.max_request_bytes as usize,
            max_response_bytes: self.max_response_bytes as usize,
            grace_ms: self.grace_ms,
            text_event_interval_ms: self.text_event_interval_ms,
            max_click_hold_ms: self.max_click_hold_ms,
        }
    }

    /// Legacy grants imported once into the profile-scoped permission store.
    pub fn permission_store(&self) -> Result<CuaPermissionStore, String> {
        CuaPermissionStore::memory(&self.allowed_apps).map_err(|error| error.to_string())
    }

    /// The configured screenshot target in the attachment-facing form.
    pub fn screenshot_target(&self) -> Option<CuaScreenshotTarget> {
        self.screenshot_target.map(|target| CuaScreenshotTarget {
            long_edge: target.long_edge,
            max_bytes: target.max_bytes as usize,
        })
    }
}

fn parse_screenshot_target(value: &Value) -> Result<CuaScreenshotTargetConfig> {
    if !value.is_object() {
        bail!(
            "$.screenshotTarget expected object but got {}",
            display_json(value)
        );
    }
    Ok(CuaScreenshotTargetConfig {
        long_edge: natural_with_path(
            value,
            "longEdge",
            "$.screenshotTarget.longEdge",
            0,
            1,
            16_384,
        )? as u32,
        max_bytes: natural_with_path(
            value,
            "maxBytes",
            "$.screenshotTarget.maxBytes",
            0,
            1024,
            u64::MAX,
        )?,
    })
}

fn parse_grant(value: &Value, index: usize) -> Result<CuaApplicationGrant> {
    if !value.is_object() {
        bail!(
            "$.allowedApps[{index}] expected object but got {}",
            display_json(value)
        );
    }
    let id = match value.get("id") {
        Some(Value::String(id)) => id.clone(),
        Some(other) => bail!(
            "$.allowedApps[{index}].id expected string but got {}",
            display_json(other)
        ),
        None => bail!("$.allowedApps[{index}].id missing required value"),
    };
    if validate_application_id(&id).is_err() {
        bail!("$.allowedApps[{index}].id expected string matching ^[a-f0-9]{{64}}$ but got {id:?}");
    }
    let name = match value.get("name") {
        Some(Value::String(name)) => name.clone(),
        Some(other) => bail!(
            "$.allowedApps[{index}].name expected string but got {}",
            display_json(other)
        ),
        None => bail!("$.allowedApps[{index}].name missing required value"),
    };
    Ok(ApplicationGrant {
        id,
        name,
        executable_path: optional_string(value, "executablePath")?,
    })
}

fn optional_string(value: &Value, field: &str) -> Result<Option<String>> {
    match value.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) if !text.is_empty() => Ok(Some(text.clone())),
        Some(Value::String(_)) => bail!("$.{field} expected string >= 1 but got \"\""),
        Some(other) => bail!("$.{field} expected string but got {}", display_json(other)),
    }
}

fn boolean(value: &Value, field: &str, default: bool) -> Result<bool> {
    match value.get(field) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Bool(flag)) => Ok(*flag),
        Some(other) => bail!("$.{field} expected boolean but got {}", display_json(other)),
    }
}

/// Bounded natural number whose schema message names a nested `$.<path>`.
fn natural_with_path(
    value: &Value,
    field: &str,
    path: &str,
    default: u64,
    min: u64,
    max: u64,
) -> Result<u64> {
    match value.get(field) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Number(number)) => {
            let Some(number) = number.as_f64() else {
                bail!("{path} expected natural but got {number}");
            };
            if number.fract() != 0.0 {
                bail!("{path} expected natural multiple of 1 but got {number}");
            }
            let number = number as u64;
            if number < min {
                bail!("{path} expected natural >= {min} but got {number}");
            }
            if max != u64::MAX && number > max {
                bail!("{path} expected natural <= {max} but got {number}");
            }
            Ok(number)
        }
        Some(other) => bail!("{path} expected natural but got {}", display_json(other)),
    }
}

fn natural(value: &Value, field: &str, default: u64, min: u64, max: u64) -> Result<u64> {
    match value.get(field) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Number(number)) => {
            let Some(number) = number.as_f64() else {
                bail!("$.{field} expected natural but got {number}");
            };
            if number.fract() != 0.0 {
                bail!("$.{field} expected natural multiple of 1 but got {number}");
            }
            let number = number as u64;
            if number < min {
                bail!("$.{field} expected natural >= {min} but got {number}");
            }
            if max != u64::MAX && number > max {
                bail!("$.{field} expected natural <= {max} but got {number}");
            }
            Ok(number)
        }
        Some(other) => bail!("$.{field} expected natural but got {}", display_json(other)),
    }
}

fn bounded_number(value: &Value, field: &str, default: f64, min: f64, max: f64) -> Result<f64> {
    match value.get(field) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Number(number)) => {
            let Some(number) = number.as_f64() else {
                bail!("$.{field} expected number but got {number}");
            };
            if number < min {
                bail!("$.{field} expected number >= {min} but got {number}");
            }
            if number > max {
                bail!("$.{field} expected number <= {max} but got {number}");
            }
            Ok(number)
        }
        Some(other) => bail!("$.{field} expected number but got {}", display_json(other)),
    }
}

fn display_json(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => format!("{text:?}"),
        Value::Array(_) => "[object Array]".into(),
        Value::Object(_) => "[object Object]".into(),
    }
}

/// Append the held-input paragraph where the provider owns native input cleanup.
pub fn with_held_input_guidance(guidance: &str) -> String {
    const PARAGRAPH: &str = "Explicit downs from sendKeyEvent and toggleMouse remain held across programs and turns until an explicit up releases them through the same target. After a successful run_code or cua_run_code, a system reminder lists any remaining keys and mouse buttons, their targets and input modes. No reminder is added when none remain. Program failure, a received cancellation, connection closure, and disposal release owned inputs together in reverse dispatch order. After a DSH stop, the next CUA operation waits for any pending cleanup. A client pause between completed MCP calls is not observable by the server, so held input can remain pressed. pressKey, typeText, click, and complete drag release their own inputs within the operation.\n\n";
    guidance.replacen(
        "click, drag, and pressKey are convenience operations;",
        &format!("{PARAGRAPH}click, drag, and pressKey are convenience operations;"),
        1,
    )
}

/// Describe the system-input option for a provider that declares the capability.
pub fn with_system_input_guidance(guidance: &str) -> String {
    let mut catalog = String::with_capacity(guidance.len());
    for line in guidance.split_inclusive('\n') {
        let trimmed = line.trim_end_matches('\n');
        let rewritten = system_input_entry(trimmed);
        catalog.push_str(rewritten.as_deref().unwrap_or(trimmed));
        if line.ends_with('\n') {
            catalog.push('\n');
        }
    }
    format!(
        "{catalog}\n\nPass useSystemInput: true only when the task requires system keyboard or mouse input. Omitting the option or passing false uses the provider default. When approval is enabled, the first explicit system input requests permission; otherwise it executes immediately. Prefer a supported non-system action when it meets the task. The approval question interrupts the user; approval or refusal lasts until this session closes or DSH restarts. Approval does not change later calls: pass true on each system operation. If the user dismisses the request, ask again only if they request it. Wait for an outstanding request to finish. Subagents cannot request system input."
    )
}

/// Rewrite one catalog entry that accepts the system-input option.
fn system_input_entry(line: &str) -> Option<String> {
    let rest = line.strip_prefix("- ")?;
    let name_end = rest.find('(').or_else(|| rest.find(' '))?;
    let method = &rest[..name_end];
    if !SYSTEM_INPUT_METHODS.contains(&method) {
        return None;
    }
    let end = line.find(") -> ")?;
    let signature = &line[..end];
    let extended = if signature.contains("options:") || signature.contains("options?:") {
        signature.replacen(" }", ", useSystemInput?: boolean }", 1)
    } else {
        format!("{signature}, options?: {{ useSystemInput?: boolean }}")
    };
    Some(format!("{extended}{}", &line[end..]))
}

/// The oracle's `formatGuidance`: operation instructions, then the configured
/// AX defaults and click-hold limit.
pub fn format_guidance(
    text: &str,
    config: &CuaConfig,
    held_inputs: bool,
    system_input: bool,
) -> String {
    let input_guidance = if held_inputs {
        with_held_input_guidance(text)
    } else {
        text.to_owned()
    };
    let instructions = if system_input {
        with_system_input_guidance(&input_guidance)
    } else {
        input_guidance
    };
    format!(
        "{instructions}\n\nAX read defaults: maxElements={}, maxDepth={}.\n\nMaximum click holdMs: {} ms.",
        config.max_elements, config.max_depth, config.max_click_hold_ms
    )
}

/// Host registrations `install_cua` performs. The native host owns the service
/// types of `computerUse` and `systemPrompt`; this seam keeps the row's own
/// registrations testable without pulling those crates into this one.
pub trait CuaHost: Send + Sync {
    /// Claim the exclusive `computerUse` provider slot; the disposer releases it.
    fn register_computer_use(&self, provider: &str) -> Result<Box<dyn Fn() + Send + Sync>, String>;

    /// Centrally owned placement of the computer-use prompt section.
    fn section_order(&self, name: &str) -> Option<i64>;

    /// Publish the row's prompt section for this activation.
    fn register_prompt_section(
        &self,
        ctx: &Context,
        section: CuaPromptSection,
    ) -> Result<(), String>;
}

/// One prompt contribution of the CUA row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CuaPromptSection {
    pub name: String,
    pub order: i64,
    pub text: String,
    pub retirement: String,
}

/// Platform-owned pieces `install_cua` needs; the platform provider supplies them.
pub trait CuaBackend: Send + Sync {
    /// Prepared native executable inside the signed helper application.
    fn helper_path(&self) -> &str;
    /// Platform operation instructions for the exposed tool form.
    fn guidance(&self, kind: GuidanceKind) -> String;
    /// Startup capabilities reported by `getCapabilities`.
    fn capabilities(&self) -> &CuaStartupCapabilities;
    /// Whether `getApp` accepts a decimal PID as an exact process selector.
    fn accepts_pid_selector(&self) -> bool {
        false
    }

    /// Whether this provider owns native held-input state and cleanup.
    fn held_input_state(&self) -> bool {
        false
    }
    /// Native permission parameters for the selected action and Client language.
    fn permission_parameters(
        &self,
        method: &str,
        permission: crate::units::u045a::PermissionKind,
        locale: &str,
    ) -> Result<Map<String, Value>>;
}

/// The installed provider: shared configuration, backend facts, and the exact
/// model-visible guidance the tool registration must publish.
#[derive(Clone)]
pub struct CuaInstall {
    config: CuaConfig,
    backend: Arc<dyn CuaBackend>,
    guidance: String,
    program_guidance: String,
    permission_store: Arc<CuaPermissionStore>,
}

impl CuaInstall {
    pub fn config(&self) -> &CuaConfig {
        &self.config
    }

    /// Raw-tool instructions after the held-input, system-input, AX-default and
    /// click-hold additions. Model-visible; the message for an empty guidance
    /// owner is the install-time rejection below.
    pub fn guidance(&self) -> &str {
        &self.guidance
    }

    /// Program-form instructions for the dedicated runtime.
    pub fn program_guidance(&self) -> &str {
        &self.program_guidance
    }

    /// Permission store shared by every Agent of this provider.
    pub fn permission_store(&self) -> &Arc<CuaPermissionStore> {
        &self.permission_store
    }

    /// Native bounds for one channel to the platform helper.
    pub fn native_client_config(&self, cwd: impl Into<String>) -> NativeClientConfig {
        self.config
            .native_client_config(self.backend.helper_path(), cwd)
    }

    /// Platform capabilities this provider reports.
    pub fn capabilities(&self) -> &CuaStartupCapabilities {
        self.backend.capabilities()
    }

    /// Apply the config-bound parameters the oracle injects for one method.
    ///
    /// # Errors
    /// The oracle's request validation message when the method/params pair is
    /// not part of the accepted union.
    pub fn native_parameters(
        &self,
        method: &str,
        mut params: Map<String, Value>,
        system_input: bool,
    ) -> Result<Map<String, Value>> {
        validate_request(method, &params, system_input).map_err(|error| anyhow!("{}", error.0))?;
        match method {
            "findApps" => {
                params.insert("maxAppMatches".into(), json!(self.config.max_app_matches));
            }
            "paste" => {
                params.insert(
                    "maxClipboardBytes".into(),
                    json!(self.config.max_clipboard_bytes),
                );
                params.insert(
                    "pasteReadTimeoutMs".into(),
                    json!(self.config.paste_read_timeout_ms),
                );
                params.insert("maxElements".into(), json!(self.config.max_elements));
                params.insert("maxDepth".into(), json!(self.config.max_depth));
            }
            "getState" => {
                // The oracle spreads provider defaults first, then the caller's params.
                if !params.contains_key("maxElements") {
                    params.insert("maxElements".into(), json!(self.config.max_elements));
                }
                if !params.contains_key("maxDepth") {
                    params.insert("maxDepth".into(), json!(self.config.max_depth));
                }
            }
            "drag" => {
                params.insert("durationMs".into(), json!(self.config.drag_duration_ms));
                params.insert("steps".into(), json!(self.config.drag_steps));
            }
            _ => {}
        }
        Ok(params)
    }

    /// Decode one native reply exactly as the oracle does for the shared methods.
    ///
    /// # Errors
    /// The oracle's screenshot refusal while no attachment store is installed,
    /// and the native reply validation message for a malformed frame.
    pub fn decode_result(&self, method: &str, result: &Value) -> Result<Value> {
        match method {
            "screenshot" => bail!(SCREENSHOT_NEEDS_ATTACHMENTS),
            "getCapabilities" => {
                let capabilities = self.backend.capabilities();
                capabilities
                    .validate()
                    .map_err(|error| anyhow!("{error}"))?;
                let mut merged = result
                    .as_object()
                    .cloned()
                    .ok_or_else(|| anyhow!("CUA capabilities reply must be an object"))?;
                merged.insert("platform".into(), json!(capabilities.platform));
                merged.insert(
                    "methods".into(),
                    Value::Array(
                        capabilities
                            .methods
                            .iter()
                            .map(|method| json!(method))
                            .collect(),
                    ),
                );
                merged.insert(
                    "appLevelAccessibility".into(),
                    json!(capabilities.app_level_accessibility),
                );
                merged.insert(
                    "keyboard".into(),
                    Value::Array(
                        capabilities
                            .keyboard
                            .iter()
                            .map(|scope| json!(scope))
                            .collect(),
                    ),
                );
                merged.insert("browser".into(), json!(capabilities.browser));
                merged.insert("systemInput".into(), json!(capabilities.system_input));
                merged.insert(
                    "coordinateSpace".into(),
                    json!(match capabilities.coordinate_space {
                        crate::units::u045a::CoordinateSpace::ScreenshotPixels => {
                            "screenshot-pixels"
                        }
                        crate::units::u045a::CoordinateSpace::NativePoints => "native-points",
                        crate::units::u045a::CoordinateSpace::IntegerThousandths => {
                            "integer-thousandths"
                        }
                    }),
                );
                Ok(Value::Object(merged))
            }
            "listApps" | "findApps" if !self.backend.accepts_pid_selector() => {
                let rows = result
                    .as_array()
                    .ok_or_else(|| anyhow!("CUA discovery reply must be an array"))?;
                Ok(Value::Array(
                    rows.iter()
                        .map(|row| match row {
                            Value::Object(map) => {
                                let mut map = map.clone();
                                map.remove("pid");
                                Value::Object(map)
                            }
                            other => other.clone(),
                        })
                        .collect(),
                ))
            }
            _ => Ok(result.clone()),
        }
    }
}

/// Install the shared CUA behavior for one platform provider.
///
/// # Errors
/// Empty platform guidance or invalid capabilities, a second computer-use
/// provider, and the shared configuration rejections.
pub fn install_cua(
    ctx: &Context,
    config: CuaConfig,
    backend: Arc<dyn CuaBackend>,
    host: &Arc<dyn CuaHost>,
) -> Result<CuaInstall> {
    let raw = backend.guidance(GuidanceKind::Raw);
    // The platform provider already prefixes its paragraph to the shared catalog;
    // `installCua` adds only the held-input, system-input and limit additions.
    let guidance = format_guidance(
        &raw,
        &config,
        backend.held_input_state(),
        backend.capabilities().system_input,
    );
    backend
        .capabilities()
        .validate()
        .map_err(|error| anyhow!("{error}"))?;
    let program_guidance = format_guidance(
        &backend.guidance(GuidanceKind::Standalone),
        &config,
        backend.held_input_state(),
        backend.capabilities().system_input,
    );
    let permission_store = Arc::new(
        config
            .permission_store()
            .map_err(|error| anyhow!("{error}"))?,
    );

    let registration = host
        .register_computer_use(PROVIDER_NAME)
        .map_err(|error| anyhow!("{error}"))?;
    ctx.effect(move || async move {
        registration();
    })?;
    ctx.provide(ACCESS_SERVICE_KEY, Arc::clone(&permission_store))
        .map_err(|error| anyhow!("{error}"))?;

    Ok(CuaInstall {
        config,
        backend,
        guidance,
        program_guidance,
        permission_store,
    })
}

/// The `@deepseek-ai/dsh-cua` row: a host marker whose registration is empty.
pub struct CuaPlugin;

#[dsh_prelude::async_trait]
impl Plugin for CuaPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    /// The oracle's `apply()` registers nothing; providers call [`install_cua`].
    async fn apply(&self, _ctx: &Context) -> Result<()> {
        Ok(())
    }
}

/// Collector for the permission ids configuration may name.
pub fn configured_application_ids(config: &CuaConfig) -> BTreeSet<String> {
    config
        .allowed_apps
        .iter()
        .map(|grant| grant.id.as_str().to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::json;
    use std::sync::Mutex;

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(future)
    }

    fn capabilities() -> CuaStartupCapabilities {
        CuaStartupCapabilities {
            platform: "macos".into(),
            methods: vec![
                "getCapabilities".into(),
                "getState".into(),
                "screenshot".into(),
            ],
            app_level_accessibility: true,
            keyboard: vec!["app".into()],
            browser: false,
            coordinate_space: crate::units::u045a::CoordinateSpace::ScreenshotPixels,
            system_input: true,
        }
    }

    struct Backend {
        capabilities: CuaStartupCapabilities,
    }

    impl CuaBackend for Backend {
        fn helper_path(&self) -> &str {
            "/Applications/CUA Helper.app/Contents/MacOS/cua-helper"
        }
        fn guidance(&self, kind: GuidanceKind) -> String {
            match kind {
                GuidanceKind::Raw => {
                    "- cua.getCapabilities() -> Capabilities — inspect reported permissions.\n- cua.pressKey(key: string, modifiers?: Modifier[]) -> ActionResult — press one keystroke.\n\nclick, drag, and pressKey are convenience operations; sendKeyEvent is primitive.".into()
                }
                GuidanceKind::Standalone => "program guidance".into(),
            }
        }
        fn capabilities(&self) -> &CuaStartupCapabilities {
            &self.capabilities
        }
        fn permission_parameters(
            &self,
            _method: &str,
            _permission: crate::units::u045a::PermissionKind,
            _locale: &str,
        ) -> Result<Map<String, Value>> {
            Ok(Map::new())
        }
    }

    fn backend() -> Arc<dyn CuaBackend> {
        Arc::new(Backend {
            capabilities: capabilities(),
        })
    }

    #[derive(Default)]
    struct FakeHost {
        providers: Mutex<Vec<String>>,
        sections: Mutex<Vec<CuaPromptSection>>,
        order: Option<i64>,
    }

    impl CuaHost for FakeHost {
        fn register_computer_use(
            &self,
            provider: &str,
        ) -> Result<Box<dyn Fn() + Send + Sync>, String> {
            let mut providers = self.providers.lock().expect("providers");
            if let Some(active) = providers.first() {
                return Err(format!(
                    "computer-use provider already registered: {active}"
                ));
            }
            providers.push(provider.to_owned());
            let registry = Arc::new(()); // keep the disposer independent of the host
            let _ = registry;
            Ok(Box::new(|| {}))
        }

        fn section_order(&self, _name: &str) -> Option<i64> {
            self.order
        }

        fn register_prompt_section(
            &self,
            _ctx: &Context,
            section: CuaPromptSection,
        ) -> Result<(), String> {
            self.sections.lock().expect("sections").push(section);
            Ok(())
        }
    }

    struct Installer {
        config: CuaConfig,
        backend: Arc<dyn CuaBackend>,
        host: Arc<dyn CuaHost>,
        installed: Arc<Mutex<Option<Result<CuaInstall>>>>,
    }

    impl Installer {
        fn new(config: CuaConfig, backend: Arc<dyn CuaBackend>, host: Arc<dyn CuaHost>) -> Self {
            Self {
                config,
                backend,
                host,
                installed: Arc::new(Mutex::new(None)),
            }
        }

        fn installed(&self) -> Option<CuaInstall> {
            match self.installed.lock().expect("installer").as_ref() {
                Some(Ok(install)) => Some(install.clone()),
                _ => None,
            }
        }

        fn failure(&self) -> Option<String> {
            match self.installed.lock().expect("installer").as_ref() {
                Some(Err(error)) => Some(format!("{error:#}")),
                _ => None,
            }
        }
    }

    #[dsh_prelude::async_trait]
    impl Plugin for Installer {
        fn name(&self) -> &'static str {
            "test-cua-installer"
        }
        async fn apply(&self, ctx: &Context) -> Result<()> {
            let outcome = install_cua(
                ctx,
                self.config.clone(),
                Arc::clone(&self.backend),
                &self.host,
            );
            *self.installed.lock().expect("installer") = Some(outcome);
            Ok(())
        }
    }

    #[test]
    fn config_fills_the_shared_defaults() {
        let config = CuaConfig::from_value(&json!({})).expect("defaults");
        assert_eq!(config, CuaConfig::default());
        assert_eq!(config.agent_preset.as_deref(), Some("ptc"));
        assert!(config.require_system_input_approval);
        assert_eq!(config.build_timeout_ms, 300_000);
        assert_eq!(config.timeout_ms, 30_000);
        assert_eq!(config.screenshot_timeout_ms, 5_000);
        assert_eq!(config.ax_timeout_ms, 3_000);
        assert_eq!(config.max_app_matches, 20);
        assert_eq!(config.max_clipboard_bytes, 32 * 1024 * 1024);
        assert_eq!(config.paste_read_timeout_ms, 1_000);
        assert_eq!(config.max_request_bytes, 1024 * 1024);
        assert_eq!(config.drag_duration_ms, 400);
        assert_eq!(config.max_click_hold_ms, 5_000);
        assert_eq!(config.drag_steps, 20);
        assert_eq!(config.max_response_bytes, 32 * 1024 * 1024);
        assert_eq!(config.text_event_interval_ms, 0.25);
        assert_eq!(config.grace_ms, 3_000);
        assert_eq!(config.max_elements, 2_000);
        assert_eq!(config.max_depth, 25);
        assert!(config.allowed_apps.is_empty());
    }

    #[test]
    fn config_accepts_the_documented_alternatives() {
        let config = CuaConfig::from_value(&json!({
            "requireSystemInputApproval": false,
            "agentPreset": false,
            "screenshotTarget": {"longEdge": 1568, "maxBytes": 5_000_000},
            "helperPath": "/opt/helper",
            "maxElements": 9000,
        }))
        .expect("config");
        assert!(!config.require_system_input_approval);
        assert_eq!(config.agent_preset, None);
        assert_eq!(
            config.screenshot_target,
            Some(CuaScreenshotTargetConfig {
                long_edge: 1568,
                max_bytes: 5_000_000
            })
        );
        assert_eq!(config.helper_path.as_deref(), Some("/opt/helper"));
        assert_eq!(config.max_elements, 9_000);
        let target = config.screenshot_target().expect("target");
        assert_eq!((target.long_edge, target.max_bytes), (1568, 5_000_000));
    }

    #[test]
    fn config_reports_the_schemastery_messages() {
        assert_eq!(
            CuaConfig::from_value(&json!({"maxElements": 0}))
                .unwrap_err()
                .to_string(),
            "$.maxElements expected natural >= 1 but got 0"
        );
        assert_eq!(
            CuaConfig::from_value(&json!({"dragSteps": 241}))
                .unwrap_err()
                .to_string(),
            "$.dragSteps expected natural <= 240 but got 241"
        );
        assert_eq!(
            CuaConfig::from_value(&json!({"maxAppMatches": 1001}))
                .unwrap_err()
                .to_string(),
            "$.maxAppMatches expected natural <= 1000 but got 1001"
        );
        assert_eq!(
            CuaConfig::from_value(&json!({"textEventIntervalMs": 1001}))
                .unwrap_err()
                .to_string(),
            "$.textEventIntervalMs expected number <= 1000 but got 1001"
        );
        assert_eq!(
            CuaConfig::from_value(&json!({"agentPreset": ""}))
                .unwrap_err()
                .to_string(),
            "$.agentPreset expected string >= 1 but got \"\""
        );
        assert_eq!(
            CuaConfig::from_value(&json!({
                "allowedApps": [{"id": "abc", "name": "App"}],
            }))
            .unwrap_err()
            .to_string(),
            "$.allowedApps[0].id expected string matching ^[a-f0-9]{64}$ but got \"abc\""
        );
        assert_eq!(
            CuaConfig::from_value(&json!({"screenshotTarget": {"longEdge": 0, "maxBytes": 1024}}))
                .unwrap_err()
                .to_string(),
            "$.screenshotTarget.longEdge expected natural >= 1 but got 0"
        );
    }

    #[test]
    fn macos_defaults_replace_the_ax_limits() {
        let defaults = CuaConfigDefaults {
            max_elements: 5_000,
            max_depth: 50,
        };
        let config = CuaConfig::from_value_with(&json!({}), defaults).expect("config");
        assert_eq!(config.max_elements, 5_000);
        assert_eq!(config.max_depth, 50);
    }

    #[test]
    fn guidance_composition_matches_the_catalog() {
        let config = CuaConfig::default();
        let guidance = format_guidance(
            "CATALOG\n\n- pressKey(key: string) -> ActionResult\n\nclick, drag, and pressKey are convenience operations; sendKeyEvent is primitive.",
            &config,
            true,
            true,
        );
        assert!(
            guidance.contains(
                "- pressKey(key: string, options?: { useSystemInput?: boolean }) -> ActionResult"
            ),
            "{guidance}"
        );
        assert!(guidance.starts_with("CATALOG"), "{guidance}");
        assert!(
            guidance.contains("Explicit downs from sendKeyEvent and toggleMouse remain held"),
            "held-input paragraph missing"
        );
        assert!(
            guidance.contains("sendKeyEvent is primitive."),
            "catalog preserved"
        );
        assert!(guidance.ends_with(
            "AX read defaults: maxElements=2000, maxDepth=25.\n\nMaximum click holdMs: 5000 ms."
        ));
        let plain = format_guidance("CATALOG", &config, false, false);
        assert_eq!(
            plain,
            "CATALOG\n\nAX read defaults: maxElements=2000, maxDepth=25.\n\nMaximum click holdMs: 5000 ms."
        );
    }

    #[test]
    fn system_input_guidance_extends_only_the_listed_signatures() {
        let text = "- pressKey(key: string) -> ActionResult\n- cua.pressKey(key: string) -> ActionResult\n- getState() -> State\n";
        let extended = with_system_input_guidance(text);
        assert!(
            extended.contains(
                "- pressKey(key: string, options?: { useSystemInput?: boolean }) -> ActionResult"
            ),
            "{extended}"
        );
        // Only the catalog's unprefixed entries carry the option, exactly as the oracle rewrites them.
        assert!(
            extended.contains("- cua.pressKey(key: string) -> ActionResult\n"),
            "{extended}"
        );
        assert!(extended.contains("- getState() -> State\n"), "{extended}");
        assert!(extended.contains("Pass useSystemInput: true only when the task requires"));
    }

    #[test]
    fn install_registers_the_provider_and_access_service() {
        block_on(async {
            let mut runtime = Runtime::new();
            let host = Arc::new(FakeHost::default());
            let installer = Installer::new(
                CuaConfig::default(),
                backend(),
                host.clone() as Arc<dyn CuaHost>,
            );
            runtime.mount(&installer).await.expect("install");
            let install = installer.installed().expect("installed");
            assert_eq!(
                host.providers.lock().expect("providers").clone(),
                vec![PROVIDER_NAME.to_owned()]
            );
            assert!(
                install
                    .guidance()
                    .contains("AX read defaults: maxElements=2000, maxDepth=25.")
            );
            assert!(
                install
                    .guidance()
                    .contains("Maximum click holdMs: 5000 ms.")
            );
            let store = runtime
                .get::<CuaPermissionStore>(ACCESS_SERVICE_KEY)
                .expect("access service");
            assert_eq!(store.state().applications.len(), 0);
            runtime.shutdown().await;
            assert!(
                store.state().applications.is_empty(),
                "the access service survives as a handle after teardown"
            );
        });
    }

    #[test]
    fn second_provider_is_rejected() {
        block_on(async {
            let mut runtime = Runtime::new();
            let host = Arc::new(FakeHost::default());
            let first = Installer::new(
                CuaConfig::default(),
                backend(),
                host.clone() as Arc<dyn CuaHost>,
            );
            runtime.mount(&first).await.expect("first");
            assert!(first.installed().is_some());
            let second = Installer::new(
                CuaConfig::default(),
                backend(),
                host.clone() as Arc<dyn CuaHost>,
            );
            runtime.mount(&second).await.expect("mount second");
            let error = second.failure().expect("second provider refused");
            assert!(error.contains("already"), "{error}");
            runtime.shutdown().await;
        });
    }

    #[test]
    fn empty_platform_guidance_yields_only_the_defaults() {
        struct Empty;
        impl CuaBackend for Empty {
            fn helper_path(&self) -> &str {
                "/h"
            }
            fn guidance(&self, _kind: GuidanceKind) -> String {
                String::new()
            }
            fn capabilities(&self) -> &CuaStartupCapabilities {
                static CAPABILITIES: std::sync::OnceLock<CuaStartupCapabilities> =
                    std::sync::OnceLock::new();
                CAPABILITIES.get_or_init(capabilities)
            }
            fn permission_parameters(
                &self,
                _method: &str,
                _permission: crate::units::u045a::PermissionKind,
                _locale: &str,
            ) -> Result<Map<String, Value>> {
                Ok(Map::new())
            }
        }
        block_on(async {
            let mut runtime = Runtime::new();
            let host = Arc::new(FakeHost::default());
            let installer = Installer::new(
                CuaConfig::default(),
                Arc::new(Empty),
                host as Arc<dyn CuaHost>,
            );
            runtime.mount(&installer).await.expect("mount");
            let install = installer
                .installed()
                .expect("empty platform guidance still installs");
            assert!(
                install.guidance().ends_with(
                    "AX read defaults: maxElements=2000, maxDepth=25.\n\nMaximum click holdMs: 5000 ms."
                ),
                "{}",
                install.guidance()
            );
            runtime.shutdown().await;
        });
    }

    #[test]
    fn parameters_carry_the_configured_bounds() {
        let config = CuaConfig {
            max_app_matches: 7,
            max_clipboard_bytes: 2048,
            paste_read_timeout_ms: 900,
            max_elements: 100,
            max_depth: 10,
            drag_duration_ms: 250,
            drag_steps: 12,
            ..CuaConfig::default()
        };
        let store = Arc::new(CuaPermissionStore::memory(&[]).expect("store"));
        let install = CuaInstall {
            config,
            backend: backend(),
            guidance: String::new(),
            program_guidance: String::new(),
            permission_store: store,
        };
        let find = install
            .native_parameters(
                "findApps",
                json!({"query": "Finder"}).as_object().unwrap().clone(),
                false,
            )
            .expect("findApps");
        assert_eq!(find.get("maxAppMatches"), Some(&json!(7)));
        let paste = install
            .native_parameters(
                "paste",
                json!({"appHandle": "a", "text": "x"})
                    .as_object()
                    .unwrap()
                    .clone(),
                false,
            )
            .expect("paste");
        assert_eq!(paste.get("maxClipboardBytes"), Some(&json!(2048)));
        assert_eq!(paste.get("pasteReadTimeoutMs"), Some(&json!(900)));
        assert_eq!(paste.get("maxElements"), Some(&json!(100)));
        assert_eq!(paste.get("maxDepth"), Some(&json!(10)));
        let state = install
            .native_parameters(
                "getState",
                json!({"appHandle": "a", "maxElements": 5})
                    .as_object()
                    .unwrap()
                    .clone(),
                false,
            )
            .expect("getState");
        assert_eq!(state.get("maxElements"), Some(&json!(5)));
        assert_eq!(state.get("maxDepth"), Some(&json!(10)));
        let drag = install
            .native_parameters(
                "drag",
                json!({"appHandle": "a", "windowId": "1", "fromX": 1.0, "fromY": 1.0, "toX": 2.0, "toY": 2.0})
                    .as_object()
                    .unwrap()
                    .clone(),
                false,
            )
            .expect("drag");
        assert_eq!(drag.get("durationMs"), Some(&json!(250)));
        assert_eq!(drag.get("steps"), Some(&json!(12)));
    }

    #[test]
    fn unknown_method_is_rejected_by_the_shared_validation() {
        let install = CuaInstall {
            config: CuaConfig::default(),
            backend: backend(),
            guidance: String::new(),
            program_guidance: String::new(),
            permission_store: Arc::new(CuaPermissionStore::memory(&[]).expect("store")),
        };
        let error = install
            .native_parameters("shutdown", Map::new(), false)
            .expect_err("unknown method");
        assert!(
            format!("{error:#}").contains("Unknown CUA method shutdown"),
            "{error:#}"
        );
    }

    #[test]
    fn capability_replies_report_the_backend_facts() {
        let install = CuaInstall {
            config: CuaConfig::default(),
            backend: backend(),
            guidance: String::new(),
            program_guidance: String::new(),
            permission_store: Arc::new(CuaPermissionStore::memory(&[]).expect("store")),
        };
        let merged = install
            .decode_result(
                "getCapabilities",
                &json!({"permissions": {"accessibility": true}, "sessionLocked": false}),
            )
            .expect("capabilities");
        assert_eq!(merged["platform"], json!("macos"));
        assert_eq!(merged["systemInput"], json!(true));
        assert_eq!(merged["permissions"]["accessibility"], json!(true));
        assert_eq!(merged["coordinateSpace"], json!("screenshot-pixels"));
        assert_eq!(
            merged["methods"],
            json!(["getCapabilities", "getState", "screenshot"])
        );
    }

    #[test]
    fn discovery_drops_pids_when_the_provider_does_not_accept_them() {
        let install = CuaInstall {
            config: CuaConfig::default(),
            backend: backend(),
            guidance: String::new(),
            program_guidance: String::new(),
            permission_store: Arc::new(CuaPermissionStore::memory(&[]).expect("store")),
        };
        let rows = install
            .decode_result(
                "listApps",
                &json!([{"id": "app", "displayName": "App", "isRunning": true, "pid": 7}]),
            )
            .expect("listApps");
        assert_eq!(
            rows,
            json!([{"id": "app", "displayName": "App", "isRunning": true}])
        );
    }

    #[test]
    fn screenshot_without_an_attachment_store_is_refused() {
        let install = CuaInstall {
            config: CuaConfig::default(),
            backend: backend(),
            guidance: String::new(),
            program_guidance: String::new(),
            permission_store: Arc::new(CuaPermissionStore::memory(&[]).expect("store")),
        };
        let error = install
            .decode_result("screenshot", &json!({"windowId": "1"}))
            .expect_err("no attachment store");
        assert_eq!(format!("{error:#}"), SCREENSHOT_NEEDS_ATTACHMENTS);
    }

    #[test]
    fn the_row_marker_registers_nothing() {
        block_on(async {
            let mut runtime = Runtime::new();
            runtime.mount(&CuaPlugin).await.expect("mount");
            assert!(runtime.service_names().is_empty());
            runtime.shutdown().await;
        });
    }
}
