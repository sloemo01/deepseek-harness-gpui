// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code)]


// source: packages/client/config/src/types.ts
pub type SyncedConfigValues = serde_json::Value;


// source: packages/client/config/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SyncedConfigRef<T> {

}


// source: packages/client/config/src/types.ts
pub type SyncedConfig<C> = serde_json::Value;


// source: packages/client/config/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SyncedConfigService {

}

// omitted interface member MethodSignature resolveConfigByPackage


// source: packages/client/connection/src/authentication.ts
#[derive(Clone, Debug, Default)]
pub struct ConnectionAuthentication {
    pub providers: serde_json::Value,
    pub owner: Context,
    pub disposed: serde_json::Value,
}


// source: packages/client/connection/src/client/connection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionHostInfo {
    pub home: String,
}


// source: packages/client/connection/src/client/connection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionGeneration {
    pub id: f64,
    pub host: ConnectionHostInfo,
}


// source: packages/client/connection/src/client/connection.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ConnectionState {
    #[serde(rename = "connected")]
    Connected,
    #[serde(rename = "disconnected")]
    Disconnected,
    #[serde(rename = "connecting")]
    Connecting,
}


// source: packages/client/connection/src/client/connection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionSinks {
    #[serde(rename = "onConnected")]
    pub on_connected: Option<serde_json::Value>,
    #[serde(rename = "onStateChange")]
    pub on_state_change: Option<serde_json::Value>,
    #[serde(rename = "onReconnectRequested")]
    pub on_reconnect_requested: Option<serde_json::Value>,
}


// source: packages/client/connection/src/client/connection.ts
pub type ConnectionGenerationSource = serde_json::Value;


// source: packages/client/connection/src/client/connection.ts
#[derive(Clone, Debug, Default)]
pub struct ConnectionController {
    pub generation: serde_json::Value,
    pub attempt: serde_json::Value,
    pub current: Option<AbortController>,
    pub retry_delay: Option<AbortController>,
    pub running: serde_json::Value,
    pub immediate_retry: serde_json::Value,
    pub network_available: serde_json::Value,
    pub last_state: Option<ConnectionState>,
    pub config: Required<ConnectionRecoveryConfig>,
}


// source: packages/client/connection/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionGenerationState {

}

// omitted interface member MethodSignature getSnapshot
// omitted interface member MethodSignature subscribe


// source: packages/client/connection/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionStateSource {

}

// omitted interface member MethodSignature getSnapshot
// omitted interface member MethodSignature subscribe


// source: packages/client/connection/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ClientTransportHooks {
    pub rpc: Option<ClientConnectionRpc>,
    pub fetch: Option<RpcFetch>,
    #[serde(rename = "openStream")]
    pub open_stream: Option<RpcStreamOpen>,
    #[serde(rename = "ownsHost")]
    pub owns_host: Option<bool>,
    #[serde(rename = "createWebSocket")]
    pub create_web_socket: Option<ConnectionWebSocketFactory>,
    #[serde(rename = "streamBaseUrl")]
    pub stream_base_url: Option<String>,
}

// omitted interface member MethodSignature loadBundle
// omitted interface member MethodSignature resolveAsset


// source: packages/client/connection/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ClientTransportGlobal {
    #[serde(rename = "__DSH_TRANSPORT__")]
    pub dsh_transport: Option<ClientTransportHooks>,
}


// source: packages/client/connection/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionLocation {
    pub hostname: String,
}


// source: packages/client/connection/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionInstallOptions {
    pub interactions: Option<ConnectionInteractions>,
    pub transport: Option<ClientTransportHooks>,
    pub recovery: Option<ConnectionRecoveryConfig>,
    pub location: Option<ConnectionLocation>,
}


// source: packages/client/connection/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionHandle {
    pub interactions: ConnectionInteractions,
    #[serde(rename = "isLoopback")]
    pub is_loopback: bool,
    pub generation: ConnectionGenerationState,
    pub state: ConnectionStateSource,
    pub rpc: ClientConnectionRpc,
}

// omitted interface member MethodSignature openWebSocket
// omitted interface member MethodSignature reconnect
// omitted interface member MethodSignature registerGenerationSource
// omitted interface member MethodSignature start


// source: packages/client/connection/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionLoop {

}

// omitted interface member MethodSignature stop


// source: packages/client/connection/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionOwner {
    pub token: serde_json::Value,
    pub source: ConnectionGenerationSource,
    pub controller: ConnectionController,
    #[serde(rename = "stopNetworkWatch")]
    pub stop_network_watch: serde_json::Value,
}


// source: packages/client/connection/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct BrowserNetworkTarget {
    pub navigator: Option<serde_json::Value>,
}

// omitted interface member MethodSignature addEventListener
// omitted interface member MethodSignature removeEventListener


// source: packages/client/connection/src/client/rpc.ts
pub type RpcFetch = serde_json::Value;


// source: packages/client/connection/src/client/rpc.ts
pub type RpcStreamOpen = serde_json::Value;


// source: packages/client/connection/src/client/socket.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionWebSocketEventMap {
    pub open: serde_json::Value,
    pub error: serde_json::Value,
    pub close: serde_json::Value,
    pub message: serde_json::Value,
}


// source: packages/client/connection/src/client/socket.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionWebSocket {
    #[serde(rename = "readyState")]
    pub ready_state: f64,
}

// omitted interface member MethodSignature send
// omitted interface member MethodSignature close
// omitted interface member MethodSignature addEventListener
// omitted interface member MethodSignature removeEventListener


// source: packages/client/connection/src/client/socket.ts
pub type ConnectionWebSocketFactory = serde_json::Value;


// source: packages/client/connection/src/connect-protocol.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ConnectionInteractions {
    #[serde(rename = "answer")]
    Answer,
    #[serde(rename = "none")]
    None,
}


// source: packages/client/connection/src/http-bridge.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct BridgeServerResponse {
    pub destroyed: bool,
    #[serde(rename = "writableEnded")]
    pub writable_ended: bool,
}

// omitted interface member MethodSignature on
// omitted interface member MethodSignature off
// omitted interface member MethodSignature once
// omitted interface member MethodSignature writeHead
// omitted interface member MethodSignature write
// omitted interface member MethodSignature end


// source: packages/client/connection/src/peer.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PeerOptions {
    pub principal: Principal,
    pub interactions: Option<String>,
}


// source: packages/client/connection/src/peer.ts
#[derive(Clone, Debug, Default)]
pub struct Peer {
    pub id: PeerId,
    pub ctx: Context,
    pub principal: Principal,
    pub interactions: String,
    pub signal: AbortSignal,
    pub scope: Scope,
}


// source: packages/client/connection/src/recovery-config.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionRecoveryConfig {
    #[serde(rename = "backoffBaseMs")]
    pub backoff_base_ms: Option<f64>,
    #[serde(rename = "backoffFactor")]
    pub backoff_factor: Option<f64>,
    #[serde(rename = "backoffMaxMs")]
    pub backoff_max_ms: Option<f64>,
    #[serde(rename = "generationReadyWarnMs")]
    pub generation_ready_warn_ms: Option<f64>,
    #[serde(rename = "generationReadyTimeoutMs")]
    pub generation_ready_timeout_ms: Option<f64>,
}


// source: packages/client/connection/src/rpc-host.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionRpcInterceptor {
    pub matches: ConnectionRpcEndpointMatcher,
    #[serde(rename = "fetchHandler")]
    pub fetch_handler: ConnectionFetchHandler,
}


// source: packages/client/connection/src/rpc-host.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RegisteredFetchRoute {
    pub methods: ReadonlySet<String>,
    #[serde(rename = "requestBody")]
    pub request_body: serde_json::Value,
    pub fetch: serde_json::Value,
}


// source: packages/client/connection/src/rpc-host.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionServerResponse {
    pub r#type: String,
    #[serde(rename = "rpcId")]
    pub rpc_id: RpcIdType,
    pub result: ConnectionRpcResult<serde_json::Value>,
}


// source: packages/client/connection/src/rpc-host.ts
#[derive(Clone, Debug, Default)]
pub struct HostConnectionService {
    pub browser_peer: PeerScope,
    pub authentication: ConnectionAuthentication,
    pub owner: Context,
    pub disposed: serde_json::Value,
    pub interceptors: serde_json::Value,
    pub fetch_routes: serde_json::Value,
    pub allows_remote_authorities: bool,
}


// source: packages/client/connection/src/rpc.ts
pub type RpcId = String;


// source: packages/client/connection/src/rpc.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionRpcFailure {
    pub code: String,
    pub message: String,
    pub details: serde_json::Value,
}


// source: packages/client/connection/src/rpc.ts
pub type ConnectionRpcResult<T> = serde_json::Value;


// source: packages/client/connection/src/rpc.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionRpcAttachment {
    pub path: Vec<serde_json::Value>,
    pub bytes: Uint8Array,
}


// source: packages/client/connection/src/rpc.ts
pub type ConnectionRpcHandlerResult = serde_json::Value;


// source: packages/client/connection/src/rpc.ts
pub type RpcResult<T> = ConnectionRpcResult<T>;


// source: packages/client/connection/src/rpc.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RpcRequest<P> {
    #[serde(rename = "rpcId")]
    pub rpc_id: RpcId,
    pub payload: P,
}


// source: packages/client/connection/src/rpc.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RpcResponse<T> {
    #[serde(rename = "rpcId")]
    pub rpc_id: RpcId,
    pub result: RpcResult<T>,
}


// source: packages/client/connection/src/rpc.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ClientRequest {
    pub r#type: String,
    #[serde(rename = "rpcId")]
    pub rpc_id: RpcId,
    pub method: String,
    pub payload: serde_json::Value,
}


// source: packages/client/connection/src/rpc.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ServerResponse {
    pub r#type: String,
    #[serde(rename = "rpcId")]
    pub rpc_id: RpcId,
    pub result: ConnectionRpcResult<serde_json::Value>,
}


// source: packages/client/connection/src/rpc.ts
pub type RpcMessage = serde_json::Value;


// source: packages/client/connection/src/rpc.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionTrustRequest {
    pub headers: serde_json::Value,
    pub signal: Option<AbortSignal>,
    pub socket: Option<serde_json::Value>,
    pub method: Option<String>,
    pub url: Option<String>,
}


// source: packages/client/connection/src/rpc.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AuthenticationProvider {

}

// omitted interface member MethodSignature authenticate


// source: packages/client/connection/src/rpc.ts
pub type PeerAdmission = serde_json::Value;


// source: packages/client/connection/src/rpc.ts
pub type ConnectionRpcHandler = serde_json::Value;


// source: packages/client/connection/src/rpc.ts
pub type ConnectionRpcEndpointMatcher = serde_json::Value;


// source: packages/client/connection/src/rpc.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ConnectionFetchMethod {
    #[serde(rename = "GET")]
    GET,
    #[serde(rename = "HEAD")]
    HEAD,
    #[serde(rename = "POST")]
    POST,
}


// source: packages/client/connection/src/rpc.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ConnectionRequestBodyMode {
    #[serde(rename = "buffered")]
    Buffered,
    #[serde(rename = "streaming")]
    Streaming,
}


// source: packages/client/connection/src/rpc.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionFetchRoute {
    pub path: String,
    pub methods: Vec<ConnectionFetchMethod>,
    #[serde(rename = "requestBody")]
    pub request_body: ConnectionRequestBodyMode,
    pub fetch: serde_json::Value,
}


// source: packages/client/connection/src/rpc.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HostConnectionFetch {

}

// omitted interface member MethodSignature register


// source: packages/client/connection/src/rpc.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HostConnectionRpc {

}

// omitted interface member MethodSignature handle
// omitted interface member MethodSignature intercept


// source: packages/client/connection/src/rpc.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HostConnectionHandle {
    pub rpc: HostConnectionRpc,
    pub fetch: HostConnectionFetch,
    #[serde(rename = "browserPeer")]
    pub browser_peer: PeerScope,
    #[serde(rename = "allowsRemoteAuthorities")]
    pub allows_remote_authorities: bool,
}

// omitted interface member MethodSignature createSharedFetchHandler
// omitted interface member MethodSignature admit
// omitted interface member MethodSignature createPeer


// source: packages/client/connection/src/rpc.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionFetchHandler {

}

// omitted interface member MethodSignature requestBodyMode
// omitted interface member MethodSignature fetch


// source: packages/client/connection/src/rpc.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ClientConnectionRpc {
    pub open: Option<serde_json::Value>,
}

// omitted interface member MethodSignature call


// source: packages/client/connection/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectionConfig {
    pub recovery: Option<Volatile<ConnectionRecoveryConfig>>,
    #[serde(rename = "trustedHosts")]
    pub trusted_hosts: Option<Vec<String>>,
    #[serde(rename = "maxRequestBodyBytes")]
    pub max_request_body_bytes: Option<f64>,
}


// source: packages/client/hmr/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PluginEventsNamespace {

}

// omitted interface member MethodSignature follow


// source: packages/client/hmr/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PluginEventSinks {
    pub baseline: serde_json::Value,
    pub increment: serde_json::Value,
    pub failed: serde_json::Value,
}


// source: packages/client/hmr/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    #[serde(rename = "pollIntervalMs")]
    pub poll_interval_ms: Option<f64>,
}


// source: packages/client/hmr/src/index.ts
pub type WatchedBundleStat = Omit<ClientArtifactBaseline, String>;


// source: packages/client/hmr/src/index.ts
pub type WatchedBundle = serde_json::Value;


// source: packages/client/hmr/src/plugin-events.ts
#[derive(Clone, Debug, Default)]
pub struct Follower {
    pub frames: serde_json::Value,
    pub wake: Option<serde_json::Value>,
    pub closed: serde_json::Value,
}


// source: packages/client/hmr/src/plugin-events.ts
#[derive(Clone, Debug, Default)]
pub struct PluginEvents {
    pub inject: serde_json::Value,
    pub followers: serde_json::Value,
}


// source: packages/client/hmr/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PluginsEventBaseline {
    pub r#type: String,
    pub graph: WebBootGraph,
}


// source: packages/client/hmr/src/types.ts
pub type PluginsEventIncrement = serde_json::Value;


// source: packages/client/hmr/src/types.ts
pub type PluginsEventFrame = serde_json::Value;


// source: packages/client/locale/src/client/LanguageRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LanguageRowInjected {
    #[serde(rename = "setLocale")]
    pub set_locale: serde_json::Value,
}


// source: packages/client/locale/src/client/LanguageRow.tsx
pub type LanguageRowComponentProps = serde_json::Value;


// source: packages/client/locale/src/client/bootstrap.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LocaleBootstrap {
    pub languages: Vec<String>,
    pub preference: Option<String>,
}


// source: packages/client/locale/src/client/bootstrap.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LocaleBridge {

}

// omitted interface member MethodSignature read
// omitted interface member MethodSignature onChange


// source: packages/client/locale/src/client/index.ts
pub type LocaleDict = std::collections::HashMap<String, String>;


// source: packages/client/locale/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LanguageRegistration {
    pub id: LocaleId,
    pub label: String,
    pub fallback: LocaleId,
}


// source: packages/client/locale/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LocaleDefinition {
    pub id: LocaleId,
    pub label: String,
    pub fallback: Option<LocaleId>,
}


// source: packages/client/locale/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LocaleSnapshot {
    pub active: LocaleId,
    pub locales: Vec<LocaleDefinition>,
    pub revision: f64,
}


// source: packages/client/locale/src/client/index.ts
#[derive(Clone, Debug, Default)]
pub struct LocaleRuntime {
    pub dicts: serde_json::Value,
    pub bound: serde_json::Value,
    pub catalog: serde_json::Value,
    pub fallback_chains: serde_json::Value,
    pub snapshot: LocaleSnapshot,
    pub listeners: serde_json::Value,
    pub ctx: ClientContext,
    pub host: Option<ConfigForm<LocaleSettings>>,
    pub provisional: LocaleId,
    pub preference: Option<LocaleId>,
}


// source: packages/client/locale/src/client/settings-store.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LanguageOptionRow {
    pub id: String,
    pub label: String,
}


// source: packages/client/locale/src/client/settings-store.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LanguageRowState {
    pub active: String,
    pub options: Vec<LanguageOptionRow>,
    pub revision: f64,
}


// source: packages/client/locale/src/client/settings-store.ts
pub type LanguageRowActions = serde_json::Value;


// source: packages/client/locale/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    pub preference: Volatile<Option<String>>,
}


// source: packages/client/locale/src/locale-settings.ts
pub type BuiltInLocaleId = serde_json::Value;


// source: packages/client/locale/src/locale-settings.ts
pub type LocaleId = String;


// source: packages/client/locale/src/locale-settings.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LocaleSettings {
    pub preference: Option<LocaleId>,
}


// source: packages/client/locale/src/locales/settings.ts
pub type SettingsLocaleKey = serde_json::Value;


// source: packages/client/locale/src/locales/zh.ts
pub type CommonKey = serde_json::Value;


// source: packages/client/modules/src/client/entries.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ClientEntryState {
    pub syncing: bool,
    pub failures: Vec<serde_json::Value>,
}


// source: packages/client/modules/src/client/entries.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ModuleIndex {

}

// omitted interface member MethodSignature update
// omitted interface member MethodSignature invalidateForReplacement
// omitted interface member MethodSignature releaseReplaced
// omitted interface member MethodSignature prune


// source: packages/client/modules/src/client/entries.ts
#[derive(Clone, Debug, Default)]
pub struct ClientEntries {
    pub state: ObservableSnapshot<ClientEntryState>,
    pub snapshot: ClientEntryState,
    pub listeners: serde_json::Value,
    pub release: ReleaseChangeGate,
    pub managed: serde_json::Value,
    pub synced: serde_json::Value,
    pub revisions: serde_json::Value,
    pub loader: Option<Loader>,
    pub queue: (),
    pub desired: BootManifest,
    pub generation: serde_json::Value,
    pub stopped: serde_json::Value,
}


// source: packages/client/modules/src/client/main-realm.ts
#[derive(Clone, Debug, Default)]
pub struct MainScriptRealm {
    pub id: serde_json::Value,
    pub pending: serde_json::Value,
    pub closed: serde_json::Value,
    pub disposal: (),
}


// source: packages/client/modules/src/client/manifest.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebBootEntry {
    pub id: String,
    pub url: String,
    pub rev: String,
    pub inject: Option<Vec<String>>,
    pub immediately: Option<bool>,
    pub external: Option<Vec<String>>,
    pub config: Option<SyncedConfigValues>,
}


// source: packages/client/modules/src/client/manifest.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum WebBootBatchPhase {
    #[serde(rename = "bootstrap")]
    Bootstrap,
    #[serde(rename = "application")]
    Application,
}


// source: packages/client/modules/src/client/manifest.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebBootBatch {
    pub phase: WebBootBatchPhase,
    pub url: String,
    pub rev: String,
    pub entries: Vec<String>,
}


// source: packages/client/modules/src/client/manifest.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebBootRelease {
    pub version: String,
    pub commit: Option<String>,
}


// source: packages/client/modules/src/client/manifest.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebBootGraph {
    pub rev: String,
    pub release: Option<WebBootRelease>,
    pub entries: Vec<WebBootEntry>,
    pub batches: Vec<WebBootBatch>,
}


// source: packages/client/modules/src/client/manifest.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct BootModuleRow {
    pub id: String,
    pub url: String,
    #[serde(rename = "initialUrl")]
    pub initial_url: String,
    pub rev: String,
    pub inject: Vec<String>,
    pub external: Vec<String>,
}


// source: packages/client/modules/src/client/manifest.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct BootPluginRow {
    pub id: String,
    pub inject: Vec<String>,
    pub immediately: bool,
    pub config: Option<SyncedConfigValues>,
}


// source: packages/client/modules/src/client/manifest.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct BootManifest {
    pub rev: String,
    pub release: Option<WebBootRelease>,
    pub modules: Vec<BootModuleRow>,
    pub plugins: Vec<BootPluginRow>,
}


// source: packages/client/modules/src/client/manifest.ts
pub type ClientBundleRegistration = DshClientModuleManifest;


// source: packages/client/modules/src/client/manifest.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ClientModuleCreateOptions {
    pub boot: serde_json::Value,
    #[serde(rename = "staticModules")]
    pub static_modules: Vec<DshClientModuleManifest>,
    #[serde(rename = "loadBundle")]
    pub load_bundle: Option<serde_json::Value>,
    #[serde(rename = "resolveAsset")]
    pub resolve_asset: Option<serde_json::Value>,
}


// source: packages/client/modules/src/client/manifest.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ClientBootstrapModule {
    pub id: String,
    pub exports: std::collections::HashMap<String, serde_json::Value>,
}


// source: packages/client/modules/src/client/manifest.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ClientModuleLoaderTarget {
    pub mode: String,
    #[serde(rename = "pendingQueue")]
    pub pending_queue: Vec<ClientBundleRegistration>,
}

// omitted interface member MethodSignature load
// omitted interface member MethodSignature create


// source: packages/client/modules/src/client/manifest.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DshWindow {
    #[serde(rename = "__DSH_BOOT__")]
    pub dsh_boot: Option<serde_json::Value>,
    #[serde(rename = "__ModuleLoader__")]
    pub module_loader: Option<ClientModuleLoaderTarget>,
}


// source: packages/client/modules/src/client/manifest.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ClientModuleRecord {
    pub id: String,
    #[serde(rename = "ownerId")]
    pub owner_id: String,
    pub exports: serde_json::Value,
    pub meta: Option<ClientModuleMetaFactory>,
    pub edges: std::collections::HashSet<String>,
}


// source: packages/client/modules/src/client/manifest.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ClientModuleLoader {
    pub version: String,
    pub manifest: BootManifest,
    pub entries: ClientEntries,
    #[serde(rename = "loadCache")]
    pub load_cache: std::collections::HashMap<String, ClientModuleRecord>,
    #[serde(rename = "mainRealm")]
    pub main_realm: Pick<ScriptRealm, String>,
}

// omitted interface member MethodSignature subscribeModules
// omitted interface member MethodSignature activeRecords
// omitted interface member MethodSignature resolveAsset
// omitted interface member MethodSignature dispose
// omitted interface member MethodSignature import
// omitted interface member MethodSignature prefetch
// omitted interface member MethodSignature importError
// omitted interface member MethodSignature invalidate


// source: packages/client/modules/src/client/manifest.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ClientModuleSystemOptions {
    pub manifest: BootManifest,
    #[serde(rename = "staticModules")]
    pub static_modules: Vec<DshClientModuleManifest>,
    #[serde(rename = "registrationTarget")]
    pub registration_target: ClientModuleLoaderTarget,
    #[serde(rename = "bootstrapModule")]
    pub bootstrap_module: ClientBootstrapModule,
    #[serde(rename = "loadBundle")]
    pub load_bundle: Option<serde_json::Value>,
    #[serde(rename = "resolveAsset")]
    pub resolve_asset: Option<serde_json::Value>,
}


// source: packages/client/modules/src/client/release-change.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ClientReleaseChange {
    pub page: Option<WebBootRelease>,
    pub previous: Option<WebBootRelease>,
    pub host: Option<WebBootRelease>,
}


// source: packages/client/modules/src/client/release-change.ts
#[derive(Clone, Debug, Default)]
pub struct ReleaseChangeGate {
    pub change: ObservableSnapshot<Option<ClientReleaseChange>>,
    pub snapshot: Option<ClientReleaseChange>,
    pub listeners: serde_json::Value,
    pub host: Option<WebBootRelease>,
    pub dismissed: Option<serde_json::Value>,
}


// source: packages/client/modules/src/client/synced-config.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RefPort {

}

// omitted interface member MethodSignature set
// omitted interface member MethodSignature notify


// source: packages/client/modules/src/client/synced-config.ts
#[derive(Clone, Debug, Default)]
pub struct SyncedConfigReference<T> {
    pub value: VolatileSnapshot<T>,
    pub listeners: serde_json::Value,
    pub get: serde_json::Value,
    pub get_snapshot: serde_json::Value,
    pub subscribe: serde_json::Value,
}


// source: packages/client/modules/src/client/synced-config.ts
#[derive(Clone, Debug, Default)]
pub struct SyncedConfigActivation {
    pub values: SyncedConfigValues,
    pub ports: serde_json::Value,
    pub refs: serde_json::Value,
    pub config: serde_json::Value,
}


// source: packages/client/modules/src/client/synced-config.ts
#[derive(Clone, Debug, Default)]
pub struct SyncedConfigEntry {
    pub values: SyncedConfigValues,
    pub current: Option<SyncedConfigActivation>,
}


// source: packages/client/modules/src/client/system.ts
#[derive(Clone, Debug, Default)]
pub struct ClientModuleSystem {
    pub version: serde_json::Value,
    pub manifest: BootManifest,
    pub entries: ClientEntries,
    pub load_cache: serde_json::Value,
    pub main_realm: MainScriptRealm,
    pub replaced: serde_json::Value,
    pub module_listeners: serde_json::Value,
    pub factories: serde_json::Value,
    pub bootstrap_ids: serde_json::Value,
    pub static_ids: serde_json::Value,
    pub pending_arrival: serde_json::Value,
    pub generations: serde_json::Value,
    pub reload_targets: serde_json::Value,
    pub materializing: serde_json::Value,
    pub graph_rows: serde_json::Value,
    pub resolve_asset: serde_json::Value,
    pub import_errors: serde_json::Value,
    pub failed_bundle_urls: serde_json::Value,
    pub executed_bundle_urls: serde_json::Value,
}


// source: packages/client/modules/src/config-projection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SchemaNode {
    pub r#type: String,
    pub meta: serde_json::Value,
    pub dict: Option<std::collections::HashMap<String, SchemaNode>>,
    pub inner: Option<SchemaNode>,
    pub list: Option<Vec<SchemaNode>>,
}


// source: packages/client/modules/src/config-sync.ts
#[derive(Clone, Debug, Default)]
pub struct SyncedConfigPublisher {
    pub values: serde_json::Value,
    pub defaults: serde_json::Value,
    pub rows: serde_json::Value,
    pub fibers: serde_json::Value,
    pub watches: serde_json::Value,
}


// source: packages/client/modules/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebBootRowFields {
    pub inject: Option<Vec<String>>,
    pub external: Vec<String>,
    pub immediately: bool,
}


// source: packages/client/modules/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ClientArtifactBaseline {
    pub path: String,
    #[serde(rename = "mtimeMs")]
    pub mtime_ms: f64,
    #[serde(rename = "ctimeMs")]
    pub ctime_ms: f64,
    pub size: f64,
}


// source: packages/client/modules/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PkgMeta {
    #[serde(rename = "clientPath")]
    pub client_path: String,
    #[serde(rename = "manifestPath")]
    pub manifest_path: String,
}


// source: packages/client/modules/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ResolvedPkgMeta {
    #[serde(rename = "packageName")]
    pub package_name: String,
    pub meta: PkgMeta,
}


// source: packages/client/modules/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ClientPackageSource {
    #[serde(rename = "loaderName")]
    pub loader_name: String,
    #[serde(rename = "baseUrl")]
    pub base_url: String,
    #[serde(rename = "sourceKey")]
    pub source_key: String,
}


// source: packages/client/modules/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct MissingClientBundleError {

}


// source: packages/client/modules/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct ClientPackageCompositionError {

}


// source: packages/client/modules/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebPluginRecord {
    pub entry: WebBootEntry,
    #[serde(rename = "loaderName")]
    pub loader_name: String,
    #[serde(rename = "sourceKey")]
    pub source_key: String,
    pub meta: PkgMeta,
    pub bundle: Buffer,
    pub baseline: ClientArtifactBaseline,
}


// source: packages/client/modules/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ComboResource {
    pub id: String,
    pub rev: String,
    #[serde(rename = "clientPath")]
    pub client_path: String,
    #[serde(rename = "fileName")]
    pub file_name: String,
    pub bundle: Buffer,
}


// source: packages/client/modules/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LazyResponse {
    #[serde(rename = "contentType")]
    pub content_type: String,
    pub body: serde_json::Value,
}


// source: packages/client/modules/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ComboArtifact {
    pub url: String,
    pub rev: String,
    pub entries: Vec<String>,
    #[serde(rename = "sourceMapUrl")]
    pub source_map_url: String,
    #[serde(rename = "scriptBody")]
    pub script_body: serde_json::Value,
    #[serde(rename = "sourceMapBody")]
    pub source_map_body: serde_json::Value,
}


// source: packages/client/modules/src/index.ts
pub type BatchArtifact = serde_json::Value;


// source: packages/client/modules/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PreparedSource {
    pub source: String,
    #[serde(rename = "fallbackSource")]
    pub fallback_source: String,
}


// source: packages/client/modules/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct ClientModuleRegistry {
    pub inject: serde_json::Value,
    pub release: WebBootRelease,
    pub table: serde_json::Value,
    pub sources: serde_json::Value,
    pub rebuild_listeners: serde_json::Value,
    pub graph_listeners: serde_json::Value,
    pub dirty: serde_json::Value,
    pub responses: serde_json::Value,
    pub batch_responses: serde_json::Value,
    pub previous_batch_responses: serde_json::Value,
    pub flush_queued: serde_json::Value,
    pub composed: WebBootGraph,
    pub synced_config: SyncedConfigPublisher,
    pub read_source_map: serde_json::Value,
}


// source: packages/client/product-analytics/src/client/index.ts
#[derive(Clone, Debug, Default)]
pub struct DesktopAnalytics {
    pub collecting: serde_json::Value,
    pub submit: serde_json::Value,
}


// source: packages/client/product-analytics/src/environment-query.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum MissingReason {
    #[serde(rename = "unavailable")]
    Unavailable,
    #[serde(rename = "invalid-value")]
    InvalidValue,
    #[serde(rename = "query-failed")]
    QueryFailed,
    #[serde(rename = "timeout")]
    Timeout,
    #[serde(rename = "output-limit")]
    OutputLimit,
    #[serde(rename = "unsupported")]
    Unsupported,
}


// source: packages/client/product-analytics/src/environment-query.ts
pub type QueryResult = serde_json::Value;


// source: packages/client/product-analytics/src/environment-query.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct QueryOptions {
    #[serde(rename = "timeoutMillis")]
    pub timeout_millis: f64,
    #[serde(rename = "maxOutputBytes")]
    pub max_output_bytes: f64,
    pub signal: AbortSignal,
}


// source: packages/client/product-analytics/src/environment.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct EnvironmentAttributes {
    pub os_name: String,
    pub os_version: Option<String>,
    pub os_version_full: Option<String>,
    pub os_build: Option<String>,
    pub os_arch: Option<String>,
    pub app_arch: String,
    pub cpu_model: Option<String>,
    pub cpu_logical_count: Option<f64>,
    pub cpu_physical_core_count: Option<f64>,
    pub memory_total_bytes: Option<f64>,
    pub missing_fields: Partial<std::collections::HashMap<EnvironmentField, MissingReason>>,
}


// source: packages/client/product-analytics/src/environment.ts
pub type EnvironmentField = Exclude<serde_json::Value, String>;


