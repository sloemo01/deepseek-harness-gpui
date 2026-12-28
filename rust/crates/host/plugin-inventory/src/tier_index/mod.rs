//! Install-time plugin tier index (`plugin-tier-index.rkyv` plus a JSON projection).
//!
//! Each third-party package of a profile is classified once, when it is
//! installed, enabled or disabled, or first seen at Host boot. The zero-copy
//! [`BINARY_FILE`] is what the native shell reads before its first frame; the
//! human-readable [`INDEX_FILE`] carries the same content for inspection.
//! Routing is per slot: a slot whose entry code stays within
//! standard components and the composer anchors the native seats provide
//! routes to the native seat (`native-jsc`); a slot whose code reaches raw
//! page DOM, canvas, WebGL, frames or media routes to the shared Web client
//! surface (`webview`). Client code outside any slot that patches the page
//! routes the page to the shared surface as well, and `webserver/index-inject`
//! rows render there through the index overlay.

pub mod level;
mod page_use;
mod scan;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub use page_use::{PageNeed, PageUse};

/// Profile-relative human-readable index file.
pub const INDEX_FILE: &str = "plugin-tier-index.json";
/// Profile-relative zero-copy launch index. This is the format the native
/// shell reads; the JSON file is the inspectable debugging projection.
pub const BINARY_FILE: &str = "plugin-tier-index.rkyv";

pub const SCHEMA_VERSION: u32 = 10;
/// Revision of the classification rules; a change reclassifies every package.
const CLASSIFIER_REVISION: &[u8] = b"12";
/// Entry of [`PluginTier::dom_anchors`] for a client that looks for the code
/// blocks of replies, which the native shell gives it.
pub const CODE_BLOCK_ANCHOR: &str = ".md-code-block";
const MAX_SOURCE_BYTES: u64 = 8 << 20;
const MAX_HOST_DEPTH: usize = 4;
/// Past this many reachable Host files the scan falls back to every file.
const MAX_REACHABLE_FILES: usize = 2000;
const TOKEN_PREFIXES: [&str; 6] = [
    "--dsh-",
    "--bg-",
    "--fg-",
    "--accent-",
    "--font-",
    "--radius-",
];

static ROUTE_PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"\.(?:get|post|put|patch|delete|all|use|route|register)\s*\(\s*['"`](/[A-Za-z0-9_\-]+)"#,
    )
    .expect("valid pattern")
});
static ROOT_BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r":root\s*\{([^}]*)\}").expect("valid pattern"));
static CSS_VAR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(--[A-Za-z0-9_\-]+)\s*:\s*([^;}]+)").expect("valid pattern"));
static FONT_FACE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"@font-face\s*\{[^}]*font-family\s*:\s*['"]?([^;'"}]+)"#).expect("valid pattern")
});
static NEGATIVE_Z: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"z-?[iI]ndex['\x22]?\s*[:=]\s*['\x22]?-\d").expect("valid pattern")
});
static COMMAND_REGISTER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)(?:ctx\s*\.\s*)?commands\s*\.\s*register\s*\(.{0,700}?\bname\s*:\s*['"`]([A-Za-z0-9_.\-/]+)"#).expect("valid pattern")
});
static TOOL_REGISTER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)(?:ctx\s*\.\s*)?tools\s*\.\s*register\s*\(.{0,800}?\bname\s*:\s*['"`]([A-Za-z0-9_\-/]+)"#).expect("valid pattern")
});
static PROVIDER_ARRAY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"registerAdapter\s*\(\s*\[([^\]]{0,400})\]"#).expect("valid pattern")
});
static PROVIDER_DIRECT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"registerAdapter\s*\(\s*['"`]([A-Za-z0-9_.:/-]+)"#).expect("valid pattern")
});
/// Boot-time evidence in Host code. Literals, not `ctx.`, because bundlers
/// rename the context parameter. These patterns can only veto laziness: a
/// match keeps the package eager, the absence of one proves nothing.
static EVENT_HOOK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\.(?:on|once)\s*\(\s*['"`][a-z][a-z0-9-]*/[A-Za-z0-9/_.:-]+['"`]"#)
        .expect("valid pattern")
});
static INTERCEPTOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\.(?:intercept|registerInterceptor|registerMessageProjection)\s*\(")
        .expect("valid pattern")
});
static TIMER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bsetInterval\s*\(|\bnode-cron\b|\bcron\s*\.\s*schedule\s*\(|\bCronJob\b")
        .expect("valid pattern")
});
static WATCHER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bfs\s*\.\s*watch(?:File)?\s*\(|\bwatchFile\s*\(|\bchokidar\b")
        .expect("valid pattern")
});
static LISTENER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bcreateServer\s*\(|\bWebSocketServer\b|\bprocess\s*\.\s*on\s*\(|\.listen\s*\(\s*\d")
        .expect("valid pattern")
});
static SERVICE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\.provide\s*\(\s*['"`]|\.plugin\s*\(|\.effect\s*\("#).expect("valid pattern")
});
/// Contributions the lazy loader's snapshots do not cover (goal 8 audit:
/// 19 of 70 sampled lazy candidates made one at apply).
static UNCOVERED_SURFACE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"\bsystemPrompt\s*\??\.\s*(?:section|context|append|add|register)\s*\(",
        r"|\bwebServer\b|\bregisterRoute\s*\(|\bfetch\s*\??\.\s*register\s*\(|\broutes?\s*\??\.\s*(?:register|add)\s*\(",
        r"|\bagentPresets\s*\??\.\s*(?:add|register|define|install|provide)\s*\(|\.agent-presets\b",
        r"|\bskills\s*\??\.\s*(?:register|registerProvider)\s*\(",
        r"|\btools\s*\??\.\s*restrict\s*\(",
        r"|\bregisterAdapter\s*\(",
    ))
    .expect("valid pattern")
});
static GLOBAL_PATCH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\.prototype\s*\.\s*[A-Za-z_$][\w$]*\s*=[^=]|\bglobalThis\s*\.\s*[A-Za-z_$][\w$]*\s*=[^=]|\brequire\s*\.\s*cache\b|\bModule\s*\.\s*_load\b")
        .expect("valid pattern")
});
static OPAQUE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\beval\s*\(|\bnew\s+Function\s*\(|\bimport\s*\(\s*[^'"`\s)]"#)
        .expect("valid pattern")
});
/// Module specifiers of static, dynamic and CommonJS imports and re-exports.
static IMPORT_SPECIFIER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:\bfrom\s*|\bimport\s*\(?\s*|\brequire\s*\(\s*)['"]([^'"\n]+)['"]"#)
        .expect("valid pattern")
});
/// Relative script paths in any string, such as a worker or child script.
static RELATIVE_SCRIPT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"['"](\.{1,2}/[^'"\n]+\.[cm]?js)['"]"#).expect("valid pattern")
});
/// Code that starts other scripts; their files may be reached only by path.
static SPAWNS_SCRIPTS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bworker_threads\b|\bchild_process\b|\bnew\s+Worker\s*\(|\bfork\s*\(")
        .expect("valid pattern")
});
/// `import 'pkg'`: a dependency imported only for what it does on load.
static SIDE_EFFECT_IMPORT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:^|[;}\s])import\s*['"]([^'"\n.][^'"\n]*)['"]"#).expect("valid pattern")
});
/// Client services and sub-plugins. `.effect(` is left out: in client code it
/// wraps register-and-dispose work, and what it starts is matched on its own.
static CLIENT_SERVICE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\.provide\s*\(\s*['"`]|\.plugin\s*\("#).expect("valid pattern")
});
/// Theme token overrides a client half applies when it loads.
static THEME_OVERRIDE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\.overrideTokens\s*\(").expect("valid pattern")
});
/// Browser-side work that starts when the client module loads.
static CLIENT_BOOT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\.addEventListener\s*\(|\bMutationObserver\b|\brequestAnimationFrame\s*\(|\bsetTimeout\s*\(|\bnew\s+(?:WebSocket|EventSource|BroadcastChannel)\s*\(|\bnavigator\s*\.\s*serviceWorker\b")
        .expect("valid pattern")
});
static STRING_ITEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"['"`]([A-Za-z0-9_.:/-]+)['"`]"#).expect("valid pattern"));

/// How the Node worker activates a package's Host half.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum LoadMode {
    /// Imported and applied at startup, as the oracle does.
    #[default]
    Eager,
    /// The static scan found no boot-time evidence and the package has entry
    /// points of its own. Still loaded eagerly: only a recorded activation
    /// trace may turn a candidate lazy.
    LazyCandidate,
    /// Confirmed lazy by a recorded activation trace; never set by the scan.
    Lazy,
    /// No Host half: neither a declared nor a default Host entry exists, and
    /// the package ships a Web client entry. The Node worker has nothing to
    /// import.
    ClientOnly,
    /// The Host entry provably does nothing when imported and applied: its
    /// only statements are an empty `apply`, a string `name` and module
    /// boilerplate, and it imports nothing. Any other statement, import,
    /// `inject`, `Config` schema, class or default-object form disqualifies it.
    HostInert,
}

