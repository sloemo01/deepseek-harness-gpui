//! Cordis plugin half of `packages/experimental/cua-macos`.
//!
//! The row is the macOS platform provider of the shared CUA runtime: it validates
//! the shared operation bounds plus its own activity, permission-poll and signing
//! settings, fixes the platform capabilities, and installs the shared behavior
//! with the macOS permission copy.
//!
//! Native helper preparation (the Swift helper build/sign step) needs a subprocess
//! service the native host does not provide, so this host requires an absolute
//! `helperPath`; without it the row fails at mount instead of silently disabling
//! computer use. Serialized by `ds-reports/port-b14.md`.

use std::path::Path;
use std::sync::Arc;

use dsh_cordis::Context;
use dsh_prelude::{
    anyhow::{Result, anyhow, bail},
    async_trait,
    serde_json::{Map, Value, json},
};

use dsh_experimental_cua::plugin::{
    CuaBackend, CuaConfig, CuaConfigDefaults, CuaHost, CuaStartupCapabilities, GuidanceKind,
    install_cua,
};
use dsh_experimental_cua::units::u045a::{CoordinateSpace, PermissionKind};

use crate::units::u080a::{
    AX_TRAVERSAL_MAX_DEPTH, AX_TRAVERSAL_MAX_ELEMENTS, CAPABILITY_METHODS, MacPermission,
    PLATFORM_GUIDANCE, WindowActivityRow, native_host_architecture, permission_parameters,
    render_window_activity,
};

/// Cordis plugin name used by loader diagnostics.
pub const NAME: &str = "cua-macos";

/// Services the shared CUA executor and the native launcher require.
pub const INJECT: [&str; 5] = [
    "computerUse",
    "tools",
    "systemPrompt",
    "subprocess",
    "agents",
];

/// Provider capabilities this platform reports at startup.
pub fn capabilities() -> CuaStartupCapabilities {
    CuaStartupCapabilities {
        platform: "macos".into(),
        methods: CAPABILITY_METHODS
            .iter()
            .map(|method| (*method).to_owned())
            .collect(),
        app_level_accessibility: true,
        keyboard: vec!["app".into()],
        browser: false,
        coordinate_space: CoordinateSpace::ScreenshotPixels,
        system_input: true,
    }
}

/// Largest timer delay the activity and poll settings accept.
pub const MAX_TIMER_DELAY_MS: u64 = 2_147_483_647;

/// Activity tracking of this connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecentActivityWindow {
    /// Tracking and notices are disabled for this connection.
    Off,
    Ms(u64),
}

/// Source-build signing of the packaged helper.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceSigning {
    /// Bind grants to the code hash.
    AdHoc,
    /// Select an existing certificate in an explicitly configured keychain.
    Certificate { identity: String, keychain: String },
}

/// Configuration of the macOS provider: the shared fields plus its own three.
#[derive(Clone, Debug, PartialEq)]
pub struct MacCuaConfig {
    pub base: CuaConfig,
    pub recent_activity_window_ms: RecentActivityWindow,
    pub permission_poll_interval_ms: u64,
    pub source_signing: SourceSigning,
}

impl Default for MacCuaConfig {
    fn default() -> Self {
        Self {
            base: CuaConfig::from_value_with(
                &json!({}),
                CuaConfigDefaults {
                    max_elements: 5_000,
                    max_depth: 50,
                },
            )
            .expect("the shared defaults parse"),
            recent_activity_window_ms: RecentActivityWindow::Ms(60_000),
            permission_poll_interval_ms: 1_000,
            source_signing: SourceSigning::AdHoc,
        }
    }
}