// source: packages/client/product-analytics/src/events.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ProductEventMap {
    pub desktop_app_launch: std::collections::HashMap<String, Never>,
    pub auth_page_view: std::collections::HashMap<String, Never>,
    pub auth_page_click: serde_json::Value,
    pub api_key_save_click: std::collections::HashMap<String, Never>,
    pub onboarding_page_view: serde_json::Value,
    pub onboarding_page_click: serde_json::Value,
    pub onboarding_popup_view: serde_json::Value,
    pub onboarding_popup_click: serde_json::Value,
    pub desktop_upgrade_click: std::collections::HashMap<String, Never>,
    pub desktop_upgrade_download_result: serde_json::Value,
    pub desktop_upgrade_install_restart_click: std::collections::HashMap<String, Never>,
    pub send_button_click: serde_json::Value,
    pub model_switch: serde_json::Value,
    pub thinking_level_switch: serde_json::Value,
    pub context_compression: serde_json::Value,
    pub branch_session_click: serde_json::Value,
    pub sidebar_menu_click: serde_json::Value,
    pub more_menu_item_click: serde_json::Value,
    pub agent_preset_switch: serde_json::Value,
    pub code_work_view_toggle: serde_json::Value,
    pub plugin_toggle: serde_json::Value,
    pub plugin_add_button_click: std::collections::HashMap<String, Never>,
    pub plugin_install_click: serde_json::Value,
    pub install_plugin_result: serde_json::Value,
    pub confirm_uninstall_plugin: serde_json::Value,
}


// source: packages/client/product-analytics/src/events.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum SidebarAnalyticsEntry {
    #[serde(rename = "new_session")]
    NewSession,
    #[serde(rename = "plugin")]
    Plugin,
    #[serde(rename = "cron")]
    Cron,
    #[serde(rename = "more")]
    More,
}


// source: packages/client/product-analytics/src/events.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum SidebarAnalyticsPosition {
    #[serde(rename = "sidebar")]
    Sidebar,
    #[serde(rename = "sidebar_more")]
    SidebarMore,
    #[serde(rename = "titlebar")]
    Titlebar,
}


// source: packages/client/product-analytics/src/events.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum EntryAnalyticsRegion {
    #[serde(rename = "sidebar")]
    Sidebar,
    #[serde(rename = "conversation")]
    Conversation,
    #[serde(rename = "rightbar")]
    Rightbar,
}


// source: packages/client/product-analytics/src/events.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum AnalyticsPreset {
    #[serde(rename = "creator")]
    Creator,
    #[serde(rename = "ptc")]
    Ptc,
    #[serde(rename = "minimal")]
    Minimal,
    #[serde(rename = "standard")]
    Standard,
}


// source: packages/client/product-analytics/src/events.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum OnboardingPage {
    #[serde(rename = "onboarding_welcome")]
    OnboardingWelcome,
    #[serde(rename = "onboarding_recharge")]
    OnboardingRecharge,
    #[serde(rename = "onboarding_use_case")]
    OnboardingUseCase,
    #[serde(rename = "onboarding_process")]
    OnboardingProcess,
}


// source: packages/client/product-analytics/src/events.ts
pub type ProductEvent = serde_json::Value;


// source: packages/client/product-analytics/src/events.ts
pub type TrackProductEvent = serde_json::Value;


// source: packages/client/product-analytics/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    pub enabled: Volatile<bool>,
    #[serde(rename = "appVersion")]
    pub app_version: Option<String>,
    #[serde(rename = "environmentQueryTimeoutMillis")]
    pub environment_query_timeout_millis: f64,
    #[serde(rename = "environmentQueryMaxOutputBytes")]
    pub environment_query_max_output_bytes: f64,
}


// source: packages/client/product-analytics/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct ProductAnalytics {
    pub inject: serde_json::Value,
    pub config: serde_json::Value,
    pub active: serde_json::Value,
    pub environment_lifetime: serde_json::Value,
    pub environment: Option<EnvironmentAttributes>,
    pub listeners: serde_json::Value,
}


// source: packages/client/remote-connection/src/anonymous/element.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PairingElement {

}

// omitted interface member MethodSignature connectedCallback
// omitted interface member MethodSignature disconnectedCallback


// source: packages/client/remote-connection/src/anonymous/locales.ts
pub type PairingLocaleKey = serde_json::Value;


// source: packages/client/remote-connection/src/anonymous/pairing.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PairingBrowser {
    pub request: serde_json::Value,
    pub navigate: serde_json::Value,
}


// source: packages/client/remote-connection/src/anonymous/pairing.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PairingRecovery {
    #[serde(rename = "requestTtlMs")]
    pub request_ttl_ms: f64,
    #[serde(rename = "pollIntervalMs")]
    pub poll_interval_ms: f64,
    #[serde(rename = "requestTimeoutMs")]
    pub request_timeout_ms: f64,
    #[serde(rename = "maxRetries")]
    pub max_retries: f64,
    #[serde(rename = "retryMaxDelayMs")]
    pub retry_max_delay_ms: f64,
}


// source: packages/client/remote-connection/src/anonymous/pairing.ts
pub type Styles = Readonly<std::collections::HashMap<String, Option<String>>>;


// source: packages/client/remote-connection/src/anonymous/pairing.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum State {
    #[serde(rename = "creating")]
    Creating,
    #[serde(rename = "waiting")]
    Waiting,
    #[serde(rename = "cancelling")]
    Cancelling,
    #[serde(rename = "replacing")]
    Replacing,
    #[serde(rename = "checking")]
    Checking,
    #[serde(rename = "denied")]
    Denied,
    #[serde(rename = "expired")]
    Expired,
    #[serde(rename = "cancelled")]
    Cancelled,
    #[serde(rename = "error")]
    Error,
}


// source: packages/client/remote-connection/src/anonymous/pairing.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum Operation {
    #[serde(rename = "request")]
    Request,
    #[serde(rename = "status")]
    Status,
    #[serde(rename = "cancel")]
    Cancel,
    #[serde(rename = "replace")]
    Replace,
    #[serde(rename = "check")]
    Check,
}


// source: packages/client/remote-connection/src/anonymous/pairing.ts
pub type Reply = serde_json::Value;


// source: packages/client/remote-connection/src/client/PairingRequests.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PairingInjected {
    pub hooks: serde_json::Value,
    pub decide: serde_json::Value,
    pub dismiss: serde_json::Value,
}


// source: packages/client/remote-connection/src/client/PairingRequests.tsx
pub type Face = serde_json::Value;


// source: packages/client/remote-connection/src/client/RemoteConnectionSection.tsx
pub type RemoteConnectionSectionProps = serde_json::Value;


// source: packages/client/remote-connection/src/client/RemoteConnectionSettings.tsx
pub type Props = serde_json::Value;


// source: packages/client/remote-connection/src/client/locales.ts
pub type RemoteConnectionLocaleKey = serde_json::Value;


// source: packages/client/remote-connection/src/client/login-link-controller.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LoginLinkState {
    pub url: Option<String>,
    pub phase: String,
    pub copied: bool,
    pub notice: Option<String>,
    pub sequence: f64,
}


// source: packages/client/remote-connection/src/client/login-link-controller.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LoginLinkFace {
    #[serde(rename = "copyLink")]
    pub copy_link: serde_json::Value,
    #[serde(rename = "reloadLink")]
    pub reload_link: serde_json::Value,
    #[serde(rename = "dismissCopyNotice")]
    pub dismiss_copy_notice: serde_json::Value,
    pub hooks: serde_json::Value,
}


// source: packages/client/remote-connection/src/client/login-link-controller.ts
#[derive(Clone, Debug, Default)]
pub struct LoginLinkController {
    pub store: serde_json::Value,
    pub live: serde_json::Value,
    pub loading: (),
    pub copying: (),
    pub read_generation: serde_json::Value,
    pub warning_generation: serde_json::Value,
    pub pending: serde_json::Value,
}


// source: packages/client/remote-connection/src/client/pairing-approval.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ApprovalState {
    pub available: bool,
    pub busy: bool,
    pub notice: Option<String>,
    pub sequence: f64,
}


// source: packages/client/remote-connection/src/client/pairing-approval.ts
#[derive(Clone, Debug, Default)]
pub struct PairingApproval {
    pub state: serde_json::Value,
    pub controller: Option<AbortController>,
}


// source: packages/client/remote-connection/src/client/pairing-locales.ts
pub type PairingLocaleKey = serde_json::Value;


// source: packages/client/remote-connection/src/client/remote-connection-controller.ts
pub type RemoteConnectionApi = serde_json::Value;


// source: packages/client/remote-connection/src/client/remote-connection-controller.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RemoteConnectionState {
    pub deployment: Option<RemoteConnectionStatus>,
    pub phase: String,
    pub ticket: Option<RemoteLoginTicket>,
    pub error: Option<String>,
    #[serde(rename = "remainingSeconds")]
    pub remaining_seconds: f64,
    #[serde(rename = "retainDetails")]
    pub retain_details: bool,
}


// source: packages/client/remote-connection/src/client/remote-connection-controller.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RemoteConnectionFace {
    pub create: serde_json::Value,
    pub cancel: serde_json::Value,
    pub reload: serde_json::Value,
    pub hooks: serde_json::Value,
}


// source: packages/client/remote-connection/src/client/remote-connection-controller.ts
#[derive(Clone, Debug, Default)]
pub struct RemoteConnectionController {
    pub store: serde_json::Value,
    pub pending: serde_json::Value,
    pub timer: Option<ReturnType<serde_json::Value>>,
    pub expiry_timer: Option<ReturnType<serde_json::Value>>,
    pub generation: serde_json::Value,
    pub deadline: serde_json::Value,
    pub live: serde_json::Value,
}


// source: packages/client/remote-connection/src/client/slots.ts
pub type RemoteConnectionContentProps = PropsRuntime<String>;


// source: packages/client/remote-connection/src/client/slots.ts
pub type RemoteConnectionExtensionProps = PropsRuntime<String>;


// source: packages/client/remote-connection/src/host-route.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LoginRoute {
    pub root: String,
    pub available: bool,
    pub consume: serde_json::Value,
    #[serde(rename = "issueCookie")]
    pub issue_cookie: Option<serde_json::Value>,
    pub signal: AbortSignal,
}


// source: packages/client/remote-connection/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    #[serde(rename = "cookieMaxAgeDays")]
    pub cookie_max_age_days: f64,
    #[serde(rename = "ticketLifetimeMs")]
    pub ticket_lifetime_ms: f64,
    #[serde(rename = "pollIntervalMs")]
    pub poll_interval_ms: f64,
    pub pairing: serde_json::Value,
}


// source: packages/client/remote-connection/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct RemoteConnection {
    pub inject: serde_json::Value,
    pub config: Z<serde_json::Value, Config>,
    pub tickets: serde_json::Value,
    pub pairing: PairingRequests,
    pub owner: Context,
    pub lifetime: serde_json::Value,
    pub pending: serde_json::Value,
    pub requests: serde_json::Value,
    pub disposed: serde_json::Value,
}


// source: packages/client/remote-connection/src/login-page.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AuthenticationPageOptions {
    #[serde(rename = "tokenLoginEnabled")]
    pub token_login_enabled: bool,
    #[serde(rename = "pairingEnabled")]
    pub pairing_enabled: Option<bool>,
}


// source: packages/client/remote-connection/src/login-tickets.ts
pub type Ticket = serde_json::Value;


// source: packages/client/remote-connection/src/login-tickets.ts
#[derive(Clone, Debug, Default)]
pub struct LoginTickets {
    pub ticket: Option<Ticket>,
}


// source: packages/client/remote-connection/src/pairing-requests.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PairingLimits {
    #[serde(rename = "requestTtlMs")]
    pub request_ttl_ms: f64,
    #[serde(rename = "maxRequests")]
    pub max_requests: f64,
    #[serde(rename = "requestIntervalMs")]
    pub request_interval_ms: f64,
    #[serde(rename = "pollIntervalMs")]
    pub poll_interval_ms: f64,
}


// source: packages/client/remote-connection/src/pairing-requests.ts
pub type RequestOutcome = serde_json::Value;


// source: packages/client/remote-connection/src/pairing-requests.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PairingRecord {
    pub id: PairingRequestId,
    pub code: String,
    pub secret: String,
    pub authority: String,
    #[serde(rename = "sourceIp")]
    pub source_ip: Option<String>,
    #[serde(rename = "expiresAt")]
    pub expires_at: f64,
    #[serde(rename = "nextPollAt")]
    pub next_poll_at: f64,
    pub outcome: RequestOutcome,
}


// source: packages/client/remote-connection/src/pairing-requests.ts
pub type PairingPoll = serde_json::Value;


// source: packages/client/remote-connection/src/pairing-requests.ts
#[derive(Clone, Debug, Default)]
pub struct PairingRequests {
    pub records: serde_json::Value,
    pub next_creation_at: serde_json::Value,
}


// source: packages/client/remote-connection/src/pairing-routes.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum Operation {
    #[serde(rename = "request")]
    Request,
    #[serde(rename = "status")]
    Status,
    #[serde(rename = "cancel")]
    Cancel,
}


// source: packages/client/remote-connection/src/pairing-routes.ts
pub type BodyResult = serde_json::Value;


// source: packages/client/remote-connection/src/pairing-types.ts
pub type PairingRequestId = String;


// source: packages/client/remote-connection/src/pairing-types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PairingCredential {
    pub id: PairingRequestId,
    pub secret: String,
}


// source: packages/client/remote-connection/src/pairing-types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PendingPairingRequest {
    pub id: PairingRequestId,
    pub code: String,
    pub authority: String,
    #[serde(rename = "sourceIp")]
    pub source_ip: Option<String>,
    #[serde(rename = "expiresInMs")]
    pub expires_in_ms: f64,
}


// source: packages/client/remote-connection/src/pairing-types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PairingTicket {
    #[serde(rename = "pollIntervalMs")]
    pub poll_interval_ms: f64,
}


// source: packages/client/remote-connection/src/pairing-types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum PairingDecision {
    #[serde(rename = "allow")]
    Allow,
    #[serde(rename = "deny")]
    Deny,
}


// source: packages/client/remote-connection/src/pairing-types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum PairingDecisionResult {
    #[serde(rename = "approved")]
    Approved,
    #[serde(rename = "denied")]
    Denied,
    #[serde(rename = "unavailable")]
    Unavailable,
}


// source: packages/client/remote-connection/src/pairing-types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PairingRequestsValue {
    pub requests: Vec<PendingPairingRequest>,
    #[serde(rename = "pollIntervalMs")]
    pub poll_interval_ms: f64,
}


// source: packages/client/remote-connection/src/pairing-types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum PairingStatus {
    #[serde(rename = "pending")]
    Pending,
    #[serde(rename = "denied")]
    Denied,
    #[serde(rename = "cancelled")]
    Cancelled,
    #[serde(rename = "expired")]
    Expired,
    #[serde(rename = "slow-down")]
    SlowDown,
    #[serde(rename = "completed")]
    Completed,
    #[serde(rename = "unavailable")]
    Unavailable,
}


// source: packages/client/remote-connection/src/remote-auth.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum AuthenticationErrorCode {
    #[serde(rename = "REMOTE_AUTH_CREDENTIAL_CORRUPT")]
    REMOTEAUTHCREDENTIALCORRUPT,
    #[serde(rename = "REMOTE_AUTH_CREDENTIAL_UNAVAILABLE")]
    REMOTEAUTHCREDENTIALUNAVAILABLE,
    #[serde(rename = "REMOTE_AUTH_CREDENTIAL_FAILED")]
    REMOTEAUTHCREDENTIALFAILED,
    #[serde(rename = "REMOTE_AUTH_INVALID_LIFETIME")]
    REMOTEAUTHINVALIDLIFETIME,
}


// source: packages/client/remote-connection/src/remote-auth.ts
#[derive(Clone, Debug, Default)]
pub struct RemoteAuthenticationError {

}


// source: packages/client/remote-connection/src/remote-auth.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CookiePayload {
    pub version: serde_json::Value,
    pub authority: String,
    #[serde(rename = "issuedAt")]
    pub issued_at: f64,
    #[serde(rename = "expiresAt")]
    pub expires_at: f64,
}


// source: packages/client/remote-connection/src/remote-auth.ts
#[derive(Clone, Debug, Default)]
pub struct RemoteBrowserAuth {

}


// source: packages/client/remote-connection/src/types.ts
pub type RemoteLoginId = String;


// source: packages/client/remote-connection/src/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum RemoteConnectionUnavailable {
    #[serde(rename = "unreachable-host")]
    UnreachableHost,
    #[serde(rename = "untrusted-host")]
    UntrustedHost,
}


// source: packages/client/remote-connection/src/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum RemoteLoginState {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "pending")]
    Pending,
    #[serde(rename = "used")]
    Used,
    #[serde(rename = "expired")]
    Expired,
    #[serde(rename = "cancelled")]
    Cancelled,
    #[serde(rename = "replaced")]
    Replaced,
}


// source: packages/client/remote-connection/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RemoteConnectionStatus {
    pub url: String,
    pub availability: serde_json::Value,
    #[serde(rename = "loginUrlAllowed")]
    pub login_url_allowed: bool,
    pub ticket: RemoteLoginState,
    #[serde(rename = "pollIntervalMs")]
    pub poll_interval_ms: f64,
}


// source: packages/client/remote-connection/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RemoteLoginTicket {
    pub id: RemoteLoginId,
    pub url: String,
    #[serde(rename = "lifetimeMs")]
    pub lifetime_ms: f64,
}


// source: packages/client/resources/src/client/contract.ts
pub type ResourceProtocol = Extract<serde_json::Value, String>;


// source: packages/client/resources/src/client/contract.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ResourceStatus {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "loading")]
    Loading,
    #[serde(rename = "live")]
    Live,
    #[serde(rename = "failed")]
    Failed,
}


// source: packages/client/resources/src/client/contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ResourceSnapshot<Value> {
    pub status: ResourceStatus,
    pub value: Option<Value>,
    pub failure: Option<RemoteFailure>,
}


// source: packages/client/resources/src/client/contract.ts
pub type UseResource = serde_json::Value;


// source: packages/client/resources/src/client/contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ResourceOpenContext {
    pub signal: AbortSignal,
}


// source: packages/client/resources/src/client/contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ResourceProvider<P> {
    pub protocol: P,
}

// omitted interface member MethodSignature open


// source: packages/client/resources/src/client/contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Resources {

}

// omitted interface member MethodSignature register
// omitted interface member MethodSignature pin
// omitted interface member MethodSignature source


// source: packages/client/resources/src/client/resources.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RuntimeProvider {
    pub protocol: String,
}

// omitted interface member MethodSignature open


// source: packages/client/resources/src/client/resources.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ResourceRecord {
    pub address: String,
    pub protocol: Option<String>,
    pub store: SnapshotStore<ResourceSnapshot<serde_json::Value>>,
    pub source: ObservableSnapshot<ResourceSnapshot<serde_json::Value>>,
    pub holders: f64,
    pub controller: Option<AbortController>,
}


// source: packages/client/resources/src/client/resources.ts
#[derive(Clone, Debug, Default)]
pub struct ResourceRegistry {
    pub providers: serde_json::Value,
    pub records: serde_json::Value,
}


// source: packages/client/script-realm-iframe/src/client/iframe.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct IFrameScriptRealmOptions {
    pub document: Document,
}


// source: packages/client/script-realm-iframe/src/client/iframe.ts
#[derive(Clone, Debug, Default)]
pub struct IFrameScriptRealm {
    pub id: ScriptRealmId,
    pub closed: serde_json::Value,
    pub disposal: (),
    pub pending: serde_json::Value,
    pub abort: serde_json::Value,
}


// source: packages/client/script-realm/src/client/index.ts
#[derive(Clone, Debug, Default)]
pub struct ScriptRealmError {
    pub stage: String,
    pub realm_id: ScriptRealmId,
    pub url: String,
}


// source: packages/client/script-realm/src/client/index.ts
#[derive(Clone, Debug, Default)]
pub struct ScriptRealmRegistry {
    pub factories: serde_json::Value,
}


// source: packages/client/script-realm/src/client/types.ts
pub type ScriptRealmId = String;


// source: packages/client/script-realm/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ScriptRealmScript {
    pub url: String,
}


// source: packages/client/script-realm/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ScriptRealm {
    pub id: ScriptRealmId,
}

// omitted interface member MethodSignature expose
// omitted interface member MethodSignature execute
// omitted interface member MethodSignature dispose


// source: packages/client/script-realm/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ScriptRealmCreateOptions {
    pub id: ScriptRealmId,
    pub signal: AbortSignal,
}


// source: packages/client/script-realm/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ScriptRealmFactory<R> {

}

// omitted interface member MethodSignature create


// source: packages/client/shortcuts/src/binding.ts
pub type ShortcutCommandId = String;


// source: packages/client/shortcuts/src/binding.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ShortcutPlatform {
    #[serde(rename = "macos")]
    Macos,
    #[serde(rename = "windows")]
    Windows,
    #[serde(rename = "linux")]
    Linux,
}


// source: packages/client/shortcuts/src/binding.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ShortcutRuntime {
    #[serde(rename = "desktop")]
    Desktop,
    #[serde(rename = "web")]
    Web,
}


// source: packages/client/shortcuts/src/binding.ts
pub type ShortcutProfile = serde_json::Value;


// source: packages/client/shortcuts/src/binding.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ShortcutModifier {
    #[serde(rename = "primary")]
    Primary,
    #[serde(rename = "control")]
    Control,
    #[serde(rename = "alt")]
    Alt,
    #[serde(rename = "shift")]
    Shift,
    #[serde(rename = "meta")]
    Meta,
}


// source: packages/client/shortcuts/src/binding.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShortcutBinding {
    pub code: String,
    #[serde(rename = "secondCode")]
    pub second_code: Option<String>,
    pub modifiers: Vec<ShortcutModifier>,
}


// source: packages/client/shortcuts/src/binding.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct NormalizedBinding {
    pub code: String,
    #[serde(rename = "secondCode")]
    pub second_code: Option<String>,
    pub modifiers: Vec<String>,
}


// source: packages/client/shortcuts/src/client/index.ts
#[derive(Clone, Debug, Default)]
pub struct ShortcutsService {
    pub inject: serde_json::Value,
    pub runtime: serde_json::Value,
    pub platform: serde_json::Value,
    pub catalog: serde_json::Value,
    pub config: serde_json::Value,
    pub fixed_catalog: serde_json::Value,
    pub stop_sequence: SyncedConfigRef<Option<f64>>,
    pub fixed_listeners: serde_json::Value,
    pub adapter: Option<DesktopShortcutsApi>,
    pub keyboard: Option<DesktopKeyboardApi>,
    pub active: serde_json::Value,
    pub connected: serde_json::Value,
    pub registry: ShortcutRegistry,
}


// source: packages/client/shortcuts/src/client/registry.ts
pub type ShortcutDispatch = serde_json::Value;


// source: packages/client/shortcuts/src/client/registry.ts
#[derive(Clone, Debug, Default)]
pub struct ShortcutRegistry {
    pub commands: serde_json::Value,
    pub fixed_commands: serde_json::Value,
    pub conflicts: serde_json::Value,
    pub bindings: serde_json::Value,
    pub state: serde_json::Value,
    pub catalog: serde_json::Value,
    pub config: serde_json::Value,
    pub fixed_catalog: serde_json::Value,
}


// source: packages/client/shortcuts/src/client/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ShortcutRegion {
    #[serde(rename = "page")]
    Page,
    #[serde(rename = "editable")]
    Editable,
    #[serde(rename = "terminal")]
    Terminal,
}


// source: packages/client/shortcuts/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShortcutContext {
    pub source: Option<String>,
    pub region: ShortcutRegion,
    pub modal: Option<String>,
    pub target: Option<Element>,
}


// source: packages/client/shortcuts/src/client/types.ts
pub type ShortcutResolution = serde_json::Value;


// source: packages/client/shortcuts/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShortcutCommand {
    pub id: ShortcutCommandId,
    pub label: serde_json::Value,
    pub aliases: Vec<String>,
    pub defaults: Readonly<Partial<std::collections::HashMap<ShortcutProfile, ShortcutBinding>>>,
    pub regions: Vec<ShortcutRegion>,
    pub modals: Vec<String>,
}

// omitted interface member MethodSignature resolve


// source: packages/client/shortcuts/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShortcutCatalogEntry {
    pub id: ShortcutCommandId,
    pub label: String,
    pub aliases: Vec<String>,
    pub keys: Vec<String>,
    pub aria: Option<String>,
    pub binding: Option<NormalizedBinding>,
    pub modified: bool,
    pub conflicts: Vec<ShortcutCommandId>,
    pub issue: Option<BindingIssue>,
}


// source: packages/client/shortcuts/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShortcutGesture {
    pub code: String,
    #[serde(rename = "secondCode")]
    pub second_code: Option<String>,
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
    pub repeat: bool,
    pub composing: bool,
    #[serde(rename = "defaultPrevented")]
    pub default_prevented: bool,
}


// source: packages/client/shortcuts/src/client/types.ts
pub type ShortcutFixedInput = serde_json::Value;


// source: packages/client/shortcuts/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShortcutFixedCommand {
    pub id: ShortcutCommandId,
    pub label: serde_json::Value,
    pub keys: Vec<String>,
    pub bindings: (ShortcutBinding, Vec<serde_json::Value>),
    pub group: String,
}


// source: packages/client/shortcuts/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShortcutFixedCatalogEntry {
    pub id: ShortcutCommandId,
    pub label: String,
    pub keys: Vec<String>,
    pub bindings: Vec<NormalizedBinding>,
    pub group: serde_json::Value,
}


// source: packages/client/shortcuts/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Shortcuts {
    pub runtime: ShortcutRuntime,
    pub platform: ShortcutPlatform,
    pub catalog: ObservableSnapshot<Vec<ShortcutCatalogEntry>>,
    pub config: ObservableSnapshot<ShortcutConfigSnapshot>,
    #[serde(rename = "fixedCatalog")]
    pub fixed_catalog: ObservableSnapshot<Vec<ShortcutFixedCatalogEntry>>,
    #[serde(rename = "stopSequenceMs")]
    pub stop_sequence_ms: f64,
}

// omitted interface member MethodSignature registerFixed
// omitted interface member MethodSignature observeFixedInput
// omitted interface member MethodSignature describeBinding
// omitted interface member MethodSignature edit
// omitted interface member MethodSignature recording
// omitted interface member MethodSignature closeWindow
// omitted interface member MethodSignature register


// source: packages/client/shortcuts/src/configuration.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShortcutDocument {
    #[serde(rename = "schemaVersion")]
    pub schema_version: serde_json::Value,
    pub profiles: Readonly<Partial<std::collections::HashMap<ShortcutProfile, Readonly<std::collections::HashMap<String, Option<ShortcutBinding>>>>>>,
}


// source: packages/client/shortcuts/src/configuration.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShortcutDefinition {
    pub id: ShortcutCommandId,
    pub defaults: Readonly<Partial<std::collections::HashMap<ShortcutProfile, ShortcutBinding>>>,
    pub fixed: Option<(ShortcutBinding, Vec<serde_json::Value>)>,
}


// source: packages/client/shortcuts/src/configuration.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum BindingIssue {
    #[serde(rename = "reserved")]
    Reserved,
    #[serde(rename = "unsupported-browser")]
    UnsupportedBrowser,
    #[serde(rename = "modifier-required")]
    ModifierRequired,
    #[serde(rename = "unsupported-key")]
    UnsupportedKey,
}


// source: packages/client/shortcuts/src/configuration.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct EffectiveShortcut {
    pub id: ShortcutCommandId,
    pub binding: Option<NormalizedBinding>,
    pub modified: bool,
    pub conflicts: Vec<ShortcutCommandId>,
    pub issue: Option<BindingIssue>,
}


// source: packages/client/shortcuts/src/configuration.ts
pub type ShortcutEdit = serde_json::Value;


// source: packages/client/shortcuts/src/index.ts
pub type Config = ShortcutsConfig;


// source: packages/client/shortcuts/src/native.ts
pub type DesktopShortcutInput = serde_json::Value;


// source: packages/client/shortcuts/src/native.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DesktopKeyboardApi {

}

// omitted interface member MethodSignature subscribe
// omitted interface member MethodSignature closeWindow


// source: packages/client/shortcuts/src/persistence.ts
pub type ShortcutRevision = String;


// source: packages/client/shortcuts/src/persistence.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShortcutConfigSnapshot {
    pub revision: ShortcutRevision,
    pub sequence: f64,
    pub document: ShortcutDocument,
    pub status: String,
    pub error: Option<String>,
    #[serde(rename = "usingDefaults")]
    pub using_defaults: bool,
}


// source: packages/client/shortcuts/src/persistence.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShortcutSaveResult {
    pub status: String,
    pub snapshot: ShortcutConfigSnapshot,
    pub issue: Option<BindingIssue>,
    pub conflicts: Option<Vec<ShortcutCommandId>>,
}


// source: packages/client/shortcuts/src/persistence.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShortcutStorage {

}

// omitted interface member MethodSignature read
// omitted interface member MethodSignature write


// source: packages/client/shortcuts/src/persistence.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DesktopShortcutsApi {

}

// omitted interface member MethodSignature get
// omitted interface member MethodSignature edit
// omitted interface member MethodSignature subscribe
// omitted interface member MethodSignature recording


// source: packages/client/shortcuts/src/persistence.ts
#[derive(Clone, Debug, Default)]
pub struct ShortcutPersistence {
    pub snapshot: serde_json::Value,
    pub raw: Option<String>,
    pub queue: serde_json::Value,
    pub definitions: Option<Vec<ShortcutDefinition>>,
    pub active: serde_json::Value,
}


// source: packages/client/shortcuts/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShortcutsConfig {
    #[serde(rename = "stopSequenceMs")]
    pub stop_sequence_ms: Volatile<f64>,
}


// source: packages/client/store/src/contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ObservableSnapshot<T> {

}

// omitted interface member MethodSignature getSnapshot
// omitted interface member MethodSignature subscribe


// source: packages/client/store/src/contract.ts
pub type SnapshotSelectorHook<T> = serde_json::Value;


// source: packages/client/store/src/contract.ts
pub type MaybeSnapshotSelectorHook<T> = Option<serde_json::Value>;


// source: packages/client/store/src/contract.ts
pub type ActionsDecl<T> = std::collections::HashMap<String, serde_json::Value>;


// source: packages/client/store/src/contract.ts
pub type BakedActions<T, A> = serde_json::Value;


// source: packages/client/store/src/contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StoreSpec<T, A> {
    pub init: serde_json::Value,
    pub persist: Option<String>,
    pub actions: A,
}


// source: packages/client/store/src/contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StoreInstance<T, A> {
    pub actions: BakedActions<T, A>,
}

// omitted interface member MethodSignature getSnapshot
// omitted interface member MethodSignature subscribe
// omitted interface member MethodSignature clearPersisted


// source: packages/client/store/src/contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StoreHandle<T, A> {
    pub spec: StoreSpec<T, A>,
}

// omitted interface member MethodSignature create


// source: packages/client/store/src/contract.ts
pub type StoreFactory = serde_json::Value;


// source: packages/client/store/src/contract.ts
pub type StoreDecl = serde_json::Value;


// source: packages/client/store/src/contract.ts
pub type HandleOf<H> = serde_json::Value;


// source: packages/client/store/src/contract.ts
pub type BoundActions<H> = serde_json::Value;


// source: packages/client/store/src/contract.ts
pub type PropsStore<H> = serde_json::Value;


// source: packages/client/store/src/contract.ts
pub type DefineStore = serde_json::Value;


// source: packages/client/store/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SnapshotStore<T> {

}

// omitted interface member MethodSignature update
// omitted interface member MethodSignature set


// source: packages/client/store/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct EngineStoreInstance<T, A> {
    pub store: SnapshotStore<T>,
}


// source: packages/client/store/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct EngineStoreHandle<T, A> {

}

// omitted interface member MethodSignature create


// source: packages/client/ui-account-notifications/src/client/AccountNotifications.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AccountNotificationsInjected {
    pub hooks: serde_json::Value,
    pub shown: serde_json::Value,
    #[serde(rename = "ctaClicked")]
    pub cta_clicked: serde_json::Value,
    pub dismiss: serde_json::Value,
}