/// Why the static scan keeps a package eager.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum BootEvidence {
    /// Subscribes to a namespaced event (`session/event`, `agent/pre-step`, ...).
    EventHook,
    /// Intercepts or projects messages, turns, tools or compaction.
    Interceptor,
    /// Recurring timers or cron schedules.
    Timer,
    /// File-system watchers.
    Watcher,
    /// Servers, sockets or process listeners.
    Listener,
    /// Provides services, mounts sub-plugins or runs lifecycle effects.
    ServiceProvider,
    /// Patches prototypes, globals or the module loader.
    GlobalPatch,
    /// Pushes Web client index rows at boot.
    IndexInject,
    /// Dynamic code or Host source the scan could not read.
    Opaque,
    /// No command, tool, provider or route that could wake it.
    NoEntryPoint,
    /// `main` or `exports` names a Host file that is not in the package,
    /// typically an uncommitted build output. Eager until it is built.
    MissingHostEntry,
    /// Imports a dependency only for its load-time side effects.
    SideEffectImport,
    /// Contributes to a surface the lazy loader does not stand in for: prompt
    /// sections, web routes, agent presets, skills, tool restrictions, LLM
    /// adapters. Deferring the row would drop the contribution until first use.
    UncoveredSurface,
}

/// How the Web client half loads.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum ClientLoadMode {
    /// Imported at boot, as the oracle imports every client half.
    #[default]
    Eager,
    /// The package has no client half.
    None,
    /// The client entry provably does nothing when imported and applied.
    Inert,
    /// Only contributes to surfaces the user must open (settings pages,
    /// on-demand panels) and starts no work on load. The GPUI slim plugin
    /// runtime holds it back on this static verdict alone (no recorded
    /// trace): settings-only halves until plugin settings open, the rest until
    /// the runtime has painted. `DSH_CLIENT_DEFER=off` keeps it eager.
    DeferredCandidate,
}

/// Why the static scan keeps a client half eager.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum ClientEvidence {
    /// Renders into a slot that is visible without the user opening anything.
    VisibleSlot,
    /// Declares a slot other plugins render into.
    DeclaresSlot,
    /// Restyles or rewrites shell regions.
    ShellMutation,
    /// Effects outside any slot on the page itself.
    PageEffect,
    /// Pushes Web client index rows.
    IndexInject,
    /// The author marked it `dsh.client.immediately`.
    Immediately,
    /// Starts listeners, timers, observers, sockets or event hooks on load.
    BootHook,
    /// Provides services or sub-plugins other plugins may depend on.
    ServiceProvider,
    /// Patches prototypes or globals.
    GlobalPatch,
    /// Dynamic code the scan cannot follow.
    Opaque,
    /// Registers something the scan cannot place, such as commands.
    UnplacedContribution,
    /// Overrides theme tokens (presets, fonts): deferring it would paint the
    /// default theme until the half wakes.
    ThemeOverride,
}

/// The surface a slot entry or page effect renders on.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum Route {
    /// A native seat.
    NativeJsc,
    /// The shared Web client surface.
    Webview,
}

/// A browser mechanism that needs the Web client page.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum Signal {
    /// Queries Web client elements other than the provided composer anchors.
    HostDom,
    /// Mounts elements into the page body.
    BodyMount,
    Canvas,
    /// WebGL or WebGPU.
    Webgl,
    Iframe,
    /// Video or audio elements.
    Media,
}

/// The launch tier of one slot.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum SlotTier {
    /// Static tokens, fonts or assets GPUI can paint without JavaScript.
    Tier0,
    /// Clean JavaScript the JSC-to-GPUI lane can host natively.
    #[default]
    Tier1Jsc,
    /// Browser behavior the shared Web client surface owns.
    Tier2Web,
}

/// A shell region that can independently stay native or hand over to its DOM twin.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum ShellRegion {
    Sidebar,
    Rightbar,
    Header,
    Conversation,
    Composer,
}

/// The surface containing a slot, used by visibility-gated mounting.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Containment {
    Sidebar,
    Rightbar,
    Header,
    Conversation,
    Composer,
    Overlay,
    Settings,
    Plugins,
    Main,
    #[default]
    Unknown,
}

/// When a slot can first own visible pixels.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum MountVisibility {
    /// Potentially visible in the opening window layout.
    OpeningScreen,
    /// Visible whenever its containing shell region is visible.
    RegionVisible,
    /// Hidden until the user opens its containing surface, drawer or tab.
    SurfaceOpen,
    /// Mounted only when its row or message enters the viewport.
    ViewportVisible,
    /// Invoked by a command, tool, route or other explicit demand.
    #[default]
    OnDemand,
}

/// A browser-pattern shim that can make a Bucket-D-looking slot JSC-native.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum JscShim {
    SelfScopedStyle,
    WebStorage,
    SimpleBodyAppend,
    SlotAnchorInjection,
}

/// The package's overall tier, the most demanding of its parts.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    /// No client contribution.
    Backend,
    Tier1Jsc,
    Tier2Web,
}

/// Where a Tier 2 package's surface sits relative to the native shell.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub enum Layer {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "overlay")]
    Overlay,
    #[serde(rename = "underlay")]
    Underlay,
    #[serde(rename = "underlay+overlay")]
    UnderlayOverlay,
}

/// Routing of one slot the package injects into or declares.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub struct SlotRoute {
    pub slot: String,
    /// Whether the package declares this slot rather than injecting into it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub declared: bool,
    pub route: Route,
    /// Launch tier derived from `route`, mirrored into the plugin's `slot_tiers` map.
    #[serde(default)]
    pub tier: SlotTier,
    /// Where this slot is contained, for visibility-gated lazy mounting.
    #[serde(default)]
    pub containment: Containment,
    /// When this slot can first own visible pixels.
    #[serde(default)]
    pub visibility: MountVisibility,
    /// Regions this slot's code evidence destructively mutates.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mutated_regions: Vec<ShellRegion>,
    /// JSC shims this slot needs before it can be promoted out of WebKit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub jsc_shims: Vec<JscShim>,
    /// Whether this slot is a "Fake D" JSC-native candidate once its shims exist.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fake_d_candidate: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub signals: Vec<Signal>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub selectors: Vec<String>,
}

#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub struct Tier0Tokens {
    pub css_vars: BTreeMap<String, String>,
    pub fonts: Vec<String>,
}

/// One package's entry.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub struct PluginTier {
    pub enabled: bool,
    pub tier: Tier,
    /// Compatibility bucket of the market scan: `A`, `C` or `D`.
    pub bucket: String,
    pub layer: Layer,
    pub client_immediately: bool,
    pub needs_node_at_boot: bool,
    pub slots: Vec<String>,
    /// The exact per-slot launch tiers consumed before Frame 1.
    #[serde(default)]
    pub slot_tiers: BTreeMap<String, SlotTier>,
    /// Shell regions with destructive host-chrome mutation evidence.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mutated_regions: Vec<ShellRegion>,
    pub route_prefixes: Vec<String>,
    pub dom_anchors: Vec<String>,
    pub tier0_tokens: Tier0Tokens,
    /// Seat sizes the native shell last measured, kept across refreshes.
    #[serde(default)]
    pub last_measured_rects: BTreeMap<String, [u32; 2]>,
    /// Per-slot routing behind `tier`.
    #[serde(default)]
    pub slot_routes: Vec<SlotRoute>,
    /// Where client effects outside any slot land; absent when there are none
    /// that need the Web client page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_route: Option<Route>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub page_signals: Vec<Signal>,
    /// Whether the host half pushes `webserver/index-inject` rows.
    #[serde(
        rename = "has_index_inject",
        alias = "index_inject",
        default,
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub has_index_inject: bool,
    /// Whether the host half names the event that asks for approvals. It is
    /// asked only once the person allows it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub answers_approvals: bool,
    /// JSC shims the package needs before a "Fake D" promotion.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub jsc_shims: Vec<JscShim>,
    /// Whether this package only looks DOM-heavy because of shim-able patterns.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fake_d_candidate: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default)]
    pub digest: String,
    /// Command ids this package can register, indexed for on-demand activation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<String>,
    /// Tool names this package can register, indexed for on-demand activation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
    /// Model provider ids this package can register, indexed for on-demand activation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub model_providers: Vec<String>,
    /// Why the package could not be classified: the last-resort diagnostic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<String>,
    /// How the Host half loads; meaningful only with `needs_node_at_boot`.
    #[serde(default)]
    pub load_mode: LoadMode,
    /// The static evidence that keeps the package eager.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boot_evidence: Vec<BootEvidence>,
    /// The user asked to always load this package at startup; kept across refreshes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub always_load: bool,
    /// Promoted to eager after boot-dependent behaviour at runtime; kept across refreshes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub promoted_eager: bool,
    /// How the Web client half loads.
    #[serde(default)]
    pub client_load_mode: ClientLoadMode,
    /// The static evidence that keeps the client half eager.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub client_evidence: Vec<ClientEvidence>,
    /// What the client half does to the page beyond its slots; see [`level`].
    #[serde(default)]
    pub page_use: PageUse,
    /// The plugins whose rows name this package, for one the profile itself
    /// does not depend on. What the person decides is decided for those.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub part_of: Vec<String>,
}