impl MacCuaConfig {
    /// Parse one row's `config` object with the macOS schema defaults.
    ///
    /// # Errors
    /// `$.<field> <schemastery message>` for a wrong type or a bound violation.
    pub fn from_value(value: &Value) -> Result<Self> {
        let base = CuaConfig::from_value_with(
            value,
            CuaConfigDefaults {
                max_elements: 5_000,
                max_depth: 50,
            },
        )?;
        let recent_activity_window_ms = match value.get("recentActivityWindowMs") {
            None | Some(Value::Null) => RecentActivityWindow::Ms(60_000),
            Some(Value::String(text)) if text == "off" => RecentActivityWindow::Off,
            Some(Value::Number(number)) => {
                let number = number.as_f64().ok_or_else(|| {
                    anyhow!("$.recentActivityWindowMs expected number but got {number}")
                })?;
                if number.fract() != 0.0 {
                    bail!(
                        "$.recentActivityWindowMs expected natural multiple of 1 but got {number}"
                    );
                }
                let number = number as u64;
                if number < 1 || number > MAX_TIMER_DELAY_MS {
                    bail!(
                        "$.recentActivityWindowMs expected natural between 1 and {MAX_TIMER_DELAY_MS} but got {number}"
                    );
                }
                RecentActivityWindow::Ms(number)
            }
            Some(other) => bail!(
                "$.recentActivityWindowMs expected \"off\" or number but got {}",
                display_json(other)
            ),
        };
        let permission_poll_interval_ms = match value.get("permissionPollIntervalMs") {
            None | Some(Value::Null) => 1_000,
            Some(Value::Number(number)) => {
                let number = number.as_f64().ok_or_else(|| {
                    anyhow!("$.permissionPollIntervalMs expected number but got {number}")
                })?;
                if number.fract() != 0.0 {
                    bail!(
                        "$.permissionPollIntervalMs expected natural multiple of 1 but got {number}"
                    );
                }
                let number = number as u64;
                if !(100..=MAX_TIMER_DELAY_MS).contains(&number) {
                    bail!(
                        "$.permissionPollIntervalMs expected natural between 100 and {MAX_TIMER_DELAY_MS} but got {number}"
                    );
                }
                number
            }
            Some(other) => bail!(
                "$.permissionPollIntervalMs expected number but got {}",
                display_json(other)
            ),
        };
        let source_signing = match value.get("sourceSigning") {
            None | Some(Value::Null) => SourceSigning::AdHoc,
            Some(Value::String(text)) if text == "ad-hoc" => SourceSigning::AdHoc,
            Some(Value::Object(object)) => {
                let identity = object
                    .get("identity")
                    .and_then(Value::as_str)
                    .ok_or_else(|| anyhow!("$.sourceSigning.identity missing required value"))?;
                let first = identity.chars().next().unwrap_or_default();
                if identity.is_empty() || first == '-' || first.is_whitespace() {
                    bail!(
                        "$.sourceSigning.identity expected string matching /^[^-\\s]/ but got {identity:?}"
                    );
                }
                let keychain = object
                    .get("keychain")
                    .and_then(Value::as_str)
                    .ok_or_else(|| anyhow!("$.sourceSigning.keychain missing required value"))?;
                if !keychain.starts_with('/') || keychain.len() < 2 {
                    bail!(
                        "$.sourceSigning.keychain expected string matching /^\\/.+/ but got {keychain:?}"
                    );
                }
                SourceSigning::Certificate {
                    identity: identity.to_owned(),
                    keychain: keychain.to_owned(),
                }
            }
            Some(other) => bail!(
                "$.sourceSigning expected \"ad-hoc\" or object but got {}",
                display_json(other)
            ),
        };
        Ok(Self {
            base,
            recent_activity_window_ms,
            permission_poll_interval_ms,
            source_signing,
        })
    }

    /// Whether this connection reports window activity.
    pub fn activity_enabled(&self) -> bool {
        !matches!(self.recent_activity_window_ms, RecentActivityWindow::Off)
    }