// source: packages/client/ui-account-notifications/src/client/AccountNotifications.tsx
pub type AccountNotificationsProps = serde_json::Value;


// source: packages/client/ui-account-notifications/src/client/locales.ts
pub type NotificationKey = serde_json::Value;


// source: packages/client/ui-account-notifications/src/client/notification-controller.ts
pub type AccountNotice = AccountNotification;


// source: packages/client/ui-account-notifications/src/client/notification-controller.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct NotificationControllerOptions {
    #[serde(rename = "pollIntervalMs")]
    pub poll_interval_ms: serde_json::Value,
    pub locale: String,
    pub read: serde_json::Value,
    #[serde(rename = "readContent")]
    pub read_content: serde_json::Value,
    #[serde(rename = "reportEvent")]
    pub report_event: serde_json::Value,
    pub publish: serde_json::Value,
}


// source: packages/client/ui-account-notifications/src/client/notification-controller.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct NotificationController {

}

// omitted interface member MethodSignature begin
// omitted interface member MethodSignature end
// omitted interface member MethodSignature refresh
// omitted interface member MethodSignature setLocale
// omitted interface member MethodSignature shown
// omitted interface member MethodSignature ctaClicked
// omitted interface member MethodSignature dismiss


// source: packages/client/ui-account-notifications/src/client/notification-controller.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct NotificationPoll {
    #[serde(rename = "intervalMs")]
    pub interval_ms: Option<f64>,
    pub timer: Option<ReturnType<serde_json::Value>>,
}


// source: packages/client/ui-account-notifications/src/index.ts
pub type Config = AccountNotificationsConfig;


// source: packages/client/ui-account-notifications/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AccountNotificationsConfig {
    #[serde(rename = "notificationPollIntervalMs")]
    pub notification_poll_interval_ms: Volatile<f64>,
}


// source: packages/client/ui-action-cards/src/client/Card.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TailInjected {
    pub act: serde_json::Value,
    pub bind: serde_json::Value,
    pub hooks: serde_json::Value,
    #[serde(rename = "sessionId")]
    pub session_id: SessionId,
}


// source: packages/client/ui-action-cards/src/client/Card.tsx
pub type TailProps = serde_json::Value;


// source: packages/client/ui-action-cards/src/client/SettingsRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CardSettings {
    pub enabled: bool,
}


// source: packages/client/ui-action-cards/src/client/SettingsRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SettingsRowInjected {
    pub hooks: serde_json::Value,
}

// omitted interface member MethodSignature setEnabled


// source: packages/client/ui-action-cards/src/client/locales.ts
pub type ActionCardKey = serde_json::Value;


// source: packages/client/ui-action-cards/src/client/registry.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FoldedTextProps {
    pub text: String,
    #[serde(rename = "expandLabel")]
    pub expand_label: String,
    #[serde(rename = "collapseLabel")]
    pub collapse_label: String,
}


// source: packages/client/ui-action-cards/src/client/registry.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ActionCardBodyProps<N> {
    pub proposal: ActionCardProposal,
    pub decision: Option<ActionCardDecision>,
    #[serde(rename = "sessionId")]
    pub session_id: SessionId,
    pub summary: ReactNode,
    pub fallback: ReactNode,
    #[serde(rename = "Folded")]
    pub folded: ComponentType<FoldedTextProps>,
    pub act: serde_json::Value,
    pub t: TranslateNS<N>,
}


// source: packages/client/ui-action-cards/src/client/registry.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ActionCardDescriptor<N> {
    pub action: String,
    pub locale: N,
    #[serde(rename = "Body")]
    pub body: ComponentType<ActionCardBodyProps<N>>,
}


// source: packages/client/ui-action-cards/src/client/registry.ts
pub type ActionCardFrameProps = Omit<ActionCardBodyProps<Never>, String>;


// source: packages/client/ui-action-cards/src/client/registry.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RegisteredBody {
    pub locale: String,
    pub render: serde_json::Value,
}


// source: packages/client/ui-action-cards/src/client/registry.ts
#[derive(Clone, Debug, Default)]
pub struct ActionCardRegistry {
    pub bodies: std::collections::HashMap<String, RegisteredBody>,
    pub listeners: serde_json::Value,
    pub source: HostObservable<std::collections::HashMap<String, RegisteredBody>>,
}


// source: packages/client/ui-attachment/src/AttachmentRail.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AttachmentRailItem {
    pub id: String,
}


// source: packages/client/ui-attachment/src/AttachmentRail.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AttachmentRailLabels {
    pub group: String,
    #[serde(rename = "scrollLeft")]
    pub scroll_left: String,
    #[serde(rename = "scrollRight")]
    pub scroll_right: String,
}


// source: packages/client/ui-attachment/src/DropOverlay.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DropOverlayLabels {
    pub title: String,
    pub desc: Option<String>,
}


// source: packages/client/ui-attachment/src/FileCard.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FileCardLabels {
    pub label: String,
    pub remove: String,
    pub uploading: String,
    pub failed: String,
    pub retry: String,
}


// source: packages/client/ui-attachment/src/FileCard.tsx
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum FileCardState {
    #[serde(rename = "uploading")]
    Uploading,
    #[serde(rename = "ready")]
    Ready,
    #[serde(rename = "error")]
    Error,
}


// source: packages/client/ui-attachment/src/MessageImage.tsx
pub type ImageLoader = serde_json::Value;


// source: packages/client/ui-attachment/src/MessageImage.tsx
pub type MessageImageSpec = serde_json::Value;


// source: packages/client/ui-attachment/src/client/ComposerAttachments.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ComposerRailItem {
    pub attachment: ComposerAttachment,
}


// source: packages/client/ui-attachment/src/client/ComposerAttachments.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ComposerAttachmentsInjected {
    #[serde(rename = "readFileDrag")]
    pub read_file_drag: Option<serde_json::Value>,
}


// source: packages/client/ui-attachment/src/client/ComposerAttachments.tsx
pub type ComposerAttachmentsInput = Pick<ComposerAttachmentsProps, String>;


// source: packages/client/ui-attachment/src/client/MessageImages.tsx
pub type MessageImagesProps = serde_json::Value;


// source: packages/client/ui-attachment/src/client/index.ts
pub type MessageImagesInjected = serde_json::Value;


// source: packages/client/ui-brand-official/src/client/home-whale/PixelWhale.tsx
pub type PixelWhaleProps = serde_json::Value;


// source: packages/client/ui-brand-official/src/client/home-whale/artwork.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WhaleArtwork {
    #[serde(rename = "activeOpacity")]
    pub active_opacity: f64,
    #[serde(rename = "fontSize")]
    pub font_size: f64,
    pub phrases: Vec<String>,
    #[serde(rename = "frameRate")]
    pub frame_rate: f64,
    #[serde(rename = "rippleDurationMs")]
    pub ripple_duration_ms: f64,
}


// source: packages/client/ui-brand-official/src/client/home-whale/code-fill.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CodeFill {

}

// omitted interface member MethodSignature resize
// omitted interface member MethodSignature paint
// omitted interface member MethodSignature dispose


// source: packages/client/ui-brand-official/src/client/home-whale/renderer.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PixelWhaleHandle {
    pub play: serde_json::Value,
    pub dispose: serde_json::Value,
}


// source: packages/client/ui-commands/src/client/PopupSelectView.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PopupSelectInjected {
    pub popup: PopupSelectController,
}


// source: packages/client/ui-commands/src/client/PopupSelectView.tsx
pub type PopupSelectViewProps = serde_json::Value;


// source: packages/client/ui-commands/src/client/contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SelectConfirmation {
    pub title: String,
    pub description: String,
    #[serde(rename = "acknowledgeLabel")]
    pub acknowledge_label: String,
    #[serde(rename = "cancelLabel")]
    pub cancel_label: String,
    #[serde(rename = "confirmLabel")]
    pub confirm_label: String,
}


// source: packages/client/ui-commands/src/client/contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SelectOptionGroup {
    pub name: String,
    pub label: String,
}


// source: packages/client/ui-commands/src/client/contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SelectOption {
    pub id: String,
    pub label: String,
    pub badge: Option<String>,
    pub detail: Option<String>,
    pub group: Option<SelectOptionGroup>,
    pub active: Option<bool>,
    pub confirmation: Option<SelectConfirmation>,
}


// source: packages/client/ui-commands/src/client/contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PopupSearchLabels {
    pub placeholder: String,
    pub empty: String,
    #[serde(rename = "noResults")]
    pub no_results: String,
}


// source: packages/client/ui-commands/src/client/contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PopupSelectSpec {
    pub kind: String,
}

// omitted interface member MethodSignature searchLabels
// omitted interface member MethodSignature options
// omitted interface member MethodSignature onSelect


// source: packages/client/ui-commands/src/client/contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ActionSpec {
    pub kind: String,
}

// omitted interface member MethodSignature run


// source: packages/client/ui-commands/src/client/contract.ts
pub type CommandUiSpec = serde_json::Value;


// source: packages/client/ui-commands/src/client/contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CommandContribution {
    pub name: String,
    pub icon: Option<ComponentType<IconProps>>,
    pub ui: CommandUiSpec,
}

// omitted interface member MethodSignature label
// omitted interface member MethodSignature description
// omitted interface member MethodSignature available


// source: packages/client/ui-commands/src/client/contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CommandDecoration {
    pub name: String,
    pub ui: CommandUiSpec,
}

// omitted interface member MethodSignature available


// source: packages/client/ui-commands/src/client/contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CommandUiContract {

}

// omitted interface member MethodSignature register
// omitted interface member MethodSignature decorate
// omitted interface member MethodSignature dismiss
// omitted interface member MethodSignature popupFor


// source: packages/client/ui-commands/src/client/directory.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum DirectoryStatus {
    #[serde(rename = "cold")]
    Cold,
    #[serde(rename = "pending")]
    Pending,
    #[serde(rename = "ready")]
    Ready,
    #[serde(rename = "failed")]
    Failed,
}


// source: packages/client/ui-commands/src/client/directory.ts
pub type FetchCommands = serde_json::Value;


// source: packages/client/ui-commands/src/client/directory.ts
#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub state: DirectoryStatus,
    pub commands: Vec<CommandDescriptor>,
    pub epoch: serde_json::Value,
    pub last_error: serde_json::Value,
    pub waiters: Vec<serde_json::Value>,
}


// source: packages/client/ui-commands/src/client/directory.ts
#[derive(Clone, Debug, Default)]
pub struct CommandDirectory {
    pub entries: serde_json::Value,
}


// source: packages/client/ui-commands/src/client/locales.ts
pub type CommandKey = serde_json::Value;


// source: packages/client/ui-commands/src/client/option-groups.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct OptionGroup {
    pub group: Option<SelectOptionGroup>,
    pub rows: Vec<SelectOption>,
}


// source: packages/client/ui-commands/src/client/popup.ts
pub type TokenSegment = serde_json::Value;


// source: packages/client/ui-commands/src/client/popup.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PopupSpec<TCtx> {

}

// omitted interface member MethodSignature options
// omitted interface member MethodSignature onSelect


// source: packages/client/ui-commands/src/client/popup.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PopupSelectDeps {

}

// omitted interface member MethodSignature consume
// omitted interface member MethodSignature focusComposer


// source: packages/client/ui-commands/src/client/popup.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PopupState {
    pub open: bool,
    pub command: Option<String>,
    pub status: String,
    pub options: Vec<SelectOption>,
    pub search: String,
    #[serde(rename = "searchLabels")]
    pub search_labels: Option<PopupSearchLabels>,
    pub active: f64,
    pub submitting: bool,
    pub confirming: Option<SelectOption>,
    pub acknowledged: bool,
    pub error: Option<String>,
}


// source: packages/client/ui-commands/src/client/popup.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct OpenBinding<TCtx> {
    pub command: String,
    pub spec: PopupSpec<TCtx>,
    pub context: TCtx,
    pub segment: TokenSegment,
    pub abort: AbortController,
}


// source: packages/client/ui-commands/src/client/popup.ts
#[derive(Clone, Debug, Default)]
pub struct PopupSelectController<TCtx> {
    pub state: SnapshotStore<PopupState>,
    pub binding: Option<OpenBinding<TCtx>>,
}


// source: packages/client/ui-commands/src/client/presentation.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum MenuSection {
    #[serde(rename = "add")]
    Add,
    #[serde(rename = "commands")]
    Commands,
}


// source: packages/client/ui-commands/src/client/presentation.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HostFace {
    pub label: CommandKey,
    pub description: CommandKey,
    pub icon: ComponentType<IconProps>,
}


// source: packages/client/ui-commands/src/client/service.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LiveState {
    pub contributions: std::collections::HashMap<String, CommandContribution>,
    pub decorations: std::collections::HashMap<String, CommandDecoration>,
    pub popups: WeakMapWithValues<SessionBinding, PopupSelectController<ClientSessionContext>>,
}


// source: packages/client/ui-commands/src/client/service.ts
#[derive(Clone, Debug, Default)]
pub struct CommandUiRuntime {
    pub inject: serde_json::Value,
    pub directory: CommandDirectory,
    pub live: LiveState,
    pub t: TranslateNS<String>,
}


// source: packages/client/ui-connector-account/src/client/components.tsx
pub type FaceProps = serde_json::Value;


// source: packages/client/ui-connector-account/src/client/components.tsx
pub type BundleFaceProps = serde_json::Value;


// source: packages/client/ui-connector-account/src/client/locales.ts
pub type ConnectorAccountKey = serde_json::Value;


// source: packages/client/ui-connector-account/src/client/state.ts
#[derive(Clone, Debug, Default)]
pub struct BrowserAccounts {
    pub state: SnapshotStore<ConnectorAccountsState>,
    pub followed: serde_json::Value,
    pub seq: serde_json::Value,
    pub disposed: serde_json::Value,
    pub stream: RemoteStream<ConnectorAccountsView>,
    pub observing: (),
}


// source: packages/client/ui-connector-account/src/client/types.ts
pub type ConnectorAccountNotice = serde_json::Value;


// source: packages/client/ui-connector-account/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectorAccountsState {
    pub accounts: std::collections::HashMap<String, ConnectorAccountEntry>,
    pub linked: bool,
    pub notice: Option<ConnectorAccountNotice>,
}


// source: packages/client/ui-connector-account/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectorAccountFace {
    pub hooks: serde_json::Value,
    pub start: serde_json::Value,
    pub cancel: serde_json::Value,
    #[serde(rename = "resolveText")]
    pub resolve_text: serde_json::Value,
    pub follow: serde_json::Value,
    pub failed: serde_json::Value,
    #[serde(rename = "dismissNotice")]
    pub dismiss_notice: serde_json::Value,
}


// source: packages/client/ui-connector-account/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectorBundleAccountFace {
    pub account: String,
}


// source: packages/client/ui-connector-account/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Registered {
    #[serde(rename = "packageName")]
    pub package_name: Option<String>,
    pub entry: serde_json::Value,
    pub refresh: serde_json::Value,
    pub start: serde_json::Value,
    pub cancel: serde_json::Value,
}


// source: packages/client/ui-connector-account/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct ConnectorAccounts {
    pub accounts: serde_json::Value,
    pub listeners: serde_json::Value,
    pub lifetime: serde_json::Value,
    pub subscribers: serde_json::Value,
}


// source: packages/client/ui-connector-account/src/types.ts
pub type ConnectorOperationId = String;


// source: packages/client/ui-connector-account/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectorOperation<Kind, Phase> {
    pub id: ConnectorOperationId,
    pub kind: Kind,
    pub phase: Phase,
    pub cancellable: bool,
    #[serde(rename = "authorizationUrl")]
    pub authorization_url: Option<String>,
}


// source: packages/client/ui-connector-account/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectorOperationResult<Kind, Failure> {
    pub id: ConnectorOperationId,
    pub kind: Kind,
    pub outcome: String,
    pub failure: Option<Failure>,
}


// source: packages/client/ui-connector-account/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectorAccountView<Account, Kind, Phase, Failure> {
    pub account: Account,
    pub operation: Option<ConnectorOperation<Kind, Phase>>,
    pub result: Option<ConnectorOperationResult<Kind, Failure>>,
}


// source: packages/client/ui-connector-account/src/types.ts
pub type AnyConnectorAccountView = ConnectorAccountView<serde_json::Value, String, String>;


// source: packages/client/ui-connector-account/src/types.ts
pub type ConnectorOperationKindOf<View> = serde_json::Value;


// source: packages/client/ui-connector-account/src/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ConnectorAccountPhase {
    #[serde(rename = "checking")]
    Checking,
    #[serde(rename = "connecting")]
    Connecting,
    #[serde(rename = "connected")]
    Connected,
    #[serde(rename = "disconnected")]
    Disconnected,
    #[serde(rename = "unavailable")]
    Unavailable,
}


// source: packages/client/ui-connector-account/src/types.ts
pub type ConnectorAccountCommand = serde_json::Value;


// source: packages/client/ui-connector-account/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectorAccountConfirmation {
    pub title: LocalizedText,
    pub body: LocalizedText,
    pub label: LocalizedText,
}


// source: packages/client/ui-connector-account/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectorAccountButton {
    pub label: LocalizedText,
    pub command: ConnectorAccountCommand,
    pub variant: Option<String>,
    pub confirm: Option<ConnectorAccountConfirmation>,
}


// source: packages/client/ui-connector-account/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectorAccountNote {
    pub text: LocalizedText,
    pub button: Option<ConnectorAccountButton>,
}


// source: packages/client/ui-connector-account/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectorAccountFailure {
    pub text: LocalizedText,
    pub details: Option<Vec<String>>,
}


// source: packages/client/ui-connector-account/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectorAccountDisplay {
    pub phase: ConnectorAccountPhase,
    pub status: LocalizedText,
    pub badge: Option<LocalizedText>,
    pub buttons: Vec<ConnectorAccountButton>,
    pub connect: Option<Extract<ConnectorAccountCommand, serde_json::Value>>,
    pub detail: Option<LocalizedText>,
    pub notes: Vec<ConnectorAccountNote>,
    pub failure: Option<ConnectorAccountFailure>,
}


// source: packages/client/ui-connector-account/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectorAccountCopy {
    pub title: LocalizedText,
    pub hint: LocalizedText,
    pub activation: serde_json::Value,
}


// source: packages/client/ui-connector-account/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectorAccountEntry {
    pub key: String,
    #[serde(rename = "packageName")]
    pub package_name: Option<String>,
    pub copy: ConnectorAccountCopy,
    pub display: ConnectorAccountDisplay,
    pub operation: Option<serde_json::Value>,
    pub result: Option<serde_json::Value>,
}


// source: packages/client/ui-connector-account/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectorAccountsView {
    pub accounts: Vec<ConnectorAccountEntry>,
}


// source: packages/client/ui-connector-account/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectorAccountSource<View> {

}

// omitted interface member MethodSignature snapshot
// omitted interface member MethodSignature observe
// omitted interface member MethodSignature refresh
// omitted interface member MethodSignature start
// omitted interface member MethodSignature cancel


// source: packages/client/ui-connector-account/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectorAccountOperation<Kind> {
    pub kind: Kind,
    pub notice: Option<LocalizedText>,
}


// source: packages/client/ui-connector-account/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConnectorAccountRegistration<View> {
    pub key: String,
    #[serde(rename = "packageName")]
    pub package_name: Option<String>,
    pub source: ConnectorAccountSource<View>,
    pub operations: Vec<ConnectorAccountOperation<ConnectorOperationKindOf<View>>>,
    pub copy: ConnectorAccountCopy,
    pub present: serde_json::Value,
}


// source: packages/client/ui-context-menu/src/client/Button.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ContextMenuButtonInjected {
    pub hooks: serde_json::Value,
    pub toggle: serde_json::Value,
}


// source: packages/client/ui-context-menu/src/client/View.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MenuOverlayInjected {
    pub hooks: serde_json::Value,
    pub close: serde_json::Value,
    #[serde(rename = "returnFocus")]
    pub return_focus: Option<serde_json::Value>,
    pub select: serde_json::Value,
}


// source: packages/client/ui-context-menu/src/client/View.tsx
pub type Props = serde_json::Value;


// source: packages/client/ui-context-menu/src/client/registry.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Provider {
    pub id: String,
    pub order: f64,
    pub kind: serde_json::Value,
    pub lifetime: AbortController,
}

// omitted interface member MethodSignature observe
// omitted interface member MethodSignature resolve


// source: packages/client/ui-context-menu/src/client/registry.ts
#[derive(Clone, Debug, Default)]
pub struct MenuRegistry {
    pub kinds_source: serde_json::Value,
    pub registered_kinds: ObservableSnapshot<Vec<serde_json::Value>>,
    pub providers: serde_json::Value,
    pub occurrences: serde_json::Value,
    pub disposed: serde_json::Value,
}


// source: packages/client/ui-context-menu/src/client/store.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Notice {
    pub id: f64,
    pub text: String,
    pub success: bool,
    pub action: Option<serde_json::Value>,
}


// source: packages/client/ui-context-menu/src/client/store.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MenuState {
    pub occurrence: f64,
    pub closing: bool,
    pub replacing: bool,
    pub target: Option<ContextMenuTarget>,
    pub point: MenuPoint,
    pub items: Vec<MenuActionView>,
    pub notice: Option<Notice>,
}


// source: packages/client/ui-context-menu/src/client/store.ts
pub type MenuActions = serde_json::Value;


// source: packages/client/ui-context-menu/src/client/types.ts
pub type ContextMenuTriggerProps = Pick<HTMLAttributes<HTMLElement>, String>;


// source: packages/client/ui-context-menu/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ContextMenuBindings {
    #[serde(rename = "getTriggerProps")]
    pub get_trigger_props: serde_json::Value,
}


// source: packages/client/ui-context-menu/src/client/types.ts
pub type UseContextMenu = serde_json::Value;


// source: packages/client/ui-context-menu/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ContextMenuTargetMap {
    pub session: serde_json::Value,
    pub file: serde_json::Value,
    pub directory: serde_json::Value,
    pub url: serde_json::Value,
    pub image: serde_json::Value,
    pub tab: serde_json::Value,
}


// source: packages/client/ui-context-menu/src/client/types.ts
pub type ContextMenuTarget = serde_json::Value;


// source: packages/client/ui-context-menu/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ContextMenuButtonProps {
    pub target: ContextMenuTarget,
    pub label: String,
    #[serde(rename = "className")]
    pub class_name: Option<String>,
    pub size: Option<String>,
}


// source: packages/client/ui-context-menu/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MenuPoint {
    pub x: f64,
    pub y: f64,
}


// source: packages/client/ui-context-menu/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ContextMenuIcon {
    pub key: String,
    pub src: Option<String>,
}


// source: packages/client/ui-context-menu/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MenuActionView {
    pub id: String,
    pub label: String,
    #[serde(rename = "commandId")]
    pub command_id: Option<ShortcutCommandId>,
    pub disabled: Option<bool>,
    pub icon: Option<ContextMenuIcon>,
    pub danger: Option<bool>,
    #[serde(rename = "separatorBefore")]
    pub separator_before: Option<bool>,
    #[serde(rename = "afterContent")]
    pub after_content: Option<bool>,
    pub children: Option<Vec<MenuActionView>>,
}


// source: packages/client/ui-context-menu/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MenuAction {
    pub children: Option<Vec<MenuAction>>,
    #[serde(rename = "failureLabel")]
    pub failure_label: Option<String>,
    pub run: Option<serde_json::Value>,
}


// source: packages/client/ui-context-menu/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MenuContribution<K> {
    pub id: String,
    pub target: K,
    pub order: f64,
}

// omitted interface member MethodSignature observe
// omitted interface member MethodSignature resolve


// source: packages/client/ui-context-menu/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MenuResolution {
    pub source: ObservableSnapshot<Vec<MenuActionView>>,
    pub ready: (),
}

// omitted interface member MethodSignature select
// omitted interface member MethodSignature dispose


// source: packages/client/ui-context-menu/src/client/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ContextMenus {
    pub active: ObservableSnapshot<Option<ContextMenuTarget>>,
    #[serde(rename = "registeredKinds")]
    pub registered_kinds: ObservableSnapshot<Vec<serde_json::Value>>,
}

// omitted interface member MethodSignature register
// omitted interface member MethodSignature open
// omitted interface member MethodSignature resolve
// omitted interface member MethodSignature close
// omitted interface member MethodSignature notify


// source: packages/client/ui-context-menu/src/index.ts
pub type Config = ContextMenuConfig;


// source: packages/client/ui-context-menu/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ContextMenuConfig {
    #[serde(rename = "resolutionTimeoutMs")]
    pub resolution_timeout_ms: Volatile<f64>,
}


// source: packages/client/ui-creation-recommendations/src/client/Card.tsx
pub type PageCardProps = serde_json::Value;


// source: packages/client/ui-creation-recommendations/src/client/Card.tsx
pub type LocationChoice = serde_json::Value;


// source: packages/client/ui-creation-recommendations/src/client/Card.tsx
pub type CardVerb = serde_json::Value;


// source: packages/client/ui-creation-recommendations/src/client/locales.ts
pub type RecommendationKey = serde_json::Value;


// source: packages/client/ui-directory-picker-browse/src/client/DirectoryBrowser.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DirectoryBrowserProps {
    pub open: bool,
    #[serde(rename = "listDirectory")]
    pub list_directory: serde_json::Value,
    #[serde(rename = "createDirectory")]
    pub create_directory: serde_json::Value,
    #[serde(rename = "onOpen")]
    pub on_open: serde_json::Value,
    #[serde(rename = "onClose")]
    pub on_close: serde_json::Value,
    pub busy: bool,
    pub t: Translate,
}


// source: packages/client/ui-directory-picker-browse/src/client/DirectoryBrowser.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ScannedDirectory {
    pub directory: String,
    pub landed: String,
}


// source: packages/client/ui-directory-picker-browse/src/client/flow.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct BrowseFlowInjected {
    #[serde(rename = "listDirectory")]
    pub list_directory: serde_json::Value,
    #[serde(rename = "createDirectory")]
    pub create_directory: serde_json::Value,
    pub t: Translate,
}


// source: packages/client/ui-directory-picker-native/src/client/flow.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct NativeFlowInjected {
    pub pick: serde_json::Value,
}


// source: packages/client/ui-dockkit/src/components/DockSurface.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DockSurfaceProps {
    pub state: LayoutState,
    #[serde(rename = "canSplit")]
    pub can_split: bool,
    #[serde(rename = "hideSplitWhenBlocked")]
    pub hide_split_when_blocked: Option<bool>,
    #[serde(rename = "dropZones")]
    pub drop_zones: Option<String>,
    #[serde(rename = "minPaneFraction")]
    pub min_pane_fraction: Option<f64>,
    #[serde(rename = "canAddTab")]
    pub can_add_tab: Option<serde_json::Value>,
    #[serde(rename = "canCloseTab")]
    pub can_close_tab: Option<serde_json::Value>,
    pub intents: DockIntents,
    pub labels: DockLabels,
    #[serde(rename = "renderTab")]
    pub render_tab: TabRenderer,
    #[serde(rename = "renderTabTitle")]
    pub render_tab_title: Option<TabRenderer>,
    #[serde(rename = "tabMenuOpen")]
    pub tab_menu_open: Option<bool>,
    #[serde(rename = "getTabTriggerProps")]
    pub get_tab_trigger_props: Option<serde_json::Value>,
    #[serde(rename = "renderTabMenuItems")]
    pub render_tab_menu_items: Option<TabMenuExtras>,
    pub chrome: Option<ReactNode>,
    #[serde(rename = "onRoom")]
    pub on_room: Option<serde_json::Value>,
}


// source: packages/client/ui-dockkit/src/components/DockSurface.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DividerDrag {
    #[serde(rename = "splitId")]
    pub split_id: SplitId,
    pub index: f64,
    pub axis: String,
    pub origin: f64,
    pub extent: f64,
    pub sizes: Vec<f64>,
}


// source: packages/client/ui-dockkit/src/components/DockSurface.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Preview {
    #[serde(rename = "draggingTabId")]
    pub dragging_tab_id: Option<TabId>,
    #[serde(rename = "dropTarget")]
    pub drop_target: Option<DropTarget>,
    pub sizes: Option<SizePreview>,
}


// source: packages/client/ui-dockkit/src/components/DockSurface.tsx
pub type DockLayoutProps = serde_json::Value;


// source: packages/client/ui-dockkit/src/components/FloatLayer.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FloatLayerProps {
    pub state: LayoutState,
    pub intents: DockIntents,
    pub labels: DockLabels,
    #[serde(rename = "renderTab")]
    pub render_tab: TabRenderer,
    #[serde(rename = "canCloseTab")]
    pub can_close_tab: Option<serde_json::Value>,
    #[serde(rename = "renderTabTitle")]
    pub render_tab_title: Option<TabRenderer>,
}


// source: packages/client/ui-dockkit/src/components/FloatLayer.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FloatDrag {
    pub mode: String,
    #[serde(rename = "originX")]
    pub origin_x: f64,
    #[serde(rename = "originY")]
    pub origin_y: f64,
    pub rect: FloatRect,
}


// source: packages/client/ui-dockkit/src/components/FloatLayer.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DrawnSample {
    pub t: f64,
    pub x: f64,
    pub y: f64,
}


// source: packages/client/ui-dockkit/src/components/FloatLayer.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Settling {
    #[serde(rename = "paneId")]
    pub pane_id: PaneId,
    pub target: FloatRect,
    pub started: f64,
    pub x: SpringAxis,
    pub y: SpringAxis,
    pub last: f64,
    pub frame: f64,
}


// source: packages/client/ui-dockkit/src/components/PaneTree.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SizePreview {
    #[serde(rename = "splitId")]
    pub split_id: SplitId,
    pub sizes: Vec<f64>,
}


// source: packages/client/ui-dockkit/src/components/PaneTree.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PaneTreeProps {
    pub state: LayoutState,
    #[serde(rename = "nodeId")]
    pub node_id: NodeId,
    pub callbacks: PaneCallbacks,
    pub preview: Option<SizePreview>,
}


// source: packages/client/ui-dockkit/src/components/TabLayout.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TabRetention {
    #[serde(rename = "keepMounted")]
    pub keep_mounted: Option<serde_json::Value>,
    pub active: Option<bool>,
}


// source: packages/client/ui-dockkit/src/components/TabLayout.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LayoutProps {
    pub state: LayoutState,
    pub callbacks: PaneCallbacks,
    pub preview: Option<SizePreview>,
    pub intents: DockIntents,
}


// source: packages/client/ui-dockkit/src/components/TabLayout.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TabHostProps {
    pub tab: TabRecord,
    pub pane: PaneNode,
    pub column: f64,
    pub floats: ReturnType<serde_json::Value>,
    #[serde(rename = "focusRequest")]
    pub focus_request: MutableRefObject<Option<serde_json::Value>>,
    pub offsets: std::collections::HashMap<PaneId, f64>,
}


// source: packages/client/ui-dockkit/src/components/TabMenu.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TabMenuProps {
    pub labels: DockLabels,
    pub anchor: HTMLElement,
    #[serde(rename = "onClose")]
    pub on_close: Option<serde_json::Value>,
    #[serde(rename = "onDismiss")]
    pub on_dismiss: serde_json::Value,
    pub extras: ReactNode,
}


// source: packages/client/ui-dockkit/src/components/TabPanel.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TabPanelProps {
    pub state: LayoutState,
    pub pane: PaneNode,
    pub callbacks: PaneCallbacks,
}


// source: packages/client/ui-dockkit/src/components/TabPanel.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TabStripProps {
    pub offsets: Option<std::collections::HashMap<PaneId, f64>>,
}