/// A package that a plugin of the profile brings and names in a row of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub name: String,
    pub dir: PathBuf,
    /// The plugin that brings it.
    pub of: String,
}

impl PluginTier {
    fn unclassified(enabled: bool, version: Option<String>, failure: String) -> Self {
        Self {
            enabled,
            tier: Tier::Backend,
            bucket: "A".into(),
            layer: Layer::None,
            client_immediately: false,
            needs_node_at_boot: false,
            slots: Vec::new(),
            slot_tiers: BTreeMap::new(),
            mutated_regions: Vec::new(),
            route_prefixes: Vec::new(),
            dom_anchors: Vec::new(),
            tier0_tokens: Tier0Tokens::default(),
            last_measured_rects: BTreeMap::new(),
            slot_routes: Vec::new(),
            page_route: None,
            page_signals: Vec::new(),
            has_index_inject: false,
            answers_approvals: false,
            jsc_shims: Vec::new(),
            fake_d_candidate: false,
            commands: Vec::new(),
            tools: Vec::new(),
            model_providers: Vec::new(),
            version,
            digest: String::new(),
            failure: Some(failure),
            load_mode: LoadMode::Eager,
            boot_evidence: vec![BootEvidence::Opaque],
            client_load_mode: ClientLoadMode::Eager,
            client_evidence: vec![ClientEvidence::Opaque],
            page_use: PageUse::default(),
            part_of: Vec::new(),
            always_load: false,
            promoted_eager: false,
        }
    }

    /// The load mode the worker should honour once overrides apply.
    pub fn effective_load_mode(&self) -> LoadMode {
        if self.always_load || self.promoted_eager {
            LoadMode::Eager
        } else {
            self.load_mode
        }
    }
}

#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub struct Summary {
    pub has_any_tier2_overlay: bool,
    pub has_any_tier2_underlay: bool,
    pub boot_node_eagerly: bool,
    pub eager_route_prefixes: Vec<String>,
}

impl Summary {
    fn of(plugins: &BTreeMap<String, PluginTier>) -> Self {
        let enabled = || plugins.values().filter(|plugin| plugin.enabled);
        let mut prefixes: Vec<String> = enabled()
            .flat_map(|plugin| plugin.route_prefixes.iter().cloned())
            .collect();
        prefixes.sort_unstable();
        prefixes.dedup();
        Self {
            has_any_tier2_overlay: enabled().any(|plugin| plugin.layer != Layer::None),
            has_any_tier2_underlay: enabled()
                .any(|plugin| matches!(plugin.layer, Layer::Underlay | Layer::UnderlayOverlay)),
            boot_node_eagerly: enabled().any(|plugin| plugin.needs_node_at_boot),
            eager_route_prefixes: prefixes,
        }
    }
}

/// Lookup tables built at install time so launch never scans every package.
/// Each map's value is the enabled package names owning that key.
#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub struct TierIndexes {
    /// `opening_screen`, `region_visible`, `surface_open`, `viewport_visible` and `on_demand`.
    pub surface_visibility: BTreeMap<String, Vec<String>>,
    pub slot_id: BTreeMap<String, Vec<String>>,
    pub route_prefix: BTreeMap<String, Vec<String>>,
    pub command_id: BTreeMap<String, Vec<String>>,
    pub tool_name: BTreeMap<String, Vec<String>>,
    pub model_provider: BTreeMap<String, Vec<String>>,
}

impl TierIndexes {
    fn of(plugins: &BTreeMap<String, PluginTier>) -> Self {
        fn insert(index: &mut BTreeMap<String, Vec<String>>, key: &str, package: &str) {
            let owners = index.entry(key.to_owned()).or_default();
            if !owners.iter().any(|owner| owner == package) {
                owners.push(package.to_owned());
            }
        }

        let mut indexes = Self::default();
        for (name, plugin) in plugins.iter().filter(|(_, plugin)| plugin.enabled) {
            for slot in &plugin.slot_routes {
                insert(
                    &mut indexes.surface_visibility,
                    visibility_key(slot.visibility),
                    name,
                );
                insert(&mut indexes.slot_id, &slot.slot, name);
            }
            // One that does not say where it draws may draw there. The bundled
            // ones are the native window's own business.
            let unplaced = !name.starts_with("@deepseek-ai/")
                && plugin.client_evidence.contains(&ClientEvidence::UnplacedContribution);
            if plugin.page_route.is_some() || plugin.client_immediately || plugin.has_index_inject || unplaced {
                insert(
                    &mut indexes.surface_visibility,
                    visibility_key(MountVisibility::OpeningScreen),
                    name,
                );
            }
            for prefix in &plugin.route_prefixes {
                insert(&mut indexes.route_prefix, prefix, name);
            }
            for command in &plugin.commands {
                insert(&mut indexes.command_id, command, name);
            }
            for tool in &plugin.tools {
                insert(&mut indexes.tool_name, tool, name);
            }
            for provider in &plugin.model_providers {
                insert(&mut indexes.model_provider, provider, name);
            }
        }
        indexes
    }
}

fn visibility_key(visibility: MountVisibility) -> &'static str {
    match visibility {
        MountVisibility::OpeningScreen => "opening_screen",
        MountVisibility::RegionVisible => "region_visible",
        MountVisibility::SurfaceOpen => "surface_open",
        MountVisibility::ViewportVisible => "viewport_visible",
        MountVisibility::OnDemand => "on_demand",
    }
}

/// The whole index file.
#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
pub struct TierIndex {
    pub schema_version: u32,
    pub generated_at: String,
    pub cordis_lock_hash: String,
    pub plugins: BTreeMap<String, PluginTier>,
    #[serde(default)]
    pub indexes: TierIndexes,
    pub summary: Summary,
}

impl TierIndex {
    fn same_content(&self, other: &Self) -> bool {
        self.schema_version == other.schema_version
            && self.cordis_lock_hash == other.cordis_lock_hash
            && self.plugins == other.plugins
            && self.indexes == other.indexes
            && self.summary == other.summary
    }
}

#[derive(Debug, thiserror::Error)]
pub enum TierIndexError {
    #[error("cannot read {path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("cannot parse {path}: {source}")]
    Parse {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("cannot write {path}: {source}")]
    Write { path: PathBuf, source: io::Error },
}

/// The profile's stored index, if one of this schema exists.
pub fn read(profile_dir: &Path) -> Result<Option<TierIndex>, TierIndexError> {
    let path = profile_dir.join(INDEX_FILE);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(TierIndexError::Read { path, source }),
    };
    let index: TierIndex =
        serde_json::from_str(&text).map_err(|source| TierIndexError::Parse { path, source })?;
    Ok((index.schema_version == SCHEMA_VERSION).then_some(index))
}