    /// The explicit helper executable, validated as absolute.
    ///
    /// # Errors
    /// `macOS CUA helperPath must be absolute`, message for message with `index.ts`.
    pub fn helper_path(&self) -> Result<&str> {
        let Some(path) = self.base.helper_path.as_deref() else {
            bail!("macOS CUA requires an absolute helperPath");
        };
        if !Path::new(path).is_absolute() {
            bail!("macOS CUA helperPath must be absolute");
        }
        Ok(path)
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

/// The macOS backend of the shared CUA runtime.
pub struct MacCuaBackend {
    config: MacCuaConfig,
    helper_path: String,
    capabilities: CuaStartupCapabilities,
}

impl MacCuaBackend {
    /// # Errors
    /// A relative or missing `helperPath`, and a helper built for another host
    /// architecture.
    pub fn new(config: MacCuaConfig) -> Result<Self> {
        let helper_path = config.helper_path()?.to_owned();
        Ok(Self {
            capabilities: capabilities(),
            helper_path,
            config,
        })
    }

    /// The configuration this backend was built from.
    pub fn config(&self) -> &MacCuaConfig {
        &self.config
    }

    /// Permission copy for one action, in the Client language.
    ///
    /// # Errors
    /// The permission-poll bound and unknown permission methods.
    pub fn permission_parameters(
        &self,
        method: &str,
        permission: PermissionKind,
        locale: &str,
    ) -> Result<Map<String, Value>> {
        let permission = match permission {
            PermissionKind::Accessibility => MacPermission::Accessibility,
            PermissionKind::ScreenRecording => MacPermission::ScreenRecording,
        };
        let fields = permission_parameters(
            method,
            permission,
            locale,
            self.config.permission_poll_interval_ms,
        )
        .map_err(|error| anyhow!("{error}"))?;
        Ok(fields
            .into_iter()
            .map(|(key, value)| (key, Value::String(value)))
            .collect())
    }

    /// Model-facing recent-activity reminder for one turn.
    pub fn activity_reminder(&self, rows: &[WindowActivityRow]) -> Option<String> {
        if !self.config.activity_enabled() {
            return None;
        }
        render_window_activity(rows)
    }
}

#[async_trait]
impl CuaBackend for MacCuaBackend {
    fn helper_path(&self) -> &str {
        &self.helper_path
    }

    fn guidance(&self, _kind: GuidanceKind) -> String {
        // The macOS paragraph is pinned; the shared catalog comes from the CUA
        // crate's migration unit until `guidance.ts` is ported verbatim.
        format!(
            "{PLATFORM_GUIDANCE}\n\n{}",
            dsh_experimental_cua::units::u045a::COMMON_GUIDANCE
        )
    }

    fn capabilities(&self) -> &CuaStartupCapabilities {
        &self.capabilities
    }

    fn accepts_pid_selector(&self) -> bool {
        true
    }

    fn held_input_state(&self) -> bool {
        true
    }

    fn permission_parameters(
        &self,
        method: &str,
        permission: PermissionKind,
        locale: &str,
    ) -> Result<Map<String, Value>> {
        MacCuaBackend::permission_parameters(self, method, permission, locale)
    }
}

/// The macOS CUA provider row.
pub struct CuaMacosPlugin {
    config: MacCuaConfig,
    host: Arc<dyn CuaHost>,
}

impl CuaMacosPlugin {
    /// # Errors
    /// The shared configuration or the macOS fields, including `helperPath`.
    pub fn new(config: MacCuaConfig, host: Arc<dyn CuaHost>) -> Self {
        Self { config, host }
    }

    /// Build the row from one `config` object.
    ///
    /// # Errors
    /// `$.<field> …` for an invalid shared or macOS field.
    pub fn from_value(value: &Value, host: Arc<dyn CuaHost>) -> Result<Self> {
        Ok(Self {
            config: MacCuaConfig::from_value(value)?,
            host,
        })
    }
}

#[async_trait]
impl dsh_cordis::Plugin for CuaMacosPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        // `index.ts` validates an explicit helper path before installing; an
        // unpreparable packaged helper is a mount failure, never a silent skip.
        let backend = Arc::new(MacCuaBackend::new(self.config.clone())?);
        let (platform, arch) = host_platform_arch();
        native_host_architecture(platform, arch).map_err(|error| anyhow!("{error}"))?;
        install_cua(ctx, self.config.base.clone(), backend, &self.host)?;
        Ok(())
    }
}

/// Node's platform/architecture names for the running host, which the native
/// preparation contract uses (`darwin`/`arm64` rather than `macos`/`aarch64`).
pub fn host_platform_arch() -> (&'static str, &'static str) {
    let platform = if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(target_os = "windows") {
        "win32"
    } else {
        "linux"
    };
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else if cfg!(target_arch = "x86_64") {
        "x64"
    } else {
        std::env::consts::ARCH
    };
    (platform, arch)
}