// source: packages/client/ui-dockkit/src/components/pointer.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PointerFollowers {
    pub r#move: serde_json::Value,
    pub up: serde_json::Value,
    pub cancel: serde_json::Value,
}


// source: packages/client/ui-dockkit/src/components/pointer.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GestureFollowers {
    pub r#move: serde_json::Value,
    pub up: serde_json::Value,
}


// source: packages/client/ui-dockkit/src/components/pointer.ts
pub type BeginGesture = serde_json::Value;


// source: packages/client/ui-dockkit/src/components/render.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum SplitBlock {
    #[serde(rename = "budget")]
    Budget,
    #[serde(rename = "width")]
    Width,
}


// source: packages/client/ui-dockkit/src/components/render.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PaneCallbacks {
    #[serde(rename = "onFocusTab")]
    pub on_focus_tab: serde_json::Value,
    #[serde(rename = "onFocusPane")]
    pub on_focus_pane: serde_json::Value,
    #[serde(rename = "onSplitPane")]
    pub on_split_pane: serde_json::Value,
    #[serde(rename = "onAddTab")]
    pub on_add_tab: serde_json::Value,
    #[serde(rename = "onCloseTab")]
    pub on_close_tab: serde_json::Value,
    #[serde(rename = "onTabPressed")]
    pub on_tab_pressed: serde_json::Value,
    #[serde(rename = "onDividerPressed")]
    pub on_divider_pressed: serde_json::Value,
    #[serde(rename = "splitBlock")]
    pub split_block: Option<serde_json::Value>,
    #[serde(rename = "hideSplitWhenBlocked")]
    pub hide_split_when_blocked: Option<bool>,
    #[serde(rename = "canAddTab")]
    pub can_add_tab: serde_json::Value,
    #[serde(rename = "canCloseTab")]
    pub can_close_tab: serde_json::Value,
    #[serde(rename = "dropTarget")]
    pub drop_target: Option<DropTarget>,
    #[serde(rename = "horizontalDrops")]
    pub horizontal_drops: Option<bool>,
    #[serde(rename = "draggingTabId")]
    pub dragging_tab_id: Option<TabId>,
    pub labels: DockLabels,
    #[serde(rename = "renderTab")]
    pub render_tab: TabRenderer,
    #[serde(rename = "renderTabTitle")]
    pub render_tab_title: Option<TabRenderer>,
    #[serde(rename = "tabMenuOpen")]
    pub tab_menu_open: Option<bool>,
    #[serde(rename = "getTabTriggerProps")]
    pub get_tab_trigger_props: Option<serde_json::Value>,
    #[serde(rename = "renderTabMenuItems")]
    pub render_tab_menu_items: Option<TabMenuExtras>,
    #[serde(rename = "chromePaneId")]
    pub chrome_pane_id: PaneId,
    pub chrome: ReactNode,
}


// source: packages/client/ui-dockkit/src/contract/adapter.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DockLabels {
    #[serde(rename = "emptyPane")]
    pub empty_pane: String,
    #[serde(rename = "splitPane")]
    pub split_pane: String,
    #[serde(rename = "splitPaneShortcut")]
    pub split_pane_shortcut: Option<String>,
    #[serde(rename = "splitPaneKeys")]
    pub split_pane_keys: Option<Vec<String>>,
    #[serde(rename = "splitPaneDisabled")]
    pub split_pane_disabled: String,
    #[serde(rename = "splitPaneNarrow")]
    pub split_pane_narrow: String,
    #[serde(rename = "closeTab")]
    pub close_tab: String,
    #[serde(rename = "closeTabShortcut")]
    pub close_tab_shortcut: Option<String>,
    #[serde(rename = "closeTabKeys")]
    pub close_tab_keys: Option<Vec<String>>,
    #[serde(rename = "addTab")]
    pub add_tab: String,
    #[serde(rename = "dockFloat")]
    pub dock_float: String,
    #[serde(rename = "closeFloat")]
    pub close_float: String,
    #[serde(rename = "dropZone")]
    pub drop_zone: Readonly<std::collections::HashMap<DockZone, String>>,
}


// source: packages/client/ui-dockkit/src/contract/adapter.ts
pub type TabRenderer = serde_json::Value;


// source: packages/client/ui-dockkit/src/contract/adapter.ts
pub type TabMenuExtras = serde_json::Value;


// source: packages/client/ui-dockkit/src/contract/adapter.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DockIntents {
    #[serde(rename = "focusTab")]
    pub focus_tab: serde_json::Value,
    #[serde(rename = "focusPane")]
    pub focus_pane: serde_json::Value,
    #[serde(rename = "splitPane")]
    pub split_pane: serde_json::Value,
    #[serde(rename = "addTab")]
    pub add_tab: serde_json::Value,
    #[serde(rename = "closeTab")]
    pub close_tab: serde_json::Value,
    #[serde(rename = "duplicateTab")]
    pub duplicate_tab: serde_json::Value,
    #[serde(rename = "floatTab")]
    pub float_tab: serde_json::Value,
    #[serde(rename = "unfloatPane")]
    pub unfloat_pane: serde_json::Value,
    #[serde(rename = "placeTab")]
    pub place_tab: serde_json::Value,
    #[serde(rename = "dropTab")]
    pub drop_tab: serde_json::Value,
    #[serde(rename = "moveFloat")]
    pub move_float: serde_json::Value,
    #[serde(rename = "resizeFloat")]
    pub resize_float: serde_json::Value,
    #[serde(rename = "resizeSplit")]
    pub resize_split: serde_json::Value,
}


// source: packages/client/ui-dockkit/src/contract/types.ts
pub type PaneId = String;


// source: packages/client/ui-dockkit/src/contract/types.ts
pub type SplitId = String;


// source: packages/client/ui-dockkit/src/contract/types.ts
pub type NodeId = serde_json::Value;


// source: packages/client/ui-dockkit/src/contract/types.ts
pub type TabId = String;


// source: packages/client/ui-dockkit/src/contract/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum SplitAxis {
    #[serde(rename = "row")]
    Row,
    #[serde(rename = "column")]
    Column,
}


// source: packages/client/ui-dockkit/src/contract/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum SplitDirection {
    #[serde(rename = "before")]
    Before,
    #[serde(rename = "after")]
    After,
}


// source: packages/client/ui-dockkit/src/contract/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum DockZone {
    #[serde(rename = "center")]
    Center,
    #[serde(rename = "top")]
    Top,
    #[serde(rename = "right")]
    Right,
    #[serde(rename = "bottom")]
    Bottom,
    #[serde(rename = "left")]
    Left,
}


// source: packages/client/ui-dockkit/src/contract/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum DockMode {
    #[serde(rename = "push")]
    Push,
    #[serde(rename = "fullscreen")]
    Fullscreen,
}


// source: packages/client/ui-dockkit/src/contract/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FloatRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}


// source: packages/client/ui-dockkit/src/contract/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SplitNode {
    pub kind: String,
    pub id: SplitId,
    pub axis: SplitAxis,
    pub children: Vec<NodeId>,
    pub sizes: Vec<f64>,
}


// source: packages/client/ui-dockkit/src/contract/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum PaneHost {
    #[serde(rename = "dock")]
    Dock,
    #[serde(rename = "float")]
    Float,
}


// source: packages/client/ui-dockkit/src/contract/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PaneNode {
    pub kind: String,
    pub id: PaneId,
    pub host: PaneHost,
    pub tabs: Vec<TabId>,
    #[serde(rename = "activeTabId")]
    pub active_tab_id: Option<TabId>,
    pub rect: Option<FloatRect>,
}


// source: packages/client/ui-dockkit/src/contract/types.ts
pub type LayoutNode = serde_json::Value;


// source: packages/client/ui-dockkit/src/contract/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TabRecord {
    pub id: TabId,
    pub kind: String,
    #[serde(rename = "contentId")]
    pub content_id: String,
    pub title: String,
}


// source: packages/client/ui-dockkit/src/contract/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LayoutState {
    pub nodes: Readonly<std::collections::HashMap<NodeId, LayoutNode>>,
    pub tabs: Readonly<std::collections::HashMap<TabId, TabRecord>>,
    #[serde(rename = "rootId")]
    pub root_id: NodeId,
    pub floats: Vec<PaneId>,
    #[serde(rename = "activePaneId")]
    pub active_pane_id: PaneId,
    pub expanded: bool,
    pub mode: DockMode,
}


// source: packages/client/ui-dockkit/src/contract/types.ts
pub type PaneAttachment = serde_json::Value;


// source: packages/client/ui-dockkit/src/contract/types.ts
pub type LayoutOp = serde_json::Value;


// source: packages/client/ui-dockkit/src/contract/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum FocusOpType {
    #[serde(rename = "focusTab")]
    FocusTab,
    #[serde(rename = "focusPane")]
    FocusPane,
    #[serde(rename = "restoreFocus")]
    RestoreFocus,
}


// source: packages/client/ui-dockkit/src/contract/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ApplyResult {
    pub state: LayoutState,
    pub inverse: Vec<LayoutOp>,
}


// source: packages/client/ui-dockkit/src/engine/controller.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DockSnapshot {
    pub state: LayoutState,
    #[serde(rename = "canUndo")]
    pub can_undo: bool,
    #[serde(rename = "canRedo")]
    pub can_redo: bool,
    #[serde(rename = "canSplit")]
    pub can_split: bool,
    #[serde(rename = "opCount")]
    pub op_count: f64,
    pub cursor: f64,
}


// source: packages/client/ui-dockkit/src/engine/controller.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DockControllerOptions {
    #[serde(rename = "makeInitialTab")]
    pub make_initial_tab: Option<TabFactory>,
    #[serde(rename = "makePaneTab")]
    pub make_pane_tab: Option<TabFactory>,
    pub mode: Option<DockMode>,
}


// source: packages/client/ui-dockkit/src/engine/controller.ts
#[derive(Clone, Debug, Default)]
pub struct DockController {
    pub minter: IdMinter,
    pub sequencer: Sequencer,
    pub listeners: serde_json::Value,
    pub make_pane_tab: Option<TabFactory>,
    pub snapshot: DockSnapshot,
    pub subscribe: serde_json::Value,
    pub get_snapshot: serde_json::Value,
}


// source: packages/client/ui-dockkit/src/engine/geometry.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}


// source: packages/client/ui-dockkit/src/engine/geometry.ts
pub type DropTarget = serde_json::Value;


// source: packages/client/ui-dockkit/src/engine/geometry.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PaneMeasure {
    pub pane: Rect,
    pub strip: Rect,
    #[serde(rename = "chipsWidth")]
    pub chips_width: f64,
    #[serde(rename = "fillWidth")]
    pub fill_width: f64,
    #[serde(rename = "splitControlWidth")]
    pub split_control_width: Option<f64>,
}


// source: packages/client/ui-dockkit/src/engine/geometry.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SplitMinimums {
    pub divider: f64,
    pub chip: f64,
    pub body: f64,
}


// source: packages/client/ui-dockkit/src/engine/geometry.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HalvesFit {
    pub row: bool,
    pub column: bool,
}


// source: packages/client/ui-dockkit/src/engine/geometry.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}


// source: packages/client/ui-dockkit/src/engine/geometry.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FloatBounds {
    pub top: f64,
    pub width: f64,
    pub height: f64,
}


// source: packages/client/ui-dockkit/src/engine/initial.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct IdMinter {
    pub next: Mint,
}


// source: packages/client/ui-dockkit/src/engine/initial.ts
pub type TabFactory = serde_json::Value;


// source: packages/client/ui-dockkit/src/engine/planner.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Mint {

}


// source: packages/client/ui-dockkit/src/engine/planner.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct OpenContentInput {
    #[serde(rename = "contentId")]
    pub content_id: String,
    pub title: String,
    pub kind: String,
    #[serde(rename = "paneId")]
    pub pane_id: Option<PaneId>,
    pub index: Option<f64>,
    #[serde(rename = "revealIfOpened")]
    pub reveal_if_opened: Option<bool>,
}


// source: packages/client/ui-dockkit/src/engine/planner.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PlannedTab {
    pub ops: Vec<LayoutOp>,
    #[serde(rename = "tabId")]
    pub tab_id: TabId,
}


// source: packages/client/ui-dockkit/src/engine/sequence.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HistoryEntry {
    pub ops: Vec<LayoutOp>,
    pub inverse: Vec<LayoutOp>,
}


// source: packages/client/ui-dockkit/src/engine/sequence.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct History {
    pub entries: Vec<HistoryEntry>,
    pub cursor: f64,
}


// source: packages/client/ui-dockkit/src/engine/sequence.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HistoryStep {
    pub history: History,
    pub state: LayoutState,
}


// source: packages/client/ui-dockkit/src/engine/sequence.ts
#[derive(Clone, Debug, Default)]
pub struct Sequencer {
    pub current: LayoutState,
    pub recorded: History,
}


// source: packages/client/ui-dockkit/src/engine/spring.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SpringAxis {
    pub position: f64,
    pub velocity: f64,
}


// source: packages/client/ui-entry-customization/src/client/EntryMenuContent.tsx
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum EntryRegion {
    #[serde(rename = "sidebar")]
    Sidebar,
    #[serde(rename = "conversation")]
    Conversation,
    #[serde(rename = "rightbar")]
    Rightbar,
}


// source: packages/client/ui-entry-customization/src/client/EntryMenuContent.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct EntryMenuInjected {
    pub region: EntryRegion,
    pub hooks: serde_json::Value,
    #[serde(rename = "browsePlugins")]
    pub browse_plugins: serde_json::Value,
    #[serde(rename = "createPlugin")]
    pub create_plugin: serde_json::Value,
}


// source: packages/client/ui-entry-customization/src/client/EntryMenuContent.tsx
pub type EntryMenuContentProps = serde_json::Value;


// source: packages/client/ui-goal/src/client/GoalBar.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GoalBarProps {
    pub goal: Option<GoalSnapshot>,
    pub activation: Option<GoalActivation>,
}


// source: packages/client/ui-goal/src/client/GoalBar.tsx
pub type GoalDockProps = serde_json::Value;


// source: packages/client/ui-goal/src/client/GoalCommandInputView.tsx
pub type GoalCommandInputViewProps = serde_json::Value;


// source: packages/client/ui-goal/src/client/activation-source.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GoalActivationDeps {
    pub projection: HostObservable<Option<GoalProjection>>,
    pub session: HostObservable<serde_json::Value>,
    #[serde(rename = "getGoal")]
    pub get_goal: serde_json::Value,
    #[serde(rename = "subscribeActivation")]
    pub subscribe_activation: serde_json::Value,
    #[serde(rename = "subscribeReset")]
    pub subscribe_reset: serde_json::Value,
}


// source: packages/client/ui-goal/src/client/goal-command-input.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GoalCommandInputData {
    #[serde(rename = "commandId")]
    pub command_id: CommandId,
    pub text: String,
    pub time: f64,
}


// source: packages/client/ui-goal/src/client/goal-command-input.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GoalCommandInputState {
    pub seq: f64,
}


// source: packages/client/ui-goal/src/client/locales.ts
pub type GoalKey = serde_json::Value;


// source: packages/client/ui-goal/src/client/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GoalLocalFailure {
    pub ok: bool,
    pub error: serde_json::Value,
}


// source: packages/client/ui-goal/src/client/slots.ts
pub type GoalActionResult = serde_json::Value;


// source: packages/client/ui-goal/src/client/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GoalActivationSnapshot {
    pub id: Option<GoalId>,
    pub revision: Option<f64>,
    pub activation: Option<GoalActivation>,
}


// source: packages/client/ui-goal/src/client/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GoalActivationInjected {
    pub hooks: serde_json::Value,
}


// source: packages/client/ui-goal/src/client/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GoalBarActions {
    #[serde(rename = "onEdit")]
    pub on_edit: serde_json::Value,
    #[serde(rename = "onPause")]
    pub on_pause: serde_json::Value,
    #[serde(rename = "onResume")]
    pub on_resume: serde_json::Value,
    #[serde(rename = "onClear")]
    pub on_clear: serde_json::Value,
}


// source: packages/client/ui-goal/src/client/slots.ts
pub type GoalBarInjected = serde_json::Value;


// source: packages/client/ui-input-trigger/src/client/MenuView.tsx
pub type MenuViewProps = serde_json::Value;


// source: packages/client/ui-input-trigger/src/client/contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InputTriggerServiceContract {

}

// omitted interface member MethodSignature registerSource
// omitted interface member MethodSignature sessionOf


// source: packages/client/ui-input-trigger/src/client/controller.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DismissedHit {
    pub trigger: String,
    pub query: String,
    pub quoted: bool,
    pub start: f64,
    pub end: f64,
}


// source: packages/client/ui-input-trigger/src/client/controller.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SourceRoster {

}

// omitted interface member MethodSignature sources
// omitted interface member MethodSignature all


// source: packages/client/ui-input-trigger/src/client/controller.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InputTriggerControllerDeps {
    pub actx: ClientContext,
    #[serde(rename = "sessionId")]
    pub session_id: SessionId,
    pub roster: SourceRoster,
}


// source: packages/client/ui-input-trigger/src/client/controller.ts
#[derive(Clone, Debug, Default)]
pub struct InputTriggerController {
    pub menu: SnapshotStore<MenuState>,
    pub launcher: SnapshotStore<Option<String>>,
    pub headers: SnapshotStore<std::collections::HashMap<String, Vec<InputTriggerCrumb>>>,
    pub lexicon: SnapshotStore<std::collections::HashMap<TriggerChar, Vec<String>>>,
    pub hit: Option<TriggerHit>,
    pub dismissed: Option<DismissedHit>,
    pub drilled: serde_json::Value,
    pub fetch: Option<AbortController>,
    pub disposed: serde_json::Value,
    pub lexicon_offs: serde_json::Value,
}


// source: packages/client/ui-input-trigger/src/client/locales.ts
pub type MenuKey = serde_json::Value;


// source: packages/client/ui-input-trigger/src/client/service.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LiveState {
    pub sources: Vec<InputTriggerSource>,
    pub controllers: WeakMapWithValues<SessionBinding, InputTriggerController>,
}


// source: packages/client/ui-input-trigger/src/client/service.ts
#[derive(Clone, Debug, Default)]
pub struct InputTriggerService {
    pub inject: serde_json::Value,
    pub live: LiveState,
}


// source: packages/client/ui-input-trigger/src/client/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MenuViewInjected {
    pub menu: SnapshotStore<MenuState>,
    pub headers: SnapshotStore<std::collections::HashMap<String, Vec<InputTriggerCrumb>>>,
    #[serde(rename = "onPick")]
    pub on_pick: serde_json::Value,
    #[serde(rename = "onHover")]
    pub on_hover: serde_json::Value,
    #[serde(rename = "onCrumb")]
    pub on_crumb: serde_json::Value,
    #[serde(rename = "onDismiss")]
    pub on_dismiss: serde_json::Value,
}


// source: packages/client/ui-input-trigger/src/core/contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TriggerHit {
    pub trigger: TriggerChar,
    pub query: String,
    pub quoted: bool,
    pub position: TriggerPosition,
    pub span: TokenSpan,
}


// source: packages/client/ui-input-trigger/src/core/contract.ts
pub type DetectTrigger = Option<serde_json::Value>;


// source: packages/client/ui-input-trigger/src/core/contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MenuState {
    pub open: bool,
    pub hit: Option<TriggerHit>,
    pub generation: f64,
    pub groups: Vec<serde_json::Value>,
    pub highlight: Option<serde_json::Value>,
}


// source: packages/client/ui-input-trigger/src/core/contract.ts
pub type MenuEvent = serde_json::Value;


// source: packages/client/ui-input-trigger/src/core/contract.ts
pub type MenuReduce = serde_json::Value;


// source: packages/client/ui-input-trigger/src/core/contract.ts
pub type ExactMatch = Option<serde_json::Value>;


// source: packages/client/ui-input-trigger/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ClientSessionContext {
    #[serde(rename = "sessionId")]
    pub session_id: SessionId,
}


// source: packages/client/ui-input-trigger/src/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum TriggerChar {
    #[serde(rename = "/")]
    Value,
    #[serde(rename = "@")]
    Value1,
}


// source: packages/client/ui-input-trigger/src/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum TriggerPosition {
    #[serde(rename = "leading")]
    Leading,
    #[serde(rename = "inline")]
    Inline,
}


// source: packages/client/ui-input-trigger/src/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum PickVia {
    #[serde(rename = "menu")]
    Menu,
    #[serde(rename = "space")]
    Space,
    #[serde(rename = "enter")]
    Enter,
}


// source: packages/client/ui-input-trigger/src/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum PickAction {
    #[serde(rename = "pick")]
    Pick,
    #[serde(rename = "drill")]
    Drill,
}


// source: packages/client/ui-input-trigger/src/types.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum InputTriggerCandidateIcon {
    #[serde(rename = "file")]
    File,
    #[serde(rename = "folder")]
    Folder,
    #[serde(rename = "session")]
    Session,
}


// source: packages/client/ui-input-trigger/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InputTriggerCandidate {
    pub name: String,
    pub label: Option<String>,
    pub description: Option<String>,
    pub icon: Option<serde_json::Value>,
    pub hint: Option<String>,
    pub section: Option<String>,
    pub value: Option<String>,
    pub drill: Option<bool>,
}


// source: packages/client/ui-input-trigger/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InputTriggerCrumb {
    pub label: String,
    pub value: String,
    pub current: Option<bool>,
}


// source: packages/client/ui-input-trigger/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HeaderRequest {
    pub query: String,
    pub quoted: Option<bool>,
    pub drilled: bool,
}


// source: packages/client/ui-input-trigger/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SubmitEnvelope {
    pub attachments: f64,
}


// source: packages/client/ui-input-trigger/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CandidateRequest {
    pub query: String,
    pub quoted: Option<bool>,
    pub position: TriggerPosition,
    pub drilled: bool,
    pub signal: AbortSignal,
}


// source: packages/client/ui-input-trigger/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InputTriggerPick {
    pub candidate: InputTriggerCandidate,
    pub session: ClientSessionContext,
    pub position: TriggerPosition,
    pub via: PickVia,
    pub action: PickAction,
    pub span: TokenSpan,
}


// source: packages/client/ui-input-trigger/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ReferenceCodec {

}

// omitted interface member MethodSignature clipboardText
// omitted interface member MethodSignature serialize


// source: packages/client/ui-input-trigger/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InputTriggerSource {
    pub trigger: TriggerChar,
    pub name: String,
    pub order: Option<f64>,
    #[serde(rename = "showGroupTitle")]
    pub show_group_title: Option<bool>,
    pub codec: Option<ReferenceCodec>,
}

// omitted interface member MethodSignature candidates
// omitted interface member MethodSignature header
// omitted interface member MethodSignature onPick
// omitted interface member MethodSignature matchSpace
// omitted interface member MethodSignature matchEnter
// omitted interface member MethodSignature matchClaim
// omitted interface member MethodSignature warm
// omitted interface member MethodSignature lexicon
// omitted interface member MethodSignature subscribeLexicon
// omitted interface member MethodSignature openReference


// source: packages/client/ui-input-trigger/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TriggerGuard {
    pub tier: String,
}


// source: packages/client/ui-layout/src/client/AppFrame.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AppFrameInjected {
    pub hooks: serde_json::Value,
}


// source: packages/client/ui-layout/src/client/AppFrame.tsx
pub type AppFrameProps = serde_json::Value;


// source: packages/client/ui-layout/src/client/DocumentTitle.tsx
pub type DocumentTitleProps = serde_json::Value;


// source: packages/client/ui-layout/src/client/columns.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Columns {
    pub sidebar: f64,
    pub center: f64,
    pub rightbar: f64,
}


// source: packages/client/ui-layout/src/client/index.ts
pub type UsePanelInfo = SnapshotSelectorHook<PanelInfo>;


// source: packages/client/ui-layout/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SidebarOwnerProps {
    pub collapsed: bool,
    pub width: f64,
    pub drawer: bool,
}


// source: packages/client/ui-layout/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RightbarOwnerProps {
    pub width: f64,
    #[serde(rename = "viewportWidth")]
    pub viewport_width: f64,
    #[serde(rename = "canShow")]
    pub can_show: bool,
}


// source: packages/client/ui-layout/src/client/service.ts
pub type MainPanelId = String;


// source: packages/client/ui-layout/src/client/service.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PanelInfo {
    #[serde(rename = "activePanelId")]
    pub active_panel_id: Option<MainPanelId>,
}


// source: packages/client/ui-layout/src/client/service.ts
pub type PanelActions = BoundActions<ReturnType<serde_json::Value>>;


// source: packages/client/ui-layout/src/client/service.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ILayout {
    #[serde(rename = "panelInfo")]
    pub panel_info: HostObservable<PanelInfo>,
}

// omitted interface member MethodSignature selectPanel
// omitted interface member MethodSignature beginNavigation
// omitted interface member MethodSignature toggleSidebar
// omitted interface member MethodSignature openRightbar
// omitted interface member MethodSignature closeRightbar


// source: packages/client/ui-layout/src/client/service.ts
#[derive(Clone, Debug, Default)]
pub struct LayoutController {
    pub navigation: serde_json::Value,
}


// source: packages/client/ui-layout/src/client/stores.ts
pub type LayoutState = serde_json::Value;


// source: packages/client/ui-layout/src/client/stores.ts
pub type LayoutInfo = serde_json::Value;


// source: packages/client/ui-layout/src/client/stores.ts
pub type LayoutActions = serde_json::Value;


// source: packages/client/ui-layout/src/client/theme-presenter.ts
#[derive(Clone, Debug, Default)]
pub struct ThemePresenter {
    pub applied_tokens: Vec<String>,
    pub theme_color_meta: HTMLMetaElement,
    pub style_observer: Option<MutationObserver>,
}


// source: packages/client/ui-model-selection/src/client/ModelSelect.tsx
pub type Pane = serde_json::Value;


// source: packages/client/ui-model-selection/src/client/ModelSelect.tsx
pub type DrilledPane = Exclude<Pane, serde_json::Value>;


// source: packages/client/ui-model-selection/src/client/ModelSelect.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct EffortChoice {
    pub key: String,
    pub effort: Option<String>,
    pub label: String,
}


// source: packages/client/ui-model-selection/src/client/catalog.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ModelCatalogState {
    pub value: Option<ModelCatalog>,
    pub status: String,
    pub error: Option<String>,
}


// source: packages/client/ui-model-selection/src/client/catalog.ts
#[derive(Clone, Debug, Default)]
pub struct ModelCatalogDirectory {
    pub store: SnapshotStore<ModelCatalogState>,
    pub reasoning: serde_json::Value,
    pub generation: serde_json::Value,
    pub inflight: Option<ModelCatalog>,
}


// source: packages/client/ui-model-selection/src/client/directory.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ModelDirectoryState {
    pub current: Option<ModelSelection>,
    #[serde(rename = "retainedEffort")]
    pub retained_effort: Option<String>,
    pub routable: Option<bool>,
    pub groups: Vec<ModelProviderGroup>,
    pub failures: Vec<ModelCatalogFailure>,
    pub status: String,
    pub pending: Option<ModelSelection>,
    pub error: Option<String>,
}


// source: packages/client/ui-model-selection/src/client/directory.ts
#[derive(Clone, Debug, Default)]
pub struct ModelDirectory {
    pub store: SnapshotStore<ModelDirectoryState>,
    pub generation: serde_json::Value,
    pub disposed: serde_json::Value,
    pub unsubscribe_catalog: serde_json::Value,
    pub unsubscribe_selection: serde_json::Value,
}


// source: packages/client/ui-model-selection/src/client/locales.ts
pub type ModelKey = serde_json::Value;


// source: packages/client/ui-model-selection/src/client/service.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LiveState {
    pub directories: WeakMapWithValues<SessionBinding, ModelDirectory>,
}


// source: packages/client/ui-model-selection/src/client/service.ts
#[derive(Clone, Debug, Default)]
pub struct ModelDirectoryResolver {
    pub inject: serde_json::Value,
    pub live: LiveState,
    pub catalog: ModelCatalogDirectory,
}


// source: packages/client/ui-model-selection/src/client/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ModelLabelOwner {
    pub provider: Pick<ModelProviderGroup, String>,
    pub model: ModelCatalogModel,
    pub placement: String,
    pub selected: bool,
}


// source: packages/client/ui-model-selection/src/client/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ModelMenuPaneRef {
    pub key: String,
    pub title: String,
}


// source: packages/client/ui-model-selection/src/client/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ModelMenuControls {
    pub locked: bool,
    pub dismiss: serde_json::Value,
    #[serde(rename = "reportFailure")]
    pub report_failure: serde_json::Value,
}


// source: packages/client/ui-model-selection/src/client/slots.ts
pub type ModelMenuOptions = serde_json::Value;


// source: packages/client/ui-model-selection/src/client/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ModelSelectInjected {
    pub available: bool,
    pub directory: SnapshotStore<ModelDirectoryState>,
    pub load: serde_json::Value,
    #[serde(rename = "resolveText")]
    pub resolve_text: serde_json::Value,
    pub select: serde_json::Value,
}


// source: packages/client/ui-permission-presets/src/client/PermissionRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PermissionRowInjected {
    pub hooks: serde_json::Value,
    pub load: serde_json::Value,
    pub select: serde_json::Value,
}


// source: packages/client/ui-permission-presets/src/client/PermissionRow.tsx
pub type PermissionRowProps = serde_json::Value;


// source: packages/client/ui-permission-presets/src/client/PermissionSelect.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PermissionSelectInjected {
    pub hooks: serde_json::Value,
    pub select: serde_json::Value,
}


// source: packages/client/ui-permission-presets/src/client/PermissionSelect.tsx
pub type PermissionSelectProps = serde_json::Value;


// source: packages/client/ui-permission-presets/src/client/catalog.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PermissionCatalogState {
    pub value: Option<PermissionCatalog>,
}


// source: packages/client/ui-permission-presets/src/client/catalog.ts
#[derive(Clone, Debug, Default)]
pub struct PermissionCatalogDirectory {
    pub store: SnapshotStore<PermissionCatalogState>,
    pub invalidations: SnapshotStore<serde_json::Value>,
    pub connection: ConnectionHandle,
    pub stop_catalog: serde_json::Value,
    pub stop_generation: serde_json::Value,
    pub generation_id: Option<f64>,
    pub initialized: serde_json::Value,
    pub epoch: serde_json::Value,
    pub pending: (),
    pub failure: serde_json::Value,
    pub disposed: serde_json::Value,
}


// source: packages/client/ui-permission-presets/src/client/locales.ts
pub type PermissionSettingsKey = serde_json::Value;


// source: packages/client/ui-permission-presets/src/client/locales.ts
pub type PermissionAccessKey = serde_json::Value;


// source: packages/client/ui-permission-presets/src/client/presentation.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum PermissionPresetLabelKey {
    #[serde(rename = "preset.readOnly")]
    PresetReadOnly,
    #[serde(rename = "preset.workspaceWrite")]
    PresetWorkspaceWrite,
    #[serde(rename = "preset.fullAccess")]
    PresetFullAccess,
}


// source: packages/client/ui-permission-presets/src/client/settings-store.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PermissionDefaultOption {
    pub id: String,
    pub label: String,
}


// source: packages/client/ui-permission-presets/src/client/settings-store.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PermissionSettingsState {
    pub status: String,
    pub error: Option<String>,
    pub writable: bool,
    #[serde(rename = "currentValue")]
    pub current_value: String,
    pub options: Vec<PermissionDefaultOption>,
    pub revision: f64,
}