/// Reclassify every third-party dependency of the profile, and every one of
/// `parts`, whose version or client code changed since the stored index, apply
/// `enabled`, drop removed packages, and store the result when it changed. A
/// part is enabled with a plugin that brings it.
pub fn refresh(
    profile_dir: &Path,
    enabled: &dyn Fn(&str) -> bool,
    parts: &[Part],
) -> Result<TierIndex, TierIndexError> {
    let manifest_path = profile_dir.join("package.json");
    let manifest_bytes = fs::read(&manifest_path).map_err(|source| TierIndexError::Read {
        path: manifest_path.clone(),
        source,
    })?;
    let manifest: Value =
        serde_json::from_slice(&manifest_bytes).map_err(|source| TierIndexError::Parse {
            path: manifest_path,
            source,
        })?;
    let mut lock = Sha256::new();
    lock.update(&manifest_bytes);
    for name in [
        "pnpm-lock.yaml",
        "package-lock.json",
        "cordis.yml",
        "cordis.patch.yml",
    ] {
        if let Ok(bytes) = fs::read(profile_dir.join(name)) {
            lock.update(&bytes);
        }
    }
    let mut names: Vec<&str> = ["dependencies", "optionalDependencies"]
        .iter()
        .filter_map(|field| manifest.get(field).and_then(Value::as_object))
        .flat_map(|deps| deps.keys().map(String::as_str))
        .filter(|name| !name.starts_with("@deepseek-ai/"))
        .collect();
    names.sort_unstable();
    names.dedup();
    let modules = profile_dir.join("node_modules");
    let mut found: BTreeMap<&str, (PathBuf, Vec<String>)> =
        names.into_iter().map(|name| (name, (modules.join(name), Vec::new()))).collect();
    for part in parts.iter().filter(|part| !part.name.starts_with("@deepseek-ai/")) {
        let (_, of) = found.entry(&part.name).or_insert_with(|| (part.dir.clone(), Vec::new()));
        // One the profile depends on itself is a plugin of its own.
        if !manifest_names(&manifest, &part.name) && !of.contains(&part.of) {
            of.push(part.of.clone());
        }
    }
    let stored = read(profile_dir).ok().flatten().unwrap_or_default();
    let mut plugins = BTreeMap::new();
    for (name, (dir, part_of)) in found {
        if !dir.join("package.json").is_file() {
            continue;
        }
        let on = if part_of.is_empty() { enabled(name) } else { part_of.iter().any(|plugin| enabled(plugin)) };
        let mut plugin = match fingerprint(&dir) {
            Ok((version, digest)) => match stored.plugins.get(name) {
                Some(known)
                    if known.digest == digest
                        && known.version == version
                        && known.failure.is_none() =>
                {
                    known.clone()
                }
                _ => classify(&dir, version, digest),
            },
            Err(error) => PluginTier::unclassified(on, None, error.to_string()),
        };
        plugin.enabled = on;
        plugin.part_of = part_of;
        if let Some(known) = stored.plugins.get(name) {
            plugin.last_measured_rects = known.last_measured_rects.clone();
            plugin.always_load = known.always_load;
            plugin.promoted_eager = known.promoted_eager;
        }
        plugins.insert(name.to_owned(), plugin);
    }
    let summary = Summary::of(&plugins);
    let indexes = TierIndexes::of(&plugins);
    let index = TierIndex {
        schema_version: SCHEMA_VERSION,
        generated_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        cordis_lock_hash: format!("sha256:{}", hex(&lock.finalize())),
        plugins,
        indexes,
        summary,
    };
    if index.same_content(&stored) && profile_dir.join(BINARY_FILE).is_file() {
        return Ok(stored);
    }
    let binary_path = profile_dir.join(BINARY_FILE);
    let binary =
        rkyv::to_bytes::<rkyv::rancor::Error>(&index).map_err(|error| TierIndexError::Write {
            path: binary_path,
            source: io::Error::other(format!("cannot serialize zero-copy index: {error}")),
        })?;
    write_atomic(profile_dir, BINARY_FILE, binary.as_slice())?;
    let text = serde_json::to_string_pretty(&index).expect("serializable index");
    write_atomic(profile_dir, INDEX_FILE, text.as_bytes())?;
    Ok(index)
}

/// Whether the profile's `manifest` depends on `name`.
fn manifest_names(manifest: &Value, name: &str) -> bool {
    ["dependencies", "optionalDependencies"]
        .iter()
        .any(|field| manifest.get(field).and_then(|deps| deps.get(name)).is_some())
}

fn write_atomic(profile_dir: &Path, name: &str, bytes: &[u8]) -> Result<(), TierIndexError> {
    let path = profile_dir.join(name);
    let staged = profile_dir.join(format!(".{name}.tmp"));
    fs::write(&staged, bytes)
        .and_then(|()| fs::rename(&staged, &path))
        .map_err(|source| TierIndexError::Write { path, source })
}

/// Read the zero-copy launch index into aligned memory.
pub fn read_binary(profile_dir: &Path) -> Result<Option<rkyv::util::AlignedVec>, TierIndexError> {
    let path = profile_dir.join(BINARY_FILE);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(TierIndexError::Read { path, source }),
    };
    let mut aligned = rkyv::util::AlignedVec::with_capacity(bytes.len());
    aligned.extend_from_slice(&bytes);
    Ok(Some(aligned))
}

/// Validate and borrow the archived index without copying or deserializing it.
pub fn access_archived(bytes: &[u8]) -> Result<&ArchivedTierIndex, rkyv::rancor::Error> {
    rkyv::access::<ArchivedTierIndex, rkyv::rancor::Error>(bytes)
}

fn slot_tier(route: Route) -> SlotTier {
    match route {
        Route::NativeJsc => SlotTier::Tier1Jsc,
        Route::Webview => SlotTier::Tier2Web,
    }
}

/// The containing surface and first-paint visibility of a client slot. These
/// are install-time facts about the slot contract, not evidence of a plugin's
/// runtime state, and let the launcher mount only opening-screen contributions.
fn containment_of(slot: &str) -> Containment {
    if slot == "shell.overlay" || slot == "shell.bottom" || slot == "conversation.input.overlay" {
        Containment::Overlay
    } else if slot.starts_with("settings.") {
        Containment::Settings
    } else if slot.starts_with("plugins.") {
        Containment::Plugins
    } else if slot == "main" || slot.starts_with("main.") {
        Containment::Main
    } else if slot.starts_with("sidebar.right") {
        Containment::Rightbar
    } else if slot.starts_with("sidebar.") || slot == "sidebar" {
        Containment::Sidebar
    } else if slot.starts_with("conversation.input")
        || slot.starts_with("conversation.composer")
        || slot == "conversation.composer"
    {
        Containment::Composer
    } else if slot.starts_with("conversation.session.header")
        || slot.starts_with("conversation.header")
        || slot == "conversation.header"
    {
        Containment::Header
    } else if slot.starts_with("conversation.") {
        Containment::Conversation
    } else {
        Containment::Unknown
    }
}

fn visibility_of(slot: &str, containment: Containment) -> MountVisibility {
    if matches!(
        containment,
        Containment::Settings | Containment::Plugins | Containment::Main
    ) {
        return MountVisibility::SurfaceOpen;
    }
    if slot.starts_with("sidebar.right.pane.tab") || slot.starts_with("sidebar.right.tab") {
        return MountVisibility::SurfaceOpen;
    }
    if slot.starts_with("conversation.chat")
        || slot.starts_with("conversation.user")
        || slot.starts_with("conversation.approval")
        || slot == "conversation.view"
    {
        return MountVisibility::ViewportVisible;
    }
    if slot.starts_with("contextMenu.")
        || slot.starts_with("settings.launcher")
        || slot.starts_with("workspace.")
    {
        return MountVisibility::OnDemand;
    }
    if matches!(containment, Containment::Overlay)
        || slot.starts_with("sidebar.panellist")
        || slot.starts_with("sidebar.footer")
        || slot.starts_with("sidebar.brand")
        || slot.starts_with("conversation.input")
        || slot.starts_with("conversation.session.header.utilities")
    {
        return MountVisibility::OpeningScreen;
    }
    if containment == Containment::Unknown {
        MountVisibility::OnDemand
    } else {
        MountVisibility::RegionVisible
    }
}

/// Whether the web-facing evidence is only the DOM-looking patterns the Wall 6
/// JSC shims can absorb. Heavy browser primitives and destructive host-chrome
/// mutation remain irreducible Tier 2 evidence.
fn fake_d_candidate(
    signals: &BTreeSet<Signal>,
    selectors: &BTreeSet<String>,
    mutated_regions: &BTreeSet<ShellRegion>,
    jsc_shims: &BTreeSet<JscShim>,
) -> bool {
    let domy = signals
        .iter()
        .any(|signal| matches!(signal, Signal::BodyMount | Signal::HostDom));
    let shimable = signals
        .iter()
        .all(|signal| matches!(signal, Signal::BodyMount | Signal::HostDom));
    let simple_selectors = selectors
        .iter()
        .all(|selector| scan::is_slot_anchor_selector(selector));
    let proven_selectors = !signals.contains(&Signal::HostDom) || !selectors.is_empty();
    domy && shimable
        && simple_selectors
        && proven_selectors
        && mutated_regions.is_empty()
        && !jsc_shims.is_empty()
}

