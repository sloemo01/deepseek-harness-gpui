//! Native Rust implementation of the application boot/package-composition
//! behavior owned by migration unit `u093a`.
//!
//! The module intentionally keeps the JavaScript-facing edges narrow. YAML is
//! parsed in the Cordis `!!js` dialect without evaluating expressions; legacy
//! evaluation stays behind `dsh_cordis::js_bridge`. Filesystem profile,
//! compatibility, environment, patch composition, and metadata behavior are
//! native Rust implementations of `packages/boot/app-boot`.

pub mod agent_plane_bridge;
mod agent_waits;
pub mod compatibility;
mod compaction_factories;
pub mod npm_semver;
mod composition;
mod deepseek_auth_bridge;
mod environment;
mod factories;
pub mod forge_summary;
mod host_factories;
pub mod inventory;
pub mod jobs_factories;
pub mod lazy_recordings;
mod persistence;
pub mod port;
mod goal_factory;
mod connection_bridge;
mod goals_bridge;
pub mod image_codec_bridge;
pub mod llm_bridge;
pub mod pi_ai_bridge;
pub mod team;
mod goal_tools;
mod plan_factory;
pub mod program_questions;
pub mod user_questions;
#[cfg(target_os = "macos")]
mod computer_use_factory;
mod presets;
mod remote_connection;
pub use model_images::request_context;
mod model_images;
mod more_tools;
mod ptc_factories;
pub use ptc_factories::NATIVE_RUN_CODE_RETAINS_STATE;
mod sandbox_factories;
mod plugin_maintenance;
mod plugin_shell;
mod plugin_default_model;
mod plugin_presets;
mod plugin_services;
mod member_bridge;
pub mod telemetry_stand_ins;
mod commands_bridge;
mod plugin_packages_bridge;
mod unscoped_tools;
pub mod sandbox_bridge;
mod session_log_factory;
mod llm_request_extensions;
pub mod remote_service_bridge;
pub mod session_controller_bridge;
pub mod session_persistence_bridge;
pub mod authorization_bridge;
pub mod approval_answers;
pub mod directory_access;
pub mod host_events;
#[path = "boot.rs"]
pub mod startup;
pub mod outside_subagents;
pub mod subagent_service;

pub use composition::{
    BundleAdmission, ComposeProfile, CompatibilityAdmission, Composition, PATCH_FILENAME, Platform, ProfileLayer,
    SkippedBundle, compose_profile, embedded_bundle_patches, init_profile, keep_reports_off, profile_directory,
    resolve_home, template,
};
pub use environment::{EnvironmentLayer, LaunchEnvironment, environment};
pub use factories::{
    CLIENT_BOOT_ROUTE, NativeAgentLoopService, WebAppService, register_client_module_routes,
    register_core_factories,
};
pub use host_factories::register_host_factories;
pub use sandbox_factories::authorize_sandbox_mode;
pub use inventory::{
    BootDiffResolution, BootDiffRow, CompositionInventoryRow, CompositionResolution,
    EXPLICIT_LEGACY_ADMISSIONS, LegacyAdmission, boot_diff, inventory_composition,
    legacy_admission,
};
pub use persistence::register_persistence_backends;
pub use presets::{
    LoaderPresetMounter, PRESET_RECORDING_SCOPE_SERVICE, prepare_preset_entries,
    register_preset_declarations, register_presets, restart_presets_with,
};
pub use remote_connection::RemoteConnectionService;
pub use session_log_factory::{SESSION_LOG_UPLOAD_SERVICE, SessionLogUpload};
pub use factories::{ACCOUNT_CREDENTIALS_SERVICE, AccountCredentialSeat, PERSONA_TEXTS_SERVICE, PersonaTexts};
pub use factories::authentication_token::CredentialAdapter as AuthenticationTokenCredentialAdapter;

pub mod env;
pub mod patch;
pub mod profile;
pub mod profile_plugins;
pub mod startup_links;

pub use compatibility::{
    PROFILE_COMPATIBILITY_FILENAME, PluginCompatibility, ProfileCompatibility, dsh_runtime_version,
    evaluate_plugin_compatibility, is_exact_plugin_version, plugin_compatibility_warning,
    read_profile_compatibility, read_profile_version_exemptions, set_profile_version_exemption,
    validate_plugin_version_exemption,
};
pub use env::{
    BOOTSTRAP_NAMES, BOOTSTRAP_PREFIXES, EnvLayer, EnvLayerSource, LaunchEnvironmentSnapshot,
    is_bootstrap_only, is_home_layer_route_name, load_env, load_layered_env, parse_env,
};
pub use patch::{
    ConfigDumpLayer, PatchApplication, PatchDiagnostic, PatchEntryOwner, PatchOptions,
    anchor_inserted_plugin_names, apply_entry_patches, compose_entries, grouped_dump,
    load_optional_patches, load_overlay_patches, parse_patch_list, render_config_dump,
    resolve_config_path,
};
pub use profile::{
    LinkedRoot, PROFILE_PATCH_FILENAME, PROFILES_DIR, Profile, ProfileManifest, RuntimeResolution,
    RuntimeResolutionEntry, assert_bundle_platform, bundle_patch_files, bundle_patch_paths,
    read_profile_manifest, remove_link_projections, report_skipped_bundles, resolve_bundle_dir,
    resolve_profile_dir, sanitize_profile, write_profile_manifest,
};
#[cfg(target_os = "macos")]
pub use dsh_experimental_computer_use_cua_driver_native::provider::{
    ComputerUse, SERVICE as COMPUTER_USE, apps as computer_use_apps,
};
pub use profile_plugins::{
    ProfilePluginDependency, ProfilePluginInventory, ProfilePluginLocation,
    ProfilePluginReconciliation, read_profile_plugins, reconcile_profile_plugins,
    write_profile_bundles,
};
pub use startup::{
    EntryOutcome, FAIL_LOUD_RELEASE_TIMEOUT_MS, FailLoudGuard, FailLoudProcess, FiberState,
    InactiveEntry, StartupEntryDiagnostic, StartupError as StartupPolicyError,
    activation_diagnostic, audit_startup_entries, inactive_diagnostic, required_startup_entry_ids,
    startup_diagnostic,
};

pub use dsh_vendor_loader::units::u101b::{
    ActivationKind, ActivationRecord, Booted, LegacyModule, LegacyResolver, NativeFactory,
    Registry, StartupError,
};

use dsh_cordis::{
    EventPlane, EventPlaneProvider, Plugin,
    js_bridge::{EvalScope, JsBridge},
};
use dsh_prelude::{anyhow::Result, serde_json::json};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

/// Register every factory shipped by the composition root. Registrations are
/// defaults so an embedding launcher can install a narrower test double first.
///
/// This is the fact-free wiring: the ported rows that need composition facts
/// (a profile, a storage tree, a terminal runtime) keep their legacy modules
/// until the caller supplies them through [`register_builtin_factories_with`].
pub fn register_builtin_factories(registry: &mut Registry) -> usize {
    register_builtin_factories_with(registry, port::PortWiring::default())
}

/// Register every factory shipped by the composition root, including the
/// ported rows whose composition facts `wiring` carries. Returns how many
/// ported rows bound.
pub fn register_builtin_factories_with(
    registry: &mut Registry,
    wiring: port::PortWiring,
) -> usize {
    register_builtin_factories_without_ports(registry);
    port::register_all(registry, wiring)
}

/// Register every built-in factory except the ported rows, which then keep
/// running on their legacy modules.
///
/// A ported row replaces its legacy module's service with a native one that
/// the plugin worker cannot reach unless a bridge projection exists for it, so
/// a host must leave the rows unbound while legacy consumers of their services
/// remain.
pub fn register_builtin_factories_without_ports(registry: &mut Registry) {
    register_preset_declarations(registry);
    register_persistence_backends(registry);
    register_core_factories(registry);
    jobs_factories::register_jobs_factories(registry);
    compaction_factories::register_compaction_factories(registry);
    plan_factory::register(registry);
    #[cfg(target_os = "macos")]
    computer_use_factory::register(registry);
    goal_factory::register(registry);
    team::register(registry);
    register_host_factories(registry);
    dsh_bundle_acp_app::units::u103a::register_acp_startup(registry);
    dsh_bundle_sdk_app::units::u100b::register_sdk_app_startup(registry);
    dsh_bundle_web_app::units::u099c::register_web_startup(registry);
}

fn legacy_module_path(specifier: &str, base_url: Option<&str>) -> Option<PathBuf> {
    if specifier.starts_with("file:") {
        return url::Url::parse(specifier)
            .ok()
            .and_then(|url| url.to_file_path().ok());
    }
    let path = Path::new(specifier);
    if path.is_absolute() {
        return Some(path.to_path_buf());
    }
    if specifier.starts_with("./") || specifier.starts_with("../") {
        return base_url.map(|base| Path::new(base).join(specifier));
    }
    None
}

/// Collect enabled package rows of a composed tree, descending into groups.
fn unactivated_composed_names(values: &[dsh_prelude::serde_json::Value], output: &mut Vec<String>) {
    for value in values {
        if !value["disabled"].is_null() && value["disabled"] != false {
            continue;
        }
        let Some(name) = value["name"].as_str() else {
            continue;
        };
        if value["group"].as_bool() == Some(true) {
            if let Some(children) = value["config"].as_array() {
                unactivated_composed_names(children, output);
            }
            continue;
        }
        if name.starts_with('@') {
            output.push(name.to_owned());
        }
    }
}