// source: packages/client/ui-permission-presets/src/client/settings-store.ts
#[derive(Clone, Debug, Default)]
pub struct PermissionPresetSettingsController {
    pub store: SnapshotStore<PermissionSettingsState>,
    pub following: Option<serde_json::Value>,
    pub following_catalog: Option<serde_json::Value>,
    pub saving: serde_json::Value,
    pub disposed: serde_json::Value,
}


// source: packages/client/ui-plan/src/client/PlanCard.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PlanOpenInjected {
    #[serde(rename = "openPlan")]
    pub open_plan: serde_json::Value,
}


// source: packages/client/ui-plan/src/client/PlanCard.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PlanCardsInjected {
    #[serde(rename = "keyedHooks")]
    pub keyed_hooks: serde_json::Value,
}


// source: packages/client/ui-plan/src/client/PlanCard.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PlanReviewOpenInjected {
    #[serde(rename = "openReview")]
    pub open_review: serde_json::Value,
    pub hooks: serde_json::Value,
}


// source: packages/client/ui-plan/src/client/PlanModeControl.tsx
pub type PlanChipProps = serde_json::Value;


// source: packages/client/ui-plan/src/client/PlanPreview.tsx
pub type PlanPreviewProps = serde_json::Value;


// source: packages/client/ui-plan/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PlanChipInjected {
    #[serde(rename = "exitPlanMode")]
    pub exit_plan_mode: serde_json::Value,
}


// source: packages/client/ui-plan/src/client/locales.ts
pub type PlanKey = serde_json::Value;


// source: packages/client/ui-plan/src/client/plan.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PlanDocument {
    pub markdown: String,
    pub title: String,
}


// source: packages/client/ui-plan/src/client/plan.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SubmittedPlan {
    #[serde(rename = "callId")]
    pub call_id: ToolCallId,
}


// source: packages/client/ui-plan/src/client/plan.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PlanAddress {
    pub session: SessionAddress,
    #[serde(rename = "callId")]
    pub call_id: ToolCallId,
}


// source: packages/client/ui-plan/src/client/review-store.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PlanReviewState {
    pub opened: Partial<std::collections::HashMap<String, bool>>,
}


// source: packages/client/ui-plan/src/client/review-store.ts
pub type PlanReviewActions = serde_json::Value;


// source: packages/client/ui-primitives/src/AnimatedRows.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AnimatedRowsProps {
    pub children: ReactNode,
    #[serde(rename = "className")]
    pub class_name: String,
    pub role: Option<AriaRole>,
    pub label: Option<String>,
    #[serde(rename = "rowKeys")]
    pub row_keys: Vec<String>,
    pub ready: bool,
    #[serde(rename = "resetKey")]
    pub reset_key: String,
}


// source: packages/client/ui-primitives/src/AnimatedRows.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RowPosition {
    pub element: HTMLElement,
    pub rect: DOMRect,
    pub opacity: f64,
}


// source: packages/client/ui-primitives/src/AnimatedRows.tsx
pub type Viewport = Pick<DOMRect, String>;


// source: packages/client/ui-primitives/src/AnimatedRows.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RowSnapshot {
    pub viewport: Viewport,
    pub positions: std::collections::HashMap<String, RowPosition>,
    pub removed: std::collections::HashMap<String, RowPosition>,
}


// source: packages/client/ui-primitives/src/AnimatedRows.tsx
#[derive(Clone, Debug, Default)]
pub struct AnimatedRows {
    pub armed: serde_json::Value,
    pub list: serde_json::Value,
    pub overlay: serde_json::Value,
    pub movements: serde_json::Value,
    pub exits: serde_json::Value,
}


// source: packages/client/ui-primitives/src/BrandWordmark.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct BrandWordmarkProps {
    #[serde(rename = "includeMark")]
    pub include_mark: Option<bool>,
}


// source: packages/client/ui-primitives/src/Button.tsx
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ButtonVariant {
    #[serde(rename = "primary")]
    Primary,
    #[serde(rename = "ghost")]
    Ghost,
    #[serde(rename = "outline")]
    Outline,
    #[serde(rename = "toolbar")]
    Toolbar,
}


// source: packages/client/ui-primitives/src/Button.tsx
pub type ButtonProps = serde_json::Value;


// source: packages/client/ui-primitives/src/CodeToolbar.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CodeToolbarLabels {
    #[serde(rename = "codeLabel")]
    pub code_label: String,
    #[serde(rename = "wrapLabel")]
    pub wrap_label: String,
    #[serde(rename = "unwrapLabel")]
    pub unwrap_label: String,
}


// source: packages/client/ui-primitives/src/CodeToolbar.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CodeToolbarProps {
    pub lang: Option<String>,
    pub title: Option<String>,
    pub status: Option<String>,
    pub labels: CodeToolbarLabels,
    #[serde(rename = "copyLabel")]
    pub copy_label: String,
    #[serde(rename = "copiedLabel")]
    pub copied_label: String,
    pub copied: bool,
    pub wrapped: bool,
    #[serde(rename = "onCopy")]
    pub on_copy: Option<serde_json::Value>,
    #[serde(rename = "onWrap")]
    pub on_wrap: Option<serde_json::Value>,
}


// source: packages/client/ui-primitives/src/CommandText.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CommandTextProps {
    pub text: String,
    pub label: String,
    #[serde(rename = "className")]
    pub class_name: Option<String>,
}


// source: packages/client/ui-primitives/src/ConfigField.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ConfigFieldProps {
    pub label: String,
    pub value: String,
    pub secret: bool,
    pub choices: Vec<String>,
    pub disabled: bool,
    pub overridden: bool,
    pub invalid: bool,
    pub labels: serde_json::Value,
    #[serde(rename = "onChange")]
    pub on_change: serde_json::Value,
    #[serde(rename = "onReset")]
    pub on_reset: serde_json::Value,
}


// source: packages/client/ui-primitives/src/ConnectionIndicator.tsx
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ConnectionIndicatorState {
    #[serde(rename = "disconnected")]
    Disconnected,
    #[serde(rename = "connecting")]
    Connecting,
    #[serde(rename = "recovered")]
    Recovered,
}


// source: packages/client/ui-primitives/src/DetailDocument.tsx
pub type DetailDocumentState = serde_json::Value;


// source: packages/client/ui-primitives/src/DetailDocument.tsx
pub type DetailDocumentRead = Option<serde_json::Value>;


// source: packages/client/ui-primitives/src/DetailDocument.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DetailDocumentCopy {
    pub title: String,
    pub loading: String,
    pub retry: String,
    pub copy: String,
    pub copied: String,
    #[serde(rename = "codeBlock")]
    pub code_block: String,
    pub wrap: String,
    pub unwrap: String,
    pub footnotes: String,
}


// source: packages/client/ui-primitives/src/DetailDocument.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DetailDocumentLabels {
    pub title: String,
    pub loading: String,
    pub retry: String,
    pub markdown: MarkdownLabels,
}


// source: packages/client/ui-primitives/src/DiffBlock.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DiffHunk {
    pub path: String,
    #[serde(rename = "oldText")]
    pub old_text: Option<String>,
    #[serde(rename = "newText")]
    pub new_text: String,
}


// source: packages/client/ui-primitives/src/DiffBlock.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DiffBlockProps {
    pub diffs: Vec<DiffHunk>,
    pub labels: DiffBlockLabels,
    #[serde(rename = "maxLines")]
    pub max_lines: Option<f64>,
    #[serde(rename = "className")]
    pub class_name: Option<String>,
}


// source: packages/client/ui-primitives/src/DiffBlock.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DiffBlockLabels {
    pub copy: String,
    pub copied: String,
    #[serde(rename = "collapseAria")]
    pub collapse_aria: String,
    #[serde(rename = "expandAria")]
    pub expand_aria: serde_json::Value,
    pub collapse: String,
    pub expand: serde_json::Value,
}


// source: packages/client/ui-primitives/src/DiffBlock.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DiffRow {
    pub kind: String,
    pub text: String,
}


// source: packages/client/ui-primitives/src/DisclosureRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DisclosureRowProps {
    pub icon: ReactNode,
    pub title: String,
    pub open: bool,
    pub expandable: bool,
    #[serde(rename = "onToggle")]
    pub on_toggle: serde_json::Value,
    pub running: Option<bool>,
    #[serde(rename = "expandOnRowClick")]
    pub expand_on_row_click: Option<bool>,
    #[serde(rename = "previewChevron")]
    pub preview_chevron: Option<bool>,
    #[serde(rename = "keepContentWhenOpen")]
    pub keep_content_when_open: Option<bool>,
    #[serde(rename = "collapsedContent")]
    pub collapsed_content: Option<ReactNode>,
    #[serde(rename = "headerAccessory")]
    pub header_accessory: Option<ReactNode>,
    pub children: Option<ReactNode>,
    #[serde(rename = "className")]
    pub class_name: Option<String>,
    #[serde(rename = "rowClassName")]
    pub row_class_name: Option<String>,
    #[serde(rename = "contentClassName")]
    pub content_class_name: Option<String>,
    #[serde(rename = "contentLayoutClassName")]
    pub content_layout_class_name: Option<String>,
    #[serde(rename = "leadingClassName")]
    pub leading_class_name: Option<String>,
    #[serde(rename = "chevronClassName")]
    pub chevron_class_name: Option<String>,
    #[serde(rename = "titleClassName")]
    pub title_class_name: Option<String>,
}


// source: packages/client/ui-primitives/src/DraggableImage.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DraggableImageProps {
    #[serde(rename = "fileDrag")]
    pub file_drag: FileDragActions,
    pub src: String,
    pub name: String,
    #[serde(rename = "resourceAddress")]
    pub resource_address: Option<String>,
    pub original: Option<File>,
}


// source: packages/client/ui-primitives/src/FileTypeIcon.tsx
pub type FileType = serde_json::Value;


// source: packages/client/ui-primitives/src/FileTypeIcon.tsx
pub type FileTypeKind = FileType;


// source: packages/client/ui-primitives/src/FileTypeIcon.tsx
pub type ClassifiedFileType = Exclude<FileType, String>;


// source: packages/client/ui-primitives/src/FileTypeIcon.tsx
pub type TraditionalFileType = Exclude<FileType, CodeFileType>;


// source: packages/client/ui-primitives/src/FileTypeIcon.tsx
pub type FileTypeIconProps = serde_json::Value;


// source: packages/client/ui-primitives/src/FoldToggle.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FoldToggleProps {
    #[serde(rename = "className")]
    pub class_name: Option<String>,
    pub expanded: bool,
    pub hidden: f64,
    pub labels: serde_json::Value,
    #[serde(rename = "onToggle")]
    pub on_toggle: serde_json::Value,
}


// source: packages/client/ui-primitives/src/HoverCard.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CardPosition {
    pub left: Option<f64>,
    pub top: Option<f64>,
    pub width: Option<f64>,
    #[serde(rename = "maxWidth")]
    pub max_width: Option<f64>,
    #[serde(rename = "maxHeight")]
    pub max_height: Option<f64>,
    pub bridge: Option<serde_json::Value>,
}


// source: packages/client/ui-primitives/src/HoverCardGroup.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GroupState {
    #[serde(rename = "isWarm")]
    pub is_warm: serde_json::Value,
    pub enter: serde_json::Value,
    pub leave: serde_json::Value,
    #[serde(rename = "containsCard")]
    pub contains_card: serde_json::Value,
    pub shown: serde_json::Value,
    pub release: serde_json::Value,
}


// source: packages/client/ui-primitives/src/ImageLightbox.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ImageLightboxLabels {
    pub dialog: String,
    pub close: String,
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct JsonTreeLabels {
    #[serde(rename = "copyValue")]
    pub copy_value: String,
    #[serde(rename = "copyJson")]
    pub copy_json: String,
    #[serde(rename = "copyPath")]
    pub copy_path: String,
    #[serde(rename = "copyPrettyJson")]
    pub copy_pretty_json: String,
    #[serde(rename = "copyCompactJson")]
    pub copy_compact_json: String,
    pub copied: String,
    #[serde(rename = "copyFailed")]
    pub copy_failed: String,
    #[serde(rename = "collapseNode")]
    pub collapse_node: String,
    #[serde(rename = "expandNode")]
    pub expand_node: String,
    #[serde(rename = "copyButtonTitle")]
    pub copy_button_title: serde_json::Value,
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
pub type JsonPath = Vec<serde_json::Value>;


// source: packages/client/ui-primitives/src/JsonTree.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RowTarget {
    pub path: JsonPath,
    pub value: serde_json::Value,
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum CopyMode {
    #[serde(rename = "json")]
    Json,
    #[serde(rename = "path")]
    Path,
    #[serde(rename = "prettyJson")]
    PrettyJson,
    #[serde(rename = "value")]
    Value,
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CopySnapshot {
    pub id: String,
    pub target: RowTarget,
    pub state: String,
    #[serde(rename = "menuOpen")]
    pub menu_open: bool,
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct JsonTreeNodeProps {
    #[serde(rename = "collapsedStringLines")]
    pub collapsed_string_lines: f64,
    #[serde(rename = "stringWrapping")]
    pub string_wrapping: serde_json::Value,
    pub field: Option<String>,
    #[serde(rename = "initialExpanded")]
    pub initial_expanded: bool,
    pub labels: JsonTreeLabels,
    #[serde(rename = "lastElement")]
    pub last_element: bool,
    #[serde(rename = "onClaimTabStop")]
    pub on_claim_tab_stop: serde_json::Value,
    #[serde(rename = "onRowHover")]
    pub on_row_hover: serde_json::Value,
    pub path: JsonPath,
    #[serde(rename = "renderCopy")]
    pub render_copy: Option<serde_json::Value>,
    #[serde(rename = "tabStopId")]
    pub tab_stop_id: Option<String>,
    pub value: serde_json::Value,
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct JsonTreeProps {
    pub data: serde_json::Value,
    pub label: String,
    #[serde(rename = "className")]
    pub class_name: Option<String>,
    #[serde(rename = "collapsedStringLines")]
    pub collapsed_string_lines: Option<f64>,
    #[serde(rename = "stringWrapping")]
    pub string_wrapping: Option<serde_json::Value>,
    pub copyable: Option<bool>,
    #[serde(rename = "expandTopLevel")]
    pub expand_top_level: Option<bool>,
    pub labels: JsonTreeLabels,
}


// source: packages/client/ui-primitives/src/LinkIcon.tsx
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum LinkIconKind {
    #[serde(rename = "url")]
    Url,
    #[serde(rename = "folder")]
    Folder,
    #[serde(rename = "code")]
    Code,
    #[serde(rename = "image")]
    Image,
    #[serde(rename = "document")]
    Document,
    #[serde(rename = "other")]
    Other,
}


// source: packages/client/ui-primitives/src/LinkIcon.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LinkIconProps {
    pub kind: LinkIconKind,
    pub href: Option<String>,
}


// source: packages/client/ui-primitives/src/LinkIcon.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WeightedLinkIconProps {
    #[serde(rename = "strokeWidth")]
    pub stroke_width: f64,
}


// source: packages/client/ui-primitives/src/Marquee.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HoverMarquee {
    #[serde(rename = "onPointerEnter")]
    pub on_pointer_enter: serde_json::Value,
    #[serde(rename = "onPointerLeave")]
    pub on_pointer_leave: serde_json::Value,
}


// source: packages/client/ui-primitives/src/Marquee.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HoverMarqueeOptions {
    pub hold: Option<bool>,
}


// source: packages/client/ui-primitives/src/Marquee.tsx
pub type MarqueeTextProps = HTMLAttributes<HTMLSpanElement>;


// source: packages/client/ui-primitives/src/Menu.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MenuItem {
    pub id: String,
    pub label: ReactNode,
    pub disabled: Option<bool>,
    pub shortcut: Option<serde_json::Value>,
    pub icon: Option<ReactNode>,
    pub danger: Option<bool>,
    pub submenu: Option<Vec<MenuEntry>>,
}


// source: packages/client/ui-primitives/src/Menu.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MenuSeparator {
    pub r#type: String,
    pub id: String,
}


// source: packages/client/ui-primitives/src/Menu.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MenuLabel {
    pub r#type: String,
    pub id: String,
    pub text: String,
}


// source: packages/client/ui-primitives/src/Menu.tsx
pub type MenuEntry = serde_json::Value;


// source: packages/client/ui-primitives/src/Menu.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MenuItemButtonProps {
    pub children: ReactNode,
    pub shortcut: Option<serde_json::Value>,
    pub icon: Option<ReactNode>,
    pub current: Option<bool>,
    pub disabled: Option<bool>,
    #[serde(rename = "disabledReason")]
    pub disabled_reason: Option<String>,
    pub danger: Option<bool>,
    #[serde(rename = "separatorBefore")]
    pub separator_before: Option<bool>,
    #[serde(rename = "onSelect")]
    pub on_select: serde_json::Value,
}


// source: packages/client/ui-primitives/src/MenuRow.tsx
pub type OptionalProps<T, K> = serde_json::Value;


// source: packages/client/ui-primitives/src/MenuRow.tsx
pub type MenuRowProps = serde_json::Value;


// source: packages/client/ui-primitives/src/MenuSurface.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MenuSurfaceProps {
    pub compact: Option<bool>,
    pub phase: Option<String>,
}


// source: packages/client/ui-primitives/src/Modal.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ModalBaseProps {
    pub open: bool,
    #[serde(rename = "onClose")]
    pub on_close: serde_json::Value,
    pub title: String,
    pub tone: Option<String>,
    pub description: Option<String>,
    pub children: Option<ReactNode>,
    pub footer: Option<ReactNode>,
    #[serde(rename = "className")]
    pub class_name: Option<String>,
    #[serde(rename = "contentClassName")]
    pub content_class_name: Option<String>,
    #[serde(rename = "shortcutModal")]
    pub shortcut_modal: Option<String>,
    #[serde(rename = "onKeyDownCapture")]
    pub on_key_down_capture: Option<KeyboardEventHandler<HTMLDivElement>>,
    #[serde(rename = "backdropBlur")]
    pub backdrop_blur: Option<bool>,
}


// source: packages/client/ui-primitives/src/Modal.tsx
pub type ModalProps = serde_json::Value;


// source: packages/client/ui-primitives/src/PermissionIcon.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PermissionIconArtworkProps {
    #[serde(rename = "strokeWidth")]
    pub stroke_width: f64,
}


// source: packages/client/ui-primitives/src/QuotePreview.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct QuotePreviewRemoval {
    pub label: String,
    #[serde(rename = "onRemove")]
    pub on_remove: serde_json::Value,
}


// source: packages/client/ui-primitives/src/QuotePreview.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct QuoteSummary {
    pub label: String,
    pub title: String,
    pub detail: Option<String>,
    pub body: String,
}


// source: packages/client/ui-primitives/src/QuotePreview.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct QuotePreviewProps {
    pub text: String,
    pub summary: Option<QuoteSummary>,
    pub removal: Option<QuotePreviewRemoval>,
}


// source: packages/client/ui-primitives/src/ReadBlock.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ReadBlockLine {
    pub number: f64,
    pub text: String,
}


// source: packages/client/ui-primitives/src/ReadBlock.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ReadBlockProps {
    pub label: Option<String>,
    pub lines: Vec<ReadBlockLine>,
    pub labels: ReadBlockLabels,
    #[serde(rename = "totalLines")]
    pub total_lines: f64,
    pub lang: Option<String>,
    #[serde(rename = "maxLines")]
    pub max_lines: Option<f64>,
    #[serde(rename = "className")]
    pub class_name: Option<String>,
}


// source: packages/client/ui-primitives/src/ReadBlock.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ReadBlockLabels {
    pub window: serde_json::Value,
    pub copy: String,
    pub copied: String,
    #[serde(rename = "collapseAria")]
    pub collapse_aria: String,
    #[serde(rename = "expandAria")]
    pub expand_aria: serde_json::Value,
    pub collapse: String,
    pub expand: serde_json::Value,
}


// source: packages/client/ui-primitives/src/ReferenceIcon.tsx
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ReferenceIconKind {
    #[serde(rename = "session")]
    Session,
    #[serde(rename = "file")]
    File,
    #[serde(rename = "folder")]
    Folder,
}


// source: packages/client/ui-primitives/src/ReferenceIcon.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ReferenceIconProps {
    pub kind: ReferenceIconKind,
}


// source: packages/client/ui-primitives/src/ReferenceIcon.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WeightedReferenceIconProps {
    #[serde(rename = "strokeWidth")]
    pub stroke_width: f64,
}


// source: packages/client/ui-primitives/src/RiskConfirmation.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RiskConfirmationProps {
    pub open: bool,
    pub title: String,
    pub description: String,
    #[serde(rename = "acknowledgeLabel")]
    pub acknowledge_label: String,
    #[serde(rename = "cancelLabel")]
    pub cancel_label: String,
    #[serde(rename = "closeLabel")]
    pub close_label: String,
    #[serde(rename = "confirmLabel")]
    pub confirm_label: String,
    pub acknowledged: bool,
    pub disabled: Option<bool>,
    #[serde(rename = "onAcknowledgedChange")]
    pub on_acknowledged_change: serde_json::Value,
    #[serde(rename = "onCancel")]
    pub on_cancel: serde_json::Value,
    #[serde(rename = "onConfirm")]
    pub on_confirm: serde_json::Value,
}


// source: packages/client/ui-primitives/src/SearchBlock.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SearchBlockLineMatch {
    #[serde(rename = "lineNumber")]
    pub line_number: f64,
    pub line: String,
}


// source: packages/client/ui-primitives/src/SearchBlock.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SearchFileGroup {
    pub path: String,
    pub matches: Vec<SearchBlockLineMatch>,
}


// source: packages/client/ui-primitives/src/SearchBlock.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SearchBlockCommon {
    pub labels: SearchBlockLabels,
    pub truncated: bool,
    pub total: f64,
    #[serde(rename = "maxLines")]
    pub max_lines: Option<f64>,
    #[serde(rename = "className")]
    pub class_name: Option<String>,
}


// source: packages/client/ui-primitives/src/SearchBlock.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SearchBlockLabels {
    #[serde(rename = "pathsSummary")]
    pub paths_summary: serde_json::Value,
    #[serde(rename = "matchesSummary")]
    pub matches_summary: serde_json::Value,
    pub copy: String,
    pub copied: String,
    #[serde(rename = "noResults")]
    pub no_results: String,
    #[serde(rename = "collapseAria")]
    pub collapse_aria: String,
    #[serde(rename = "expandAria")]
    pub expand_aria: serde_json::Value,
    pub collapse: String,
    pub expand: serde_json::Value,
}


// source: packages/client/ui-primitives/src/SearchBlock.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SearchMatchesBlockProps {
    pub kind: String,
    pub files: Vec<SearchFileGroup>,
}


// source: packages/client/ui-primitives/src/SearchBlock.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SearchPathsBlockProps {
    pub kind: String,
    pub paths: Vec<String>,
}


// source: packages/client/ui-primitives/src/SearchBlock.tsx
pub type SearchBlockProps = serde_json::Value;


// source: packages/client/ui-primitives/src/SearchBlock.tsx
pub type SearchRow = serde_json::Value;


// source: packages/client/ui-primitives/src/SegmentedControl.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SegmentedControlOption<Value> {
    pub value: Value,
    pub label: String,
    pub disabled: Option<bool>,
    pub title: Option<String>,
}


// source: packages/client/ui-primitives/src/SegmentedControl.tsx
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum WalkKey {
    #[serde(rename = "ArrowLeft")]
    ArrowLeft,
    #[serde(rename = "ArrowRight")]
    ArrowRight,
    #[serde(rename = "ArrowUp")]
    ArrowUp,
    #[serde(rename = "ArrowDown")]
    ArrowDown,
    #[serde(rename = "Home")]
    Home,
    #[serde(rename = "End")]
    End,
}


// source: packages/client/ui-primitives/src/SegmentedTabs.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SegmentedTab<Value> {
    pub value: Value,
    pub label: ReactNode,
    pub id: String,
    #[serde(rename = "panelId")]
    pub panel_id: String,
}


// source: packages/client/ui-primitives/src/SiteGlyph.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SiteGlyphProps {
    pub href: Option<String>,
    pub size: f64,
    #[serde(rename = "className")]
    pub class_name: Option<String>,
}


// source: packages/client/ui-primitives/src/StateDot.tsx
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum StateDotState {
    #[serde(rename = "done")]
    Done,
    #[serde(rename = "warning")]
    Warning,
    #[serde(rename = "ongoing")]
    Ongoing,
    #[serde(rename = "error")]
    Error,
    #[serde(rename = "idle")]
    Idle,
}


// source: packages/client/ui-primitives/src/Tag.tsx
pub type TagTone = serde_json::Value;


// source: packages/client/ui-primitives/src/TerminalBlock.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalBlockLabels {
    #[serde(rename = "commandLine")]
    pub command_line: serde_json::Value,
    pub signal: serde_json::Value,
    #[serde(rename = "exitCode")]
    pub exit_code: serde_json::Value,
    #[serde(rename = "noExitCode")]
    pub no_exit_code: String,
    pub running: String,
    pub failed: String,
    pub done: String,
    pub copy: String,
    pub copied: String,
    #[serde(rename = "noOutput")]
    pub no_output: String,
    #[serde(rename = "collapseAria")]
    pub collapse_aria: String,
    pub collapse: String,
    #[serde(rename = "expandAria")]
    pub expand_aria: serde_json::Value,
    pub expand: serde_json::Value,
}


// source: packages/client/ui-primitives/src/TerminalBlock.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalBlockProps {
    pub command: String,
    pub cwd: Option<String>,
    pub home: Option<String>,
    pub output: Option<String>,
    #[serde(rename = "exitCode")]
    pub exit_code: Option<f64>,
    pub signal: Option<String>,
    pub running: Option<bool>,
    pub background: Option<bool>,
    #[serde(rename = "maxLines")]
    pub max_lines: Option<f64>,
    #[serde(rename = "copyText")]
    pub copy_text: Option<String>,
    #[serde(rename = "runStateDot")]
    pub run_state_dot: Option<bool>,
    #[serde(rename = "className")]
    pub class_name: Option<String>,
    pub labels: TerminalBlockLabels,
}


// source: packages/client/ui-primitives/src/TextShimmer.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TextShimmerProps {
    pub children: ReactNode,
    pub active: Option<bool>,
    #[serde(rename = "className")]
    pub class_name: Option<String>,
    #[serde(rename = "contentClassName")]
    pub content_class_name: Option<String>,
}


// source: packages/client/ui-primitives/src/Tooltip.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AnchorProps {
    #[serde(rename = "'aria-describedby'")]
    pub aria_describedby: Option<String>,
    pub r#ref: Option<Ref<HTMLElement>>,
    #[serde(rename = "onPointerEnter")]
    pub on_pointer_enter: Option<PointerEventHandler>,
    #[serde(rename = "onPointerLeave")]
    pub on_pointer_leave: Option<PointerEventHandler>,
    #[serde(rename = "onPointerDown")]
    pub on_pointer_down: Option<PointerEventHandler>,
    #[serde(rename = "onClick")]
    pub on_click: Option<MouseEventHandler>,
    #[serde(rename = "onFocus")]
    pub on_focus: Option<FocusEventHandler>,
    #[serde(rename = "onBlur")]
    pub on_blur: Option<FocusEventHandler>,
}


// source: packages/client/ui-primitives/src/Tooltip.tsx
pub type TooltipLabel = serde_json::Value;


// source: packages/client/ui-primitives/src/UserMessageBubble.tsx
pub type UserMessageBubbleProps = ComponentPropsWithoutRef<String>;


// source: packages/client/ui-primitives/src/WebBlock.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebSourceView {
    pub url: String,
    pub title: Option<String>,
    pub snippet: Option<String>,
    #[serde(rename = "publishedAt")]
    pub published_at: Option<String>,
}


// source: packages/client/ui-primitives/src/WebBlock.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebSearchBlockProps {
    pub kind: String,
    pub labels: WebBlockLabels,
    pub answer: Option<String>,
    pub sources: Vec<WebSourceView>,
    pub truncated: bool,
    #[serde(rename = "className")]
    pub class_name: Option<String>,
}


// source: packages/client/ui-primitives/src/WebBlock.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebFetchBlockProps {
    pub kind: String,
    pub labels: WebBlockLabels,
    pub url: String,
    #[serde(rename = "statusCode")]
    pub status_code: f64,
    pub truncated: bool,
    #[serde(rename = "className")]
    pub class_name: Option<String>,
}


// source: packages/client/ui-primitives/src/WebBlock.tsx
pub type WebBlockProps = serde_json::Value;


// source: packages/client/ui-primitives/src/WebBlock.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebBlockLabels {
    #[serde(rename = "noResults")]
    pub no_results: String,
    #[serde(rename = "sourcesTruncated")]
    pub sources_truncated: String,
    pub http: String,
    #[serde(rename = "contentTruncated")]
    pub content_truncated: String,
    pub markdown: MarkdownLabels,
}


// source: packages/client/ui-primitives/src/ZoomControls.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ZoomControlsHandle {
    #[serde(rename = "showZoom")]
    pub show_zoom: serde_json::Value,
}


// source: packages/client/ui-primitives/src/ansi.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AnsiChunk {
    pub content: String,
    pub fg: Option<String>,
    pub bg: Option<String>,
    pub decorations: Vec<String>,
}


// source: packages/client/ui-primitives/src/ansi.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AnsiSpan {
    pub text: String,
    pub style: Option<CSSProperties>,
}


// source: packages/client/ui-primitives/src/ansi.ts
pub type AnsiLine = Vec<AnsiSpan>;


// source: packages/client/ui-primitives/src/ansi.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SgrState {
    pub fg: String,
    pub bg: String,
    pub attrs: Vec<String>,
}


// source: packages/client/ui-primitives/src/ansi.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Cell {
    pub sgr: SgrState,
    pub char: String,
    pub spacer: Option<bool>,
}


// source: packages/client/ui-primitives/src/code-file-types.ts
pub type CodeFileType = serde_json::Value;


// source: packages/client/ui-primitives/src/code-file-types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FileTypeProjectContext {
    pub files: Readonly<std::collections::HashMap<String, Option<String>>>,
}


// source: packages/client/ui-primitives/src/code-highlighting.ts
pub type CodeHighlighter = Option<Vec<Vec<serde_json::Value>>>;


// source: packages/client/ui-primitives/src/document-zoom.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DocumentZoomLabels {
    pub controls: String,
    pub menu: String,
    pub out: String,
    pub into: String,
    pub value: serde_json::Value,
}


// source: packages/client/ui-primitives/src/file-drag-actions.ts
pub type FileDragSource = serde_json::Value;


// source: packages/client/ui-primitives/src/file-drag-actions.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PreparedFileDrag {

}

// omitted interface member MethodSignature start
// omitted interface member MethodSignature release


// source: packages/client/ui-primitives/src/file-drag-actions.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FileDragActions {

}

// omitted interface member MethodSignature prepare
// omitted interface member MethodSignature reportFailure


// source: packages/client/ui-primitives/src/head-tail-cap.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HeadTailCap {
    pub hidden: f64,
    pub capped: bool,
    #[serde(rename = "headLines")]
    pub head_lines: f64,
    #[serde(rename = "tailLines")]
    pub tail_lines: f64,
}


// source: packages/client/ui-primitives/src/icons/artwork.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct IconArtwork {
    pub size: f64,
    pub aspect: Option<(f64, f64)>,
    pub svg: serde_json::Value,
}


// source: packages/client/ui-primitives/src/icons/artwork.ts
pub type IconGlyph = serde_json::Value;


// source: packages/client/ui-primitives/src/icons/artwork.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum IconWeight {
    #[serde(rename = "regular")]
    Regular,
    #[serde(rename = "medium")]
    Medium,
}