/// Classify the package at `dir`, enabled.
pub fn classify_package(dir: &Path) -> PluginTier {
    match fingerprint(dir) {
        Ok((version, digest)) => classify(dir, version, digest),
        Err(error) => PluginTier::unclassified(true, None, error.to_string()),
    }
}

fn classify(dir: &Path, version: Option<String>, digest: String) -> PluginTier {
    let manifest = match read_json(&dir.join("package.json")) {
        Ok(manifest) => manifest,
        Err(error) => return PluginTier::unclassified(true, version, error.to_string()),
    };
    let mut host = HostScan {
        reachable: host_entry_file(dir, &manifest).and_then(|entry| reachable_host_files(&entry)),
        ..HostScan::default()
    };
    host.scan(dir, 0);
    let (load_mode, boot_evidence) = host.load_mode(dir, &manifest);
    let client = manifest.get("dsh").and_then(|dsh| dsh.get("client"));
    let mut plugin = PluginTier {
        enabled: true,
        tier: Tier::Backend,
        bucket: "A".into(),
        layer: Layer::None,
        client_immediately: client
            .and_then(|client| client.get("immediately"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        needs_node_at_boot: host_entry(dir, &manifest),
        slots: Vec::new(),
        slot_tiers: BTreeMap::new(),
        mutated_regions: Vec::new(),
        route_prefixes: host.route_prefixes.into_iter().collect(),
        dom_anchors: Vec::new(),
        tier0_tokens: Tier0Tokens::default(),
        last_measured_rects: BTreeMap::new(),
        slot_routes: Vec::new(),
        page_route: None,
        page_signals: Vec::new(),
        has_index_inject: host.index_inject,
        answers_approvals: host.answers_approvals,
        jsc_shims: Vec::new(),
        fake_d_candidate: false,
        commands: host.commands.into_iter().collect(),
        tools: host.tools.into_iter().collect(),
        model_providers: host.model_providers.into_iter().collect(),
        load_mode,
        boot_evidence,
        always_load: false,
        promoted_eager: false,
        client_load_mode: ClientLoadMode::None,
        client_evidence: Vec::new(),
        page_use: PageUse::default(),
        part_of: Vec::new(),
        version,
        digest,
        failure: None,
    };
    let mut styles = host.styles;
    let host_style_count = styles.len();
    let mut anchors = BTreeSet::new();
    let mut underlay_source = false;
    let mut client_raw = None;
    if let Some(entry) = client_entry(dir, &manifest) {
        let raw = match read_source(&entry) {
            Ok(raw) => raw,
            Err(error) => return PluginTier::unclassified(true, plugin.version, error.to_string()),
        };
        let source = scan::Source::new(&raw);
        let mut slot_ranges = Vec::new();
        let mut mutated_regions = BTreeSet::new();
        let mut jsc_shims = BTreeSet::new();
        for registration in source.registrations() {
            let ranges = source.reached(&[registration.span]);
            let findings = source.findings(&ranges);
            slot_ranges.extend(ranges);
            anchors.extend(findings.selectors.iter().cloned());
            anchors.extend(findings.anchors.iter().cloned());
            mutated_regions.extend(findings.mutated_regions.iter().copied());
            jsc_shims.extend(findings.jsc_shims.iter().copied());
            let route = if findings.signals.is_empty() {
                Route::NativeJsc
            } else {
                Route::Webview
            };
            let tier = slot_tier(route);
            let containment = containment_of(&registration.slot);
            let visibility = visibility_of(&registration.slot, containment);
            let slot_mutations: Vec<ShellRegion> =
                findings.mutated_regions.iter().copied().collect();
            let slot_shims: Vec<JscShim> = findings.jsc_shims.iter().copied().collect();
            let fake_d = fake_d_candidate(
                &findings.signals,
                &findings.selectors,
                &findings.mutated_regions,
                &findings.jsc_shims,
            );
            let known = plugin.slot_routes.iter_mut().find(|known| {
                known.slot == registration.slot && known.declared == registration.declared
            });
            match known {
                Some(known) => {
                    known.route = known.route.max(route);
                    known.tier = known.tier.max(tier);
                    known.mutated_regions = known
                        .mutated_regions
                        .iter()
                        .copied()
                        .chain(slot_mutations)
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect();
                    known.jsc_shims = known
                        .jsc_shims
                        .iter()
                        .copied()
                        .chain(slot_shims)
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect();
                    known.fake_d_candidate |= fake_d;
                    known.signals = known
                        .signals
                        .iter()
                        .copied()
                        .chain(findings.signals)
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect();
                    known.selectors = known
                        .selectors
                        .iter()
                        .cloned()
                        .chain(findings.selectors)
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect();
                }
                None => plugin.slot_routes.push(SlotRoute {
                    slot: registration.slot,
                    declared: registration.declared,
                    route,
                    tier,
                    containment,
                    visibility,
                    mutated_regions: slot_mutations,
                    jsc_shims: slot_shims,
                    fake_d_candidate: fake_d,
                    signals: findings.signals.into_iter().collect(),
                    selectors: findings.selectors.into_iter().collect(),
                }),
            }
        }
        let page = source.outside(&slot_ranges);
        anchors.extend(page.selectors.iter().cloned());
        anchors.extend(page.anchors.iter().cloned());
        mutated_regions.extend(page.mutated_regions.iter().copied());
        jsc_shims.extend(page.jsc_shims.iter().copied());
        let page_selectors = page.selectors.clone();
        let page_fake_d = fake_d_candidate(
            &page.signals,
            &page_selectors,
            &page.mutated_regions,
            &page.jsc_shims,
        );
        if !page.signals.is_empty() {
            plugin.page_route = Some(Route::Webview);
            plugin.page_signals = page.signals.iter().copied().collect();
        }
        plugin.mutated_regions = mutated_regions.iter().copied().collect();
        plugin.jsc_shims = jsc_shims.iter().copied().collect();
        plugin.fake_d_candidate = !jsc_shims.is_empty()
            && mutated_regions.is_empty()
            && (page_fake_d || plugin.slot_routes.iter().any(|slot| slot.fake_d_candidate));
        let all_signals = || {
            plugin.page_signals.iter().chain(
                plugin
                    .slot_routes
                    .iter()
                    .flat_map(|slot| slot.signals.iter()),
            )
        };
        underlay_source = all_signals()
            .any(|signal| matches!(signal, Signal::Webgl | Signal::Media))
            && NEGATIVE_Z.is_match(&raw);
        // Bundlers keep the names in strings, often away from the query.
        if raw.contains("md-code-block") || raw.contains("data-code-block") {
            anchors.insert(CODE_BLOCK_ANCHOR.to_owned());
        }
        client_raw = Some(raw.clone());
        styles.push(raw);
    }
    for companion in companions(dir, &manifest) {
        let mut host = HostScan::default();
        host.scan(&companion, 0);
        plugin.has_index_inject |= host.index_inject;
    }
    plugin.page_use = page_use_of(dir, &manifest);
    for style in styles.iter().take(host_style_count) {
        plugin.mutated_regions = plugin
            .mutated_regions
            .iter()
            .copied()
            .chain(scan::stylesheet_mutations(style))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
    }
    if !plugin.mutated_regions.is_empty() {
        plugin.fake_d_candidate = false;
    }
    plugin.tier0_tokens = tokens(&styles);
    plugin.dom_anchors = anchors.into_iter().collect();
    let mut slots: Vec<String> = plugin
        .slot_routes
        .iter()
        .filter(|route| !route.declared)
        .map(|route| route.slot.clone())
        .collect();
    slots.dedup();
    plugin.slots = slots;
    plugin.slot_tiers = plugin
        .slot_routes
        .iter()
        .filter(|route| !route.declared)
        .map(|route| (route.slot.clone(), route.tier))
        .collect();
    (plugin.client_load_mode, plugin.client_evidence) =
        client_load_mode(&plugin, client_raw.as_deref());
    let web = plugin.has_index_inject
        || plugin.page_route == Some(Route::Webview)
        || plugin
            .slot_routes
            .iter()
            .any(|slot| slot.route == Route::Webview);
    let foreground_overlay = plugin.has_index_inject
        || plugin.page_signals.contains(&Signal::HostDom)
        || plugin.slot_routes.iter().any(|slot| {
            slot.signals.contains(&Signal::HostDom)
                || (slot.route == Route::Webview
                    && slot.signals.iter().any(|signal| {
                        !matches!(
                            signal,
                            Signal::BodyMount | Signal::Canvas | Signal::Webgl | Signal::Media
                        )
                    }))
        });
    let web_layer = if underlay_source {
        if foreground_overlay {
            Layer::UnderlayOverlay
        } else {
            Layer::Underlay
        }
    } else {
        Layer::Overlay
    };
    (plugin.tier, plugin.bucket, plugin.layer) = if web {
        (Tier::Tier2Web, "D".into(), web_layer)
    } else if !plugin.slot_routes.is_empty() {
        (Tier::Tier1Jsc, "C".into(), Layer::None)
    } else {
        (Tier::Backend, "A".into(), Layer::None)
    };
    plugin
}

#[derive(Default)]
struct HostScan {
    index_inject: bool,
    answers_approvals: bool,
    route_prefixes: BTreeSet<String>,
    commands: BTreeSet<String>,
    tools: BTreeSet<String>,
    model_providers: BTreeSet<String>,
    styles: Vec<String>,
    evidence: BTreeSet<BootEvidence>,
    /// Every file the Host entry can load, when the import graph was fully
    /// resolved. Boot evidence then counts only these files; otherwise every
    /// Host file counts.
    reachable: Option<BTreeSet<PathBuf>>,
}

impl HostScan {
    fn scan(&mut self, dir: &Path, level: usize) {
        self.scan_in(dir, level, false);
        if let Some(files) = self.reachable.take() {
            for file in &files {
                if is_script(file) {
                    match read_source(file) {
                        Ok(text) => self.boot_evidence(&text),
                        Err(_) => {
                            self.evidence.insert(BootEvidence::Opaque);
                        }
                    }
                }
            }
            self.reachable = Some(files);
        }
    }

    /// `client` marks files under a `client` directory, which the Node
    /// worker never loads; they do not count as boot evidence.
    fn scan_in(&mut self, dir: &Path, level: usize, client: bool) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            if path.is_dir() {
                if level < MAX_HOST_DEPTH && name != "node_modules" && name != ".git" {
                    self.scan_in(&path, level + 1, client || name == "client");
                }
                continue;
            }
            let extension = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");
            let client_file = client
                || name
                    .to_str()
                    .is_some_and(|name| name.starts_with("client."));
            let Ok(text) = (if matches!(extension, "js" | "mjs" | "cjs" | "css") {
                read_source(&path)
            } else {
                continue;
            }) else {
                if extension != "css" && !client_file && self.reachable.is_none() {
                    self.evidence.insert(BootEvidence::Opaque);
                }
                continue;
            };
            if extension == "css" {
                self.styles.push(text);
                continue;
            }
            self.index_inject |= text.contains("webserver/index-inject");
            self.answers_approvals |= !client_file && text.contains("approval/request");
            if !client_file && self.reachable.is_none() {
                self.boot_evidence(&text);
            }
            if text.contains("webServer") {
                self.route_prefixes.extend(
                    ROUTE_PREFIX
                        .captures_iter(&text)
                        .map(|capture| capture[1].to_owned()),
                );
            }
            self.commands.extend(
                COMMAND_REGISTER
                    .captures_iter(&text)
                    .map(|capture| capture[1].to_owned()),
            );
            self.tools.extend(
                TOOL_REGISTER
                    .captures_iter(&text)
                    .map(|capture| capture[1].to_owned()),
            );
            for adapter in PROVIDER_ARRAY.captures_iter(&text) {
                self.model_providers.extend(
                    STRING_ITEM
                        .captures_iter(&adapter[1])
                        .map(|capture| capture[1].to_owned()),
                );
            }
            self.model_providers.extend(
                PROVIDER_DIRECT
                    .captures_iter(&text)
                    .map(|capture| capture[1].to_owned()),
            );
        }
    }
}