/// The largest accessibility traversal this provider accepts, for callers that
/// build a schema from {@link capabilities}.
pub const fn ax_traversal_max() -> (u64, u64) {
    (
        AX_TRAVERSAL_MAX_ELEMENTS as u64,
        AX_TRAVERSAL_MAX_DEPTH as u64,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_experimental_cua::plugin::{ACCESS_SERVICE_KEY, CuaPermissionStore, CuaPromptSection};
    use dsh_prelude::serde_json::json;
    use std::sync::Mutex;

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(future)
    }

    #[derive(Default)]
    struct FakeHost {
        providers: Mutex<Vec<String>>,
    }

    impl CuaHost for FakeHost {
        fn register_computer_use(
            &self,
            provider: &str,
        ) -> Result<Box<dyn Fn() + Send + Sync>, String> {
            self.providers
                .lock()
                .expect("providers")
                .push(provider.to_owned());
            Ok(Box::new(|| {}))
        }
        fn section_order(&self, _name: &str) -> Option<i64> {
            None
        }
        fn register_prompt_section(
            &self,
            _ctx: &Context,
            _section: CuaPromptSection,
        ) -> Result<(), String> {
            Ok(())
        }
    }

    const HELPER: &str = "/Applications/CUA Helper.app/Contents/MacOS/cua-helper";

    fn config(value: Value) -> MacCuaConfig {
        MacCuaConfig::from_value(&value).expect("config")
    }

    #[test]
    fn configuration_carries_the_macos_defaults() {
        let config = config(json!({"helperPath": HELPER}));
        assert_eq!(config.base.max_elements, 5_000);
        assert_eq!(config.base.max_depth, 50);
        assert_eq!(
            config.recent_activity_window_ms,
            RecentActivityWindow::Ms(60_000)
        );
        assert_eq!(config.permission_poll_interval_ms, 1_000);
        assert_eq!(config.source_signing, SourceSigning::AdHoc);
        assert!(config.activity_enabled());
        assert_eq!(config.helper_path().expect("absolute"), HELPER);
    }

    #[test]
    fn activity_can_be_switched_off() {
        let config = config(json!({"helperPath": HELPER, "recentActivityWindowMs": "off"}));
        assert_eq!(config.recent_activity_window_ms, RecentActivityWindow::Off);
        assert!(!config.activity_enabled());
        let rows = [WindowActivityRow {
            window_id: "42".into(),
            source: crate::units::u080a::WindowActivitySource::Agent,
            age_seconds: 3,
        }];
        let backend = MacCuaBackend::new(config).expect("backend");
        assert_eq!(backend.activity_reminder(&rows), None);
    }

    #[test]
    fn activity_reminder_is_the_exact_system_reminder() {
        let backend = MacCuaBackend::new(config(json!({"helperPath": HELPER}))).expect("backend");
        let rows = [
            WindowActivityRow {
                window_id: "42".into(),
                source: crate::units::u080a::WindowActivitySource::Agent,
                age_seconds: 1,
            },
            WindowActivityRow {
                window_id: "7".into(),
                source: crate::units::u080a::WindowActivitySource::ExternalInput,
                age_seconds: 12,
            },
        ];
        assert_eq!(
            backend.activity_reminder(&rows).expect("reminder"),
            "<system-reminder>\n\
             Activity from another agent was last detected on window 42, 1 second ago.\n\
             Activity from a user or an automated program was last detected on window 7, 12 seconds ago.\n\
             Your actions may have been influenced.\n\
             </system-reminder>"
        );
    }

    #[test]
    fn macos_validation_reports_the_oracle_text() {
        assert_eq!(
            config(json!({"helperPath": "relative/helper"}))
                .helper_path()
                .unwrap_err()
                .to_string(),
            "macOS CUA helperPath must be absolute"
        );
        assert_eq!(
            MacCuaConfig::from_value(&json!({"permissionPollIntervalMs": 99}))
                .unwrap_err()
                .to_string(),
            format!(
                "$.permissionPollIntervalMs expected natural between 100 and {MAX_TIMER_DELAY_MS} but got 99"
            )
        );
        assert_eq!(
            MacCuaConfig::from_value(&json!({"recentActivityWindowMs": 0}))
                .unwrap_err()
                .to_string(),
            format!(
                "$.recentActivityWindowMs expected natural between 1 and {MAX_TIMER_DELAY_MS} but got 0"
            )
        );
        assert_eq!(
            MacCuaConfig::from_value(
                &json!({"sourceSigning": {"identity": "-x", "keychain": "/kc"}})
            )
            .unwrap_err()
            .to_string(),
            "$.sourceSigning.identity expected string matching /^[^-\\s]/ but got \"-x\""
        );
        assert_eq!(
            MacCuaConfig::from_value(
                &json!({"sourceSigning": {"identity": "Developer", "keychain": "kc"}})
            )
            .unwrap_err()
            .to_string(),
            "$.sourceSigning.keychain expected string matching /^\\/.+/ but got \"kc\""
        );
    }

    #[test]
    fn capabilities_match_the_macos_provider() {
        let capabilities = capabilities();
        assert_eq!(capabilities.platform, "macos");
        assert!(capabilities.system_input);
        assert!(capabilities.app_level_accessibility);
        assert!(!capabilities.browser);
        assert_eq!(capabilities.keyboard, vec!["app"]);
        assert_eq!(
            capabilities.coordinate_space,
            CoordinateSpace::ScreenshotPixels
        );
        assert_eq!(capabilities.methods.len(), 28);
        assert!(capabilities.methods.contains(&"getCapabilities".to_owned()));
        assert!(capabilities.methods.contains(&"screenshot".to_owned()));
        assert!(capabilities.validate().is_ok());
        assert_eq!(ax_traversal_max(), (100_000, 512));
    }

    #[test]
    fn permission_copy_uses_the_client_language() {
        let backend = MacCuaBackend::new(config(json!({"helperPath": HELPER}))).expect("backend");
        let english = backend
            .permission_parameters(
                "showPermissionGuide",
                PermissionKind::Accessibility,
                "en-US",
            )
            .expect("english");
        assert_eq!(english["permission"], json!("Accessibility"));
        assert_eq!(
            english["settingsMessage"],
            json!("Open System Settings > Privacy & Security > Accessibility manually.")
        );
        let japanese = backend
            .permission_parameters(
                "showPermissionGuide",
                PermissionKind::ScreenRecording,
                "ja-JP",
            )
            .expect("japanese");
        assert_eq!(japanese["permission"], json!("画面収録"));
        let settings_only = backend
            .permission_parameters(
                "openPermissionSettings",
                PermissionKind::Accessibility,
                "de",
            )
            .expect("settings");
        assert_eq!(settings_only["permission"], json!("Barrierefreiheit"));
        assert!(!settings_only.contains_key("instruction"));
        assert!(
            backend
                .permission_parameters("status", PermissionKind::Accessibility, "en")
                .is_err()
        );
    }

    #[test]
    fn relative_helper_is_rejected_at_mount() {
        block_on(async {
            let mut runtime = dsh_cordis::Runtime::new();
            let host = Arc::new(FakeHost::default());
            let plugin = CuaMacosPlugin::from_value(
                &json!({"helperPath": "relative/helper"}),
                host as Arc<dyn CuaHost>,
            )
            .expect("parses");
            let error = runtime.mount(&plugin).await.expect_err("relative helper");
            let chain = format!("{error:#}");
            assert!(
                chain.ends_with("macOS CUA helperPath must be absolute"),
                "{chain}"
            );
        });
    }

    #[test]
    fn missing_helper_path_fails_the_mount() {
        block_on(async {
            let mut runtime = dsh_cordis::Runtime::new();
            let host = Arc::new(FakeHost::default());
            let plugin =
                CuaMacosPlugin::from_value(&json!({}), host as Arc<dyn CuaHost>).expect("parses");
            let error = runtime.mount(&plugin).await.expect_err("no helper");
            let chain = format!("{error:#}");
            assert!(chain.contains("absolute helperPath"), "{chain}");
        });
    }

    #[test]
    fn install_registers_the_shared_provider_and_access_service() {
        block_on(async {
            let mut runtime = dsh_cordis::Runtime::new();
            let host = Arc::new(FakeHost::default());
            let plugin = CuaMacosPlugin::from_value(
                &json!({"helperPath": HELPER}),
                host.clone() as Arc<dyn CuaHost>,
            )
            .expect("parses");
            runtime.mount(&plugin).await.expect("mount");
            assert_eq!(
                host.providers.lock().expect("providers").clone(),
                vec!["dsh-cua".to_owned()]
            );
            let store = runtime
                .get::<CuaPermissionStore>(ACCESS_SERVICE_KEY)
                .expect("access service");
            assert!(store.state().applications.is_empty());
            runtime.shutdown().await;
        });
    }

    #[test]
    fn backend_guidance_starts_with_the_macos_paragraph() {
        let backend = MacCuaBackend::new(config(json!({"helperPath": HELPER}))).expect("backend");
        let guidance = backend.guidance(GuidanceKind::Raw);
        assert!(
            guidance.starts_with(PLATFORM_GUIDANCE),
            "platform paragraph"
        );
        assert!(guidance.contains("Computer Use programs operate real desktop applications"));
        assert!(backend.accepts_pid_selector());
        assert_eq!(backend.helper_path(), HELPER);
    }
}