// source: packages/client/ui-primitives/src/icons/artwork.ts
pub type IconSymbolId = serde_json::Value;


// source: packages/client/ui-primitives/src/icons/index.tsx
pub type AppsAddIconProps = serde_json::Value;


// source: packages/client/ui-primitives/src/icons/props.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct IconProps {
    pub size: Option<f64>,
    #[serde(rename = "className")]
    pub class_name: Option<String>,
}


// source: packages/client/ui-primitives/src/icons/shared-artwork.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WeightedArtworkProps {
    #[serde(rename = "strokeWidth")]
    pub stroke_width: f64,
}


// source: packages/client/ui-primitives/src/image-drag.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Preparation {
    pub abort: AbortController,
    pub prepared: Option<PreparedFileDrag>,
    pub failed: bool,
}


// source: packages/client/ui-primitives/src/image-drag.ts
pub type ImageGestures = Required<Pick<ImgHTMLAttributes<HTMLImageElement>, String>>;


// source: packages/client/ui-primitives/src/markdown/CodeBlock.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CodeBlockProps {
    pub code: String,
    pub lang: Option<String>,
    pub diff: Option<bool>,
    pub streaming: Option<bool>,
    #[serde(rename = "className")]
    pub class_name: Option<String>,
    #[serde(rename = "contentRef")]
    pub content_ref: Option<Ref<HTMLDivElement>>,
    #[serde(rename = "lineNumbers")]
    pub line_numbers: Option<bool>,
    #[serde(rename = "showHeader")]
    pub show_header: Option<bool>,
    #[serde(rename = "copyLabel")]
    pub copy_label: String,
    #[serde(rename = "copiedLabel")]
    pub copied_label: String,
    #[serde(rename = "toolbarLabels")]
    pub toolbar_labels: Option<CodeToolbarLabels>,
    pub wrap: Option<bool>,
}


// source: packages/client/ui-primitives/src/markdown/FenceBlocks.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FenceCodeBlockProps {
    pub lang: Option<String>,
    pub code: String,
    pub streaming: bool,
    pub labels: MarkdownCodeLabels,
    pub diff: Option<bool>,
}


// source: packages/client/ui-primitives/src/markdown/MarkdownDelegate.tsx
pub type MarkdownExternalLinkHandler = serde_json::Value;


// source: packages/client/ui-primitives/src/markdown/MarkdownDelegate.tsx
pub type MarkdownMenuTarget = serde_json::Value;


// source: packages/client/ui-primitives/src/markdown/MarkdownDelegate.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MarkdownDelegateFenceInfo {
    pub lang: String,
    pub code: String,
    pub streaming: bool,
    pub meta: Option<String>,
}


// source: packages/client/ui-primitives/src/markdown/MarkdownDelegate.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MarkdownDelegate {
    #[serde(rename = "getTriggerProps")]
    pub get_trigger_props: Option<serde_json::Value>,
    #[serde(rename = "fileImages")]
    pub file_images: Option<serde_json::Value>,
    #[serde(rename = "openExternalLink")]
    pub open_external_link: Option<MarkdownExternalLinkHandler>,
    #[serde(rename = "openFile")]
    pub open_file: Option<serde_json::Value>,
    #[serde(rename = "renderCode")]
    pub render_code: Option<serde_json::Value>,
}


// source: packages/client/ui-primitives/src/markdown/MarkdownDelegate.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MarkdownDelegateProviderProps {
    pub children: ReactNode,
}


// source: packages/client/ui-primitives/src/markdown/MarkdownText.tsx
#[derive(Clone, Debug, Default)]
pub struct StreamingRenderer {
    pub parser: serde_json::Value,
    pub generation: serde_json::Value,
    pub frozen_count: serde_json::Value,
    pub frozen_elements: Vec<ReactNode>,
    pub frozen_targets: ReferenceTargets,
    pub frozen_footnote_order: Vec<String>,
    pub frozen_footnote_counts: serde_json::Value,
    pub last_text: Option<String>,
    pub last_rendered: Vec<ReactNode>,
}


// source: packages/client/ui-primitives/src/markdown/diff-fence.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DiffRow {
    pub kind: String,
    pub marker: String,
    pub body: String,
    pub raw: String,
    pub file: f64,
}


// source: packages/client/ui-primitives/src/markdown/diff-fence.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DiffFence {
    pub rows: Vec<DiffRow>,
    pub languages: std::collections::HashMap<f64, String>,
}


// source: packages/client/ui-primitives/src/markdown/diff-fence.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HunkRemainder {
    pub old: f64,
    pub new: f64,
}


// source: packages/client/ui-primitives/src/markdown/highlight.ts
pub type LangModule = serde_json::Value;


// source: packages/client/ui-primitives/src/markdown/highlight.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HighlightSpan {
    pub text: String,
    pub style: CSSProperties,
}


// source: packages/client/ui-primitives/src/markdown/highlight.ts
#[derive(Clone, Debug, Default)]
pub struct StreamingHighlightSession {
    pub resolved: Option<String>,
    pub prefix: serde_json::Value,
    pub spans: Vec<Vec<HighlightSpan>>,
    pub state: Option<GrammarState>,
    pub last_code: Option<String>,
    pub last_lang: Option<String>,
    pub last_result: Option<Vec<Vec<HighlightSpan>>>,
    pub generation: serde_json::Value,
    pub last_frame: Option<StreamingHighlightFrame>,
}


// source: packages/client/ui-primitives/src/markdown/highlight.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StreamingHighlightFrame {
    pub generation: f64,
    pub appended: Vec<Vec<HighlightSpan>>,
    pub tail: Vec<Vec<HighlightSpan>>,
}


// source: packages/client/ui-primitives/src/markdown/incremental.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PositionedBlock {
    pub node: RootContent,
    pub key: f64,
}


// source: packages/client/ui-primitives/src/markdown/incremental.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct IncrementalBlocks {
    pub frozen: Vec<PositionedBlock>,
    pub tail: Vec<PositionedBlock>,
    pub generation: f64,
}


// source: packages/client/ui-primitives/src/markdown/incremental.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct OpenFenceState {
    pub marker: String,
    #[serde(rename = "markerLength")]
    pub marker_length: f64,
    #[serde(rename = "syntheticPrefix")]
    pub synthetic_prefix: String,
    #[serde(rename = "codeIndex")]
    pub code_index: f64,
    pub frozen: Vec<PositionedBlock>,
    pub tail: Vec<PositionedBlock>,
    #[serde(rename = "pendingStart")]
    pub pending_start: f64,
    #[serde(rename = "valuePrefix")]
    pub value_prefix: String,
    pub end: serde_json::Value,
    #[serde(rename = "endedWithCarriageReturn")]
    pub ended_with_carriage_return: bool,
}


// source: packages/client/ui-primitives/src/markdown/incremental.ts
#[derive(Clone, Debug, Default)]
pub struct IncrementalMarkdownParser {
    pub prev_text: serde_json::Value,
    pub tail_start: serde_json::Value,
    pub frozen: Vec<PositionedBlock>,
    pub generation: serde_json::Value,
    pub cached: Option<IncrementalBlocks>,
    pub open_fence: Option<OpenFenceState>,
}


// source: packages/client/ui-primitives/src/markdown/plain-text.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum MarkdownPlainTextMode {
    #[serde(rename = "all")]
    All,
    #[serde(rename = "first-line")]
    FirstLine,
    #[serde(rename = "first-paragraph")]
    FirstParagraph,
}


// source: packages/client/ui-primitives/src/markdown/plain-text.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MarkdownPlainTextOptions {
    pub mode: Option<MarkdownPlainTextMode>,
}


// source: packages/client/ui-primitives/src/markdown/plain-text.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MarkdownNode {
    pub r#type: String,
    pub value: Option<String>,
    pub alt: Option<String>,
    pub children: Option<Vec<MarkdownNode>>,
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MarkdownCodeLabels {
    #[serde(rename = "copyLabel")]
    pub copy_label: String,
    #[serde(rename = "copiedLabel")]
    pub copied_label: String,
    #[serde(rename = "toolbarLabels")]
    pub toolbar_labels: Option<CodeToolbarLabels>,
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MarkdownLabels {
    pub code: MarkdownCodeLabels,
    pub footnotes: String,
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ReferenceTargets {
    pub definitions: std::collections::HashMap<String, Md::Definition>,
    pub footnotes: std::collections::HashMap<String, Md::FootnoteDefinition>,
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MarkdownPathImages {

}

// omitted interface member MethodSignature resolve


// source: packages/client/ui-primitives/src/markdown/render.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MarkdownFileMentions {

}

// omitted interface member MethodSignature resolve


// source: packages/client/ui-primitives/src/markdown/render.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MarkdownRenderContext {
    pub streaming: bool,
    pub labels: MarkdownLabels,
    #[serde(rename = "inBlockquote")]
    pub in_blockquote: Option<bool>,
    #[serde(rename = "fileMentions")]
    pub file_mentions: Option<MarkdownFileMentions>,
    #[serde(rename = "pathImages")]
    pub path_images: Option<MarkdownPathImages>,
    #[serde(rename = "omitHtml")]
    pub omit_html: bool,
    #[serde(rename = "inLink")]
    pub in_link: Option<bool>,
    pub targets: ReferenceTargets,
    #[serde(rename = "footnoteOrder")]
    pub footnote_order: Vec<String>,
    #[serde(rename = "footnoteCounts")]
    pub footnote_counts: std::collections::HashMap<String, f64>,
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub type BlockEntry = serde_json::Value;


// source: packages/client/ui-primitives/src/markdown/useViewportHighlighting.ts
#[derive(Clone, Debug, Default)]
pub struct HighlightViewport {
    pub observer: Option<IntersectionObserver>,
    pub activators: serde_json::Value,
}


// source: packages/client/ui-primitives/src/pointer-grace.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PointerGrace {
    pub arm: serde_json::Value,
    pub cancel: serde_json::Value,
}


// source: packages/client/ui-primitives/src/relative-time.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum RelativeTimeUnit {
    #[serde(rename = "now")]
    Now,
    #[serde(rename = "minutes")]
    Minutes,
    #[serde(rename = "hours")]
    Hours,
    #[serde(rename = "days")]
    Days,
    #[serde(rename = "months")]
    Months,
    #[serde(rename = "years")]
    Years,
}


// source: packages/client/ui-primitives/src/relative-time.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RelativeTime {
    pub unit: RelativeTimeUnit,
    pub n: f64,
}


// source: packages/client/ui-primitives/src/settings-form/SettingsForm.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SettingsFormLabels {
    pub unavailable: String,
    #[serde(rename = "readOnly")]
    pub read_only: String,
    #[serde(rename = "saveFailed")]
    pub save_failed: String,
    pub save: String,
    pub saving: String,
}


// source: packages/client/ui-primitives/src/settings-form/SettingsForm.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SettingsFormProps {
    pub labels: SettingsFormLabels,
    pub state: SettingsFormShell,
    #[serde(rename = "onSave")]
    pub on_save: serde_json::Value,
    #[serde(rename = "onDiscard")]
    pub on_discard: serde_json::Value,
    pub children: ReactNode,
}


// source: packages/client/ui-primitives/src/settings-form/fields.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SettingsFieldProps {
    pub id: String,
    pub label: String,
    pub hint: String,
    pub text: String,
    pub overridden: bool,
    pub invalid: bool,
    #[serde(rename = "overriddenLabel")]
    pub overridden_label: String,
    #[serde(rename = "resetLabel")]
    pub reset_label: String,
    #[serde(rename = "invalidLabel")]
    pub invalid_label: String,
    pub disabled: bool,
    #[serde(rename = "onEdit")]
    pub on_edit: serde_json::Value,
    #[serde(rename = "onReset")]
    pub on_reset: serde_json::Value,
}


// source: packages/client/ui-primitives/src/settings-form/form-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SettingsFormScopeSnapshot<T> {
    pub status: String,
    pub value: Option<T>,
    pub base: serde_json::Value,
    pub user: serde_json::Value,
    pub writable: bool,
    pub revision: Option<f64>,
}


// source: packages/client/ui-primitives/src/settings-form/form-model.ts
pub type SettingsFormPathOp = serde_json::Value;


// source: packages/client/ui-primitives/src/settings-form/form-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SettingsFormScope<T> {

}

// omitted interface member MethodSignature getSnapshot
// omitted interface member MethodSignature subscribe
// omitted interface member MethodSignature mutate


// source: packages/client/ui-primitives/src/settings-form/form-model.ts
pub type SettingsFieldWrite = serde_json::Value;


// source: packages/client/ui-primitives/src/settings-form/form-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SettingsFieldSpec {
    pub field: String,
    pub format: serde_json::Value,
    pub parse: Option<serde_json::Value>,
}


// source: packages/client/ui-primitives/src/settings-form/form-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SettingsSecretSpec {
    pub field: String,
    pub write: serde_json::Value,
}


// source: packages/client/ui-primitives/src/settings-form/form-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SettingsFieldState {
    pub text: String,
    pub overridden: bool,
    pub invalid: bool,
}


// source: packages/client/ui-primitives/src/settings-form/form-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SettingsFormShell {
    pub available: bool,
    pub writable: bool,
    pub dirty: bool,
    pub invalid: bool,
    pub saving: bool,
    pub failed: bool,
}


// source: packages/client/ui-primitives/src/settings-form/form-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SettingsFormActions {
    pub edit: serde_json::Value,
    #[serde(rename = "resetField")]
    pub reset_field: serde_json::Value,
    pub save: serde_json::Value,
    pub discard: serde_json::Value,
}


// source: packages/client/ui-primitives/src/settings-form/form-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StagedEdit {
    pub text: String,
    pub clear: bool,
}


// source: packages/client/ui-primitives/src/settings-form/form-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PlannedWrite {
    pub field: String,
    pub run: Option<serde_json::Value>,
    pub op: Option<SettingsFormPathOp>,
}


// source: packages/client/ui-primitives/src/settings-form/form-model.ts
#[derive(Clone, Debug, Default)]
pub struct SettingsFormModel<T> {
    pub specs: std::collections::HashMap<String, SettingsFieldSpec>,
    pub secret_specs: std::collections::HashMap<String, SettingsSecretSpec>,
    pub staged: serde_json::Value,
    pub listeners: serde_json::Value,
    pub baseline: Option<SettingsFormScopeSnapshot<T>>,
    pub unsubscribe: serde_json::Value,
    pub saving: serde_json::Value,
    pub failed: serde_json::Value,
}


// source: packages/client/ui-primitives/src/tooltip-placement.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum TooltipSide {
    #[serde(rename = "right")]
    Right,
    #[serde(rename = "left")]
    Left,
    #[serde(rename = "bottom")]
    Bottom,
    #[serde(rename = "top")]
    Top,
}


// source: packages/client/ui-primitives/src/tooltip-placement.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PlacementInput {
    pub anchor: serde_json::Value,
    pub width: f64,
    pub height: f64,
    #[serde(rename = "viewportWidth")]
    pub viewport_width: f64,
    #[serde(rename = "viewportHeight")]
    pub viewport_height: f64,
    pub side: TooltipSide,
    pub align: String,
    pub gap: f64,
}


// source: packages/client/ui-primitives/src/tooltip-placement.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TooltipPlacement {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub side: TooltipSide,
    pub overflow: bool,
}


// source: packages/client/ui-primitives/src/use-clipboard-copy.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ClipboardCopyState {
    pub copied: bool,
    #[serde(rename = "onCopy")]
    pub on_copy: serde_json::Value,
}


// source: packages/client/ui-primitives/src/useMenuSubmenu.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct MenuSubmenu {
    pub entry: Option<serde_json::Value>,
    #[serde(rename = "panelRef")]
    pub panel_ref: RefObject<HTMLDivElement>,
    #[serde(rename = "parentAnchor")]
    pub parent_anchor: String,
    pub measured: bool,
    pub page: bool,
    pub hidden: bool,
    pub contains: serde_json::Value,
    #[serde(rename = "activeList")]
    pub active_list: Option<serde_json::Value>,
    #[serde(rename = "returnToParent")]
    pub return_to_parent: serde_json::Value,
    #[serde(rename = "openChild")]
    pub open_child: serde_json::Value,
    #[serde(rename = "focusParent")]
    pub focus_parent: serde_json::Value,
    pub leave: serde_json::Value,
    #[serde(rename = "cancelClose")]
    pub cancel_close: serde_json::Value,
    #[serde(rename = "collapseFrom")]
    pub collapse_from: serde_json::Value,
}


// source: packages/client/ui-primitives/src/user-text.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UserTextRunProps {
    pub text: String,
}


// source: packages/client/ui-primitives/src/user-text.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ReferenceChipProps {
    pub appearance: serde_json::Value,
    #[serde(rename = "contextMenuProps")]
    pub context_menu_props: Option<Pick<HTMLAttributes<HTMLElement>, String>>,
    pub label: String,
    pub title: String,
    #[serde(rename = "onActivate")]
    pub on_activate: Option<serde_json::Value>,
}


// source: packages/client/ui-reference/src/client/FileReference.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PathPresenceInjected {
    #[serde(rename = "keyedHooks")]
    pub keyed_hooks: serde_json::Value,
}


// source: packages/client/ui-reference/src/client/FileReference.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FileReferenceInjected {
    #[serde(rename = "openFile")]
    pub open_file: serde_json::Value,
    #[serde(rename = "resolveFilePath")]
    pub resolve_file_path: serde_json::Value,
}


// source: packages/client/ui-reference/src/client/FileReference.tsx
pub type FileReferenceProps = serde_json::Value;


// source: packages/client/ui-reference/src/client/FileReference.tsx
pub type FolderReferenceProps = serde_json::Value;


// source: packages/client/ui-reference/src/client/index.ts
pub type Translate = serde_json::Value;


// source: packages/client/ui-reference/src/client/index.ts
pub type ReferenceCandidateValue = serde_json::Value;


// source: packages/client/ui-reference/src/client/locales.ts
pub type ReferenceKey = serde_json::Value;


// source: packages/client/ui-reference/src/client/path-presence.ts
pub type MentionSessionId = serde_json::Value;


// source: packages/client/ui-reference/src/client/path-presence.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum PathPresence {
    #[serde(rename = "present")]
    Present,
    #[serde(rename = "absent")]
    Absent,
}


// source: packages/client/ui-reference/src/client/path-presence.ts
pub type PathStat = serde_json::Value;


// source: packages/client/ui-reference/src/client/path-presence.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PathPresenceSources {

}

// omitted interface member MethodSignature source
// omitted interface member MethodSignature confirm
// omitted interface member MethodSignature dispose


// source: packages/client/ui-reference/src/client/path-presence.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Entry {
    pub presence: Option<PathPresence>,
    pub probing: bool,
    pub listeners: std::collections::HashSet<serde_json::Value>,
    pub source: HostObservable<Option<PathPresence>>,
}


// source: packages/client/ui-reference/src/client/user-text-rules.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PathReferenceData {
    pub path: String,
    pub label: String,
}


// source: packages/client/ui-secret-mask/src/client/SecretText.tsx
pub type SecretTextProps = serde_json::Value;


// source: packages/client/ui-secret-mask/src/client/credential-formats.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CredentialFormat {
    pub literal: String,
    pub kind: serde_json::Value,
    pub shape: f64,
    pub run: f64,
    pub min: f64,
    pub max: f64,
}


// source: packages/client/ui-secret-mask/src/client/credential-masks.ts
#[derive(Clone, Debug, Default)]
pub struct CredentialMasks {
    pub marks_only: serde_json::Value,
    pub marks_lf: serde_json::Value,
    pub marks_cr: serde_json::Value,
    pub ordinary: serde_json::Value,
}


// source: packages/client/ui-secret-mask/src/client/credential-scanner.ts
#[derive(Clone, Debug, Default)]
pub struct CredentialScanner {
    pub classes: Uint16Array,
    pub literals: Vec<String>,
    pub literal_length: Uint8Array,
    pub literal_kind: Uint8Array,
    pub literal_shape: Uint8Array,
    pub literal_min: Int32Array,
    pub literal_max: Int32Array,
    pub literal_overlap: Uint8Array,
    pub ending: Int8Array,
    pub shared_endings: Vec<Option<Vec<f64>>>,
    pub literal_slot: Uint8Array,
    pub literal_pattern: Vec<RegExp>,
    pub prefixes: RegExp,
    pub key_run: serde_json::Value,
    pub user_run: serde_json::Value,
    pub password_run: serde_json::Value,
    pub non_digits: serde_json::Value,
    pub masks: serde_json::Value,
    pub memo: serde_json::Value,
    pub text: serde_json::Value,
}


// source: packages/client/ui-secret-mask/src/client/format-tables.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FormatTables {
    pub classes: Uint16Array,
    pub literals: Vec<String>,
    #[serde(rename = "literalLength")]
    pub literal_length: Uint8Array,
    #[serde(rename = "literalKind")]
    pub literal_kind: Uint8Array,
    #[serde(rename = "literalShape")]
    pub literal_shape: Uint8Array,
    #[serde(rename = "literalRun")]
    pub literal_run: Uint16Array,
    #[serde(rename = "literalMin")]
    pub literal_min: Int32Array,
    #[serde(rename = "literalMax")]
    pub literal_max: Int32Array,
    #[serde(rename = "literalOverlap")]
    pub literal_overlap: Uint8Array,
    #[serde(rename = "prefixSource")]
    pub prefix_source: String,
    pub ending: Int8Array,
    #[serde(rename = "sharedEndings")]
    pub shared_endings: Vec<Option<Vec<f64>>>,
}


// source: packages/client/ui-secret-mask/src/client/locales.ts
pub type SecretMaskKey = serde_json::Value;


// source: packages/client/ui-session-status/src/client/model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionReadSnapshot {
    pub items: Readonly<std::collections::HashMap<SessionId, SessionReadState>>,
    pub ready: bool,
}


// source: packages/client/ui-session-status/src/client/model.ts
#[derive(Clone, Debug, Default)]
pub struct SessionReadModel {
    pub state: SnapshotStore<SessionReadSnapshot>,
}


// source: packages/client/ui-session-status/src/client/read.ts
pub type SessionReadBaseline = Extract<SessionReadFrame, serde_json::Value>;


// source: packages/client/ui-session-status/src/client/read.ts
pub type SessionReadChange = Extract<SessionReadFrame, serde_json::Value>;


// source: packages/client/ui-session-status/src/client/status.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionStatus {
    pub running: Option<bool>,
    #[serde(rename = "pendingInteraction")]
    pub pending_interaction: Option<SessionPendingInteraction>,
    #[serde(rename = "completionUnread")]
    pub completion_unread: bool,
    #[serde(rename = "completionFailed")]
    pub completion_failed: bool,
}


// source: packages/client/ui-session-status/src/client/status.ts
pub type SessionStatusSnapshot = std::collections::HashMap<SessionId, SessionStatus>;


// source: packages/client/ui-session-status/src/client/status.ts
pub type UseSessionStatus = SnapshotSelectorHook<SessionStatusSnapshot>;


// source: packages/client/ui-session-status/src/client/status.ts
#[derive(Clone, Debug, Default)]
pub struct UiSessionStatus {
    pub running: serde_json::Value,
    pub status_snapshot: SessionStatusSnapshot,
    pub viewed_binding: Option<SessionBinding>,
    pub viewed_open_state: Option<String>,
    pub release_viewed: serde_json::Value,
    pub status_listeners: serde_json::Value,
    pub reading: SessionReadModel,
    pub reading_ready: HostObservable<bool>,
    pub get_snapshot: serde_json::Value,
    pub subscribe: serde_json::Value,
}


// source: packages/client/ui-session-status/src/feed.ts
pub type ChangedFrame = Extract<SessionReadFrame, serde_json::Value>;


// source: packages/client/ui-session-status/src/feed.ts
#[derive(Clone, Debug, Default)]
pub struct SessionReadFollower {
    pub frames: serde_json::Value,
    pub wake: Option<serde_json::Value>,
    pub lifetime: serde_json::Value,
    pub failure: Option<Error>,
}


// source: packages/client/ui-session-status/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct SessionStatusService {
    pub inject: serde_json::Value,
    pub records: serde_json::Value,
    pub closing: serde_json::Value,
    pub followers: serde_json::Value,
}


// source: packages/client/ui-session-status/src/spec.ts
pub type SessionReadRecord = Omit<SessionReadState, String>;


// source: packages/client/ui-session-status/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionReadState {
    #[serde(rename = "sessionId")]
    pub session_id: SessionId,
    #[serde(rename = "completedTurn")]
    pub completed_turn: f64,
    pub failed: bool,
    #[serde(rename = "readTurn")]
    pub read_turn: f64,
    #[serde(rename = "manualUnread")]
    pub manual_unread: bool,
}


// source: packages/client/ui-session-status/src/types.ts
pub type SessionReadAction = serde_json::Value;


// source: packages/client/ui-session-status/src/types.ts
pub type SessionReadFrame = serde_json::Value;


// source: packages/client/ui-shortcuts/src/client/Editor.tsx
pub type EditorInjected = ReferenceInjected;


// source: packages/client/ui-shortcuts/src/client/Editor.tsx
pub type EditorProps = serde_json::Value;


// source: packages/client/ui-shortcuts/src/client/Reference.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ReferenceInjected {
    pub platform: ShortcutPlatform,
    pub runtime: serde_json::Value,
    pub edit: serde_json::Value,
    pub recording: serde_json::Value,
    #[serde(rename = "describeBinding")]
    pub describe_binding: serde_json::Value,
    pub hooks: serde_json::Value,
}


// source: packages/client/ui-shortcuts/src/client/Reference.tsx
pub type Store = PropsStore<ReturnType<serde_json::Value>>;


// source: packages/client/ui-shortcuts/src/client/Reference.tsx
pub type Locale = PropsLocale<String>;


// source: packages/client/ui-shortcuts/src/client/store.ts
pub type State = serde_json::Value;


// source: packages/client/ui-shortcuts/src/client/store.ts
pub type Actions = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SlotMap {

}


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SlotFactoryMap {

}


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LocaleNamespaceMap {

}


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ResourceProtocolMap {

}


// source: packages/client/ui-slots/src/index.ts
pub type Translate<K> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type CommonKeyOf = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type LocaleKeysOf<N> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type TranslateNS<N> = Translate<LocaleKeysOf<N>>;


// source: packages/client/ui-slots/src/index.ts
pub type LocaleDictOf<N> = std::collections::HashMap<serde_json::Value, String>;


// source: packages/client/ui-slots/src/index.ts
pub type PropsLocale<N> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum SlotKind {
    #[serde(rename = "single")]
    Single,
    #[serde(rename = "list")]
    List,
    #[serde(rename = "keyed")]
    Keyed,
    #[serde(rename = "chain")]
    Chain,
    #[serde(rename = "hoc")]
    Hoc,
}


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum SlotScope {
    #[serde(rename = "root")]
    Root,
    #[serde(rename = "session-maybe")]
    SessionMaybe,
    #[serde(rename = "session")]
    Session,
}


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SlotScopeTargetMap {

}


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SlotEntryDef {
    pub kind: SlotKind,
    pub scope: SlotScope,
    pub inline: Option<bool>,
    pub owner: Option<serde_json::Value>,
    #[serde(rename = "keyProps")]
    pub key_props: Option<std::collections::HashMap<String, serde_json::Value>>,
    #[serde(rename = "hookContext")]
    pub hook_context: Option<serde_json::Value>,
    pub inject: Option<serde_json::Value>,
}


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FactoryLocalSlotDef {
    pub scope: SlotScope,
    pub props: Option<serde_json::Value>,
}


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SlotFactoryDef {
    pub scope: SlotScope,
    pub props: Option<serde_json::Value>,
    pub children: Option<ChildrenDecl>,
    pub store: Option<StoreDecl>,
    pub inject: Option<serde_json::Value>,
    pub locale: Option<serde_json::Value>,
    pub slots: Option<std::collections::HashMap<String, FactoryLocalSlotDef>>,
}


// source: packages/client/ui-slots/src/index.ts
pub type SlotSpec<E> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type ChildrenDecl = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type OwnerOf<K> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type EntryKeyOf<K> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type KeyPropsOf<K, EntryKey> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type HookContextOf<K> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type SlotInjectOf<K> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type ScopeOf<K> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionStandardProps {

}


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionMaybeStandardProps {

}


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct GlobalStandardProps {

}


// source: packages/client/ui-slots/src/index.ts
pub type SessionIdOf = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type ScopeStandardProps<S> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type PropsRuntime<K, EntryKey> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RenderOpts<EntryKey> {
    #[serde(rename = "entryKey")]
    pub entry_key: Option<EntryKey>,
    pub only: Option<String>,
    pub fallback: Option<ReactNode>,
    #[serde(rename = "hookContext")]
    pub hook_context: Option<serde_json::Value>,
}


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ChainRenderOpts {
    pub fallback: Option<ReactNode>,
    #[serde(rename = "fallbackOnly")]
    pub fallback_only: Option<bool>,
    pub overlay: Option<bool>,
}


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HocRenderOpts<EntryKey> {
    pub children: Option<ReactNode>,
    #[serde(rename = "entryKey")]
    pub entry_key: Option<EntryKey>,
}


// source: packages/client/ui-slots/src/index.ts
pub type ChainSelect<O, M> = Option<serde_json::Value>;


// source: packages/client/ui-slots/src/index.ts
pub type ChainKeysOf<S> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type HocKeysOf<S> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type ContextualKeysOf<S> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type OrdinaryKeysOf<S> = Exclude<S, serde_json::Value>;


// source: packages/client/ui-slots/src/index.ts
pub type RenderSlotFn<S> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type MatchedShare<E, M> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type HocShare<E> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionAreaProps {
    pub session: Option<serde_json::Value>,
    pub empty: Option<serde_json::Value>,
    pub children: ReactNode,
}


// source: packages/client/ui-slots/src/index.ts
pub type SessionProviderComponent = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type PropsRenderSlots<S> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type SlotComponent<P> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryDefOf<F> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryInputPropsOf<F> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryChildrenOf<F> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryStoreOf<F> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryInjectOf<F> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryLocaleOf<F> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryLocalSlotsOf<F> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryLocalNameOf<F> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryLocalDefOf<F, N> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryLocalInputPropsOf<F, N> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryRenderPropsOf<F> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryRegistrationPropsOf<F> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryComponentPropsOf<F> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryLocalComponentPropsOf<F, N> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryLocalComponent<F, N> = SlotComponent<FactoryLocalComponentPropsOf<F, N>>;


// source: packages/client/ui-slots/src/index.ts
pub type UseFactorySlot<F> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type RenderFactorySlot = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PropsRenderFactories {
    #[serde(rename = "renderFactorySlot")]
    pub render_factory_slot: RenderFactorySlot,
}


// source: packages/client/ui-slots/src/index.ts
pub type HooksSources = std::collections::HashMap<String, HostObservable<serde_json::Value>>;


// source: packages/client/ui-slots/src/index.ts
pub type KeyedHooksSources = std::collections::HashMap<String, KeyedStandardSource>;