impl HostScan {
    fn boot_evidence(&mut self, text: &str) {
        for (pattern, evidence) in [
            (&*EVENT_HOOK, BootEvidence::EventHook),
            (&*INTERCEPTOR, BootEvidence::Interceptor),
            (&*TIMER, BootEvidence::Timer),
            (&*WATCHER, BootEvidence::Watcher),
            (&*LISTENER, BootEvidence::Listener),
            (&*SERVICE, BootEvidence::ServiceProvider),
            (&*GLOBAL_PATCH, BootEvidence::GlobalPatch),
            (&*OPAQUE, BootEvidence::Opaque),
            (&*SIDE_EFFECT_IMPORT, BootEvidence::SideEffectImport),
            (&*UNCOVERED_SURFACE, BootEvidence::UncoveredSurface),
        ] {
            if !self.evidence.contains(&evidence) && pattern.is_match(text) {
                self.evidence.insert(evidence);
            }
        }
    }

    /// Classifies how the Node worker must activate the package. Only proofs
    /// loosen the default: `HostInert` needs an entry that is inert statement
    /// by statement, `ClientOnly` needs no Host entry at all, and
    /// `LazyCandidate` needs no boot evidence anywhere in the Host code.
    fn load_mode(&mut self, dir: &Path, manifest: &Value) -> (LoadMode, Vec<BootEvidence>) {
        let Some(entry) = host_entry_file(dir, manifest) else {
            if declared_host_entry(manifest).is_some() {
                return (LoadMode::Eager, vec![BootEvidence::MissingHostEntry]);
            }
            if client_entry(dir, manifest).is_some() {
                return (LoadMode::ClientOnly, Vec::new());
            }
            return (LoadMode::Eager, Vec::new());
        };
        if !self.index_inject
            && read_source(&entry).is_ok_and(|text| inert_host_entry(&text))
        {
            return (LoadMode::HostInert, Vec::new());
        }
        if self.index_inject {
            self.evidence.insert(BootEvidence::IndexInject);
        }
        if self.commands.is_empty()
            && self.tools.is_empty()
            && self.model_providers.is_empty()
            && self.route_prefixes.is_empty()
        {
            self.evidence.insert(BootEvidence::NoEntryPoint);
        }
        let evidence: Vec<_> = self.evidence.iter().copied().collect();
        let mode = if evidence.is_empty() {
            LoadMode::LazyCandidate
        } else {
            LoadMode::Eager
        };
        (mode, evidence)
    }
}

/// The Host entry `main` or `exports` names, whether or not the file exists.
fn declared_host_entry(manifest: &Value) -> Option<&str> {
    manifest
        .get("exports")
        .and_then(|exports| exports.get(".").or(Some(exports)))
        .and_then(export_target)
        .or_else(|| manifest.get("main").and_then(Value::as_str))
}

/// Statements an inert Host entry may contain, after comments are removed.
/// Each is a whole statement with no call, import or side effect.
static INERT_STATEMENT: LazyLock<Regex> = LazyLock::new(|| {
    let string = r#"(?:'[^'\\\n]*'|"[^"\\\n]*")"#;
    let params = r"\([\w$\s,:?]*\)";
    let returns = r"(?:\s*:\s*void)?";
    Regex::new(&format!(
        r"^\s*(?:{string}\s*;?|export\s+(?:async\s+)?function\s+apply\s*{params}{returns}\s*\{{\s*\}}|(?:async\s+)?function\s+apply\s*{params}{returns}\s*\{{\s*\}}|export\s+const\s+apply\s*=\s*(?:async\s*)?{params}\s*=>\s*\{{\s*\}}\s*;?|export\s+const\s+name\s*=\s*{string}\s*;?|export\s*\{{\s*apply\s*(?:,\s*name\s*)?\}}\s*;?|Object\.defineProperty\(\s*exports\s*,\s*{string}\s*,\s*\{{\s*value\s*:\s*(?:true|!0)\s*\}}\s*\)\s*;?|exports\.(?:apply|name)\s*=\s*(?:exports\.(?:apply|name)\s*=\s*)?(?:void 0|apply|{string})\s*;?)"
    ))
    .expect("valid pattern")
});

/// Whether importing and applying this Host entry provably does nothing.
fn inert_host_entry(text: &str) -> bool {
    let Some(mut rest) = strip_comments(text) else {
        return false;
    };
    let mut applies = false;
    loop {
        let trimmed = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ';');
        if trimmed.is_empty() {
            return applies;
        }
        let Some(found) = INERT_STATEMENT.find(trimmed) else {
            return false;
        };
        applies |= found.as_str().contains("apply");
        rest = trimmed[found.end()..].to_owned();
    }
}