/// Resolve the browser-package rows of the activation snapshot.
/// This runs inside the first client-module use when discovery is deferred;
/// until then it performs no package-manifest or bundle reads.
fn dynamic_client_entries(
    activations: &[ActivationRecord],
    tree_entries: &[dsh_prelude::serde_json::Value],
    profile_directory: &Path,
    home: &Path,
    without_row: &[&str],
) -> Vec<dsh_client_modules::units::u137b::LoaderEntrySnapshot> {
    let fallback_base = profile_directory.display().to_string();
    // Native rows for packages that also ship a browser half (the API gateway,
    // client connection, type registry) resolve that half from the same
    // node_modules chain as the legacy payload rows.
    let node_modules = activations.iter().find_map(|activation| match &activation.kind {
        ActivationKind::Legacy {
            base_url: Some(base),
            ..
        } => {
            let base_path = url::Url::parse(base)
                .ok()
                .and_then(|url| url.to_file_path().ok())
                .unwrap_or_else(|| PathBuf::from(base));
            base_path
                .ancestors()
                .find(|dir| dir.file_name().is_some_and(|name| name == "node_modules"))
                .map(Path::to_path_buf)
        }
        _ => None,
    });
    let node_modules = node_modules.or_else(|| {
        let payload_parent = home.join("legacy-plugin-payload");
        std::fs::read_dir(&payload_parent)
            .ok()
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|entry| entry.path().join("node_modules"))
            .filter(|candidate| {
                candidate
                    .join("@deepseek-ai/dsh-client-ui-renderer/package.json")
                    .is_file()
            })
            .max_by_key(|candidate| {
                candidate
                    .metadata()
                    .and_then(|metadata| metadata.modified())
                    .ok()
            })
    });
    let mut entries = activations
        .iter()
        .filter_map(|activation| {
            let (specifier, base_url) = match &activation.kind {
                ActivationKind::Legacy {
                    specifier,
                    base_url,
                } => (specifier.as_str(), base_url.clone()),
                ActivationKind::Native => {
                    let package = node_modules.as_ref()?.join(&activation.name);
                    if !activation.name.starts_with('@') || !package.join("package.json").is_file() {
                        return None;
                    }
                    (activation.name.as_str(), Some(package.display().to_string()))
                }
                ActivationKind::Group => return None,
            };
            let base = base_url.unwrap_or_else(|| fallback_base.clone());
            Some(dsh_client_modules::units::u137b::LoaderEntrySnapshot {
                name: activation.name.clone(),
                base_url: base.clone(),
                disabled: false,
                has_fiber: true,
                module_path: legacy_module_path(specifier, Some(&base)),
            })
        })
        .collect::<Vec<_>>();
    // Composed rows the native runtime serves without an activation record of
    // their own (for example the Session controller, whose browser half
    // provides `sessions`) still contribute their browser half. Rows disabled
    // literally or by expression are skipped.
    if let Some(node_modules) = node_modules.as_ref() {
        let mut composed = Vec::new();
        unactivated_composed_names(tree_entries, &mut composed);
        composed.extend(without_row.iter().map(|name| (*name).to_owned()));
        for name in composed {
            if activations.iter().any(|activation| activation.name == name)
                || entries.iter().any(|entry| entry.name == name)
            {
                continue;
            }
            let package = node_modules.join(&name);
            if !package.join("package.json").is_file() {
                continue;
            }
            let base = package.display().to_string();
            entries.push(dsh_client_modules::units::u137b::LoaderEntrySnapshot {
                name: name.clone(),
                base_url: base.clone(),
                disabled: false,
                has_fiber: true,
                module_path: legacy_module_path(&name, Some(&base)),
            });
        }
    }
    // The page starts its parts in the profile's order, as in the oracle. Rows
    // mount here when their services are there, which can put a part before the
    // one that declares the place it draws at.
    let mut order = Vec::new();
    row_names(tree_entries, &mut order);
    let position = |name: &str| order.iter().position(|row| *row == name);
    entries.sort_by_key(|entry| {
        let next = NEWER_PARTS.iter().find(|(part, _)| *part == entry.name).map(|(_, next)| *next);
        match next.filter(|_| position(&entry.name).is_none()) {
            Some(next) => (position(next).unwrap_or(usize::MAX), 0),
            None => (position(&entry.name).unwrap_or(usize::MAX), 1),
        }
    });
    entries
}

/// Names of all rows of a composed profile, in its order.
fn row_names<'a>(rows: &'a [dsh_prelude::serde_json::Value], names: &mut Vec<&'a str>) {
    for row in rows {
        names.extend(row["name"].as_str());
        if let Some(children) = row["config"].as_array().filter(|_| row["group"] == true) {
            row_names(children, names);
        }
    }
}

/// The browser half of the mounted directory picker. The oracle's
/// `directory-picker-auto` creates a row for it; here the row mounts only the
/// Host's half.
fn directory_picker_surface(services: &dsh_cordis::WeakServices) -> Option<&'static str> {
    use dsh_host_directory_picker::units::u011a::{DirectoryPickerCapability, service};
    let picker = services.get::<service::DirectoryPicker>(service::DIRECTORY_PICKER_SERVICE_KEY)?;
    Some(match picker.capability() {
        DirectoryPickerCapability::Native(_) => "@deepseek-ai/dsh-client-ui-directory-picker-native",
        DirectoryPickerCapability::Browse(_) => "@deepseek-ai/dsh-client-ui-directory-picker-browse",
        DirectoryPickerCapability::Extension(_) => return None,
    })
}

/// Browser packages that 0.4 split off, each with the row it starts before.
/// The rows here are those of an earlier version, and the packages of 0.4 that
/// draw the conversation wait for what these provide. Their Host halves do nothing.
const NEWER_PARTS: [(&str, &str); 3] = [
    ("@deepseek-ai/dsh-client-input-trigger", "@deepseek-ai/dsh-client-ui-input-trigger"),
    ("@deepseek-ai/dsh-client-commands", "@deepseek-ai/dsh-client-ui-commands"),
    ("@deepseek-ai/dsh-client-ui-code-viewer", "@deepseek-ai/dsh-client-ui-sidebar-documentpreview"),
];

/// The browser half of the import of DeepSeek chats, whose routes the desktop
/// Host serves itself.
const CHAT_IMPORT: &str = "@deepseek-ai/dsh-deepseek-chat-import";

/// Give the client module registry the browser halves of the running rows, and
/// keep them current: a live profile reload scans the rows it mounted or
/// disposed again, as the oracle's `client/modules` does on every
/// `internal/plugin` emission.
///
/// The oracle scans `ctx.loader.entries()` when the service is constructed.
/// Here native construction happens before external legacy fibers exist, so
/// the scan follows activation. The desktop shell defers it until plugin
/// content asks for the client module graph, keeping ordinary native content
/// free of browser package work.
fn activate_dynamic_client_entries(booted: &Booted, profile: &Composition, home: &Path) {
    let Some(registry) = booted
        .runtime
        .get::<dsh_client_modules::units::u137b::ClientModuleRegistry>("clientModules")
    else {
        return;
    };
    let composed = Arc::new(std::sync::RwLock::new(profile.tree.entries.clone()));
    registry.defer_entries({
        let rows = booted.live.rows();
        let composed = composed.clone();
        let profile_directory = profile.directory.clone();
        let home = home.to_path_buf();
        let services = booted.runtime.weak_services();
        let chat_import = (profile.name == "desktop").then_some(CHAT_IMPORT);
        move || {
            let composed = composed.read().expect("composed rows poisoned");
            let mut activations = rows.activations();
            // Native rows without an activation are among the composed rows.
            activations.extend(
                rows.not_running()
                    .into_iter()
                    .filter(|row| matches!(row.kind, ActivationKind::Legacy { .. })),
            );
            let without_row: Vec<_> = directory_picker_surface(&services)
                .into_iter()
                .chain(chat_import)
                .chain(NEWER_PARTS.map(|(part, _)| part))
                .collect();
            dynamic_client_entries(&activations, &composed, &profile_directory, &home, &without_row)
        }
    });
    let observer = Arc::downgrade(&registry);
    booted.live.on_reconciled(move |change| {
        *composed.write().expect("composed rows poisoned") = change.composed;
        let Some(registry) = observer.upgrade() else { return };
        for error in registry.rescan_entries(change.names) {
            dsh_prelude::tracing::warn!(%error, "client-modules live scan failed");
        }
    });
    if profile.name != "desktop"
        && let Err(error) = registry.scan_deferred_entries()
    {
        dsh_prelude::tracing::warn!(%error, "client-modules dynamic activation scan failed");
    }
}

/// Mount the composed profile using the product's native factory registry.
pub async fn boot(
    profile: Composition,
    registry: &Registry,
    bridge: Arc<dyn JsBridge>,
    environment: &LaunchEnvironment,
    cwd: &Path,
    home: &Path,
    required: &[String],
) -> Result<Booted> {
    boot_with(
        profile,
        registry,
        bridge,
        environment,
        cwd,
        home,
        required,
        &[],
    )
    .await
}