// source: packages/client/ui-slots/src/index.ts
pub type KeyedSnapshotSelectorHook<Snapshot> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type StandardPropsOf<K> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type SlotHookFactory<K, Hook> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type BoundHookOf<Definition> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type PropsSlotHooks<HS> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type SlotInjectFace<I> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type PropsHooks<HS> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type PropsKeyedHooks<HS> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type InjectFace<I> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type ComposedProps<K, EntryKey, S, H, I, M, N> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type InjectParams<K, H> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryInjectParams<F> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryField<F, K, Value> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type RuntimeFactorySlots<F> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryInjectCollisionKeys<F> = Extract<serde_json::Value, serde_json::Value>;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryInputCollisionKeys<F> = Extract<serde_json::Value, serde_json::Value>;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryLocalCollisionKeys<F> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryRegistrationLocalScopeCollisionKeys<F> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryCollisionCheck<F> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryChildMismatchKeys<F> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type FactoryChildrenCheck<F> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type RegisterFactoryOptions<F> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RegisterFactory {

}


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StoredFactory {
    pub name: String,
    pub component: serde_json::Value,
    pub scope: SlotScope,
    pub children: Option<Readonly<std::collections::HashMap<String, SlotSpec<SlotEntryDef>>>>,
    pub store: Option<StoreDecl>,
    pub inject: Option<serde_json::Value>,
    pub locale: Option<String>,
    pub slots: Option<Readonly<std::collections::HashMap<String, serde_json::Value>>>,
    pub registrant: Option<String>,
}


// source: packages/client/ui-slots/src/index.ts
pub type SlotLabel = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type KindOptions<K, EntryKey, M> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type RendersCheck<C, D> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
pub type BaseOptions<K, EntryKey, D, H, M, N> = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StoredEntry {
    pub component: serde_json::Value,
    pub options: serde_json::Value,
    pub select: Option<serde_json::Value>,
    pub inject: Option<serde_json::Value>,
    pub children: Option<Readonly<std::collections::HashMap<String, SlotSpec<SlotEntryDef>>>>,
    pub store: Option<StoreDecl>,
    pub locale: Option<String>,
    pub registrant: Option<String>,
    pub module: Option<String>,
}


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ErasedOptions {
    pub name: String,
    pub key: Option<String>,
    pub id: Option<String>,
    pub order: Option<f64>,
    pub label: Option<SlotLabel>,
    pub select: Option<serde_json::Value>,
    pub priority: Option<f64>,
    pub children: Option<std::collections::HashMap<String, SlotSpec<SlotEntryDef>>>,
    pub store: Option<StoreDecl>,
    pub locale: Option<String>,
    pub inject: Option<serde_json::Value>,
    pub registrant: Option<String>,
    pub module: Option<String>,
}


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SlotRecord {
    pub spec: Option<SlotSpec<SlotEntryDef>>,
    #[serde(rename = "declaredBy")]
    pub declared_by: Option<String>,
    pub parent: Option<String>,
    #[serde(rename = "declarationEpoch")]
    pub declaration_epoch: f64,
    pub entries: Vec<StoredEntry>,
    pub version: f64,
    pub listeners: std::collections::HashSet<serde_json::Value>,
    #[serde(rename = "declarationListeners")]
    pub declaration_listeners: std::collections::HashSet<serde_json::Value>,
}


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FactoryRecord {
    pub definition: Option<StoredFactory>,
    pub version: f64,
    pub listeners: std::collections::HashSet<serde_json::Value>,
}


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LiveSlotOccupant {
    pub registrant: Option<String>,
    pub key: Option<String>,
    pub id: Option<String>,
    pub order: Option<f64>,
    pub priority: f64,
    pub active: bool,
}


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LiveSlotNode {
    pub r#type: String,
    pub name: String,
    pub kind: SlotKind,
    pub scope: SlotScope,
    #[serde(rename = "declaredBy")]
    pub declared_by: Option<String>,
    pub occupants: Vec<LiveSlotOccupant>,
    pub children: Vec<LiveSlotNode>,
}


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LiveFactoryNode {
    pub r#type: String,
    pub name: String,
    pub scope: SlotScope,
    pub registrant: Option<String>,
    pub children: Vec<LiveSlotNode>,
}


// source: packages/client/ui-slots/src/index.ts
pub type LiveCompositionNode = serde_json::Value;


// source: packages/client/ui-slots/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct SlotCore {
    pub records: serde_json::Value,
    pub factories: serde_json::Value,
    pub mutate_listeners: serde_json::Value,
    pub handle_scopes: serde_json::Value,
    pub dirty: serde_json::Value,
    pub flush_scheduled: serde_json::Value,
    pub abdicated: serde_json::Value,
    pub entry_error_listeners: serde_json::Value,
    pub register_factory: RegisterFactory,
}


// source: packages/client/ui-slots/src/renderer.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LocaleFace {

}

// omitted interface member MethodSignature bind


// source: packages/client/ui-slots/src/renderer.ts
pub type HostObservable<T> = ObservableSnapshot<T>;


// source: packages/client/ui-slots/src/renderer.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StoreInstanceLike {
    pub actions: std::collections::HashMap<String, serde_json::Value>,
}

// omitted interface member MethodSignature getSnapshot
// omitted interface member MethodSignature subscribe


// source: packages/client/ui-slots/src/renderer.ts
pub type KeyedStandardSource = Option<serde_json::Value>;


// source: packages/client/ui-slots/src/renderer.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StandardSourceBinding {
    pub key: Option<String>,
    pub hooks: Readonly<std::collections::HashMap<String, Option<HostObservable<serde_json::Value>>>>,
    #[serde(rename = "keyedHooks")]
    pub keyed_hooks: Readonly<std::collections::HashMap<String, Option<KeyedStandardSource>>>,
    pub props: Readonly<std::collections::HashMap<String, serde_json::Value>>,
}


// source: packages/client/ui-slots/src/renderer.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ScopedStandardSourceBinding {
    pub key: String,
    pub ctx: Context,
}


// source: packages/client/ui-slots/src/renderer.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SlotScopeAdapter {
    pub current: HostObservable<StandardSourceBinding>,
}

// omitted interface member MethodSignature bindingSource
// omitted interface member MethodSignature renderArea


// source: packages/client/ui-slots/src/renderer.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RootStandardSourceContribution {
    pub hooks: Option<Readonly<std::collections::HashMap<String, HostObservable<serde_json::Value>>>>,
    #[serde(rename = "keyedHooks")]
    pub keyed_hooks: Option<Readonly<std::collections::HashMap<String, KeyedStandardSource>>>,
    pub props: Option<Readonly<std::collections::HashMap<String, serde_json::Value>>>,
}


// source: packages/client/ui-slots/src/renderer.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RenderOpts {
    #[serde(rename = "entryKey")]
    pub entry_key: Option<String>,
    pub only: Option<String>,
    pub fallback: Option<ReactNode>,
    #[serde(rename = "hookContext")]
    pub hook_context: Option<serde_json::Value>,
}


// source: packages/client/ui-slots/src/renderer.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SlotRendererHost {
    pub root: HostObservable<StandardSourceBinding>,
    #[serde(rename = "scopeRevision")]
    pub scope_revision: HostObservable<f64>,
    pub locale: Option<LocaleFace>,
}

// omitted interface member MethodSignature subscribe
// omitted interface member MethodSignature getVersion
// omitted interface member MethodSignature entriesOf
// omitted interface member MethodSignature entriesOfSlot
// omitted interface member MethodSignature reportEntryError
// omitted interface member MethodSignature reportFactoryError
// omitted interface member MethodSignature specOf
// omitted interface member MethodSignature isLive
// omitted interface member MethodSignature storeOf
// omitted interface member MethodSignature factoryStoreOf
// omitted interface member MethodSignature retainFactoryOccurrence
// omitted interface member MethodSignature subscribeFactory
// omitted interface member MethodSignature getFactoryVersion
// omitted interface member MethodSignature factoryOf
// omitted interface member MethodSignature isFactoryLive
// omitted interface member MethodSignature scope


// source: packages/client/ui-slots/src/renderer.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SlotRenderer {

}

// omitted interface member MethodSignature renderRoot


// source: packages/client/ui-slots/src/renderer.ts
#[derive(Clone, Debug, Default)]
pub struct StaleAuthorizationError {

}


// source: packages/client/ui-slots/src/renderer.ts
#[derive(Clone, Debug, Default)]
pub struct SlotOwnershipError {

}


// source: packages/client/ui-theme/src/client/AppearanceRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AppearanceRowInjected {
    #[serde(rename = "setTheme")]
    pub set_theme: serde_json::Value,
}


// source: packages/client/ui-theme/src/client/AppearanceRow.tsx
pub type AppearanceRowComponentProps = serde_json::Value;


// source: packages/client/ui-theme/src/client/FontFamilyRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FontFamilyRowInjected {
    pub role: FontRole,
    #[serde(rename = "setFontFamily")]
    pub set_font_family: serde_json::Value,
}


// source: packages/client/ui-theme/src/client/FontFamilyRow.tsx
pub type FontFamilyRowComponentProps = serde_json::Value;


// source: packages/client/ui-theme/src/client/FontSettingsGroup.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FontSettingsInjected {
    #[serde(rename = "setFontFamily")]
    pub set_font_family: serde_json::Value,
    #[serde(rename = "setFontSize")]
    pub set_font_size: serde_json::Value,
}


// source: packages/client/ui-theme/src/client/FontSettingsGroup.tsx
pub type FontSettingsGroupProps = serde_json::Value;


// source: packages/client/ui-theme/src/client/FontSizeRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FontSizeRowInjected {
    pub role: FontRole,
    #[serde(rename = "setFontSize")]
    pub set_font_size: serde_json::Value,
}


// source: packages/client/ui-theme/src/client/FontSizeRow.tsx
pub type FontSizeRowComponentProps = serde_json::Value;


// source: packages/client/ui-theme/src/client/FontSizeRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FontSizeRowExpander {
    pub open: bool,
    pub controls: String,
    #[serde(rename = "onToggle")]
    pub on_toggle: serde_json::Value,
}


// source: packages/client/ui-theme/src/client/icon-sprite.ts
pub type IconReplacements = Readonly<Partial<std::collections::HashMap<IconSymbolId, String>>>;


// source: packages/client/ui-theme/src/client/index.ts
pub type ThemeTokens = std::collections::HashMap<String, String>;


// source: packages/client/ui-theme/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ThemeTokenModes {
    pub light: String,
    pub dark: String,
}


// source: packages/client/ui-theme/src/client/index.ts
pub type ThemeTokenOverrides = std::collections::HashMap<String, ThemeTokenModes>;


// source: packages/client/ui-theme/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ThemeDefinition {
    pub id: String,
    #[serde(rename = "colorScheme")]
    pub color_scheme: String,
    pub tokens: ThemeTokens,
    pub icons: Option<IconReplacements>,
}


// source: packages/client/ui-theme/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ThemeSnapshot {
    pub preference: ThemePreference,
    #[serde(rename = "fontSizes")]
    pub font_sizes: FontSizes,
    #[serde(rename = "fontFamilies")]
    pub font_families: FontFamilies,
    pub active: ThemeDefinition,
    pub themes: Vec<ThemeDefinition>,
    pub revision: f64,
}


// source: packages/client/ui-theme/src/client/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ThemeTokenInspection {
    pub name: String,
    pub description: String,
    #[serde(rename = "valueType")]
    pub value_type: String,
    #[serde(rename = "requiresLightAndDark")]
    pub requires_light_and_dark: bool,
    #[serde(rename = "cssVariable")]
    pub css_variable: Option<String>,
}


// source: packages/client/ui-theme/src/client/index.ts
#[derive(Clone, Debug, Default)]
pub struct ThemeRuntime {
    pub ctx: ClientContext,
    pub host: ConfigForm<ThemeSettings>,
    pub themes: Vec<ThemeDefinition>,
    pub preference: ThemePreference,
    pub font_sizes: FontSizes,
    pub font_families: FontFamilies,
    pub revision: serde_json::Value,
    pub pending_writes: serde_json::Value,
    pub snapshot: ThemeSnapshot,
    pub media: Option<MediaQueryList>,
    pub overrides: serde_json::Value,
    pub override_seq: serde_json::Value,
}


// source: packages/client/ui-theme/src/client/locales.ts
pub type ThemeKey = serde_json::Value;


// source: packages/client/ui-theme/src/client/settings-store.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AppearanceRowState {
    pub preference: ThemePreference,
    pub revision: f64,
}


// source: packages/client/ui-theme/src/client/settings-store.ts
pub type AppearanceRowActions = serde_json::Value;


// source: packages/client/ui-theme/src/client/settings-store.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FontRowState {
    #[serde(rename = "fontSizes")]
    pub font_sizes: FontSizes,
    #[serde(rename = "fontFamilies")]
    pub font_families: FontFamilies,
    pub revision: f64,
}


// source: packages/client/ui-theme/src/client/settings-store.ts
pub type FontRowActions = serde_json::Value;


// source: packages/client/ui-theme/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    pub preference: Volatile<ThemePreference>,
    #[serde(rename = "fontSize")]
    pub font_size: Volatile<f64>,
    #[serde(rename = "codeFontSize")]
    pub code_font_size: Volatile<f64>,
    #[serde(rename = "terminalFontSize")]
    pub terminal_font_size: Volatile<f64>,
    #[serde(rename = "textFontFamily")]
    pub text_font_family: Volatile<String>,
    #[serde(rename = "codeFontFamily")]
    pub code_font_family: Volatile<String>,
    #[serde(rename = "terminalFontFamily")]
    pub terminal_font_family: Volatile<String>,
}


// source: packages/client/ui-theme/src/theme-settings.ts
pub type ThemePreference = serde_json::Value;


// source: packages/client/ui-theme/src/theme-settings.ts
pub type FontRole = serde_json::Value;


// source: packages/client/ui-theme/src/theme-settings.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FontSizeSpec {
    pub field: String,
    pub variable: String,
    pub min: f64,
    pub max: f64,
    pub default: f64,
}


// source: packages/client/ui-theme/src/theme-settings.ts
pub type FontSizes = Readonly<std::collections::HashMap<FontRole, f64>>;


// source: packages/client/ui-theme/src/theme-settings.ts
pub type FontFamilies = Readonly<std::collections::HashMap<FontRole, String>>;


// source: packages/client/ui-theme/src/theme-settings.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ThemeSettings {
    pub preference: ThemePreference,
    #[serde(rename = "fontSize")]
    pub font_size: f64,
    #[serde(rename = "codeFontSize")]
    pub code_font_size: f64,
    #[serde(rename = "terminalFontSize")]
    pub terminal_font_size: f64,
    #[serde(rename = "textFontFamily")]
    pub text_font_family: String,
    #[serde(rename = "codeFontFamily")]
    pub code_font_family: String,
    #[serde(rename = "terminalFontFamily")]
    pub terminal_font_family: String,
}


// source: packages/client/ui-tool/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ToolImagesOwnerProps {
    pub images: Vec<MessageImageSource>,
    #[serde(rename = "loadImage")]
    pub load_image: MessageImageLoader,
    pub align: String,
}


// source: packages/client/ui-tool/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ToolCallCommonProps {
    #[serde(rename = "useDisclosure")]
    pub use_disclosure: UseDisclosure,
    #[serde(rename = "callId")]
    pub call_id: String,
    #[serde(rename = "toolName")]
    pub tool_name: String,
    pub cwd: Option<String>,
    pub home: Option<String>,
    #[serde(rename = "openFile")]
    pub open_file: serde_json::Value,
    #[serde(rename = "loadImage")]
    pub load_image: MessageImageLoader,
    pub inspect: Option<serde_json::Value>,
}


// source: packages/client/ui-tool/src/client/contract/slots.ts
pub type ToolCallPhaseProps = serde_json::Value;


// source: packages/client/ui-tool/src/client/contract/slots.ts
pub type ToolCallOwnerProps = serde_json::Value;


// source: packages/client/ui-tool/src/client/contract/slots.ts
pub type ToolCallViewProps = PropsRuntime<String>;


// source: packages/client/ui-tool/src/client/contract/slots.ts
pub type StartedToolCallViewProps = Exclude<ToolCallViewProps, serde_json::Value>;


// source: packages/client/ui-tool/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UserQuestionRecord {
    pub questions: Vec<AskUserQuestionItem>,
    pub answers: Vec<AskUserQuestionAnswerItem>,
}


// source: packages/client/ui-tool/src/client/contract/slots.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UserQuestionPanels {

}

// omitted interface member MethodSignature reveal
// omitted interface member MethodSignature review


// source: packages/client/ui-tool/src/client/contract/slots.ts
pub type ToolHostInfoInjected = serde_json::Value;


// source: packages/client/ui-tool/src/client/contract/slots.ts
pub type ToolTreeProps = serde_json::Value;


// source: packages/client/ui-tool/src/client/tool/components/QuestionToolRow.tsx
pub type QuestionToolRowProps = serde_json::Value;


// source: packages/client/ui-tool/src/client/tool/components/ToolDetails.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ToolDetailItem {
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    pub badge: Option<serde_json::Value>,
    pub status: Option<serde_json::Value>,
    #[serde(rename = "previousStatus")]
    pub previous_status: Option<String>,
    pub change: Option<serde_json::Value>,
    pub fields: Vec<serde_json::Value>,
    pub lines: Option<Vec<String>>,
    pub markdown: Option<String>,
    pub code: Option<serde_json::Value>,
    pub location: Option<serde_json::Value>,
    pub groups: Option<Vec<serde_json::Value>>,
}


// source: packages/client/ui-tool/src/client/tool/components/ToolDetails.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ToolDetailsModel {
    pub items: Vec<ToolDetailItem>,
    pub compact: Option<bool>,
    pub summary: Option<String>,
    #[serde(rename = "expandedSummary")]
    pub expanded_summary: Option<String>,
    pub empty: Option<String>,
    pub caption: Option<String>,
    pub unchanged: Option<serde_json::Value>,
}


// source: packages/client/ui-tool/src/client/tool/components/ToolDetails.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DetailContentProps {
    pub t: TranslateNS<String>,
    #[serde(rename = "onOpenFile")]
    pub on_open_file: Option<serde_json::Value>,
}


// source: packages/client/ui-tool/src/client/tool/components/ToolRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ToolRowProps {
    #[serde(rename = "useDisclosure")]
    pub use_disclosure: UseDisclosure,
    pub t: TranslateNS<String>,
    pub variant: ToolRowVariant,
    #[serde(rename = "toolName")]
    pub tool_name: Option<String>,
    pub icon: ReactNode,
    pub title: String,
    pub summary: String,
    #[serde(rename = "summarySuffix")]
    pub summary_suffix: Option<String>,
    #[serde(rename = "bodyRaw")]
    pub body_raw: Option<String>,
    pub output: Option<String>,
    #[serde(rename = "askQuestion")]
    pub ask_question: Option<AskQuestionCardModel>,
    #[serde(rename = "errorSummary")]
    pub error_summary: Option<String>,
    pub terminal: Option<TerminalCardModel>,
    pub diff: Option<DiffCardModel>,
    pub read: Option<ReadCardModel>,
    pub image: Option<ImageCardModel>,
    #[serde(rename = "renderSlot")]
    pub render_slot: Option<serde_json::Value>,
    #[serde(rename = "loadImage")]
    pub load_image: Option<MessageImageLoader>,
    pub search: Option<SearchCardModel>,
    pub web: Option<WebCardModelProps>,
    pub details: Option<ToolDetailsModel>,
    pub state: ToolRowState,
    #[serde(rename = "filePath")]
    pub file_path: Option<String>,
    #[serde(rename = "filePathLine")]
    pub file_path_line: Option<f64>,
    #[serde(rename = "onOpenFile")]
    pub on_open_file: Option<serde_json::Value>,
    #[serde(rename = "fileContextMenuProps")]
    pub file_context_menu_props: Option<ContextMenuTriggerProps>,
    #[serde(rename = "fileTargets")]
    pub file_targets: Option<Vec<ToolRowFileTarget>>,
    #[serde(rename = "fileTargetContextMenuProps")]
    pub file_target_context_menu_props: Option<serde_json::Value>,
    #[serde(rename = "urlContextMenuProps")]
    pub url_context_menu_props: Option<ContextMenuTriggerProps>,
    pub href: Option<String>,
    pub inspect: Option<serde_json::Value>,
}


// source: packages/client/ui-tool/src/client/tool/components/ToolRow.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FileTargetLinkProps {
    pub label: String,
    pub path: String,
    #[serde(rename = "onOpenFile")]
    pub on_open_file: serde_json::Value,
    #[serde(rename = "contextMenuProps")]
    pub context_menu_props: Option<ContextMenuTriggerProps>,
    #[serde(rename = "onLinkKeyDown")]
    pub on_link_key_down: serde_json::Value,
}


// source: packages/client/ui-tool/src/client/tool/file-menu.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ToolFileInjected {
    #[serde(rename = "resolveFilePath")]
    pub resolve_file_path: serde_json::Value,
}


// source: packages/client/ui-tool/src/client/tool/models/ask-question-card-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AnsweredQuestionCardItem {
    pub id: String,
    pub question: String,
    pub answers: Vec<String>,
}


// source: packages/client/ui-tool/src/client/tool/models/ask-question-card-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UnansweredQuestionCardItem {
    pub id: String,
    pub question: String,
}


// source: packages/client/ui-tool/src/client/tool/models/ask-question-card-model.ts
pub type AskQuestionCardModel = serde_json::Value;


// source: packages/client/ui-tool/src/client/tool/models/auto-review-denial.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AutoReviewDenialPresentation {
    pub summary: String,
    pub output: String,
}


// source: packages/client/ui-tool/src/client/tool/models/detail-model-shared.ts
pub type DetailTranslate = TranslateNS<String>;


// source: packages/client/ui-tool/src/client/tool/models/detail-model-shared.ts
pub type DetailItem = ToolDetailItem;


// source: packages/client/ui-tool/src/client/tool/models/details-card-model.ts
pub type Translate = TranslateNS<String>;


// source: packages/client/ui-tool/src/client/tool/models/details-card-model.ts
pub type DetailItem = serde_json::Value;


// source: packages/client/ui-tool/src/client/tool/models/diff-card-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DiffCardModel {
    pub card: Pick<DiffBlockProps, String>,
}


// source: packages/client/ui-tool/src/client/tool/models/diff-card-model.ts
pub type IntendedDiff = serde_json::Value;


// source: packages/client/ui-tool/src/client/tool/models/image-card-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ImageCardModel {
    pub path: String,
    pub images: Vec<serde_json::Value>,
    #[serde(rename = "extraText")]
    pub extra_text: Option<String>,
}


// source: packages/client/ui-tool/src/client/tool/models/image-card-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ImageMeta {
    pub path: String,
}


// source: packages/client/ui-tool/src/client/tool/models/office-card-model.ts
pub type OfficeTitleKey = Extract<LocaleKeysOf<String>, String>;


// source: packages/client/ui-tool/src/client/tool/models/office-card-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct OfficeRowModel {
    #[serde(rename = "titleKey")]
    pub title_key: OfficeTitleKey,
    pub summary: String,
    #[serde(rename = "filePath")]
    pub file_path: Option<String>,
}


// source: packages/client/ui-tool/src/client/tool/models/primitive-labels.ts
pub type T = TranslateNS<String>;


// source: packages/client/ui-tool/src/client/tool/models/raw-tool-call.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ParsedToolCall {
    pub name: String,
    pub args: std::collections::HashMap<String, serde_json::Value>,
}


// source: packages/client/ui-tool/src/client/tool/models/read-card-model.ts
pub type ReadCardModel = Pick<ReadBlockProps, String>;


// source: packages/client/ui-tool/src/client/tool/models/read-card-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ReadMeta {
    pub path: String,
    pub offset: f64,
    pub lines: Vec<ReadBlockLine>,
    #[serde(rename = "totalLines")]
    pub total_lines: f64,
    pub lang: Option<String>,
}


// source: packages/client/ui-tool/src/client/tool/models/search-card-model.ts
pub type DistributiveOmit<T, K> = serde_json::Value;


// source: packages/client/ui-tool/src/client/tool/models/search-card-model.ts
pub type SearchBlockModelProps = DistributiveOmit<SearchBlockProps, String>;


// source: packages/client/ui-tool/src/client/tool/models/search-card-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SearchCardModel {
    pub card: SearchBlockModelProps,
    pub recovery: Option<String>,
}


// source: packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalCardModel {
    pub card: Pick<TerminalBlockProps, String>,
    pub copy: serde_json::Value,
}


// source: packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LocalizedTerminalCardModel {
    pub card: Pick<TerminalBlockProps, String>,
    pub description: Option<String>,
}


// source: packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ShellCall {
    pub kind: String,
    pub command: String,
    pub description: Option<String>,
    pub workdir: Option<String>,
    pub persistent: bool,
    pub background: bool,
}


// source: packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TerminalSendCall {
    pub kind: String,
    pub text: String,
    #[serde(rename = "sessionId")]
    pub session_id: String,
    pub background: bool,
}


// source: packages/client/ui-tool/src/client/tool/models/todo-history.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TodoBaseline {
    pub todos: Option<Vec<TodoItem>>,
}


// source: packages/client/ui-tool/src/client/tool/models/todo-history.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TodoHistory {

}

// omitted interface member MethodSignature get


// source: packages/client/ui-tool/src/client/tool/models/todo-history.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TodoHistoryNode {
    pub data: TodoBaseline,
}


// source: packages/client/ui-tool/src/client/tool/models/tool-call-model.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ToolRowVariant {
    #[serde(rename = "search")]
    Search,
    #[serde(rename = "read")]
    Read,
    #[serde(rename = "bash")]
    Bash,
    #[serde(rename = "write")]
    Write,
    #[serde(rename = "edit")]
    Edit,
    #[serde(rename = "code")]
    Code,
    #[serde(rename = "others")]
    Others,
}


// source: packages/client/ui-tool/src/client/tool/models/tool-call-model.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum ToolRowState {
    #[serde(rename = "preparing")]
    Preparing,
    #[serde(rename = "running")]
    Running,
    #[serde(rename = "ok")]
    Ok,
    #[serde(rename = "error")]
    Error,
    #[serde(rename = "stopped")]
    Stopped,
}


// source: packages/client/ui-tool/src/client/tool/models/tool-call-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AutoReviewDenial {
    pub reason: Option<String>,
}


// source: packages/client/ui-tool/src/client/tool/models/tool-call-model.ts
pub type ToolTitleKey = serde_json::Value;


// source: packages/client/ui-tool/src/client/tool/models/tool-call-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ToolRowFileTarget {
    pub id: f64,
    pub from: Option<String>,
    pub label: String,
    #[serde(rename = "filePath")]
    pub file_path: Option<String>,
}


// source: packages/client/ui-tool/src/client/tool/models/tool-call-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ToolRowModel {
    pub variant: ToolRowVariant,
    #[serde(rename = "titleKey")]
    pub title_key: ToolTitleKey,
    pub summary: String,
    #[serde(rename = "filePath")]
    pub file_path: Option<String>,
    #[serde(rename = "fileTargets")]
    pub file_targets: Option<Vec<ToolRowFileTarget>>,
    #[serde(rename = "bodyRaw")]
    pub body_raw: Option<String>,
    pub output: Option<String>,
    #[serde(rename = "errorSummary")]
    pub error_summary: Option<String>,
    #[serde(rename = "autoReviewDenial")]
    pub auto_review_denial: Option<AutoReviewDenial>,
    pub state: ToolRowState,
}


// source: packages/client/ui-tool/src/client/tool/models/tool-call-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PatchSummary {
    pub summary: String,
    #[serde(rename = "filePath")]
    pub file_path: Option<String>,
    pub targets: Vec<ToolRowFileTarget>,
}


// source: packages/client/ui-tool/src/client/tool/models/web-card-model.ts
pub type DistributiveOmit<T, K> = serde_json::Value;


// source: packages/client/ui-tool/src/client/tool/models/web-card-model.ts
pub type WebCardModelProps = DistributiveOmit<WebBlockProps, String>;


// source: packages/client/ui-tool/src/client/tool/models/web-card-model.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WebSource {
    pub url: String,
    pub title: Option<String>,
    pub snippet: Option<String>,
    #[serde(rename = "publishedAt")]
    pub published_at: Option<String>,
}


// source: packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx
pub type GenericToolCardProps = serde_json::Value;


// source: packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AnsweredQuestion {
    pub id: String,
    pub question: String,
    pub answers: Vec<String>,
}


// source: packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AnswerPresentation {
    pub summary: String,
    pub transcript: Option<AskQuestionCardModel>,
    pub record: Option<UserQuestionRecord>,
}


// source: packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AskQuestionPanelInjected {
    #[serde(rename = "revealPanel")]
    pub reveal_panel: serde_json::Value,
    #[serde(rename = "reviewPanel")]
    pub review_panel: serde_json::Value,
}


// source: packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx
pub type AskQuestionRowProps = serde_json::Value;


// source: packages/client/ui-tool/src/client/tool/toolviews/bash-sample.tsx
pub type BashRowProps = serde_json::Value;


// source: packages/client/ui-tool/src/client/tool/toolviews/details-row.tsx
pub type DetailsRowProps = serde_json::Value;


// source: packages/client/ui-tool/src/client/tool/toolviews/file-mutation-row.tsx
pub type FileMutationRowProps = serde_json::Value;


// source: packages/client/ui-tool/src/client/tool/toolviews/office-row.tsx
pub type OfficeRowProps = ReadFamilyRowProps;


// source: packages/client/ui-tool/src/client/tool/toolviews/plan-summary.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PlanItemLike {
    pub content: Option<serde_json::Value>,
    pub status: Option<serde_json::Value>,
}


// source: packages/client/ui-tool/src/client/tool/toolviews/plan-summary.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PlanSummary {
    pub done: f64,
    pub total: f64,
    #[serde(rename = "activeContent")]
    pub active_content: Option<String>,
    #[serde(rename = "activeExtra")]
    pub active_extra: f64,
}


// source: packages/client/ui-tool/src/client/tool/toolviews/read-family-row.tsx
pub type ReadFamilyRowProps = serde_json::Value;


// source: packages/client/ui-tool/src/client/tool/toolviews/read-family-row.tsx
pub type ReadImageRowProps = serde_json::Value;


// source: packages/client/ui-tool/src/client/tool/toolviews/read-family-row.tsx
pub type ReadFamilyCard = Pick<ToolRowProps, String>;


// source: packages/client/ui-tool/src/client/tool/toolviews/read-row.tsx
pub type ReadRowProps = serde_json::Value;


// source: packages/client/ui-tool/src/client/tool/toolviews/search-row.tsx
pub type SearchRowProps = serde_json::Value;


// source: packages/client/ui-tool/src/client/tool/toolviews/todo-row.tsx
pub type TodoHistoryInjected = serde_json::Value;


// source: packages/client/ui-tool/src/client/tool/toolviews/todo-row.tsx
pub type TodoRowProps = serde_json::Value;


// source: packages/client/ui-tool/src/client/tool/toolviews/todo-row.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RowSummary {
    pub text: String,
    pub extra: f64,
}


// source: packages/client/ui-tool/src/client/tool/toolviews/web-row.tsx
pub type WebRowProps = serde_json::Value;