/// Removes comments outside string literals; `None` for template literals or
/// regex-looking text the scanner will not reason about.
fn strip_comments(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' | '"' => {
                out.push(c);
                loop {
                    let next = chars.next()?;
                    out.push(next);
                    if next == '\\' {
                        out.push(chars.next()?);
                    } else if next == c {
                        break;
                    } else if next == '\n' {
                        return None;
                    }
                }
            }
            '`' => return None,
            '/' if chars.peek() == Some(&'/') => {
                for next in chars.by_ref() {
                    if next == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut star = false;
                loop {
                    let next = chars.next()?;
                    if star && next == '/' {
                        break;
                    }
                    star = next == '*';
                }
                out.push(' ');
            }
            _ => out.push(c),
        }
    }
    Some(out)
}

/// `:root` custom properties of the shared token families and `@font-face` families.
fn tokens(styles: &[String]) -> Tier0Tokens {
    let mut tokens = Tier0Tokens::default();
    for style in styles {
        for block in ROOT_BLOCK.captures_iter(style) {
            for var in CSS_VAR.captures_iter(&block[1]) {
                if TOKEN_PREFIXES
                    .iter()
                    .any(|prefix| var[1].starts_with(prefix))
                {
                    tokens
                        .css_vars
                        .insert(var[1].to_owned(), var[2].trim().to_owned());
                }
            }
        }
        tokens.fonts.extend(
            FONT_FACE
                .captures_iter(style)
                .map(|font| font[1].trim().to_owned()),
        );
    }
    tokens.fonts.sort_unstable();
    tokens.fonts.dedup();
    tokens
}

/// The package version and a digest of its manifest and client entry.
fn fingerprint(dir: &Path) -> Result<(Option<String>, String), TierIndexError> {
    let manifest_path = dir.join("package.json");
    let manifest_bytes = fs::read(&manifest_path).map_err(|source| TierIndexError::Read {
        path: manifest_path.clone(),
        source,
    })?;
    let manifest: Value =
        serde_json::from_slice(&manifest_bytes).map_err(|source| TierIndexError::Parse {
            path: manifest_path,
            source,
        })?;
    let mut hasher = Sha256::new();
    hasher.update(CLASSIFIER_REVISION);
    hasher.update(&manifest_bytes);
    // The Host entry decides the load mode, so its code is part of the digest.
    if let Some(entry) = host_entry_file(dir, &manifest) {
        if let Ok(bytes) = fs::read(&entry) {
            hasher.update(&bytes);
        }
    }
    if let Some(entry) = client_entry(dir, &manifest) {
        let bytes = fs::read(&entry).map_err(|source| TierIndexError::Read {
            path: entry,
            source,
        })?;
        hasher.update(&bytes);
    }
    for companion in companions(dir, &manifest) {
        hasher.update(fs::read(companion.join("package.json")).unwrap_or_default());
    }
    for half in web_clients(dir, &manifest).into_iter().flatten() {
        for file in half {
            hasher.update(fs::read(&file).unwrap_or_default());
        }
    }
    let version = manifest
        .get("version")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok((version, hex(&hasher.finalize())))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn export_target(value: &Value) -> Option<&str> {
    value.as_str().or_else(|| {
        ["browser", "import", "default"]
            .iter()
            .find_map(|key| value.get(key).and_then(export_target))
    })
}

/// The browser entry of the package's client half.
fn client_entry(dir: &Path, manifest: &Value) -> Option<PathBuf> {
    let exported = manifest
        .get("exports")
        .and_then(|exports| exports.get("./client"))
        .and_then(export_target);
    exported
        .into_iter()
        .chain([
            "lib/client.js",
            "lib/client.mjs",
            "dist/client.js",
            "src/client/index.js",
            "src/client.js",
        ])
        .map(|relative| dir.join(relative.trim_start_matches("./")))
        .find(|path| path.is_file())
}

/// The files of each client half the original loads for the package at `dir`
/// and the packages it mounts, entry first; `None` for a half that is declared
/// but not there.
fn web_clients(dir: &Path, manifest: &Value) -> Vec<Option<Vec<PathBuf>>> {
    let own = web_client(dir, manifest);
    let mounted = companions(dir, manifest)
        .into_iter()
        .filter_map(|dir| web_client(&dir, &read_json(&dir.join("package.json")).ok()?));
    own.into_iter().chain(mounted).collect()
}

/// The client half of one package. Only `dsh.client` declares one; a file named
/// like a client is not loaded.
fn web_client(dir: &Path, manifest: &Value) -> Option<Option<Vec<PathBuf>>> {
    let declared = manifest.get("dsh")?.get("client").filter(|client| !client.is_null())?;
    if declared.get("platform").and_then(Value::as_str).is_some_and(|platform| platform != "web") {
        return None;
    }
    let entry = manifest
        .get("exports")
        .and_then(|exports| exports.get("./client"))
        .and_then(export_target)
        .map(|relative| dir.join(relative.trim_start_matches("./")))
        .filter(|path| path.is_file());
    Some(entry.map(|entry| {
        let chunks = client_chunks(&entry);
        [entry].into_iter().chain(chunks).collect()
    }))
}

/// Other third-party packages the bundle patches of the package mount.
fn companions(dir: &Path, manifest: &Value) -> Vec<PathBuf> {
    static MOUNTED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?m)^[\s-]*name\s*:\s*['"]?([@A-Za-z0-9][\w@./-]*)['"]?\s*(?:#.*)?$"#).expect("valid pattern")
    });
    let patch = manifest.pointer("/dsh/bundle/patch");
    let files: Vec<&str> = match patch {
        Some(Value::String(file)) => vec![file],
        Some(Value::Array(files)) => files.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    let own = manifest.get("name").and_then(Value::as_str).unwrap_or("");
    let mut names = BTreeSet::new();
    for file in files {
        let text = fs::read_to_string(dir.join(file)).unwrap_or_default();
        names.extend(MOUNTED.captures_iter(&text).map(|name| name[1].to_owned()));
    }
    names
        .iter()
        .filter(|name| *name != own && !name.starts_with("@deepseek-ai/"))
        .filter_map(|name| {
            dir.ancestors()
                .map(|above| above.join("node_modules").join(name))
                .find(|found| found.join("package.json").is_file())
        })
        .collect()
}

/// What the client halves of the package do to the page.
fn page_use_of(dir: &Path, manifest: &Value) -> PageUse {
    let mut whole = String::new();
    let mut unread = false;
    for half in web_clients(dir, manifest) {
        let texts = half.and_then(|files| {
            files.iter().map(|file| read_source(file).ok()).collect::<Option<Vec<_>>>()
        });
        match texts {
            Some(texts) if texts.len() == 1 && inert_host_entry(&texts[0]) => {}
            Some(texts) => {
                for text in texts {
                    whole.push_str(&text);
                    whole.push_str("\n;\n");
                }
            }
            None => unread = true,
        }
    }
    let mut found = if whole.is_empty() {
        PageUse::default()
    } else {
        page_use::page_use(&scan::Source::new(&whole))
    };
    if unread {
        found.client = true;
        found.needs.push(PageNeed::UnreadClient);
    }
    found
}

/// The parts of a client half beside its entry, `client.<name>.js`.
fn client_chunks(entry: &Path) -> Vec<PathBuf> {
    let (Some(dir), Some(stem)) = (entry.parent(), entry.file_stem().and_then(|stem| stem.to_str())) else {
        return Vec::new();
    };
    let prefix = format!("{stem}.");
    let mut found: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|file| file.path())
        .filter(|path| path != entry && is_script(path))
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(&prefix) && !name.contains(".test."))
        })
        .collect();
    found.sort_unstable();
    found
}

/// Whether the package has a Host entry, which the Node worker loads at boot.
fn host_entry(dir: &Path, manifest: &Value) -> bool {
    host_entry_file(dir, manifest).is_some()
}

/// The file the Node worker imports for the package's Host half.
fn host_entry_file(dir: &Path, manifest: &Value) -> Option<PathBuf> {
    let exported = manifest
        .get("exports")
        .and_then(|exports| exports.get(".").or(Some(exports)))
        .and_then(export_target);
    let main = manifest.get("main").and_then(Value::as_str);
    exported
        .into_iter()
        .chain(main)
        .chain(["index.js", "lib/index.js"])
        .map(|relative| dir.join(relative.trim_start_matches("./")))
        .find(|path| path.is_file())
}