/// Supply services owned by the launch process before the profile resolves.
pub async fn boot_with(
    profile: Composition,
    registry: &Registry,
    bridge: Arc<dyn JsBridge>,
    environment: &LaunchEnvironment,
    cwd: &Path,
    home: &Path,
    required: &[String],
    providers: &[&dyn Plugin],
) -> Result<Booted> {
    let scope = EvalScope {
        env: environment.values(),
        cwd: Some(cwd.to_owned()),
        dsh_home: Some(home.to_owned()),
        ..EvalScope::default()
    }
    .with_service(
        "profileContext",
        json!({
            "name": profile.name,
            "dir": profile.directory,
            "home": home,
            "cwd": cwd,
            "patchPath": profile.directory.join(PATCH_FILENAME),
            "runtimeVersion": compatibility::dsh_runtime_version(),
        }),
    );
    let mut preset_registry = registry.clone();
    register_preset_declarations(&mut preset_registry);
    let preset_mounter = Arc::new(LoaderPresetMounter::new(
        preset_registry,
        bridge.clone(),
        scope.clone(),
    ));
    let mut registry = registry.clone();
    register_presets(&mut registry, preset_mounter)?;
    register_persistence_backends(&mut registry);
    register_core_factories(&mut registry);
    jobs_factories::register_jobs_factories(&mut registry);
    register_host_factories(&mut registry);
    dsh_bundle_acp_app::units::u103a::register_acp_startup(&mut registry);
    dsh_bundle_headless::units::u103a::startup::register_headless_startup(&mut registry);
    dsh_bundle_headless::units::u103a::register_headless_runner(&mut registry);
    dsh_bundle_sdk_app::units::u100b::register_sdk_app_startup(&mut registry);
    dsh_bundle_web_app::units::u099c::register_web_startup(&mut registry);
    let event_plane = EventPlaneProvider::new(Arc::new(EventPlane::new()));
    let authentication_process_owner =
        factories::authentication_token::AuthenticationProcessOwnerProvider::new();
    let mut activation_providers: Vec<&dyn Plugin> = Vec::with_capacity(providers.len() + 2);
    activation_providers.push(&event_plane);
    activation_providers.push(&authentication_process_owner);
    activation_providers.extend_from_slice(providers);
    let booted = dsh_vendor_loader::units::u101b::activate_with(
        profile.tree.entries.clone(),
        &registry,
        bridge,
        scope,
        required,
        &activation_providers,
    )
    .await?;
    activate_dynamic_client_entries(&booted, &profile, home);
    Ok(booted)
}