// source: packages/client/ui-trajectory/src/client/TrajectoryGroupHeader.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectoryGroupHeaderProps {
    pub title: String,
    pub description: Option<String>,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TableRecord {
    pub turn: Option<f64>,
    pub section: f64,
    pub group: String,
    #[serde(rename = "groupStart")]
    pub group_start: bool,
    #[serde(rename = "turnStart")]
    pub turn_start: bool,
    pub cell: TrajectoryCellProps,
    #[serde(rename = "turnEnd")]
    pub turn_end: bool,
    #[serde(rename = "collapsedSummary")]
    pub collapsed_summary: Option<String>,
    #[serde(rename = "collapsedSummaryKind")]
    pub collapsed_summary_kind: Option<String>,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct VirtualRowStructure {
    pub height: f64,
    pub key: String,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum DetailTab {
    #[serde(rename = "system-prompt")]
    SystemPrompt,
    #[serde(rename = "tools")]
    Tools,
    #[serde(rename = "overview")]
    Overview,
    #[serde(rename = "rendered")]
    Rendered,
    #[serde(rename = "raw")]
    Raw,
    #[serde(rename = "source")]
    Source,
    #[serde(rename = "input")]
    Input,
    #[serde(rename = "output")]
    Output,
    #[serde(rename = "schema")]
    Schema,
    #[serde(rename = "options")]
    Options,
    #[serde(rename = "usage")]
    Usage,
    #[serde(rename = "timing")]
    Timing,
    #[serde(rename = "diff")]
    Diff,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum RecordState {
    #[serde(rename = "complete")]
    Complete,
    #[serde(rename = "running")]
    Running,
    #[serde(rename = "error")]
    Error,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DetailTabItem {
    pub id: DetailTab,
    #[serde(rename = "labelKey")]
    pub label_key: TrajectoryKey,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ParentRecords {
    pub message: Option<TableRecord>,
    pub tool: Option<TableRecord>,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ToolCallTextParts {
    pub program: bool,
    pub name: String,
    pub args: Option<String>,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SelectedRequest {
    pub identity: String,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DetailsResizeDrag {
    #[serde(rename = "pointerId")]
    pub pointer_id: f64,
    #[serde(rename = "startX")]
    pub start_x: f64,
    #[serde(rename = "startWidth")]
    pub start_width: f64,
    #[serde(rename = "splitWidth")]
    pub split_width: f64,
    #[serde(rename = "startToolRequestOffset")]
    pub start_tool_request_offset: f64,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub type TrajectorySplitStyle = serde_json::Value;


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub type RequestBoundaryStyle = serde_json::Value;


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub type VirtualSpacerStyle = serde_json::Value;


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct OlderLoadAnchor {
    #[serde(rename = "historyStartSeq")]
    pub history_start_seq: Option<f64>,
    #[serde(rename = "scrollHeight")]
    pub scroll_height: f64,
    #[serde(rename = "scrollTop")]
    pub scroll_top: f64,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectoryTableProps {
    #[serde(rename = "watchToolResult")]
    pub watch_tool_result: Option<WatchToolResult>,
    #[serde(rename = "stringWrapping")]
    pub string_wrapping: Option<serde_json::Value>,
    pub t: TrajectoryTranslate,
    #[serde(rename = "renderSlot")]
    pub render_slot: serde_json::Value,
    #[serde(rename = "loadImage")]
    pub load_image: MessageImageLoader,
    #[serde(rename = "requestNumbers")]
    pub request_numbers: Option<Vec<TrajectoryRequestNumber>>,
    pub turns: Vec<TrajectoryTurnModel>,
    #[serde(rename = "streamingCells")]
    pub streaming_cells: Option<Vec<TrajectoryCellProps>>,
    #[serde(rename = "timelineFocusIndexes")]
    pub timeline_focus_indexes: Option<ReadonlySet<f64>>,
    #[serde(rename = "searchMatchIndexes")]
    pub search_match_indexes: Option<ReadonlySet<f64>>,
    #[serde(rename = "onSelectedIndexChange")]
    pub on_selected_index_change: Option<serde_json::Value>,
    #[serde(rename = "onRecordSelect")]
    pub on_record_select: Option<serde_json::Value>,
    #[serde(rename = "recordSelection")]
    pub record_selection: Option<serde_json::Value>,
    #[serde(rename = "recordFocus")]
    pub record_focus: Option<serde_json::Value>,
    #[serde(rename = "historyLoading")]
    pub history_loading: Option<bool>,
    #[serde(rename = "olderHistoryLoading")]
    pub older_history_loading: Option<bool>,
    #[serde(rename = "historyStartSeq")]
    pub history_start_seq: Option<f64>,
    #[serde(rename = "hasOlderRecords")]
    pub has_older_records: Option<bool>,
    #[serde(rename = "onLoadOlder")]
    pub on_load_older: Option<serde_json::Value>,
    #[serde(rename = "onClearSelection")]
    pub on_clear_selection: Option<serde_json::Value>,
    #[serde(rename = "collapsedTurns")]
    pub collapsed_turns: ReadonlySet<f64>,
    #[serde(rename = "onToggleTurn")]
    pub on_toggle_turn: serde_json::Value,
    #[serde(rename = "collapsedAssistants")]
    pub collapsed_assistants: ReadonlySet<String>,
    #[serde(rename = "onToggleAssistant")]
    pub on_toggle_assistant: serde_json::Value,
    #[serde(rename = "collapsedTools")]
    pub collapsed_tools: ReadonlySet<String>,
    #[serde(rename = "onToggleTool")]
    pub on_toggle_tool: serde_json::Value,
    #[serde(rename = "inspectCallId")]
    pub inspect_call_id: Option<String>,
    #[serde(rename = "onInspectApplied")]
    pub on_inspect_applied: Option<serde_json::Value>,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectoryRequestNumberBase {
    pub group: String,
    pub number: f64,
    pub status: Option<String>,
    #[serde(rename = "startedAt")]
    pub started_at: Option<f64>,
    #[serde(rename = "completedAt")]
    pub completed_at: Option<f64>,
    pub error: Option<String>,
    #[serde(rename = "errorCode")]
    pub error_code: Option<String>,
    pub retry: Option<f64>,
    #[serde(rename = "maxRetries")]
    pub max_retries: Option<f64>,
    #[serde(rename = "retryDelayMs")]
    pub retry_delay_ms: Option<f64>,
    #[serde(rename = "resultSeq")]
    pub result_seq: Option<f64>,
    pub provider: Option<String>,
    pub model: Option<String>,
    #[serde(rename = "requestConfig")]
    pub request_config: Option<AssistantRequestConfig>,
    pub usage: Option<TrajectoryUsage>,
    #[serde(rename = "cumulativeUsage")]
    pub cumulative_usage: Option<TrajectoryUsage>,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub type TrajectoryRequestNumber = serde_json::Value;


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectoryUsage {
    pub input: Option<f64>,
    #[serde(rename = "cacheRead")]
    pub cache_read: Option<f64>,
    #[serde(rename = "cacheWrite")]
    pub cache_write: Option<f64>,
    pub output: Option<f64>,
    pub reasoning: Option<f64>,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RecordPresentationValue {
    #[serde(rename = "displayText")]
    pub display_text: String,
    #[serde(rename = "listDisplayText")]
    pub list_display_text: String,
    #[serde(rename = "resultText")]
    pub result_text: Option<String>,
    #[serde(rename = "toolCallOnly")]
    pub tool_call_only: bool,
    #[serde(rename = "toolCallText")]
    pub tool_call_text: Option<ToolCallTextParts>,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PromptDiffLine {
    pub kind: String,
    pub text: String,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ParsedToolSchema {
    pub name: String,
    pub description: String,
    pub parameters: serde_json::Value,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTimeline.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TimelineRecordDetail {
    #[serde(rename = "decodingMs")]
    pub decoding_ms: Option<f64>,
    #[serde(rename = "durationMs")]
    pub duration_ms: Option<f64>,
    #[serde(rename = "startedAt")]
    pub started_at: Option<f64>,
    #[serde(rename = "ttftMs")]
    pub ttft_ms: Option<f64>,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTimeline.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct FractionRange {
    pub start: f64,
    pub end: f64,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTimeline.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct HoverPoint {
    pub fraction: f64,
    #[serde(rename = "recordIndex")]
    pub record_index: Option<f64>,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTimeline.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PanGesture {
    #[serde(rename = "anchorClientX")]
    pub anchor_client_x: f64,
    #[serde(rename = "anchorStart")]
    pub anchor_start: f64,
    pub moved: bool,
    pub pannable: bool,
    #[serde(rename = "pointerId")]
    pub pointer_id: f64,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTimeline.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectoryTimelineProps {
    pub t: TrajectoryTranslate,
    pub turns: Vec<TrajectoryTurnModel>,
    pub mode: TrajectoryTimelineMode,
    pub range: Option<TrajectoryTimeRange>,
    #[serde(rename = "hasEarlierRecords")]
    pub has_earlier_records: Option<bool>,
    #[serde(rename = "onLoadEarlier")]
    pub on_load_earlier: Option<serde_json::Value>,
    #[serde(rename = "selectedIndex")]
    pub selected_index: Option<f64>,
    #[serde(rename = "searchMatchIndexes")]
    pub search_match_indexes: Option<ReadonlySet<f64>>,
    #[serde(rename = "onRangeChange")]
    pub on_range_change: serde_json::Value,
    #[serde(rename = "onRecordSelect")]
    pub on_record_select: Option<serde_json::Value>,
    #[serde(rename = "onRecordFocus")]
    pub on_record_focus: Option<serde_json::Value>,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryToolbar.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectoryToolbarProps {
    #[serde(rename = "actualDuration")]
    pub actual_duration: bool,
    #[serde(rename = "onActualDurationChange")]
    pub on_actual_duration_change: serde_json::Value,
    #[serde(rename = "actualTime")]
    pub actual_time: bool,
    #[serde(rename = "onActualTimeChange")]
    pub on_actual_time_change: serde_json::Value,
    #[serde(rename = "allTurnsCollapsed")]
    pub all_turns_collapsed: bool,
    #[serde(rename = "onToggleAllTurns")]
    pub on_toggle_all_turns: serde_json::Value,
    #[serde(rename = "allAssistantsCollapsed")]
    pub all_assistants_collapsed: bool,
    #[serde(rename = "onToggleAllAssistants")]
    pub on_toggle_all_assistants: serde_json::Value,
    #[serde(rename = "allSubCallsCollapsed")]
    pub all_sub_calls_collapsed: bool,
    #[serde(rename = "onToggleAllSubCalls")]
    pub on_toggle_all_sub_calls: serde_json::Value,
    #[serde(rename = "searchQuery")]
    pub search_query: String,
    #[serde(rename = "onSearchQueryChange")]
    pub on_search_query_change: serde_json::Value,
    pub t: TranslateNS<serde_json::Value>,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTurn.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectoryTurnProps {
    pub turn: f64,
    pub children: Option<ReactNode>,
    pub t: TrajectoryTranslate,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTurnHeader.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectoryTurnHeaderProps {
    pub turn: f64,
    pub t: TrajectoryTranslate,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryView.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectoryViewInjected {
    #[serde(rename = "jsonStringWrapping")]
    pub json_string_wrapping: Option<Omit<NonNullable<serde_json::Value>, String>>,
    pub hooks: serde_json::Value,
    #[serde(rename = "loadOlder")]
    pub load_older: serde_json::Value,
    #[serde(rename = "loadImage")]
    pub load_image: MessageImageLoader,
    #[serde(rename = "setActualDuration")]
    pub set_actual_duration: serde_json::Value,
    #[serde(rename = "watchToolResult")]
    pub watch_tool_result: Option<WatchToolResult>,
}


// source: packages/client/ui-trajectory/src/client/TrajectoryView.tsx
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UsageLike {
    #[serde(rename = "inputTokens")]
    pub input_tokens: Option<f64>,
    #[serde(rename = "cacheReadTokens")]
    pub cache_read_tokens: Option<f64>,
    #[serde(rename = "cacheWriteTokens")]
    pub cache_write_tokens: Option<f64>,
    #[serde(rename = "outputTokens")]
    pub output_tokens: Option<f64>,
    #[serde(rename = "reasoningTokens")]
    pub reasoning_tokens: Option<f64>,
}


// source: packages/client/ui-trajectory/src/client/code-program.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CodeProgram {
    #[serde(rename = "rawInput")]
    pub raw_input: String,
    pub source: String,
    pub description: String,
    pub arguments: std::collections::HashMap<String, serde_json::Value>,
    pub language: Option<String>,
}


// source: packages/client/ui-trajectory/src/client/layout.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectoryGroupModel {
    pub title: String,
    pub description: Option<String>,
    pub cells: Vec<TrajectoryCellProps>,
}


// source: packages/client/ui-trajectory/src/client/layout.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectoryTurnModel {
    pub turn: Option<f64>,
    pub groups: Vec<TrajectoryGroupModel>,
}


// source: packages/client/ui-trajectory/src/client/layout.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectoryLayoutInput {
    #[serde(rename = "systemPrompts")]
    pub system_prompts: Option<serde_json::Value>,
    pub nodes: serde_json::Value,
    #[serde(rename = "eventLocations")]
    pub event_locations: Option<std::collections::HashMap<f64, ConversationLocation>>,
    pub partial: serde_json::Value,
    #[serde(rename = "runningCalls")]
    pub running_calls: serde_json::Value,
    pub requests: Option<Vec<RequestView>>,
    #[serde(rename = "callSchemas")]
    pub call_schemas: Option<serde_json::Value>,
}


// source: packages/client/ui-trajectory/src/client/layout.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UsageLike {
    #[serde(rename = "inputTokens")]
    pub input_tokens: Option<f64>,
    #[serde(rename = "cacheReadTokens")]
    pub cache_read_tokens: Option<f64>,
    #[serde(rename = "cacheWriteTokens")]
    pub cache_write_tokens: Option<f64>,
    #[serde(rename = "outputTokens")]
    pub output_tokens: Option<f64>,
    #[serde(rename = "reasoningTokens")]
    pub reasoning_tokens: Option<f64>,
}


// source: packages/client/ui-trajectory/src/client/layout.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LaidCell {
    pub cell: TrajectoryCellProps,
    #[serde(rename = "absTime")]
    pub abs_time: Option<f64>,
    #[serde(rename = "toolName")]
    pub tool_name: Option<String>,
    #[serde(rename = "callId")]
    pub call_id: Option<String>,
    #[serde(rename = "subCalls")]
    pub sub_calls: Option<Vec<ToolCallBlock>>,
}


// source: packages/client/ui-trajectory/src/client/layout.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LaidGroup {
    pub title: String,
    pub laid: Vec<LaidCell>,
}


// source: packages/client/ui-trajectory/src/client/layout.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnBucket {
    pub groups: Vec<LaidGroup>,
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub type AssistantRequestView = Extract<RequestView, serde_json::Value>;


// source: packages/client/ui-trajectory/src/client/layout.ts
pub type CompactionRequestView = Extract<RequestView, serde_json::Value>;


// source: packages/client/ui-trajectory/src/client/layout.ts
pub type InputNode = Extract<serde_json::Value, serde_json::Value>;


// source: packages/client/ui-trajectory/src/client/layout.ts
pub type OrderedLayoutEntry = serde_json::Value;


// source: packages/client/ui-trajectory/src/client/locales.ts
pub type TrajectoryKey = serde_json::Value;


// source: packages/client/ui-trajectory/src/client/locales.ts
pub type TrajectoryTranslate = serde_json::Value;


// source: packages/client/ui-trajectory/src/client/timeline.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum TrajectoryTimelineMode {
    #[serde(rename = "sequence")]
    Sequence,
    #[serde(rename = "duration")]
    Duration,
    #[serde(rename = "time")]
    Time,
    #[serde(rename = "actual")]
    Actual,
}


// source: packages/client/ui-trajectory/src/client/timeline.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectoryTimeRange {
    pub start: f64,
    pub end: f64,
}


// source: packages/client/ui-trajectory/src/client/timeline.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectoryTimelineSpan {
    pub index: f64,
    #[serde(rename = "isError")]
    pub is_error: bool,
    pub kind: TrajectoryCellKind,
    pub label: String,
    pub lane: f64,
}


// source: packages/client/ui-trajectory/src/client/timeline.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectoryTimelineTurnBoundary {
    pub turn: f64,
    pub time: f64,
}


// source: packages/client/ui-trajectory/src/client/timeline.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectoryTimelineModel {
    pub spans: Vec<TrajectoryTimelineSpan>,
    #[serde(rename = "turnBoundaries")]
    pub turn_boundaries: Vec<TrajectoryTimelineTurnBoundary>,
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct UsageValue {
    #[serde(rename = "inputTokens")]
    pub input_tokens: f64,
    #[serde(rename = "outputTokens")]
    pub output_tokens: f64,
    #[serde(rename = "cacheReadTokens")]
    pub cache_read_tokens: Option<f64>,
    #[serde(rename = "cacheWriteTokens")]
    pub cache_write_tokens: Option<f64>,
    #[serde(rename = "reasoningTokens")]
    pub reasoning_tokens: Option<f64>,
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RetryValue {
    pub message: String,
    pub code: Option<String>,
    pub retry: f64,
    #[serde(rename = "maxRetries")]
    pub max_retries: Option<f64>,
    #[serde(rename = "delayMs")]
    pub delay_ms: f64,
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AssistantState {
    pub turn: f64,
    pub step: f64,
    #[serde(rename = "startSeq")]
    pub start_seq: f64,
    #[serde(rename = "startTime")]
    pub start_time: f64,
    pub started: bool,
    pub blocks: Vec<Option<AssistantBlock>>,
    #[serde(rename = "visibleBlocks")]
    pub visible_blocks: f64,
    #[serde(rename = "firstVisibleSeq")]
    pub first_visible_seq: Option<f64>,
    #[serde(rename = "firstVisibleTime")]
    pub first_visible_time: Option<f64>,
    #[serde(rename = "firstTokenTime")]
    pub first_token_time: Option<f64>,
    pub r#final: Option<ConversationMatch>,
    pub usage: Option<UsageValue>,
    pub retry: Option<RetryValue>,
    #[serde(rename = "stepEnd")]
    pub step_end: Option<ConversationMatch>,
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TurnEndState {
    pub turn: f64,
    pub seq: f64,
    pub time: f64,
    pub error: Option<String>,
    #[serde(rename = "errorCode")]
    pub error_code: Option<String>,
}


// source: packages/client/ui-trajectory/src/client/trajectory-compaction-definition.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct CompactionState {
    pub start: ConversationMatch,
    pub summary: Option<ConversationMatch>,
    pub end: Option<ConversationMatch>,
    pub checkpoint: Option<ConversationMatch>,
}


// source: packages/client/ui-trajectory/src/client/trajectory-compaction-definition.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionEndState {
    pub seq: f64,
    pub time: f64,
}


// source: packages/client/ui-trajectory/src/client/trajectory-contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectoryRequestHeaderState {
    pub seq: f64,
    pub time: f64,
    pub prompt: ConversationPromptSnapshot,
    pub change: Option<RequestPromptChange>,
    pub location: ConversationLocation,
}


// source: packages/client/ui-trajectory/src/client/trajectory-contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectoryPartialAssistant {
    pub timing: Option<Pick<AssistantTiming, String>>,
}


// source: packages/client/ui-trajectory/src/client/trajectory-contract.ts
pub type TrajectoryContribution = serde_json::Value;


// source: packages/client/ui-trajectory/src/client/trajectory-contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectoryConversationViewNode {
    pub target: String,
    #[serde(rename = "anchorSeq")]
    pub anchor_seq: f64,
    pub location: ConversationLocation,
    pub data: TrajectoryContribution,
}


// source: packages/client/ui-trajectory/src/client/trajectory-contract.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectorySnapshot {
    #[serde(rename = "systemPrompts")]
    pub system_prompts: Option<Vec<SystemPromptNode>>,
    #[serde(rename = "eventNodes")]
    pub event_nodes: Vec<ConversationNode>,
    #[serde(rename = "eventLocations")]
    pub event_locations: std::collections::HashMap<f64, ConversationLocation>,
    pub requests: Vec<RequestView>,
    #[serde(rename = "callSchemas")]
    pub call_schemas: std::collections::HashMap<String, serde_json::Value>,
    pub partial: Option<TrajectoryPartialAssistant>,
    #[serde(rename = "runningCalls")]
    pub running_calls: Vec<RunningToolCall>,
}


// source: packages/client/ui-trajectory/src/client/trajectory-contract.ts
pub type UseTrajectory = SnapshotSelectorHook<TrajectorySnapshot>;


// source: packages/client/ui-trajectory/src/client/trajectory-event-projection.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DisplayFailure {
    pub code: Option<String>,
    pub message: String,
}


// source: packages/client/ui-trajectory/src/client/trajectory-message-definitions.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InboxIdentity {
    pub id: String,
}


// source: packages/client/ui-trajectory/src/client/trajectory-message-definitions.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InboxSplice {
    pub start: f64,
    #[serde(rename = "removedCount")]
    pub removed_count: Option<f64>,
    pub inserted: Vec<InboxIdentity>,
    pub outcome: Option<String>,
}


// source: packages/client/ui-trajectory/src/client/trajectory-message-definitions.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PendingSnapshot {
    pub kind: String,
    pub ids: Vec<String>,
}


// source: packages/client/ui-trajectory/src/client/trajectory-message-definitions.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct PendingSplice {
    pub kind: String,
    pub previous: PendingState,
    pub start: f64,
    #[serde(rename = "removedCount")]
    pub removed_count: f64,
    pub inserted: Vec<String>,
}


// source: packages/client/ui-trajectory/src/client/trajectory-message-definitions.ts
pub type PendingState = serde_json::Value;


// source: packages/client/ui-trajectory/src/client/trajectory-message-definitions.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct InboxState {
    pub pending: PendingState,
    #[serde(rename = "currentClaimed")]
    pub current_claimed: ReadonlySet<String>,
}


// source: packages/client/ui-trajectory/src/client/trajectory-message-definitions.ts
pub type MessageNode = serde_json::Value;


// source: packages/client/ui-trajectory/src/client/trajectory-record.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum TrajectoryCellKind {
    #[serde(rename = "system")]
    System,
    #[serde(rename = "user")]
    User,
    #[serde(rename = "context")]
    Context,
    #[serde(rename = "compacted")]
    Compacted,
    #[serde(rename = "message")]
    Message,
    #[serde(rename = "tool")]
    Tool,
    #[serde(rename = "subtool")]
    Subtool,
}


// source: packages/client/ui-trajectory/src/client/trajectory-record.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct AssistantMetricDetail {
    #[serde(rename = "timingRecorded")]
    pub timing_recorded: bool,
    #[serde(rename = "stepStartTime")]
    pub step_start_time: Option<f64>,
    #[serde(rename = "firstTokenTime")]
    pub first_token_time: Option<f64>,
    #[serde(rename = "completedTime")]
    pub completed_time: Option<f64>,
    #[serde(rename = "usageProvided")]
    pub usage_provided: bool,
    #[serde(rename = "outputTokens")]
    pub output_tokens: Option<f64>,
}


// source: packages/client/ui-trajectory/src/client/trajectory-record.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectorySourceBlock {
    pub r#type: String,
    pub content: String,
    pub attachment: Option<ImageAttachmentRef>,
    pub file: Option<FileAttachmentRef>,
    #[serde(rename = "callId")]
    pub call_id: Option<String>,
    #[serde(rename = "toolName")]
    pub tool_name: Option<String>,
}


// source: packages/client/ui-trajectory/src/client/trajectory-record.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectoryCellProps {
    pub index: f64,
    #[serde(rename = "recordId")]
    pub record_id: Option<String>,
    pub kind: TrajectoryCellKind,
    pub text: String,
    #[serde(rename = "previewMarkdown")]
    pub preview_markdown: Option<String>,
    #[serde(rename = "opensTurn")]
    pub opens_turn: Option<bool>,
    #[serde(rename = "sourceSeq")]
    pub source_seq: Option<f64>,
    #[serde(rename = "messageSource")]
    pub message_source: Option<serde_json::Value>,
    #[serde(rename = "requestOnly")]
    pub request_only: Option<bool>,
    #[serde(rename = "inputDetail")]
    pub input_detail: Option<String>,
    #[serde(rename = "promptDetail")]
    pub prompt_detail: Option<ConversationPromptSnapshot>,
    #[serde(rename = "systemPromptDetail")]
    pub system_prompt_detail: Option<String>,
    #[serde(rename = "previousPromptDetail")]
    pub previous_prompt_detail: Option<ConversationPromptSnapshot>,
    #[serde(rename = "outputDetail")]
    pub output_detail: Option<String>,
    #[serde(rename = "resultSeq")]
    pub result_seq: Option<f64>,
    #[serde(rename = "thinkingDetail")]
    pub thinking_detail: Option<String>,
    #[serde(rename = "sourceBlocks")]
    pub source_blocks: Option<Vec<TrajectorySourceBlock>>,
    #[serde(rename = "outputBlocks")]
    pub output_blocks: Option<Vec<TrajectorySourceBlock>>,
    #[serde(rename = "schemaDetail")]
    pub schema_detail: Option<String>,
    #[serde(rename = "assistantMetrics")]
    pub assistant_metrics: Option<AssistantMetricDetail>,
    pub result: Option<String>,
    #[serde(rename = "resultPreviewMarkdown")]
    pub result_preview_markdown: Option<String>,
    #[serde(rename = "callId")]
    pub call_id: Option<String>,
    #[serde(rename = "toolName")]
    pub tool_name: Option<String>,
    #[serde(rename = "isError")]
    pub is_error: Option<bool>,
    #[serde(rename = "timeSeconds")]
    pub time_seconds: Option<f64>,
    #[serde(rename = "startedAt")]
    pub started_at: Option<f64>,
    pub input: Option<f64>,
    #[serde(rename = "cacheRead")]
    pub cache_read: Option<f64>,
    #[serde(rename = "cacheWrite")]
    pub cache_write: Option<f64>,
    pub output: Option<f64>,
    pub think: Option<f64>,
    pub selected: Option<bool>,
}


// source: packages/client/ui-trajectory/src/client/trajectory-request-header-definition.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectorySystemMessageState {
    pub header: Option<TrajectoryRequestHeaderState>,
}


// source: packages/client/ui-trajectory/src/client/trajectory-search-index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SearchEntry {
    pub sources: Vec<String>,
    pub text: String,
}


// source: packages/client/ui-trajectory/src/client/trajectory-search-index.ts
#[derive(Clone, Debug, Default)]
pub struct TrajectorySearchIndex {
    pub entries: serde_json::Value,
    pub layouts: Option<Vec<Vec<TrajectoryTurnModel>>>,
}


// source: packages/client/ui-trajectory/src/client/trajectory-snapshot-builder.ts
pub type AssistantRequest = Extract<RequestView, serde_json::Value>;


// source: packages/client/ui-trajectory/src/client/trajectory-snapshot-builder.ts
pub type ToolSchema = serde_json::Value;


// source: packages/client/ui-trajectory/src/client/trajectory-snapshot-builder.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct StepHeaders {
    pub latest: TrajectoryRequestHeaderState,
    pub change: Option<RequestPromptChange>,
}


// source: packages/client/ui-trajectory/src/client/trajectory-snapshot-builder.ts
#[derive(Clone, Debug, Default)]
pub struct TrajectorySnapshotBuilder {
    pub nodes: serde_json::Value,
    pub positions: serde_json::Value,
    pub contributions: Vec<TrajectoryConversationViewNode>,
    pub empty: serde_json::Value,
}


// source: packages/client/ui-trajectory/src/client/trajectory-tool-definition.ts
pub type ToolCallBlock = serde_json::Value;


// source: packages/client/ui-trajectory/src/client/trajectory-tool-definition.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ToolState {
    #[serde(rename = "rootId")]
    pub root_id: String,
    pub calls: std::collections::HashMap<String, ToolCallBlock>,
    pub children: std::collections::HashMap<String, Vec<String>>,
    pub parents: std::collections::HashMap<String, String>,
}


// source: packages/client/ui-trajectory/src/client/trajectory-tool-definition.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct DispatchData {
    #[serde(rename = "parentCallId")]
    pub parent_call_id: String,
    #[serde(rename = "subCallId")]
    pub sub_call_id: String,
    pub name: String,
    pub arguments: serde_json::Value,
    #[serde(rename = "isError")]
    pub is_error: Option<bool>,
    pub error: Option<serde_json::Value>,
    pub content: Option<serde_json::Value>,
    pub meta: Option<serde_json::Value>,
}


// source: packages/client/ui-trajectory/src/client/trajectory-virtual-rows.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct VirtualizableTrajectoryRecord {
    pub cell: TrajectoryCellProps,
    #[serde(rename = "collapsedSummaryKind")]
    pub collapsed_summary_kind: Option<String>,
}


// source: packages/client/ui-trajectory/src/client/trajectory-virtual-rows.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectoryVirtualRowEntry<T> {
    #[serde(rename = "logicalIndex")]
    pub logical_index: f64,
    pub record: T,
}


// source: packages/client/ui-trajectory/src/client/trajectory-virtual-rows.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct TrajectoryVirtualRow<T> {
    pub entries: Vec<TrajectoryVirtualRowEntry<T>>,
    pub height: f64,
    pub key: String,
}


// source: packages/client/ui-trajectory/src/client/watch-tool-result.ts
pub type WatchToolResult = serde_json::Value;


// source: packages/client/ui-trajectory/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct LiveResults {
    pub values: std::collections::HashMap<serde_json::Value, JsonValue>,
    pub listeners: std::collections::HashSet<serde_json::Value>,
}


// source: packages/client/ui-trajectory/src/index.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Config {
    #[serde(rename = "maxResultsPerSession")]
    pub max_results_per_session: f64,
}


// source: packages/client/ui-trajectory/src/index.ts
#[derive(Clone, Debug, Default)]
pub struct SessionToolResults {
    pub inject: serde_json::Value,
    pub config: Z<Partial<Config>, Config>,
    pub results: serde_json::Value,
    pub lifetime: serde_json::Value,
}


// source: packages/client/ui-trajectory/src/types.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct SessionToolResultRequest {
    #[serde(rename = "sessionId")]
    pub session_id: SessionId,
    pub seq: f64,
}


// source: packages/client/ui-trajectory/src/types.ts
pub type SessionToolResultValue = serde_json::Value;


// source: packages/client/web/src/boot-client.ts
pub type EntryStateLabel = serde_json::Value;


// source: packages/client/web/src/boot-client.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct ClientBootOptions {
    pub ctx: Context,
    pub modules: ClientModuleLoader,
    pub manifest: BootManifest,
    #[serde(rename = "onEntryState")]
    pub on_entry_state: Option<serde_json::Value>,
}


// source: packages/client/web/src/boot-page.ts
#[derive(Clone, Debug, Default)]
pub struct BootPage {
    pub root: HTMLDivElement,
    pub card: HTMLDivElement,
    pub wordmark: HTMLDivElement,
    pub spinner: HTMLDivElement,
    pub hint: HTMLDivElement,
    pub states: serde_json::Value,
    pub active: serde_json::Value,
    pub total: serde_json::Value,
    pub failure: Option<String>,
}


// source: packages/client/web/src/boot.ts
pub type BootSeams = Pick<ClientModuleCreateOptions, String>;


// source: packages/client/web/src/boot.ts
#[derive(Clone, Debug, Default)]
pub struct AppWebEntry {
    pub container: HTMLElement,
    pub seams: Option<BootSeams>,
    pub page: BootPage,
    pub ctx: Option<Context>,
    pub stop_drag_recall: Option<serde_json::Value>,
    pub modules: Option<ClientModuleSystem>,
    pub manifest: BootManifest,
}


// source: packages/client/web/src/loader-status.ts
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum LoaderEntryState {
    #[serde(rename = "pending")]
    Pending,
    #[serde(rename = "loading")]
    Loading,
    #[serde(rename = "active")]
    Active,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "disposed")]
    Disposed,
    #[serde(rename = "unloading")]
    Unloading,
}


// source: packages/client/web/src/platform.ts
pub type PlatformModule = serde_json::Value;


// source: packages/client/web/src/window-drag/recall.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct WindowDragRecallOptions {
    pub document: Document,
    #[serde(rename = "scheduleFrame")]
    pub schedule_frame: Option<serde_json::Value>,
    #[serde(rename = "watchBox")]
    pub watch_box: Option<serde_json::Value>,
}


// source: packages/client/web/src/window-drag/regions.ts
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct RegionRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub draggable: bool,
}