fn read_source(path: &Path) -> Result<String, TierIndexError> {
    let read = |source| TierIndexError::Read {
        path: path.to_owned(),
        source,
    };
    let length = fs::metadata(path).map_err(read)?.len();
    if length > MAX_SOURCE_BYTES {
        return Err(read(io::Error::other(format!(
            "{length} bytes exceeds the {MAX_SOURCE_BYTES}-byte scan limit"
        ))));
    }
    let bytes = fs::read(path).map_err(read)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn read_json(path: &Path) -> Result<Value, TierIndexError> {
    let text = fs::read_to_string(path).map_err(|source| TierIndexError::Read {
        path: path.to_owned(),
        source,
    })?;
    serde_json::from_str(&text).map_err(|source| TierIndexError::Parse {
        path: path.to_owned(),
        source,
    })
}

#[cfg(test)]
mod tests;

fn is_script(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|ext| ext.to_str()),
        Some("js" | "mjs" | "cjs")
    )
}

/// Every file the Host entry can load through relative imports, re-exports,
/// `require` and relative script paths. `None` (scan every file instead) when
/// any of it cannot be followed: an unresolved relative import, a `#` import
/// map, an unreadable or native file, a spawned script, or too many files.
fn reachable_host_files(entry: &Path) -> Option<BTreeSet<PathBuf>> {
    let mut seen = BTreeSet::new();
    let mut queue = vec![fs::canonicalize(entry).ok()?];
    while let Some(file) = queue.pop() {
        if !seen.insert(file.clone()) {
            continue;
        }
        if seen.len() > MAX_REACHABLE_FILES {
            return None;
        }
        match file.extension().and_then(|ext| ext.to_str()) {
            Some("js" | "mjs" | "cjs") => {}
            Some("json" | "css") => continue,
            _ => return None,
        }
        let text = read_source(&file).ok()?;
        if SPAWNS_SCRIPTS.is_match(&text) {
            return None;
        }
        let base = file.parent()?;
        for capture in IMPORT_SPECIFIER.captures_iter(&text) {
            let specifier = &capture[1];
            if specifier.starts_with('.') || specifier.starts_with('/') {
                queue.push(resolve_relative(base, specifier)?);
            } else if specifier.starts_with('#') {
                return None;
            }
        }
        for capture in RELATIVE_SCRIPT.captures_iter(&text) {
            if let Some(found) = resolve_relative(base, &capture[1]) {
                queue.push(found);
            }
        }
    }
    Some(seen)
}

/// Node's resolution of a relative specifier, without package `exports`.
fn resolve_relative(base: &Path, specifier: &str) -> Option<PathBuf> {
    let specifier = specifier.split(['?', '#']).next()?;
    let path = base.join(specifier);
    let with = |suffix: &str| {
        let mut name = path.clone().into_os_string();
        name.push(suffix);
        PathBuf::from(name)
    };
    [
        path.clone(),
        with(".js"),
        with(".mjs"),
        with(".cjs"),
        with(".json"),
        path.join("index.js"),
        path.join("index.mjs"),
        path.join("index.cjs"),
    ]
    .into_iter()
    .find(|candidate| candidate.is_file())
    .and_then(|found| fs::canonicalize(found).ok())
}

/// How the client half loads. Eager unless proven inert, or unless every
/// contribution sits on a surface the user must open and nothing starts on load.
fn client_load_mode(plugin: &PluginTier, raw: Option<&str>) -> (ClientLoadMode, Vec<ClientEvidence>) {
    let Some(raw) = raw else {
        return (ClientLoadMode::None, Vec::new());
    };
    let mut evidence = BTreeSet::new();
    if plugin.client_immediately {
        evidence.insert(ClientEvidence::Immediately);
    }
    if plugin.has_index_inject {
        evidence.insert(ClientEvidence::IndexInject);
    }
    if !plugin.mutated_regions.is_empty() {
        evidence.insert(ClientEvidence::ShellMutation);
    }
    if plugin.page_route.is_some() || !plugin.page_signals.is_empty() {
        evidence.insert(ClientEvidence::PageEffect);
    }
    if evidence.is_empty() && inert_host_entry(raw) {
        return (ClientLoadMode::Inert, Vec::new());
    }
    for slot in &plugin.slot_routes {
        if slot.declared {
            evidence.insert(ClientEvidence::DeclaresSlot);
        } else if !matches!(
            slot.visibility,
            MountVisibility::SurfaceOpen | MountVisibility::OnDemand
        ) {
            evidence.insert(ClientEvidence::VisibleSlot);
        }
    }
    for (pattern, found) in [
        (&*EVENT_HOOK, ClientEvidence::BootHook),
        (&*INTERCEPTOR, ClientEvidence::BootHook),
        (&*TIMER, ClientEvidence::BootHook),
        (&*LISTENER, ClientEvidence::BootHook),
        (&*CLIENT_BOOT, ClientEvidence::BootHook),
        (&*SIDE_EFFECT_IMPORT, ClientEvidence::BootHook),
        (&*CLIENT_SERVICE, ClientEvidence::ServiceProvider),
        (&*GLOBAL_PATCH, ClientEvidence::GlobalPatch),
        (&*OPAQUE, ClientEvidence::Opaque),
        (&*THEME_OVERRIDE, ClientEvidence::ThemeOverride),
    ] {
        if pattern.is_match(raw) {
            evidence.insert(found);
        }
    }
    if plugin.slot_routes.is_empty() {
        evidence.insert(ClientEvidence::UnplacedContribution);
    }
    let evidence: Vec<_> = evidence.into_iter().collect();
    let mode = if evidence.is_empty() {
        ClientLoadMode::DeferredCandidate
    } else {
        ClientLoadMode::Eager
    };
    (mode, evidence)
}

static EXPORTED_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:export\s+const\s+name|exports\.name)\s*=\s*['"]([^'"\\\n]*)['"]"#)
        .expect("valid pattern")
});

/// The `host_inert` proof run on the one file a Loader row would import:
/// `Some(name)` when importing and applying it provably does nothing, with
/// the module's exported `name` if it has one.
pub fn inert_host_module(path: &Path) -> Option<Option<String>> {
    let extension = path.extension().and_then(|ext| ext.to_str());
    if !is_script(path) {
        return None;
    }
    let text = read_source(path).ok()?;
    if !inert_host_entry(&text) {
        return None;
    }
    let stripped = strip_comments(&text)?;
    // Module syntax the file's own extension cannot load stays an import, so
    // the error it raises is still reported.
    let esm = stripped.contains("export ");
    let cjs = stripped.contains("exports.");
    let module_scope = match extension {
        Some("mjs") => true,
        Some("cjs") => false,
        _ => package_type_is_module(path),
    };
    if (module_scope && cjs) || (extension == Some("cjs") && esm) {
        return None;
    }
    Some(EXPORTED_NAME.captures(&stripped).map(|capture| capture[1].to_owned()))
}

/// Whether the nearest `package.json` above `path` declares `"type": "module"`,
/// which makes Node load a `.js` file as an ES module.
fn package_type_is_module(path: &Path) -> bool {
    path.ancestors()
        .skip(1)
        .find_map(|dir| read_json(&dir.join("package.json")).ok())
        .is_some_and(|manifest| manifest.get("type").and_then(Value::as_str) == Some("module"))
}

/// A digest of everything a lazy candidate's Host half loads, for keying its
/// registration snapshot. `None` unless the classifier re-proves the package a
/// `lazy_candidate` whose Host entry is exactly `entry`, and its reachable
/// import graph is fully known.
pub fn lazy_candidate_digest(entry: &Path) -> Option<String> {
    let entry = fs::canonicalize(entry).ok()?;
    let dir = entry
        .ancestors()
        .skip(1)
        .find(|dir| dir.join("package.json").is_file())?
        .to_path_buf();
    let manifest = read_json(&dir.join("package.json")).ok()?;
    if fs::canonicalize(host_entry_file(&dir, &manifest)?).ok()? != entry {
        return None;
    }
    if classify_package(&dir).load_mode != LoadMode::LazyCandidate {
        return None;
    }
    let files = reachable_host_files(&entry)?;
    let mut hasher = Sha256::new();
    hasher.update(CLASSIFIER_REVISION);
    hasher.update(fs::read(dir.join("package.json")).ok()?);
    for file in files {
        hasher.update(file.to_string_lossy().as_bytes());
        hasher.update(fs::read(&file).ok()?);
    }
    Some(hex(&hasher.finalize()))
}