#[cfg(test)]
mod boot_tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use axum::http::{HeaderMap, Method, Request, StatusCode, Uri, header};
    use dsh_api_gateway::units::u001::host_events::{RemoteEventBroker, RemoteEventClientStream};
    use dsh_api_gateway::units::u001::protocol::remote_event_stream_payload;
    use dsh_api_gateway::units::u001::types::{CancelToken, PeerScope};
    use dsh_api_remotes::units::u010b::host::ApiRemotesPlugin;
    use dsh_cordis::js_bridge::DisabledJsBridge;
    use dsh_core::PeerId;
    use dsh_core::ids::SessionId;
    use dsh_core::session_header::SessionHeader;
    use dsh_core_agent::Agent;
    use dsh_core_agent::units::u031b::AgentOptions;
    use dsh_core_session::units::u023a::{LiveSession, SessionEventInput};
    use dsh_core_tools::units::u022a::ToolRegistry;
    use dsh_host::HostState;
    use dsh_host::rpc::{
        Admission, Invocation, Rejection, RemoteEndpoint, RemoteFailure, RemoteResult, RpcRouter,
    };
    use dsh_host_product_telemetry_otel::units::u006b as product;
    use dsh_interaction_user_approval::units::u009c::{
        ApprovalOutcome, ApprovalService as UserApprovalService, immediate_answerer,
    };
    use dsh_prelude::futures::StreamExt;
    use dsh_prelude::serde_json::Value;
    use dsh_telemetry_otel::units::u040c as otel;
    use dsh_vendor_include::units::u102a::compose;
    use tower::Service;

    #[test]
    fn the_page_gets_the_browser_halves_of_parts_without_a_row() {
        let home = std::env::temp_dir().join(format!("dsh-picker-surface-{}", std::process::id()));
        let modules = home.join("legacy-plugin-payload/1/node_modules/@deepseek-ai");
        for package in ["dsh-client-ui-renderer", "dsh-client-ui-directory-picker-native", "dsh-deepseek-chat-import"] {
            std::fs::create_dir_all(modules.join(package)).unwrap();
            std::fs::write(modules.join(package).join("package.json"), "{}").unwrap();
        }
        let names = |without_row: &[&str]| {
            dynamic_client_entries(&[], &[], &home, &home, without_row)
                .into_iter()
                .map(|entry| entry.name)
                .collect::<Vec<_>>()
        };
        let native = "@deepseek-ai/dsh-client-ui-directory-picker-native";
        assert_eq!(names(&[native, CHAT_IMPORT]), [native, CHAT_IMPORT]);
        assert!(names(&["@deepseek-ai/dsh-not-shipped"]).is_empty());
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn the_page_starts_its_parts_in_the_profiles_order() {
        let home = tempfile::tempdir().unwrap();
        let modules = home.path().join("legacy-plugin-payload/1/node_modules/@deepseek-ai");
        for package in ["dsh-client-ui-renderer", "dsh-client-ui-sidebar", "dsh-client-ui-plugin-manager"] {
            std::fs::create_dir_all(modules.join(package)).unwrap();
            std::fs::write(modules.join(package).join("package.json"), "{}").unwrap();
        }
        let base = format!("file://{}/x.js", modules.display());
        let mounted = |name: &str| ActivationRecord {
            id: name.into(),
            name: name.into(),
            kind: ActivationKind::Legacy { specifier: name.into(), base_url: Some(base.clone()) },
        };
        let sidebar = "@deepseek-ai/dsh-client-ui-sidebar";
        let manager = "@deepseek-ai/dsh-client-ui-plugin-manager";
        let rows = [
            json!({"id": "renderer", "name": "@deepseek-ai/dsh-client-ui-renderer"}),
            json!({"id": "ui", "name": "cordis:group", "group": true, "config": [
                {"id": "sidebar", "name": sidebar},
                {"id": "manager", "name": manager},
            ]}),
            json!({"id": "plugin", "name": "some-plugin"}),
        ];
        let mounts = [mounted("some-plugin"), mounted(manager), mounted(sidebar)];
        let names: Vec<_> = dynamic_client_entries(&mounts, &rows, home.path(), home.path(), &[])
            .into_iter()
            .map(|entry| entry.name)
            .collect();
        assert_eq!(names, ["@deepseek-ai/dsh-client-ui-renderer", sidebar, manager, "some-plugin"]);
    }

    #[test]
    fn the_page_gets_the_packages_that_0_4_split_off_before_the_rows_that_use_them() {
        let home = tempfile::tempdir().unwrap();
        let modules = home.path().join("legacy-plugin-payload/1/node_modules/@deepseek-ai");
        let ship = |package: &str| {
            std::fs::create_dir_all(modules.join(package)).unwrap();
            std::fs::write(modules.join(package).join("package.json"), "{}").unwrap();
        };
        for package in ["dsh-client-ui-renderer", "dsh-client-ui-input-trigger", "dsh-client-ui-commands"] {
            ship(package);
        }
        let row = |id: &str, name: &str| json!({"id": id, "name": format!("@deepseek-ai/{name}")});
        let rows = [
            row("renderer", "dsh-client-ui-renderer"),
            row("ui-input-trigger", "dsh-client-ui-input-trigger"),
            row("ui-commands", "dsh-client-ui-commands"),
        ];
        let names = |rows: &[Value]| {
            let without_row = NEWER_PARTS.map(|(part, _)| part);
            dynamic_client_entries(&[], rows, home.path(), home.path(), &without_row)
                .into_iter()
                .map(|entry| entry.name.trim_start_matches("@deepseek-ai/dsh-client-").to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&rows), ["ui-renderer", "ui-input-trigger", "ui-commands"], "earlier packages do not have them");
        ship("dsh-client-input-trigger");
        ship("dsh-client-commands");
        assert_eq!(names(&rows), ["ui-renderer", "input-trigger", "ui-input-trigger", "commands", "ui-commands"]);
        // A profile that lists one itself decides where it starts.
        let own = [row("client-commands", "dsh-client-commands"), rows[0].clone(), rows[2].clone()];
        assert_eq!(names(&own), ["commands", "ui-renderer", "ui-commands", "input-trigger"]);
    }

    #[tokio::test]
    async fn boot_with_registers_composed_product_host_factories() {
        let temp = tempfile::tempdir().unwrap();
        let rows = vec![
            json!({"id":"otel", "name":"@deepseek-ai/dsh-otel"}),
            json!({
                "id":"desktop-product-telemetry",
                "name":"@deepseek-ai/dsh-host-product-telemetry-otel",
                "config":{
                    "serviceName":"deepseek-harness-desktop",
                    "serviceVersion":"test"
                }
            }),
        ];
        let tree = compose(rows, Vec::new(), |_, message| {
            panic!("unexpected composition warning: {message}")
        })
        .unwrap();
        let profile = Composition {
            name: "web".into(),
            directory: temp.path().to_owned(),
            tree,
            layers: Vec::new(),
            warnings: Vec::new(),
            skipped_bundles: Vec::new(),
        };
        let environment = environment(
            temp.path(),
            temp.path(),
            std::iter::empty::<(String, String)>(),
            |_| {},
        )
        .unwrap();

        let booted = boot_with(
            profile,
            &Registry::default(),
            Arc::new(DisabledJsBridge::default()),
            &environment,
            temp.path(),
            temp.path(),
            &[],
            &[],
        )
        .await
        .unwrap();

        assert_eq!(booted.active, ["otel", "desktop-product-telemetry"]);
        assert!(booted.runtime.get::<otel::OTel>("otel").is_some());
        assert!(
            booted
                .runtime
                .get::<product::ProductTelemetry>("productTelemetry")
                .is_some()
        );
        booted.runtime.shutdown().await;
    }

    async fn boot_shell_chain_inner(workspace: &Path, mode: &str, approval: bool) -> Booted {
        boot_shell_chain_sandbox_inner(workspace, mode, approval, json!({})).await
    }

    async fn boot_shell_chain_sandbox_inner(
        workspace: &Path,
        mode: &str,
        approval: bool,
        sandbox_config: Value,
    ) -> Booted {
        boot_shell_chain_sandbox_jobs_inner(workspace, mode, approval, sandbox_config, false).await
    }

    async fn boot_shell_chain_sandbox_jobs_inner(
        workspace: &Path,
        mode: &str,
        approval: bool,
        sandbox_config: Value,
        include_jobs: bool,
    ) -> Booted {
        let mut rows = vec![
            json!({"id":"session-projection", "name":"@deepseek-ai/dsh-session-projection"}),
            json!({"id":"system-prompt", "name":"@deepseek-ai/dsh-system-prompt"}),
            json!({"id":"tools", "name":"@deepseek-ai/dsh-tools"}),
            json!({"id":"subprocess", "name":"@deepseek-ai/dsh-subprocess-local"}),
            json!({"id":"sandbox", "name":"@deepseek-ai/dsh-sandbox-local", "config":sandbox_config}),
            json!({
                "id":"sandbox-policy",
                "name":"@deepseek-ai/dsh-sandbox-policy",
                "config":{
                    "mode":mode,
                    "workspaceRoot":workspace.to_string_lossy(),
                }
            }),
            json!({"id":"shell-env", "name":"@deepseek-ai/dsh-shell-env"}),
            json!({
                "id":"bash-sandbox",
                "name":"@deepseek-ai/dsh-bash-sandbox",
                "config":{"timeoutMs":10000}
            }),
        ];
        if include_jobs {
            rows.push(json!({"id":"jobs", "name":"@deepseek-ai/dsh-jobs-local"}));
        }
        rows.push(json!({"id":"tool-bash", "name":"@deepseek-ai/dsh-tool-bash"}));
        if include_jobs {
            rows.push(json!({"id":"tool-jobs", "name":"@deepseek-ai/dsh-tool-jobs"}));
        }
        if approval {
            rows.push(json!({
                "id":"user-approval",
                "name":"@deepseek-ai/dsh-user-approval",
                "config":{"policy":"ask"}
            }));
        }
        let tree = compose(rows, Vec::new(), |_, message| {
            panic!("unexpected composition warning: {message}")
        })
        .unwrap();
        let profile = Composition {
            name: "shell-chain-test".into(),
            directory: workspace.to_owned(),
            tree,
            layers: Vec::new(),
            warnings: Vec::new(),
            skipped_bundles: Vec::new(),
        };
        let environment = environment(
            workspace,
            workspace,
            std::iter::empty::<(String, String)>(),
            |_| {},
        )
        .unwrap();
        boot_with(
            profile,
            &Registry::default(),
            Arc::new(DisabledJsBridge::default()),
            &environment,
            workspace,
            workspace,
            &[],
            &[],
        )
        .await
        .unwrap()
    }

    async fn boot_shell_chain(workspace: &Path, mode: &str) -> Booted {
        boot_shell_chain_inner(workspace, mode, false).await
    }

    fn live_agent(workspace: &Path, id: &str) -> Arc<Agent> {
        let mut header = SessionHeader::new(SessionId::from(id), 0);
        header.cwd = Some(workspace.to_string_lossy().into_owned());
        let session = LiveSession::new(header, Vec::new()).expect("live session");
        Agent::compose(session, AgentOptions::default()).expect("live agent")
    }

    /// True when this host can enforce `workspace-write` (bubblewrap or
    /// Landlock). Tests that execute a confined command skip with a reason
    /// otherwise, because the sandbox fails closed instead of running unconfined.
    fn workspace_write_sandbox_usable(root: &Path) -> bool {
        use dsh_sandbox_sandbox::units::u110b::SandboxMode;
        use dsh_sandbox_sandbox_local::units::u110b::{LocalSandboxPolicy, LocalSandboxProvider};
        let policy = LocalSandboxPolicy {
            mode: SandboxMode::WorkspaceWrite,
            workspace_root: root.to_path_buf(),
            additional_writable_roots: Vec::new(),
            session_id: None,
        };
        let usable = LocalSandboxProvider::for_host(None)
            .confine_detailed(&["true".into()], &policy, None)
            .is_ok();
        if !usable {
            eprintln!(
                "SKIP: no workspace-write sandbox backend (bubblewrap or Landlock) on this host"
            );
        }
        usable
    }

    fn shell_quote(path: &Path) -> String {
        format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"))
    }

    async fn execute_bash(
        tools: &ToolRegistry,
        command: String,
        call_id: &str,
    ) -> dsh_core_tools::units::u022b::ToolExecutionResult {
        tools
            .execute_input(dsh_core_tools::units::u022b::ToolExecutionInput::root(
                call_id,
                "bash",
                json!({
                    "description":"Exercise sandbox file policy",
                    "command":command,
                    "timeoutMs":5000,
                }),
                dsh_core_tools::units::u022b::ToolSignal::new(),
            ))
            .await
    }

    #[tokio::test]
    async fn composed_bash_background_job_produces_and_collects_output() {
        let temp = tempfile::tempdir().unwrap();
        if !workspace_write_sandbox_usable(temp.path()) {
            return;
        }
        let booted = boot_shell_chain_sandbox_jobs_inner(
            temp.path(),
            "workspace-write",
            false,
            json!({}),
            true,
        )
        .await;
        assert!(
            booted.active.iter().any(|id| id == "tool-bash"),
            "tool-bash inactive; active={:?} activations={:?} warnings={:?}",
            booted.active,
            booted.activations,
            booted.warnings
        );
        let tools = booted
            .runtime
            .get::<ToolRegistry>("tools")
            .expect("tools service");
        let bash = tools
            .definitions(None)
            .into_iter()
            .find(|tool| tool.name == "bash")
            .expect("registered Bash tool");
        assert!(!bash.parameters.contains_key("additionalProperties"));
        let properties = &bash.parameters["properties"];
        assert_eq!(
            properties["timeoutMs"]["description"],
            "Timeout in milliseconds. The executor applies its configured default and cap; on expiry the command moves to the background as a job instead of being killed."
        );
        assert_eq!(
            properties["run_in_background"]["description"],
            "Run in the background and return a job id immediately (collect with job_output, stop with job_kill). No timeout applies."
        );
        let result = tools
            .execute_input(dsh_core_tools::units::u022b::ToolExecutionInput::root(
                "background-call",
                "bash",
                json!({
                    "description":"Start observable background command",
                    "command":"printf background-output",
                    "timeoutMs":5000,
                    // As in the original, a property the tool does not know is ignored.
                    "timeout":5000,
                    "run_in_background":true
                }),
                dsh_core_tools::units::u022b::ToolSignal::new(),
            ))
            .await;
        assert!(
            !result.is_error,
            "tool execution failed: {:?}",
            result.error
        );
        let value = result.value.expect("background value");
        assert_eq!(
            value.get("kind").and_then(Value::as_str),
            Some("background")
        );
        let job_id = value
            .get("jobId")
            .and_then(Value::as_str)
            .expect("background job id")
            .to_owned();
        let jobs = booted
            .runtime
            .get::<jobs_factories::JobsService>("jobs")
            .expect("jobs service");
        let id = dsh_jobs_jobs_local::units::u039c::JobId::new(job_id);
        let settled = jobs
            .registry()
            .wait(&id, 2000.0, None)
            .await
            .expect("background job settles");
        assert_eq!(
            settled.status,
            dsh_jobs_jobs_local::units::u039c::JobStatus::Completed
        );
        let read = jobs.registry().read(&id, None).expect("read job output");
        assert_eq!(
            read.chunks
                .iter()
                .map(|chunk| chunk.text.as_str())
                .collect::<String>(),
            "background-output"
        );
        booted.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn composed_bash_promotes_timed_out_foreground_and_preserves_output() {
        let temp = tempfile::tempdir().unwrap();
        let booted = boot_shell_chain_sandbox_jobs_inner(
            temp.path(),
            "danger-full-access",
            false,
            json!({}),
            true,
        )
        .await;
        let tools = booted
            .runtime
            .get::<ToolRegistry>("tools")
            .expect("tools service");
        let result = tools
            .execute_input(dsh_core_tools::units::u022b::ToolExecutionInput::root(
                "promotion-call",
                "bash",
                json!({
                    "description":"Promote long-running foreground command",
                    "command":"printf early; sleep 2; printf late",
                    "timeoutMs":800
                }),
                dsh_core_tools::units::u022b::ToolSignal::new(),
            ))
            .await;
        assert!(
            !result.is_error,
            "tool execution failed: {:?}",
            result.error
        );
        let value = result.value.expect("promoted value");
        assert_eq!(value.get("kind").and_then(Value::as_str), Some("promoted"));
        assert!(
            value
                .get("output")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .contains("early"),
            "promoted output should include pre-promotion output: {value}"
        );
        let job_id = value
            .get("jobId")
            .and_then(Value::as_str)
            .expect("promoted job id")
            .to_owned();
        let jobs = booted
            .runtime
            .get::<jobs_factories::JobsService>("jobs")
            .expect("jobs service");
        let id = dsh_jobs_jobs_local::units::u039c::JobId::new(job_id);
        let settled = jobs
            .registry()
            .wait(&id, 4000.0, None)
            .await
            .expect("promoted job settles");
        assert_eq!(
            settled.status,
            dsh_jobs_jobs_local::units::u039c::JobStatus::Completed
        );
        let read = jobs
            .registry()
            .read(&id, None)
            .expect("read remaining output");
        assert!(
            read.chunks
                .iter()
                .map(|chunk| chunk.text.as_str())
                .collect::<String>()
                .contains("late"),
            "post-promotion output should be collected: {:?}",
            read.chunks
        );
        booted.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn a_command_the_call_waits_for_is_listed_only_after_it_moves_to_the_background() {
        let temp = tempfile::tempdir().unwrap();
        let booted = boot_shell_chain_sandbox_jobs_inner(
            temp.path(),
            "danger-full-access",
            false,
            json!({}),
            true,
        )
        .await;
        let tools = booted
            .runtime
            .get::<ToolRegistry>("tools")
            .expect("tools service");
        let jobs = booted
            .runtime
            .get::<jobs_factories::JobsService>("jobs")
            .expect("jobs service");
        let call = |id: &'static str, name: &'static str, args: Value| {
            tools.execute_input(dsh_core_tools::units::u022b::ToolExecutionInput::root(
                id,
                name,
                args,
                dsh_core_tools::units::u022b::ToolSignal::new(),
            ))
        };
        let bash = call(
            "attached-call",
            "bash",
            json!({"description":"  Wait for the probe  ","command":"sleep 30","timeoutMs":3000}),
        );
        let meanwhile = async {
            let job = tokio::time::timeout(std::time::Duration::from_secs(20), async {
                loop {
                    if let Some(job) = jobs.registry().list(None).pop() {
                        break job;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            })
            .await
            .expect("the command is registered");
            (job, call("while-waiting", "job_list", json!({})).await)
        };
        let (result, (waited, listed)) = tokio::join!(bash, meanwhile);
        assert!(waited.attached);
        assert_eq!(waited.description.as_deref(), Some("Wait for the probe"));
        assert_eq!(listed.value.expect("job list"), json!([]));
        assert_eq!(result.value.expect("promoted value")["kind"], "promoted");
        let promoted = jobs.registry().get(&waited.id, None).expect("job kept");
        assert!(!promoted.attached);
        assert_eq!(promoted.label, "sleep 30");
        let listed = call("after", "job_list", json!({})).await.value.expect("job list");
        assert_eq!(listed.as_array().map(Vec::len), Some(1), "{listed}");
        jobs.registry().kill(&waited.id, None, None).expect("stop the probe");
        booted.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn composed_bash_runs_without_a_description_but_rejects_an_empty_one() {
        let temp = tempfile::tempdir().unwrap();
        if !workspace_write_sandbox_usable(temp.path()) {
            return;
        }
        let booted = boot_shell_chain(temp.path(), "workspace-write").await;
        let tools = booted
            .runtime
            .get::<ToolRegistry>("tools")
            .expect("tools service");
        let run = |id: &'static str, args: Value| {
            tools.execute_input(dsh_core_tools::units::u022b::ToolExecutionInput::root(
                id,
                "bash",
                args,
                dsh_core_tools::units::u022b::ToolSignal::new(),
            ))
        };

        let unlabeled = run("unlabeled", json!({"command":"exit 3"})).await;
        assert!(!unlabeled.is_error, "{:?}", unlabeled.error);
        assert_eq!(unlabeled.value.expect("bash value")["exitCode"], 3);

        let empty = run("empty", json!({"command":"true","description":" "})).await;
        let message = empty.error.expect("an empty label is refused").message;
        assert!(message.contains("invalid description"), "{message}");

        let definitions = tools.definitions(None);
        let bash = definitions
            .iter()
            .find(|tool| tool.name == "bash")
            .expect("bash definition");
        assert_eq!(bash.parameters["required"], json!(["description", "command"]));
        booted.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn composed_bash_allows_workspace_write_inside_workspace() {
        let temp = tempfile::tempdir().unwrap();
        if !workspace_write_sandbox_usable(temp.path()) {
            return;
        }
        let booted = boot_shell_chain(temp.path(), "workspace-write").await;
        assert!(booted.active.iter().any(|id| id == "tool-bash"));
        let tools = booted
            .runtime
            .get::<ToolRegistry>("tools")
            .expect("tools service");
        let target = temp.path().join("allowed.txt");
        let result = execute_bash(
            &tools,
            format!("printf allowed > {}", shell_quote(&target)),
            "allow-write",
        )
        .await;
        assert!(
            !result.is_error,
            "tool execution failed: {:?}",
            result.error
        );
        let value = result.value.expect("bash value");
        assert_eq!(value.get("exitCode").and_then(Value::as_i64), Some(0));
        assert_eq!(std::fs::read_to_string(target).unwrap(), "allowed");
        booted.runtime.shutdown().await;
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn composed_bash_denies_workspace_write_outside_workspace() {
        let workspace = tempfile::tempdir().unwrap();
        // workspace-write intentionally permits the platform temp tree; use a
        // transient directory beside the test crate to prove the workspace boundary.
        let outside = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
        let booted = boot_shell_chain(workspace.path(), "workspace-write").await;
        let tools = booted
            .runtime
            .get::<ToolRegistry>("tools")
            .expect("tools service");
        let target = outside.path().join("denied.txt");
        let result = execute_bash(
            &tools,
            format!("printf denied > {}", shell_quote(&target)),
            "deny-write",
        )
        .await;
        assert!(
            !result.is_error,
            "sandbox denial should be returned as a foreground tool result: {:?}",
            result.error
        );
        let value = result.value.expect("bash value");
        assert_eq!(
            value
                .get("sandbox")
                .and_then(|sandbox| sandbox.get("mode"))
                .and_then(Value::as_str),
            Some("workspace-write")
        );
        assert_eq!(
            value
                .get("sandbox")
                .and_then(|sandbox| sandbox.get("denied"))
                .and_then(Value::as_bool),
            Some(true),
            "expected denial metadata in {value}"
        );
        assert!(!target.exists(), "sandboxed write escaped the workspace");
        let rendered = result
            .content
            .iter()
            .filter_map(|block| match block {
                dsh_core_tools::units::u022b::ContentBlock::Text { text, .. } => {
                    Some(text.as_str())
                }
                _ => None,
            })
            .collect::<String>();
        assert!(
            rendered.contains("[sandbox: file access denied under workspace-write mode]"),
            "rendered output missing denial marker: {rendered}"
        );
        booted.runtime.shutdown().await;
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn composed_bash_follows_a_session_into_its_new_directory() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        // The system temporary folder is writable for every confined command.
        let home = root.join("home");
        let worktree = home.join(".agents/worktrees/fix");
        std::fs::create_dir_all(&worktree).unwrap();
        if !workspace_write_sandbox_usable(&home) {
            return;
        }
        let booted = boot_shell_chain(&home, "workspace-write").await;
        let tools = booted.runtime.get::<ToolRegistry>("tools").expect("tools service");
        let policy = booted
            .runtime
            .get::<dsh_sandbox_sandbox_policy::units::u106c::service::SandboxPolicyService>("sandboxPolicy")
            .expect("sandbox policy");
        let agent = live_agent(&home, "moving-agent");
        let run = async |command: &str| {
            let mut input = dsh_core_tools::units::u022b::ToolExecutionInput::root(
                "moving-call",
                "bash",
                json!({"description":"Print the directory","command":command,"timeoutMs":5000}),
                dsh_core_tools::units::u022b::ToolSignal::new(),
            );
            input.agent = Some(agent.clone());
            tools.execute_input(input).await.value.expect("a command result")["stdout"].clone()
        };
        let boundary = || policy.resolve(Some(&agent), None).unwrap().workspace_root;
        assert_eq!(run("pwd").await["text"], json!(format!("{}\n", home.display())));
        agent.session().append(dsh_prelude::serde_json::from_value(
            json!({"type": "workspace-root/change", "data": {"cwd": worktree}}),
        ).unwrap()).unwrap();
        assert_eq!(run("pwd").await["text"], json!(format!("{}\n", worktree.display())));
        assert_eq!(boundary(), worktree);
        // A directory that is gone gives way to the Session's project.
        std::fs::remove_dir(&worktree).unwrap();
        assert_eq!(run("pwd").await["text"], json!(format!("{}\n", home.display())));
        assert_eq!(boundary(), home);
        booted.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn composed_bash_denies_read_only_write_inside_workspace() {
        let workspace = tempfile::tempdir().unwrap();
        let booted = boot_shell_chain(workspace.path(), "read-only").await;
        let tools = booted
            .runtime
            .get::<ToolRegistry>("tools")
            .expect("tools service");
        let target = workspace.path().join("denied.txt");
        let result = execute_bash(
            &tools,
            format!("printf denied > {}", shell_quote(&target)),
            "deny-read-only-write",
        )
        .await;
        let value = result.value.expect("bash value");
        assert_eq!(
            value
                .get("sandbox")
                .and_then(|sandbox| sandbox.get("denied"))
                .and_then(Value::as_bool),
            Some(true),
            "expected read-only denial metadata in {value}"
        );
        assert!(!target.exists(), "read-only sandbox permitted a write");
        booted.runtime.shutdown().await;
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn sandbox_mode_projection_overrides_deployment_default() {
        let workspace = tempfile::tempdir().unwrap();
        let booted = boot_shell_chain(workspace.path(), "workspace-write").await;
        let tools = booted
            .runtime
            .get::<ToolRegistry>("tools")
            .expect("tools service");
        let agent = live_agent(workspace.path(), "sandbox-mode-projection");
        agent
            .session()
            .append(SessionEventInput {
                kind: "sandbox/mode".into(),
                data: json!({"mode":"read-only"}),
                surface_op: None,
                source_event_seqs: None,
                ignorable: None,
                time: None,
            })
            .expect("sandbox mode event");
        let target = workspace.path().join("projection-denied.txt");
        let mut input = dsh_core_tools::units::u022b::ToolExecutionInput::root(
            "projection-override",
            "bash",
            json!({
                "description":"Exercise session sandbox override",
                "command":format!("printf denied > {}", shell_quote(&target)),
                "timeoutMs":5000,
            }),
            dsh_core_tools::units::u022b::ToolSignal::new(),
        );
        input.agent = Some(agent);
        let result = tools.execute_input(input).await;
        let value = result.value.expect("bash value");
        assert_eq!(
            value
                .get("sandbox")
                .and_then(|sandbox| sandbox.get("mode"))
                .and_then(Value::as_str),
            Some("read-only")
        );
        assert_eq!(
            value
                .get("sandbox")
                .and_then(|sandbox| sandbox.get("denied"))
                .and_then(Value::as_bool),
            Some(true),
            "expected projection override denial in {value}"
        );
        assert!(
            !target.exists(),
            "read-only session override permitted a write"
        );
        booted.runtime.shutdown().await;
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn escalation_without_approval_service_fails_closed_before_execution() {
        let workspace = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
        let booted = boot_shell_chain(workspace.path(), "workspace-write").await;
        let tools = booted
            .runtime
            .get::<ToolRegistry>("tools")
            .expect("tools service");
        let target = outside.path().join("not-escalated.txt");
        let result = tools
            .execute_input(dsh_core_tools::units::u022b::ToolExecutionInput::root(
                "missing-approval-escalation",
                "bash",
                json!({
                    "description":"Try escalation without approval service",
                    "command":format!("printf escaped > {}", shell_quote(&target)),
                    "timeoutMs":5000,
                    "sandbox_permissions":"danger-full-access",
                    "justification":"The test needs to verify fail-closed escalation."
                }),
                dsh_core_tools::units::u022b::ToolSignal::new(),
            ))
            .await;
        assert!(
            result.is_error,
            "unapproved escalation executed: {result:?}"
        );
        assert!(
            result
                .error
                .as_ref()
                .is_some_and(|error| error.message.contains("no approval service is composed")),
            "unexpected escalation error: {:?}",
            result.error
        );
        assert!(
            !target.exists(),
            "unapproved escalation escaped the sandbox"
        );
        booted.runtime.shutdown().await;
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn approved_escalation_applies_only_to_that_call() {
        let workspace = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
        let booted = boot_shell_chain_inner(workspace.path(), "workspace-write", true).await;
        let tools = booted
            .runtime
            .get::<ToolRegistry>("tools")
            .expect("tools service");
        let approval = booted
            .runtime
            .get::<UserApprovalService>("approval")
            .expect("approval service");
        let _answerer = approval.answerers().register(
            None,
            false,
            immediate_answerer(ApprovalOutcome::AllowedOnce),
        );
        let agent = live_agent(workspace.path(), "approved-escalation");
        agent
            .session()
            .append(SessionEventInput {
                kind: "turn/start".into(),
                data: json!({"turn":1}),
                surface_op: None,
                source_event_seqs: None,
                ignorable: None,
                time: None,
            })
            .expect("turn start");
        let target = outside.path().join("escalated.txt");
        let mut input = dsh_core_tools::units::u022b::ToolExecutionInput::root(
            "approved-escalation-call",
            "bash",
            json!({
                "description":"Write outside workspace with approval",
                "command":format!("printf approved > {}", shell_quote(&target)),
                "timeoutMs":5000,
                "sandbox_permissions":"danger-full-access",
                "justification":"The test needs this exact file outside the workspace."
            }),
            dsh_core_tools::units::u022b::ToolSignal::new(),
        );
        input.agent = Some(agent.clone());
        let result = tools.execute_input(input).await;
        assert!(
            !result.is_error,
            "approved escalation failed: {:?}",
            result.error
        );
        assert_eq!(
            result
                .value
                .as_ref()
                .and_then(|value| value.get("exitCode"))
                .and_then(Value::as_i64),
            Some(0)
        );
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "approved");
        let kinds = agent
            .session()
            .events()
            .into_iter()
            .map(|event| event.kind)
            .collect::<Vec<_>>();
        assert!(kinds.iter().any(|kind| kind == "approval/asked"));
        assert!(kinds.iter().any(|kind| kind == "approval/decided"));

        let second_target = outside.path().join("not-escalated-second.txt");
        let mut second = dsh_core_tools::units::u022b::ToolExecutionInput::root(
            "standing-policy-after-approval",
            "bash",
            json!({
                "description":"Verify standing policy after approval",
                "command":format!("printf denied > {}", shell_quote(&second_target)),
                "timeoutMs":5000,
            }),
            dsh_core_tools::units::u022b::ToolSignal::new(),
        );
        second.agent = Some(agent);
        let second = tools.execute_input(second).await;
        assert!(
            !second.is_error,
            "standing write failed: {:?}",
            second.error
        );
        assert!(
            !second_target.exists(),
            "one-shot approval leaked into a later call"
        );
        booted.runtime.shutdown().await;
    }

    async fn next_remote_waterfall(stream: &mut RemoteEventClientStream) -> Value {
        loop {
            let frame = tokio::time::timeout(std::time::Duration::from_secs(3), stream.next())
                .await
                .expect("timed out waiting for the approval waterfall frame")
                .expect("remote event stream ended before the approval waterfall");
            if frame.get("type").and_then(Value::as_str) == Some("waterfall") {
                return frame;
            }
        }
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn remote_owner_decisions_drive_end_to_end_bash_escalation() {
        let workspace = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
        let mut booted = boot_shell_chain_inner(workspace.path(), "workspace-write", true).await;
        let broker = Arc::new(RemoteEventBroker::new(None));
        let remotes = ApiRemotesPlugin::with_home(
            broker.clone(),
            workspace.path().to_string_lossy().into_owned(),
        );
        booted
            .runtime
            .mount(&remotes)
            .await
            .expect("mount api-remotes");
        let peer = PeerScope::owner();
        let mut stream = broker
            .open_remote_events(
                &remote_event_stream_payload(),
                peer.clone(),
                CancelToken::new(),
            )
            .expect("owner event stream");
        let ready = tokio::time::timeout(std::time::Duration::from_secs(3), stream.next())
            .await
            .expect("timed out waiting for event-stream ready frame")
            .expect("event stream ended before ready");
        assert_eq!(ready.get("type").and_then(Value::as_str), Some("ready"));
        let client_id = ready
            .get("clientId")
            .and_then(Value::as_str)
            .expect("ready clientId")
            .to_owned();
        let tools = booted
            .runtime
            .get::<ToolRegistry>("tools")
            .expect("tools service");
        let agent = live_agent(workspace.path(), "remote-approval-agent");
        agent
            .session()
            .append(SessionEventInput {
                kind: "turn/start".into(),
                data: json!({"turn":1}),
                surface_op: None,
                source_event_seqs: None,
                ignorable: None,
                time: None,
            })
            .expect("turn start");

        let approved_target = outside.path().join("remote-approved.txt");
        let justification = "The test needs this exact file outside the workspace.";
        let mut input = dsh_core_tools::units::u022b::ToolExecutionInput::root(
            "remote-approved-call",
            "bash",
            json!({
                "description":"Write outside workspace after owner approval",
                "command":format!("printf remote-approved > {}", shell_quote(&approved_target)),
                "timeoutMs":5000,
                "sandbox_permissions":"danger-full-access",
                "justification":justification
            }),
            dsh_core_tools::units::u022b::ToolSignal::new(),
        );
        input.agent = Some(agent.clone());
        let executing = {
            let tools = tools.clone();
            tokio::spawn(async move { tools.execute_input(input).await })
        };
        let frame = next_remote_waterfall(&mut stream).await;
        assert_eq!(
            frame
                .as_object()
                .expect("waterfall frame object")
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            vec!["type", "event", "eventId", "agentId", "request"]
        );
        assert_eq!(frame["event"], "approval/request");
        assert_eq!(frame["agentId"], Value::from(agent.id().to_string()));
        let event_id = frame["eventId"].as_str().expect("eventId").to_owned();
        let expected_reason = format!("escalate sandbox to danger-full-access: {justification}");
        let expected_display = json!({
            "en":format!("Allow this operation with danger-full-access permissions: {justification}"),
            "zh":format!("允许本次操作使用 danger-full-access 权限：{justification}"),
            "ja":format!("danger-full-access 権限でこの操作を許可します：{justification}"),
            "es":format!("Permitir esta operación con permisos danger-full-access: {justification}"),
            "fr":format!("Autoriser cette opération avec les permissions danger-full-access : {justification}"),
            "de":format!("Diesen Vorgang mit danger-full-access-Berechtigungen zulassen: {justification}"),
            "ru":format!("Разрешить эту операцию с правами danger-full-access: {justification}"),
            "pt":format!("Permitir esta operação com permissões danger-full-access: {justification}"),
        });
        assert_eq!(
            frame["request"],
            json!({
                "toolName":"bash",
                "callId":"remote-approved-call",
                "reason":expected_reason,
                "displayReason":expected_display,
            }),
            "approval request wire shape must exactly match the oracle projection"
        );
        assert!(
            !approved_target.exists(),
            "command executed before the owner decision"
        );
        broker
            .dispatch_event_result(
                &json!({"args":{
                    "clientId":client_id,
                    "eventId":event_id,
                    "outcome":{"kind":"result","value":"allowed-once"}
                }}),
                &peer,
            )
            .expect("dispatch owner approval");
        let result = tokio::time::timeout(std::time::Duration::from_secs(3), executing)
            .await
            .expect("approved tool execution did not settle")
            .expect("approved tool execution join");
        assert!(
            !result.is_error,
            "approved execution failed: {:?}",
            result.error
        );
        assert_eq!(
            std::fs::read_to_string(&approved_target).unwrap(),
            "remote-approved"
        );

        let rejected_target = outside.path().join("remote-rejected.txt");
        let mut rejected_input = dsh_core_tools::units::u022b::ToolExecutionInput::root(
            "remote-rejected-call",
            "bash",
            json!({
                "description":"Write outside workspace after owner rejection",
                "command":format!("printf remote-rejected > {}", shell_quote(&rejected_target)),
                "timeoutMs":5000,
                "sandbox_permissions":"danger-full-access",
                "justification":justification
            }),
            dsh_core_tools::units::u022b::ToolSignal::new(),
        );
        rejected_input.agent = Some(agent.clone());
        let rejected_execution = {
            let tools = tools.clone();
            tokio::spawn(async move { tools.execute_input(rejected_input).await })
        };
        let rejected_frame = next_remote_waterfall(&mut stream).await;
        assert_eq!(rejected_frame["event"], "approval/request");
        assert_eq!(rejected_frame["request"]["callId"], "remote-rejected-call");
        assert!(
            !rejected_target.exists(),
            "rejected command executed before decision"
        );
        broker
            .dispatch_event_result(
                &json!({"args":{
                    "clientId":client_id,
                    "eventId":rejected_frame["eventId"],
                    "outcome":{"kind":"result","value":"rejected"}
                }}),
                &peer,
            )
            .expect("dispatch owner rejection");
        let rejected = tokio::time::timeout(std::time::Duration::from_secs(3), rejected_execution)
            .await
            .expect("rejected tool execution did not settle")
            .expect("rejected tool execution join");
        assert!(
            rejected.is_error,
            "rejected escalation unexpectedly succeeded"
        );
        assert_eq!(
            rejected
                .error
                .as_ref()
                .and_then(|error| error.info.as_ref())
                .map(|info| info.code.as_str()),
            Some("SANDBOX_ESCALATION_REJECTED")
        );
        assert!(
            !rejected_target.exists(),
            "rejected command executed after denial"
        );

        let leak_target = outside.path().join("remote-one-shot-leak.txt");
        let mut leak_input = dsh_core_tools::units::u022b::ToolExecutionInput::root(
            "remote-one-shot-leak",
            "bash",
            json!({
                "description":"Verify the approved grant does not leak",
                "command":format!("printf leak > {}", shell_quote(&leak_target)),
                "timeoutMs":5000
            }),
            dsh_core_tools::units::u022b::ToolSignal::new(),
        );
        leak_input.agent = Some(agent.clone());
        let leak = tools.execute_input(leak_input).await;
        assert!(
            !leak.is_error,
            "ordinary sandbox denial became a tool failure"
        );
        assert_eq!(
            leak.value
                .as_ref()
                .and_then(|value| value.get("sandbox"))
                .and_then(|sandbox| sandbox.get("denied"))
                .and_then(Value::as_bool),
            Some(true)
        );
        assert!(
            !leak_target.exists(),
            "one-shot approval leaked into a later call"
        );

        let events = agent.session().events();
        let asked = events
            .iter()
            .filter(|event| event.kind == "approval/asked")
            .map(|event| event.data.clone())
            .collect::<Vec<_>>();
        let decided = events
            .iter()
            .filter(|event| event.kind == "approval/decided")
            .map(|event| event.data.clone())
            .collect::<Vec<_>>();
        assert_eq!(asked.len(), 2, "unexpected approval asks: {asked:?}");
        assert_eq!(
            decided.len(),
            2,
            "unexpected approval decisions: {decided:?}"
        );
        assert_eq!(asked[0]["toolName"], "bash");
        assert_eq!(asked[0]["callId"], "remote-approved-call");
        assert_eq!(asked[1]["callId"], "remote-rejected-call");
        assert_eq!(decided[0]["id"], asked[0]["id"]);
        assert_eq!(decided[0]["outcome"], "allowed-once");
        assert_eq!(decided[1]["id"], asked[1]["id"]);
        assert_eq!(decided[1]["outcome"], "rejected");
        booted.runtime.shutdown().await;
    }

    struct ProbeAdmission;
    impl Admission for ProbeAdmission {
        fn admit(&self, _: &HeaderMap, _: &Method, _: &Uri) -> Result<PeerId, Rejection> {
            Ok(PeerId::from("sandbox-probe-peer"))
        }
    }

    fn probe_event(kind: &str, data: Value) -> SessionEventInput {
        SessionEventInput {
            kind: kind.into(),
            data,
            surface_op: None,
            source_event_seqs: None,
            ignorable: None,
            time: None,
        }
    }

    struct BashProbeEndpoint {
        tools: Arc<ToolRegistry>,
        workspace: std::path::PathBuf,
    }

    #[dsh_prelude::async_trait]
    impl RemoteEndpoint for BashProbeEndpoint {
        async fn call(&self, _invocation: Invocation, payload: Option<Value>) -> RemoteResult {
            let payload = payload.unwrap_or_else(|| json!({}));
            let call_id = payload
                .get("callId")
                .and_then(Value::as_str)
                .unwrap_or("host-probe")
                .to_string();
            let arguments = payload
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let mut input = dsh_core_tools::units::u022b::ToolExecutionInput::root(
                call_id.clone(),
                "bash",
                arguments,
                dsh_core_tools::units::u022b::ToolSignal::new(),
            );
            if payload.get("agent").and_then(Value::as_bool) == Some(true)
                || payload.get("sessionMode").is_some()
            {
                let id = format!("host-probe-{call_id}");
                let agent = live_agent(&self.workspace, &id);
                agent
                    .session()
                    .append(probe_event("turn/start", json!({"turn":1})))
                    .map_err(|error| RemoteFailure {
                        code: "PROBE_SESSION".into(),
                        message: error.to_string(),
                        details: Default::default(),
                    })?;
                if let Some(mode) = payload.get("sessionMode").and_then(Value::as_str) {
                    agent
                        .session()
                        .append(probe_event("sandbox/mode", json!({"mode":mode})))
                        .map_err(|error| RemoteFailure {
                            code: "PROBE_SESSION".into(),
                            message: error.to_string(),
                            details: Default::default(),
                        })?;
                }
                input.agent = Some(agent);
            }
            let result = self.tools.execute_input(input).await;
            let value =
                dsh_prelude::serde_json::to_value(result).map_err(|error| RemoteFailure {
                    code: "PROBE_SERIALIZE".into(),
                    message: error.to_string(),
                    details: Default::default(),
                })?;
            Ok(Some(value))
        }
    }

    fn probe_state(
        endpoints: Vec<(&str, Arc<ToolRegistry>, std::path::PathBuf)>,
    ) -> Arc<HostState> {
        let mut router = RpcRouter::new(Arc::new(ProbeAdmission));
        for (endpoint, tools, workspace) in endpoints {
            router
                .register(endpoint, Arc::new(BashProbeEndpoint { tools, workspace }))
                .unwrap();
        }
        Arc::new(HostState::new(router))
    }

    async fn unary_probe(
        state: Arc<HostState>,
        endpoint: &str,
        rpc_id: &str,
        payload: Value,
    ) -> Value {
        let body =
            json!({"type":"client-request","rpcId":rpc_id,"method":endpoint,"payload":payload});
        let response = dsh_host::router(state)
            .call(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/{endpoint}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(dsh_prelude::serde_json::to_vec(&body).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        let wire: Value = dsh_prelude::serde_json::from_slice(&bytes).unwrap();
        assert_eq!(wire["type"], "server-response");
        assert_eq!(wire["result"]["ok"], true, "{wire}");
        wire["result"]["value"].clone()
    }

    fn result_text(result: &Value) -> String {
        result["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|block| block.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn host_unary_seatbelt_behavior_matrix_matches_oracle() {
        let workspace = tempfile::tempdir().unwrap();
        let approved = boot_shell_chain_inner(workspace.path(), "workspace-write", true).await;
        let approval = approved
            .runtime
            .get::<UserApprovalService>("approval")
            .expect("approval service");
        let _answerer = approval.answerers().register(
            None,
            false,
            immediate_answerer(ApprovalOutcome::AllowedOnce),
        );
        let no_approval = boot_shell_chain_inner(workspace.path(), "workspace-write", false).await;
        let broken = boot_shell_chain_sandbox_inner(
            workspace.path(), "workspace-write", false,
            json!({"runnerCommand":["/definitely/missing-sandbox-runner"],"runnerFailureSignatures":["missing-runner"]}),
        ).await;
        let tools = approved.runtime.get::<ToolRegistry>("tools").unwrap();
        let no_approval_tools = no_approval.runtime.get::<ToolRegistry>("tools").unwrap();
        let broken_tools = broken.runtime.get::<ToolRegistry>("tools").unwrap();
        let state = probe_state(vec![
            ("sandbox/probe", tools, workspace.path().to_path_buf()),
            (
                "sandbox/probe-no-approval",
                no_approval_tools,
                workspace.path().to_path_buf(),
            ),
            (
                "sandbox/probe-broken-runner",
                broken_tools,
                workspace.path().to_path_buf(),
            ),
        ]);

        let inside_path = workspace.path().join("host-inside.txt");
        let inside = unary_probe(state.clone(), "sandbox/probe", "matrix-inside", json!({
            "callId":"matrix-inside",
            "arguments":{"description":"write inside workspace","command":format!("printf oracle-ok > {}",shell_quote(&inside_path)),"timeoutMs":5000}
        })).await;
        assert_eq!(inside["isError"], false, "{inside}");
        assert_eq!(inside["value"]["exitCode"], 0);
        assert_eq!(inside["value"]["sandbox"]["mode"], "workspace-write");
        assert_eq!(inside["value"]["sandbox"]["denied"], false);
        assert_eq!(inside["value"]["sandbox"]["enforcement"], "full");
        assert_eq!(std::fs::read_to_string(&inside_path).unwrap(), "oracle-ok");

        let same_mode = unary_probe(state.clone(), "sandbox/probe", "matrix-same-mode", json!({
            "callId":"matrix-same-mode","agent":true,
            "arguments":{"description":"same mode is not escalation","command":"printf same-mode","timeoutMs":5000,"sandbox_permissions":"workspace-write"}
        })).await;
        assert_eq!(same_mode["isError"], false, "{same_mode}");
        assert_eq!(same_mode["value"]["exitCode"], 0, "{same_mode}");
        assert_eq!(same_mode["value"]["sandbox"]["mode"], "workspace-write");
        assert_eq!(same_mode["value"]["sandbox"]["denied"], false);

        // Oracle `validateBashArgs` normalization: a blank orphan justification
        // (no sandbox_permissions) is treated as absent, so the call validates.
        let blank_orphan = unary_probe(state.clone(), "sandbox/probe", "matrix-blank-orphan-justification", json!({
            "callId":"matrix-blank-orphan-justification","agent":true,
            "arguments":{"description":"blank orphan justification tolerated","command":"printf blank-orphan","timeoutMs":5000,"justification":"   "}
        })).await;
        assert_eq!(blank_orphan["isError"], false, "{blank_orphan}");
        assert_eq!(blank_orphan["value"]["exitCode"], 0, "{blank_orphan}");

        // Oracle pairing rule: a non-blank orphan justification is rejected
        // before anything executes, with the verbatim pairing message.
        let orphan = unary_probe(state.clone(), "sandbox/probe", "matrix-orphan-justification", json!({
            "callId":"matrix-orphan-justification","agent":true,
            "arguments":{"description":"orphan justification rejected","command":"printf orphan","timeoutMs":5000,"justification":"orphan reason"}
        })).await;
        assert_eq!(orphan["isError"], true, "{orphan}");
        assert!(
            orphan["error"]["message"].as_str().unwrap().contains(
                "invalid escalation: justification is only valid together with sandbox_permissions"
            ),
            "{orphan}"
        );

        let outside = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
        let outside_path = outside.path().join("host-denied.txt");
        let denied = unary_probe(state.clone(), "sandbox/probe", "matrix-workspace-denial", json!({
            "callId":"matrix-workspace-denial","agent":true,
            "arguments":{"description":"write outside workspace","command":format!("printf nope > {}",shell_quote(&outside_path)),"timeoutMs":5000}
        })).await;
        assert_eq!(denied["isError"], false, "{denied}");
        assert_ne!(denied["value"]["exitCode"], 0);
        assert_eq!(denied["value"]["sandbox"]["denied"], true);
        assert_eq!(denied["value"]["sandbox"]["enforcement"], "full");
        assert!(
            result_text(&denied).contains("file access denied under"),
            "{denied}"
        );
        assert!(!outside_path.exists());

        let readonly_path = workspace.path().join("readonly-denied.txt");
        let readonly = unary_probe(state.clone(), "sandbox/probe", "matrix-readonly-denial", json!({
            "callId":"matrix-readonly-denial","agent":true,"sessionMode":"read-only",
            "arguments":{"description":"write while read only","command":format!("printf nope > {}",shell_quote(&readonly_path)),"timeoutMs":5000}
        })).await;
        assert_eq!(readonly["isError"], false, "{readonly}");
        assert_ne!(readonly["value"]["exitCode"], 0);
        assert_eq!(readonly["value"]["sandbox"]["mode"], "read-only");
        assert_eq!(readonly["value"]["sandbox"]["denied"], true);
        assert!(
            result_text(&readonly).contains("file access denied under"),
            "{readonly}"
        );
        assert!(!readonly_path.exists());

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let _ = listener.accept();
        });
        let network = unary_probe(state.clone(), "sandbox/probe", "matrix-network", json!({
            "callId":"matrix-network",
            "arguments":{"description":"connect to loopback service","command":format!("nc -z 127.0.0.1 {port}"),"timeoutMs":5000}
        })).await;
        assert_eq!(network["isError"], false, "{network}");
        assert_eq!(network["value"]["exitCode"], 0, "{network}");
        assert_eq!(network["value"]["sandbox"]["denied"], false);

        let approved_path = outside.path().join("host-approved.txt");
        let approved_result = unary_probe(state.clone(), "sandbox/probe", "matrix-approved-escalation", json!({
            "callId":"matrix-approved-escalation","agent":true,
            "arguments":{"description":"write outside with approval","command":format!("printf approved > {}",shell_quote(&approved_path)),"timeoutMs":5000,"sandbox_permissions":"danger-full-access","justification":"matrix proof"}
        })).await;
        assert_eq!(approved_result["isError"], false, "{approved_result}");
        assert_eq!(approved_result["value"]["exitCode"], 0, "{approved_result}");
        assert_eq!(
            approved_result["value"]["sandbox"]["mode"],
            "danger-full-access"
        );
        assert_eq!(approved_result["value"]["sandbox"]["denied"], false);
        assert_eq!(std::fs::read_to_string(&approved_path).unwrap(), "approved");

        let leak_path = outside.path().join("host-escalation-leak.txt");
        let leak = unary_probe(state.clone(), "sandbox/probe", "matrix-one-shot", json!({
            "callId":"matrix-one-shot","agent":true,
            "arguments":{"description":"write outside without approval","command":format!("printf leak > {}",shell_quote(&leak_path)),"timeoutMs":5000}
        })).await;
        assert_eq!(leak["isError"], false, "{leak}");
        assert_ne!(leak["value"]["exitCode"], 0);
        assert_eq!(leak["value"]["sandbox"]["mode"], "workspace-write");
        assert_eq!(leak["value"]["sandbox"]["denied"], true);
        assert!(!leak_path.exists());

        let no_approval_path = outside.path().join("host-no-approval.txt");
        let no_approval_result = unary_probe(state.clone(), "sandbox/probe-no-approval", "matrix-no-approval", json!({
            "callId":"matrix-no-approval","agent":true,
            "arguments":{"description":"write outside with approval","command":format!("printf nope > {}",shell_quote(&no_approval_path)),"timeoutMs":5000,"sandbox_permissions":"danger-full-access","justification":"matrix proof"}
        })).await;
        assert_eq!(no_approval_result["isError"], true, "{no_approval_result}");
        assert_eq!(
            no_approval_result["error"]["info"]["code"],
            "SANDBOX_ESCALATION_UNAVAILABLE"
        );
        assert!(
            no_approval_result["error"]["message"]
                .as_str()
                .unwrap()
                .contains("no approval service is composed")
        );
        assert!(!no_approval_path.exists());

        let broken_result = unary_probe(state, "sandbox/probe-broken-runner", "matrix-broken-runner", json!({
            "callId":"matrix-broken-runner",
            "arguments":{"description":"run through missing runner","command":"printf unreachable > /tmp/host-broken-runner.txt","timeoutMs":5000}
        })).await;
        assert_eq!(broken_result["isError"], true, "{broken_result}");
        assert_eq!(
            broken_result["error"]["info"]["code"],
            "SANDBOX_UNAVAILABLE"
        );
        let broken_message = broken_result["error"]["message"].as_str().unwrap();
        assert_eq!(
            broken_result["error"]["info"]["name"],
            "SandboxUnavailableError"
        );
        assert!(
            broken_message
                .contains("Runner failure: spawn /definitely/missing-sandbox-runner ENOENT"),
            "{broken_result}"
        );
        assert!(!std::path::Path::new("/tmp/host-broken-runner.txt").exists());

        approved.runtime.shutdown().await;
        no_approval.runtime.shutdown().await;
        broken.runtime.shutdown().await;
    }

    #[tokio::test]
    #[ignore = "live NVIDIA NIM validation; requires NVIDIA_NIM_API_KEY and network access"]
    async fn live_nvidia_shell_chain_smoke() {
        assert!(
            std::env::var("NVIDIA_NIM_API_KEY").is_ok(),
            "NVIDIA_NIM_API_KEY is required for this live smoke"
        );
        let workspace = tempfile::tempdir().unwrap();
        let booted = boot_shell_chain(workspace.path(), "workspace-write").await;
        let tools = booted
            .runtime
            .get::<ToolRegistry>("tools")
            .expect("tools service");
        let result = execute_bash(
            &tools,
            "printf live > live.txt && test -f live.txt".into(),
            "live-nvidia-shell-chain",
        )
        .await;
        assert!(
            !result.is_error,
            "tool execution failed: {:?}",
            result.error
        );
        assert_eq!(
            result
                .value
                .as_ref()
                .and_then(|value| value.get("exitCode"))
                .and_then(Value::as_i64),
            Some(0)
        );
        booted.runtime.shutdown().await;
    }
}
