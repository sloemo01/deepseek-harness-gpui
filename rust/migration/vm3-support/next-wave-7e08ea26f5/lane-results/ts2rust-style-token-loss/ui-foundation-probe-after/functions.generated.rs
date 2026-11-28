// GENERATED MIGRATION SKELETON — complete exact behavior from IR.
#![allow(dead_code, unused_variables)]


// source: packages/client/config/src/client/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/config/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/api-request-trust.ts
pub fn header(headers: serde_json::Value, name: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/api-request-trust.ts
pub fn parse_authority(authority: String, scheme: String) -> Option<URL> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/api-request-trust.ts
pub fn assert_trusted_authority(entry: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/api-request-trust.ts
pub fn canonical_authority(entry: String, entry_url: URL) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/api-request-trust.ts
pub fn is_trusted_authority(host_url: URL, trusted_hosts: Vec<String>, protocol: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/api-request-trust.ts
pub fn is_remote_authority(entry: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/api-request-trust.ts
pub fn is_bind_address_authority(host_url: URL, bind_host: Option<String>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/api-request-trust.ts
pub fn is_trusted_api_request(request: ConnectionTrustRequest, trusted_hosts: Vec<String>, bind_host: Option<String>, protocol: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/api-request-trust.ts
pub fn is_same_authority_origin(origin: String, host: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/authentication.ts
impl ConnectionAuthentication {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, provider: AuthenticationProvider) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn authenticate(&self, request: ConnectionTrustRequest) -> PeerAdmission {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/connection/src/client/api.ts
pub fn result_of<T>(response: RpcResponse<T>) -> RpcResult<T> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/client/connection.ts
pub fn sleep(ms: f64, signal: AbortSignal) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/client/connection.ts
pub fn wait_for_abort(signal: AbortSignal) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/client/connection.ts
impl ConnectionController {
    pub fn new(source: ConnectionGenerationSource, sinks: ConnectionSinks, config: ConnectionRecoveryConfig) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn start(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn stop(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reconnect(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_network_available(&self, available: bool) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn backoff_cap(&self, attempt: f64) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn backoff_delay(&self, attempt: f64) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_retry_interrupted(&self, immediate: bool) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_running(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_generation_active(&self, controller: AbortController) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn r#loop(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn emit_state(&self, state: ConnectionState) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn call_sink(&self, r#fn: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/connection/src/client/connection.ts
pub fn wait_for_ready<T>(ready: T, config: Required<ConnectionRecoveryConfig>, signal: AbortSignal) -> T {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/client/index.ts
pub fn watch_browser_network(controller: ConnectionController) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/client/index.ts
pub fn install_connection(ctx: Context, options: ConnectionInstallOptions) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/client/index.ts
pub fn apply(ctx: Context, config: SyncedConfig<ConnectionConfig>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/client/random-uuid.ts
pub fn random_uuid() -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/client/rpc.ts
pub fn create_web_connection_rpc(do_fetch: Option<RpcFetch>, open_stream: Option<RpcStreamOpen>) -> ClientConnectionRpc {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/client/rpc.ts
pub async fn parse_binary_response(response: Response) -> ReturnType<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/client/rpc.ts
pub fn parse_connection_response(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/client/rpc.ts
pub fn is_record(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/client/rpc.ts
pub fn assert_target(channel: String, endpoint: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/client/socket.ts
pub fn open_connection_web_socket(path: String, factory: ConnectionWebSocketFactory, base_url: Option<String>) -> ConnectionWebSocket {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/http-bridge.ts
pub async fn bridge(req: IncomingMessage, res: BridgeServerResponse, api_handler: ConnectionFetchHandler, peer: PeerScope, max_request_body_bytes: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/index.ts
pub fn assert_image_body_capacity(ctx: Context, max_request_body_bytes: f64) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/index.ts
pub fn apply(ctx: Context, config: Option<ConnectionConfig>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/loopback-hostname.ts
pub fn is_loopback_hostname(hostname: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/peer.ts
impl Peer {
    pub fn new(owner: Context, options: PeerOptions) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/connection/src/recovery-config.ts
pub fn resolve_connection_config(config: serde_json::Value) -> Required<ConnectionRecoveryConfig> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/rpc-host.ts
impl HostConnectionService {
    pub fn new(ctx: Context, trusted_hosts: Vec<String>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn rpc(&self) -> HostConnectionRpc {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn fetch(&self) -> HostConnectionFetch {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn admit(&self, request: ConnectionTrustRequest) -> PeerAdmission {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create_peer(&self, options: serde_json::Value) -> PeerScope {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_trusted_request(&self, request: ConnectionTrustRequest) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create_shared_fetch_handler(&self, channel: String) -> ConnectionFetchHandler {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register_fetch_route(&self, owner: Context, route: ConnectionFetchRoute) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, owner: Context, channel: String, handler: ConnectionRpcHandler) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register_interceptor(&self, owner: Context, channel: String, matches: ConnectionRpcEndpointMatcher, handler: ConnectionRpcHandler) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/connection/src/rpc-host.ts
pub fn rpc_fetch_handler(channel: String, handler: ConnectionRpcHandler) -> ConnectionFetchHandler {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/rpc-host.ts
pub fn invalid_envelope_response(body: serde_json::Value, issues: Vec<serde_json::Value>) -> Response {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/rpc-host.ts
pub fn endpoint_from_path(channel: String, pathname: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/rpc-host.ts
pub fn error_response(rpc_id: RpcIdType, error: ConnectionRpcFailure) -> Response {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/rpc-host.ts
pub fn full_response(rpc_id: RpcIdType, result: Awaited<ReturnType<ConnectionRpcHandler>>) -> Response {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/rpc-host.ts
pub fn assert_channel(channel: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/rpc-host.ts
pub fn assert_fetch_route(route: ConnectionFetchRoute) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/rpc-schema.ts
pub fn rpc_result_schema<T>(value: Z::ZodType<T>) -> Z::ZodType<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/rpc.ts
pub fn rpc_id(id: String) -> RpcId {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/connection/src/rpc.ts
pub fn transport_error<T>(error: serde_json::Value) -> RpcResult<T> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/hmr/src/client/index.ts
pub async fn reconnect_while_reloading(open: serde_json::Value) -> AsyncIterable<PluginsEventFrame> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/hmr/src/client/index.ts
pub fn follow_plugin_events(ctx: Context, sinks: PluginEventSinks) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/hmr/src/client/index.ts
pub async fn apply(ctx: Context) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/hmr/src/index.ts
pub fn bundle_stat(path: String) -> WatchedBundleStat {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/hmr/src/index.ts
pub fn same_bundle_stat(left: WatchedBundleStat, right: WatchedBundleStat) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/hmr/src/index.ts
pub fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/hmr/src/plugin-events.ts
impl Follower {
    pub fn new(principal: Option<Principal>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn push(&self, frame: PluginsEventIncrement) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn close(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn take(&self) -> Option<PluginsEventIncrement> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn wait(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/hmr/src/plugin-events.ts
impl PluginEvents {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn follow(&self, signal: AbortSignal) -> AsyncIterable<PluginsEventFrame> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self, frame: PluginsEventIncrement) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish_graph(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/locale/src/client/LanguageRow.tsx
pub fn language_row(arg_0: LanguageRowComponentProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/locale/src/client/bootstrap.ts
pub fn parse_locale_bootstrap(value: serde_json::Value) -> LocaleBootstrap {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/locale/src/client/index.ts
pub fn locale_key(value: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/locale/src/client/index.ts
pub fn normalize_language(input: LanguageRegistration) -> Readonly<LanguageRegistration> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/locale/src/client/index.ts
pub fn sync_document_language(snapshot: LocaleSnapshot) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/locale/src/client/index.ts
impl LocaleRuntime {
    pub fn new(ctx: ClientContext, host: Option<ConfigForm<LocaleSettings>>, bootstrap: Option<LocaleBootstrap>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get_locale(&self) -> LocaleSnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve_text(&self, text: LocalizedText) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get_snapshot(&self) -> LocaleSnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn subscribe(&self, r#fn: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_locale(&self, id: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn add_language(&self, input: LanguageRegistration) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn adopt(&self, host: ConfigForm<LocaleSettings>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish_catalog(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve_active(&self) -> LocaleId {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn locale_list(&self) -> Vec<LocaleDefinition> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn assert_fallback_chain(&self, start: LocaleId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn fallback_chain(&self, start: LocaleId) -> Vec<LocaleId> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, ns: N, dicts: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, ns: String, locale: String, dict: LocaleDict) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, ns: String, locale_or_dicts: serde_json::Value, dict: Option<LocaleDict>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn bind(&self, ns: N) -> TranslateNS<N> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn bind(&self, ns: String) -> Translate {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn bind(&self, ns: String) -> Translate {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn translate(&self, ns: String, key: String, params: Option<std::collections::HashMap<String, serde_json::Value>>) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn lookup(&self, ns: String, key: String, chain: Vec<LocaleId>) -> Option<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self, active: LocaleId, locale_changed: bool, locales: Vec<LocaleDefinition>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/locale/src/client/index.ts
pub fn resolve_initial_locale(locales: Vec<LocaleDefinition>, languages: Option<Vec<String>>) -> LocaleId {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/locale/src/client/index.ts
pub fn detect_browser_locale(locales: Vec<LocaleDefinition>, languages: Option<Vec<String>>) -> Option<LocaleId> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/locale/src/client/index.ts
pub async fn apply(ctx: ClientContext) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/locale/src/client/settings-store.ts
pub fn create_language_row_store() -> EngineStoreHandle<LanguageRowState, LanguageRowActions> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/locale/src/index.ts
pub fn apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/assets.ts
pub fn package_asset_media_type(asset_path: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/assets.ts
pub fn package_asset_revision(bytes: Uint8Array) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/assets.ts
pub fn package_asset_revisioned_path(asset_path: String, rev: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/assets.ts
pub fn package_asset_reference(package_name: String, emitted_path: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/client/entries.ts
pub fn entry_targets(manifest: BootManifest) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/client/entries.ts
impl ClientEntries {
    pub fn new(modules: ClientModuleLoader, index: ModuleIndex) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release_change(&self) -> ObservableSnapshot<Option<ClientReleaseChange>> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dismiss_release(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn start(&self, loader: Loader, manifest: BootManifest) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn sync(&self, graph: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn retry(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reload(&self, id: String, rev: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve_config_by_package(&self, package_name: String) -> Option<serde_json::Value> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release_config(&self, id: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn apply_config(&self, manifest: BootManifest) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self, snapshot: ClientEntryState) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn enqueue(&self, task: serde_json::Value, subject: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn current(&self, generation: f64) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn create(&self, loader: Loader, id: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn replace(&self, entry: Entry, id: String, rev: String, generation: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn reconcile(&self, generation: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/modules/src/client/entry-lifecycle.ts
pub async fn tear_down_entry_fiber(entry: Entry) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/client/index.ts
pub fn create_client_module_system(target: ClientModuleLoaderTarget, bootstrap_module: ClientBootstrapModule, options: ClientModuleCreateOptions) -> ClientModuleSystem {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/client/index.ts
pub fn apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/client/main-realm.ts
pub fn load_page_bundle(url: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/client/main-realm.ts
impl MainScriptRealm {
    pub fn new(load_bundle: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn execute(&self, script: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/modules/src/client/manifest.ts
pub fn optional_string_array(subject: String, field: String, value: serde_json::Value) -> Option<Vec<String>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/client/manifest.ts
pub fn parse_dsh_client(pkg_name: String, value: serde_json::Value) -> Option<DshClientManifest> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/client/manifest.ts
pub fn exact_package_specifier(specifier: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/client/manifest.ts
pub fn strip_client_suffix(spec: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/client/manifest.ts
pub fn parse_boot_manifest(wire: serde_json::Value) -> BootManifest {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/client/manifest.ts
pub fn decode_release(value: serde_json::Value) -> Option<WebBootRelease> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/client/manifest.ts
pub fn read_release(wire: serde_json::Value) -> Option<WebBootRelease> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/client/notify.ts
pub fn notify_subscribers(listeners: serde_json::Value, label: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/client/release-change.ts
pub fn same_release(left: Option<WebBootRelease>, right: Option<WebBootRelease>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/client/release-change.ts
pub fn describe_release(release: Option<WebBootRelease>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/client/release-change.ts
impl ReleaseChangeGate {
    pub fn new(page: Option<WebBootRelease>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn matches(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn observe(&self, release: Option<WebBootRelease>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dismiss(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self, snapshot: Option<ClientReleaseChange>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/modules/src/client/synced-config.ts
impl<T> SyncedConfigReference<T> {
    pub fn new(value: VolatileSnapshot<T>, attach: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/modules/src/client/synced-config.ts
pub fn same_json(left: serde_json::Value, right: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/client/synced-config.ts
pub fn freeze(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/client/synced-config.ts
impl SyncedConfigActivation {
    pub fn new(values: SyncedConfigValues) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn write(&self, values: SyncedConfigValues) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn r#ref(&self, field: String) -> SyncedConfigReference<serde_json::Value> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/modules/src/client/synced-config.ts
impl SyncedConfigEntry {
    pub fn new(values: SyncedConfigValues) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn empty(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn config(&self) -> Option<serde_json::Value> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn activate(&self) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release(&self, config: Option<serde_json::Value>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn update(&self, values: SyncedConfigValues) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/modules/src/client/system.ts
pub fn at_revision(url: String, rev: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/client/system.ts
pub fn describe_error(error: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/client/system.ts
pub fn chunk_id(owner_id: String, file_name: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/client/system.ts
pub fn chunk_url(row: BootModuleRow, file_name: String, rev: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/client/system.ts
impl ClientModuleSystem {
    pub fn new(options: ClientModuleSystemOptions) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn subscribe_modules(&self, listener: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn active_records(&self) -> Iterable<ClientModuleRecord> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish_modules(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve_module_id(&self, specifier: String) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, registration: ClientBundleRegistration) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn load_shared(&self, url: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn arrive(&self, row: BootModuleRow) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn arrive_graph_row(&self, row: BootModuleRow, open: Vec<String>, visited: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn arrive_dependency(&self, consumer_id: String, dependency: BootModuleRow, open: Vec<String>, visited: std::collections::HashSet<String>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn materialize(&self, id: String) -> ClientModuleRecord {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn make_require(&self, owner_id: String, edges: std::collections::HashSet<String>, on_edges_changed: serde_json::Value) -> ClientBundleRequire {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn import_chunk(&self, owner_id: String, file_name: String) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn import(&self, specifier: String) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn prefetch(&self, id: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn import_error(&self, id: String) -> Option<Error> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn recording_import_error(&self, id: String, operation: serde_json::Value) -> T {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn update_manifest(&self, manifest: BootManifest, managed: Iterable<String>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn prune(&self, roots: Iterable<String>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn invalidate(&self, id: String, rev: Option<String>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn drop(&self, id: String, rev: Option<String>, retain: bool) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/modules/src/config-projection.ts
pub fn is_reference(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/config-projection.ts
pub fn is_record(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/config-projection.ts
pub fn part<K>(node: SchemaNode, key: K) -> NonNullable<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/config-projection.ts
pub fn strip_secrets(node: SchemaNode, value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/config-projection.ts
pub fn collect(properties: Vec<(String, SchemaNode, serde_json::Value)>) -> std::collections::HashMap<String, serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/config-projection.ts
pub fn top_fields(node: SchemaNode) -> Vec<(String, SchemaNode)> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/config-projection.ts
pub fn has_synced_fields(schema: SchemaNode) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/config-projection.ts
pub fn synced_values(schema: SchemaNode, effective: serde_json::Value, id: String) -> Option<SyncedConfigValues> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/config-sync.ts
impl SyncedConfigPublisher {
    pub fn new(ctx: Context, entries: Iterable<Entry>, changed: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn apply(&self, entries: Vec<WebBootEntry>, records: std::collections::HashMap<String, serde_json::Value>) -> Vec<WebBootEntry> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn graph_for(&self, graph: WebBootGraph, principal: Option<Principal>) -> WebBootGraph {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn track(&self, name: String, fiber: Fiber) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn republish(&self, name: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh(&self, id: String, loader_name: String) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn default_values(&self, schema: Z, fiber: Fiber, id: String) -> Option<SyncedConfigValues> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/modules/src/index.ts
impl MissingClientBundleError {
    pub fn new(package_name: String, client_path: String, cause: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/modules/src/index.ts
impl ClientPackageCompositionError {
    pub fn new(failures: Vec<Error>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/modules/src/index.ts
pub fn client_export_of(pkg_name: String, exports_field: serde_json::Value) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn short_hash(input: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn framed_hash(domain: String, parts: Vec<String>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn artifact_revision(baseline: ClientArtifactBaseline) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn transfor_stream_body(stream: Readable) -> ReadableStream<Uint8Array> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn held_body(buffer: Buffer) -> ReadableStream<Uint8Array> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn combo_search(ids: Vec<String>, rev: String, source_map: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn combo_url(ids: Vec<String>, rev: String, source_map: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn combo_reference(ids: Vec<String>, rev: String, source_map: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn chunk_url(id: String, file_name: String, rev: String, source_map: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn chunk_map_reference(file_name: String, rev: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn projected_combo_url_bytes(records: Vec<WebPluginRecord>) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn partition_combo_records(records: Vec<WebPluginRecord>) -> Vec<Vec<WebPluginRecord>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn prepare_source(resource: ComboResource) -> PreparedSource {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn combo_script(input: String, source_map_url: Option<String>) -> Buffer {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn read_source_map(client_path: String) -> Option<std::collections::HashMap<String, serde_json::Value>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn newline_count(value: String) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn combo_section_map(resource: ComboResource, original: std::collections::HashMap<String, serde_json::Value>) -> std::collections::HashMap<String, serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn identity_section_map(source: String, source_url: String) -> std::collections::HashMap<String, serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn lazy_body(produce: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn combo_revision(resources: Vec<ComboResource>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn build_combo_script(resources: Vec<ComboResource>, source_map_url: String) -> Buffer {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn build_combo_source_map(resources: Vec<ComboResource>, source_map_of: Option<serde_json::Value>, file_name: serde_json::Value) -> Buffer {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn build_combo(records: Vec<WebPluginRecord>, source_map_of: Option<serde_json::Value>, revision: Option<String>) -> ComboArtifact {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn build_batch(phase: WebBootBatchPhase, records: Vec<WebPluginRecord>, source_map_of: Option<serde_json::Value>) -> BatchArtifact {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn graph_row(id: String, rev: String, fields: WebBootRowFields) -> WebBootEntry {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn order_by_module_graph(entries: Vec<WebBootEntry>) -> Vec<WebBootEntry> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
pub fn boot_injections(graph: WebBootGraph) -> Vec<IndexInjection> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/modules/src/index.ts
impl ClientModuleRegistry {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn graph(&self) -> WebBootGraph {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn graph_for(&self, principal: Option<Principal>) -> WebBootGraph {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn client_path(&self, id: String) -> Option<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn fetch_bundle(&self, request: Request) -> Response {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn artifact_baseline(&self, id: String) -> Option<ClientArtifactBaseline> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn rebuilt(&self, id: String) -> Option<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn on_rebuilt(&self, listener: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn on_graph_changed(&self, listener: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn compose(&self) -> WebBootGraph {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn notify_graph_changed(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve_meta(&self, loader_name: String, base_url: String) -> Option<ResolvedPkgMeta> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn locate_pkg_json(&self, loader_name: String, base_url: String) -> Option<serde_json::Value> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn nearest_package(&self, module_url: String, expected_package_name: Option<String>) -> Option<serde_json::Value> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn source_key(&self, loader_name: String, base_url: String) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn capture_artifact_baseline(&self, client_path: String) -> ClientArtifactBaseline {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn read_client_bundle(&self, pkg_name: String, client_path: String, read: serde_json::Value) -> T {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn process_one(&self, entry_name: String, entries: Vec<Entry>, on_error: serde_json::Value) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve_source(&self, entry: Entry) -> Option<ClientPackageSource> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reconcile_package(&self, package_name: String) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn flush(&self, on_error: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn chunk_request(&self, request_url: URL) -> Option<serde_json::Value> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn chunk_response(&self, request_url: URL) -> Option<LazyResponse> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn asset_response(&self, method: String, record: Option<WebPluginRecord>, asset_path: String, if_none_match: Option<String>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn bundle_resource(&self, method: Option<String>, url: String, if_none_match: Option<String>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/product-analytics/src/client/index.ts
impl DesktopAnalytics {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn enabled(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn track(&self, name: K, attributes: serde_json::Value, timestamp: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/product-analytics/src/client/index.ts
pub fn apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/product-analytics/src/environment-query.ts
pub async fn query_environment(command: String, args: Vec<String>, options: QueryOptions) -> QueryResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/product-analytics/src/environment.ts
pub async fn collect_environment(options: QueryOptions) -> EnvironmentAttributes {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/product-analytics/src/environment.ts
pub fn lines(stdout: String) -> std::collections::HashMap<String, String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/product-analytics/src/environment.ts
pub fn decode<T>(stdout: String, schema: Z::ZodType<T>) -> Option<T> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/product-analytics/src/index.ts
impl ProductAnalytics {
    pub fn new(ctx: Context, config: Config) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn enabled(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn watch_policy(&self, signal: AbortSignal) -> AsyncIterable<bool> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn report(&self, event: ProductEvent) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/remote-connection/src/anonymous-assets.ts
pub fn register_anonymous_pairing(ctx: Context, recovery: PairingRecovery) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/anonymous/element.ts
pub fn define_pairing_element(mount: serde_json::Value, locales: serde_json::Value, labels: serde_json::Value, css: String, recovery: PairingRecovery) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/anonymous/index.ts
pub fn render_pairing_script(recovery: PairingRecovery) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/anonymous/pairing.ts
pub fn mount_pairing(method: HTMLElement, styles: Styles, t: Readonly<std::collections::HashMap<PairingLocaleKey, String>>, request_label: String, browser: PairingBrowser, recovery: PairingRecovery) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/base64.ts
pub fn encode_base64_url(bytes: Uint8Array) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/base64.ts
pub fn decode_base64_url(value: String) -> Option<Buffer> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/client/LoginLinkToast.tsx
pub fn login_link_toast(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/client/PairingRequests.tsx
pub fn pairing_requests(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/client/PairingRequests.tsx
pub fn pairing_toast(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/client/RemoteConnectionSection.tsx
pub fn remote_connection_section(props: RemoteConnectionSectionProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/client/RemoteConnectionSection.tsx
pub fn connection_notice(arg_0: Pick<RemoteConnectionSectionProps, String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/client/RemoteConnectionSection.tsx
pub fn qr_login_card(arg_0: Pick<RemoteConnectionSectionProps, String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/client/RemoteConnectionSection.tsx
pub fn access_address_card(arg_0: Pick<RemoteConnectionSectionProps, String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/client/RemoteConnectionSection.tsx
pub fn credential_warning(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/client/RemoteConnectionSettings.tsx
pub fn remote_connection_settings(arg_0: Props) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/client/index.ts
pub async fn apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/client/login-link-controller.ts
impl LoginLinkController {
    pub fn new(remote: Pick<serde_json::Value, String>, write: serde_json::Value, access_address: Option<serde_json::Value>, can_copy_credential: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn inject(&self) -> LoginLinkFace {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn load(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn invalidate(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reset_copy_warning(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn copy(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn track(&self, operation: ()) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn write_link(&self, url: String, credential: bool, warning_generation: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read(&self, previous_url: Option<String>, generation: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn active(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/remote-connection/src/client/pairing-approval.ts
impl PairingApproval {
    pub fn new(remote: Pick<serde_json::Value, String>, confirmed: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn activate(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn decide(&self, id: PairingRequestId, decision: PairingDecision) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dismiss(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/remote-connection/src/client/pairing-resource.ts
pub fn requests_resource(remote: Pick<serde_json::Value, String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/client/remote-connection-controller.ts
impl RemoteConnectionController {
    pub fn new(remote: Pick<RemoteConnectionApi, String>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn inject(&self) -> RemoteConnectionFace {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn reconnect(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn load(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn cancel(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn busy(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn begin(&self) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn current(&self, generation: f64) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn track(&self, operation: ()) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn fail(&self, generation: f64, error: NonNullable<serde_json::Value>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn run_create(&self, generation: f64, poll_interval_ms: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn run_cancel(&self, generation: f64, ticket: RemoteLoginTicket) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read(&self, generation: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn remaining_seconds(&self) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn schedule(&self, generation: f64, poll_interval_ms: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/remote-connection/src/host-route.ts
pub fn is_qr_login(url: URL) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/host-route.ts
pub async fn handle_login(route: LoginRoute, request: IncomingMessage, response: ServerResponse) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/index.ts
impl RemoteConnection {
    pub fn new(ctx: Context, config: Config) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn service_init(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn stopped(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read_root(&self, request: Request, admitted: Option<PeerScope>) -> Response {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn token_login_url(&self, base_url: String) -> Option<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn status(&self, id: Option<RemoteLoginId>) -> RemoteConnectionStatus {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create(&self) -> RemoteLoginTicket {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn login_url(&self) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn cancel(&self, id: RemoteLoginId) -> RemoteLoginState {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn pairing_requests(&self, signal: AbortSignal) -> PairingRequestsValue {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn decide_pairing(&self, id: PairingRequestId, decision: PairingDecision, signal: AbortSignal) -> PairingDecisionResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn require_owner(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn login_base_url(&self, method: String) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn deployment(&self) -> Pick<RemoteConnectionStatus, String> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/remote-connection/src/login-page.ts
pub fn script_json(value: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/login-page.ts
pub fn document_html(title: String, content: String, script: String, pairing_enabled: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/login-page.ts
pub fn enter_authentication_page(locales: serde_json::Value, exchange_qr: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/login-page.ts
pub fn render_authentication_page(options: AuthenticationPageOptions) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/login-page.ts
pub fn enter_browser(locales: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/login-tickets.ts
impl LoginTickets {
    pub fn create(&self, root: String, lifetime_ms: f64) -> RemoteLoginTicket {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn state(&self, id: Option<RemoteLoginId>) -> RemoteLoginState {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn cancel(&self, id: RemoteLoginId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn consume(&self, token: String) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn expire(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/remote-connection/src/login-tickets.ts
pub fn digest(token: String) -> Buffer {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/pairing-requests.ts
impl PairingRequests {
    pub fn new(limits: PairingLimits) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create(&self, authority: String, source_ip: Option<String>, credential: PairingCredential) -> Option<PairingTicket> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn list(&self) -> Vec<PendingPairingRequest> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn decide(&self, id: PairingRequestId, decision: PairingDecision) -> PairingDecisionResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn poll(&self, id: PairingRequestId, secret: String, authority: String, cancel: bool, issue_cookie: Option<serde_json::Value>) -> PairingPoll {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn clear(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn prune(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn public_value(&self, record: PairingRecord) -> PendingPairingRequest {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/remote-connection/src/pairing-requests.ts
pub fn matches(actual: String, expected: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/pairing-routes.ts
pub fn register_pairing_routes(ctx: Context, requests: PairingRequests, lifetime: AbortController, issue_cookie: Option<serde_json::Value>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/pairing-routes.ts
pub async fn handle_request(ctx: Context, requests: PairingRequests, lifetime: AbortSignal, issue_cookie: Option<serde_json::Value>, operation: Operation, request: IncomingMessage, response: ServerResponse) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/pairing-routes.ts
pub fn send(response: ServerResponse, status: f64, body: serde_json::Value, headers: std::collections::HashMap<String, String>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/pairing-routes.ts
pub fn read_body(request: IncomingMessage, signal: AbortSignal) -> BodyResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/remote-auth.ts
impl RemoteAuthenticationError {
    pub fn new(message: String, code: AuthenticationErrorCode, options: Option<ErrorOptions>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/remote-connection/src/remote-auth.ts
pub fn record(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/remote-auth.ts
pub fn read_secret(value: Option<CredentialRecord>) -> Option<Buffer> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/remote-auth.ts
pub async fn initialize_secret(credentials: CredentialProvider) -> Buffer {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/remote-auth.ts
pub fn header(headers: serde_json::Value, name: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/remote-auth.ts
pub fn audience(request: ConnectionTrustRequest, secure: bool) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/remote-auth.ts
pub fn cookie_name(authority: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/remote-auth.ts
pub fn cookie_value(value: String, name: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/remote-auth.ts
pub fn parse_payload(body: Buffer) -> Option<CookiePayload> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/remote-connection/src/remote-auth.ts
impl RemoteBrowserAuth {
    pub fn new(secret: Buffer, lifetime_ms: f64) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn create(credentials: CredentialProvider, cookie_max_age_days: f64) -> RemoteBrowserAuth {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create_session_cookie(&self, request: ConnectionTrustRequest, secure: bool) -> Option<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_authenticated(&self, request: ConnectionTrustRequest, secure: bool) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/resources/src/client/index.ts
pub fn apply(ctx: ClientContext) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/resources/src/client/resources.ts
pub fn protocol_of(address: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/resources/src/client/resources.ts
pub fn idle(status: String) -> ResourceSnapshot<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/resources/src/client/resources.ts
impl ResourceRegistry {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, provider: ResourceProvider<P>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn pin(&self, address: String, signal: AbortSignal) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn source(&self, address: String) -> ObservableSnapshot<ResourceSnapshot<serde_json::Value>> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn record(&self, address: String) -> ResourceRecord {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn create(&self, address: String) -> ResourceRecord {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn provider_of(&self, protocol: Option<String>) -> Option<RuntimeProvider> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn records_of(&self, protocol: String) -> Iterable<ResourceRecord> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn hold(&self, record: ResourceRecord) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release(&self, record: ResourceRecord) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn attach(&self, record: ResourceRecord) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn detach(&self, record: ResourceRecord) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn start(&self, record: ResourceRecord) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn stop(&self, record: ResourceRecord) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn consume(&self, record: ResourceRecord, provider: RuntimeProvider, signal: AbortSignal) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/resources/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/script-realm-iframe/src/client/iframe.ts
impl IFrameScriptRealm {
    pub fn new(frame: HTMLIFrameElement, window: Window, document: Document, page_document: Document, options: ScriptRealmCreateOptions) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn expose(&self, bindings: Readonly<std::collections::HashMap<String, serde_json::Value>>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn execute(&self, script: ScriptRealmScript) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn close(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn assert_live(&self, stage: String, url: Option<String>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn execution_error(&self, url: String, cause: serde_json::Value) -> ScriptRealmError {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/script-realm-iframe/src/client/iframe.ts
pub fn create_iframe_script_realm_factory(options: IFrameScriptRealmOptions) -> ScriptRealmFactory<IFrameScriptRealm> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/script-realm-iframe/src/client/index.ts
pub fn apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/script-realm-iframe/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/script-realm/src/client/index.ts
impl ScriptRealmError {
    pub fn new(options: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/script-realm/src/client/index.ts
impl ScriptRealmRegistry {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, name: String, factory: ScriptRealmFactory) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn create(&self, name: String, options: ScriptRealmCreateOptions) -> ScriptRealm {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/script-realm/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/shortcuts/src/binding.ts
pub fn normalize_binding(binding: ShortcutBinding, platform: ShortcutPlatform) -> NormalizedBinding {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/shortcuts/src/binding.ts
pub fn binding_key(binding: NormalizedBinding) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/shortcuts/src/binding.ts
pub fn present_binding(binding: Option<NormalizedBinding>, platform: ShortcutPlatform) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/shortcuts/src/binding.ts
pub fn is_web_binding_allowed(binding: NormalizedBinding, platform: ShortcutPlatform) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/shortcuts/src/client/dom.ts
pub fn detect_environment(document: Document, navigator: Navigator) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/shortcuts/src/client/dom.ts
pub fn install_keyboard(window: Window, shortcuts: Pick<ShortcutRegistry, String>, fixed: Option<serde_json::Value>, native: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/shortcuts/src/client/index.ts
impl ShortcutsService {
    pub fn new(ctx: Context, config: SyncedConfig<ShortcutsConfig>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn stop_sequence_ms(&self) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, command: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register_fixed(&self, command: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn observe_fixed_input(&self, listener: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn fixed_input(&self, input: ShortcutFixedInput) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn describe_binding(&self, binding: serde_json::Value) -> ReturnType<serde_json::Value> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn sync_definitions(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn fail_read(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn edit(&self, args: Parameters<serde_json::Value>) -> ReturnType<serde_json::Value> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn recording(&self, active: bool) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn close_window(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/shortcuts/src/client/native.ts
pub fn install_native_keyboard(window: Window, keyboard: DesktopKeyboardApi, registry: ShortcutRegistry, snapshot: serde_json::Value, reset: Option<serde_json::Value>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/shortcuts/src/client/registry.ts
impl ShortcutRegistry {
    pub fn new(runtime: ShortcutRuntime, platform: ShortcutPlatform, config: ShortcutConfigSnapshot) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn definitions(&self) -> Vec<ShortcutDefinition> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register_fixed(&self, command: ShortcutFixedCommand) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh_fixed_labels(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn configure(&self, config: ShortcutConfigSnapshot) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, command: ShortcutCommand) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh_labels(&self, config: ShortcutConfigSnapshot) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn invoke(&self, id: ShortcutCommandId, context: ShortcutContext) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispatch(&self, gesture: ShortcutGesture, context: ShortcutContext, consume: serde_json::Value) -> ShortcutDispatch {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/shortcuts/src/client/storage.ts
pub fn web_shortcut_storage(window: Window, platform: ShortcutPlatform, publish: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/shortcuts/src/client/storage.ts
pub fn desktop_shortcut_storage(window: Window) -> Option<DesktopShortcutsApi> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/shortcuts/src/configuration.ts
pub fn record(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/shortcuts/src/configuration.ts
pub fn parse_binding(value: serde_json::Value) -> Option<ShortcutBinding> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/shortcuts/src/configuration.ts
pub fn parse_shortcut_document(raw: Option<String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/shortcuts/src/configuration.ts
pub fn binding_issue(binding: NormalizedBinding, runtime: ShortcutRuntime, platform: ShortcutPlatform) -> Option<BindingIssue> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/shortcuts/src/configuration.ts
pub fn resolve_shortcut_default(definition: ShortcutDefinition, runtime: ShortcutRuntime, platform: ShortcutPlatform) -> Option<ShortcutBinding> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/shortcuts/src/configuration.ts
pub fn effective_shortcuts(definitions: Vec<ShortcutDefinition>, document: ShortcutDocument, runtime: ShortcutRuntime, platform: ShortcutPlatform) -> Vec<EffectiveShortcut> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/shortcuts/src/configuration.ts
pub fn overlapping_bindings(left: NormalizedBinding, right: NormalizedBinding) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/shortcuts/src/configuration.ts
pub fn edit_shortcut_document(document: ShortcutDocument, edit: ShortcutEdit, runtime: ShortcutRuntime, platform: ShortcutPlatform) -> ShortcutDocument {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/shortcuts/src/configuration.ts
pub fn parse_shortcut_edit(value: serde_json::Value) -> ShortcutEdit {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/shortcuts/src/configuration.ts
pub fn parse_shortcut_definitions(value: serde_json::Value) -> Vec<ShortcutDefinition> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/shortcuts/src/index.ts
pub fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/shortcuts/src/persistence.ts
pub fn initial_shortcut_config() -> ShortcutConfigSnapshot {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/shortcuts/src/persistence.ts
impl ShortcutPersistence {
    pub fn new(storage: ShortcutStorage, runtime: ShortcutRuntime, platform: ShortcutPlatform, reread_before_write: bool, publish: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_definitions(&self, definitions: Option<Vec<ShortcutDefinition>>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn read_current(&self) -> ShortcutConfigSnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn edit(&self, edit: ShortcutEdit, revision: ShortcutRevision) -> ShortcutSaveResult {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn serialize(&self, operation: serde_json::Value) -> T {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn accept(&self, snapshot: ShortcutConfigSnapshot) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read(&self) -> ShortcutConfigSnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/store/src/index.ts
pub fn notify_subscribers<Args>(listeners: serde_json::Value, label: String, args: Args) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/store/src/index.ts
pub fn shallow_equal(a: serde_json::Value, b: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/store/src/index.ts
pub fn raf_batch(notify: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/store/src/index.ts
pub fn create_snapshot_store<T>(init: T, opts: Option<serde_json::Value>) -> SnapshotStore<T> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/store/src/index.ts
pub fn attach_persistence<T>(api: StoreApi<T>, name: String) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/store/src/index.ts
pub fn dev_freeze<T>(value: T) -> T {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/store/src/index.ts
pub fn define_store<T, A>(decl: serde_json::Value) -> EngineStoreHandle<T, A> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-account-notifications/src/client/AccountNotifications.tsx
pub fn account_notifications(arg_0: AccountNotificationsProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-account-notifications/src/client/AccountNotifications.tsx
pub fn assert_never(value: Never) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-account-notifications/src/client/AccountNotifications.tsx
pub fn live(display_until: Option<String>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-account-notifications/src/client/AccountNotifications.tsx
pub fn after_paint(run: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-account-notifications/src/client/AccountNotifications.tsx
pub fn account_notice_stack(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-account-notifications/src/client/AccountNotifications.tsx
pub fn notice_card(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-account-notifications/src/client/index.ts
pub fn apply(ctx: Context, config: SyncedConfig<AccountNotificationsConfig>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-account-notifications/src/client/notice-transition.ts
pub fn dismiss_notice(card: HTMLElement, dismiss: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-account-notifications/src/client/notification-controller.ts
pub fn expired(display_until: Option<String>, at: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-account-notifications/src/client/notification-controller.ts
pub fn create_notification_controller(options: NotificationControllerOptions) -> NotificationController {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-account-notifications/src/index.ts
pub fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-action-cards/src/client/Card.tsx
pub fn folded_text(arg_0: FoldedTextProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-action-cards/src/client/Card.tsx
pub fn proposal_of(view: Option<ActionCardView>, turn: f64) -> Option<ActionCardProposal> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-action-cards/src/client/Card.tsx
pub fn decision_of(view: Option<ActionCardView>, card_id: String) -> Option<ActionCardDecision> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-action-cards/src/client/Card.tsx
pub fn hidden_card_block() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-action-cards/src/client/Card.tsx
pub fn action_card_tail(arg_0: TailProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-action-cards/src/client/Card.tsx
pub fn action_card(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-action-cards/src/client/Card.tsx
pub fn fallback_body(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-action-cards/src/client/SettingsRow.tsx
pub fn settings_row(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-action-cards/src/client/mount.ts
pub fn apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-action-cards/src/client/registry.ts
impl ActionCardRegistry {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, descriptor: ActionCardDescriptor<N>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self, bodies: std::collections::HashMap<String, RegisteredBody>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-action-cards/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-attachment/src/AttachmentRail.tsx
pub fn page_behavior() -> ScrollBehavior {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-attachment/src/AttachmentRail.tsx
pub fn attachment_rail<T>(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-attachment/src/DropOverlay.tsx
pub fn drop_overlay(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-attachment/src/DropOverlay.tsx
pub fn upload_illustration() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-attachment/src/DropOverlay.tsx
pub fn upload_disabled_illustration() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-attachment/src/FileCard.tsx
pub fn file_card(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-attachment/src/MessageImage.tsx
pub fn single_fit(dimensions: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-attachment/src/MessageImage.tsx
pub fn dimensions_of(image: MessageImageSpec) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-attachment/src/MessageImage.tsx
pub fn message_image(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-attachment/src/MessageImage.tsx
pub fn image_gallery(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-attachment/src/client/ComposerAttachments.tsx
pub fn composer_attachments(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-attachment/src/client/MessageImages.tsx
pub fn message_images_content(arg_0: FactoryComponentPropsOf<String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-attachment/src/client/MessageImages.tsx
pub fn message_images(arg_0: MessageImagesProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-attachment/src/client/drop-events.ts
pub fn dropped_directories(data_transfer: DataTransfer, files: Vec<File>) -> ReadonlySet<File> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-attachment/src/client/drop-events.ts
pub fn install_document_drop_events(can_accept_drop: serde_json::Value, on_add_files: serde_json::Value, drag_depth: serde_json::Value, set_drag_active: serde_json::Value, read_file_drag: Option<serde_json::Value>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-attachment/src/client/index.ts
pub fn apply(ctx: ClientContext) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-attachment/src/client/labels.ts
pub fn lightbox_labels(t: TranslateNS<String>) -> ImageLightboxLabels {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-attachment/src/client/labels.ts
pub fn message_image_labels(t: TranslateNS<String>) -> MessageImageLabels {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-attachment/src/client/labels.ts
pub fn drop_overlay_labels(t: TranslateNS<String>, accepting: bool, limits: Option<serde_json::Value>) -> DropOverlayLabels {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-attachment/src/client/labels.ts
pub fn file_card_labels(t: TranslateNS<String>, name: String) -> FileCardLabels {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-attachment/src/client/labels.ts
pub fn attachment_rail_labels(t: TranslateNS<String>) -> AttachmentRailLabels {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-attachment/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-brand-official/src/client/Brand.tsx
pub fn official_brand_mark(arg_0: SidebarBrandMarkOwnerProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-brand-official/src/client/Brand.tsx
pub fn official_brand_name() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-brand-official/src/client/home-whale/PixelWhale.tsx
pub fn is_blank_click(event: MouseEvent<HTMLDivElement>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-brand-official/src/client/home-whale/PixelWhale.tsx
pub fn pixel_whale(arg_0: PixelWhaleProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-brand-official/src/client/home-whale/code-fill.ts
pub fn create_code_fill(options: WhaleArtwork, atlas: serde_json::Value) -> Option<CodeFill> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-brand-official/src/client/home-whale/renderer.ts
pub fn no_whale_play() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-brand-official/src/client/home-whale/renderer.ts
pub fn no_whale_dispose() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-brand-official/src/client/home-whale/renderer.ts
pub fn attach_pixel_whale(canvas: HTMLCanvasElement, options: WhaleArtwork, atlas_url: String) -> PixelWhaleHandle {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-brand-official/src/client/index.ts
pub fn apply(ctx: ClientContext) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-brand-official/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-commands/src/client/PopupSelectView.tsx
pub fn popup_select_view(arg_0: PopupSelectViewProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-commands/src/client/directory.ts
impl Entry {

}


// source: packages/client/ui-commands/src/client/directory.ts
impl CommandDirectory {
    pub fn new(fetch_commands: FetchCommands) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn status(&self, session_id: SessionId) -> DirectoryStatus {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve(&self, session_id: SessionId, name: String) -> Option<CommandDescriptor> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn invalidate_all(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reset_session(&self, session_id: SessionId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reset_connected(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn warm(&self, session_id: SessionId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn refresh(&self, session_id: SessionId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn ensure_ready(&self, session_id: SessionId, signal: AbortSignal) -> Vec<CommandDescriptor> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn entry(&self, session_id: SessionId) -> Entry {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-commands/src/client/directory.ts
pub fn settled(entry: Entry, signal: AbortSignal) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-commands/src/client/directory.ts
pub fn notify_waiters(entry: Entry) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-commands/src/client/directory.ts
pub fn abort_reason(signal: AbortSignal) -> Error {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-commands/src/client/index.ts
pub fn apply(ctx: ClientContext) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-commands/src/client/option-groups.ts
pub fn group_options(options: Vec<SelectOption>) -> Vec<OptionGroup> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-commands/src/client/popup.ts
pub fn filter_options(options: Vec<SelectOption>, search: String) -> Vec<SelectOption> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-commands/src/client/popup.ts
pub fn current_index(options: Vec<SelectOption>, search: String) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-commands/src/client/popup.ts
pub fn error_text(error: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-commands/src/client/popup.ts
impl<TCtx> PopupSelectController<TCtx> {
    pub fn new(deps: PopupSelectDeps) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn open(&self, command: String, spec: PopupSpec<TCtx>, context: TCtx, segment: TokenSegment) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn load(&self, binding: OpenBinding<TCtx>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn retry(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_search(&self, search: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn r#move(&self, dir: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn highlight(&self, index: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn select(&self, index: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn acknowledge(&self, acknowledged: bool) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn cancel_confirmation(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn confirm(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn settle(&self, binding: OpenBinding<TCtx>, option: SelectOption) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dismiss(&self, opts: Option<serde_json::Value>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-commands/src/client/presentation.ts
pub fn host_face(name: BuiltinCommandName, icon: ComponentType<IconProps>) -> (BuiltinCommandName, HostFace) {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-commands/src/client/presentation.ts
pub fn builtin_row_face(descriptor: CommandDescriptor, t: TranslateNS<String>) -> Option<Pick<InputTriggerCandidate, String>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-commands/src/client/presentation.ts
pub fn section_rows(rows: Vec<InputTriggerCandidate>, t: TranslateNS<String>) -> Vec<InputTriggerCandidate> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-commands/src/client/resolution.ts
pub fn claim_token(descriptor: CommandDescriptor, t: TranslateNS<String>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-commands/src/client/service.ts
pub fn submitted_command_name(line: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-commands/src/client/service.ts
impl CommandUiRuntime {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, contribution: CommandContribution) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn decorate(&self, decoration: CommandDecoration) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dismiss(&self, name: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn popup_for(&self, actx: ClientContext) -> PopupSelectController<ClientSessionContext> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn candidates(&self, session: ClientSessionContext, req: CandidateRequest) -> Vec<InputTriggerCandidate> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispatch(&self, pick: InputTriggerPick) -> PickOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn match_space(&self, session: ClientSessionContext, token: String) -> PickOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn match_claim(&self, session: ClientSessionContext, token: String, signal: AbortSignal) -> Option<CommandClaim> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn claim_of(&self, session: ClientSessionContext, token: String) -> Option<CommandClaim> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn match_enter(&self, session: ClientSessionContext, line: String, signal: AbortSignal, envelope: SubmitEnvelope) -> PickOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn invoke(&self, name: String, ui: serde_json::Value, session: ClientSessionContext, segment: TokenSegment) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn leading_claim(&self, desc: CommandDescriptor, session: ClientSessionContext, shown: String) -> CommandClaim {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn execute(&self, session: ClientSessionContext, line: String, attachments: Vec<SubmitAttachment>) -> SubmitOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn notify_executed(&self, session_id: SessionId, name: String, result: CommandResult) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn warn_executed_listener_failure(&self, name: String, error: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn run_detached(&self, desc: CommandDescriptor, session: ClientSessionContext, line: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn consume_via(&self, id: SessionId, segment: TokenSegment) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn notice_for(&self, id: SessionId, level: String, text: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn scope_for(&self, id: SessionId) -> Option<ClientContext> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn sessions(&self) -> ISessions {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-commands/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-connector-account/src/client/components.tsx
pub fn use_account_command(face: Pick<FaceProps, String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-connector-account/src/client/components.tsx
pub fn confirm(props: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-connector-account/src/client/components.tsx
pub fn connector_account_section_entry(props: BundleFaceProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-connector-account/src/client/components.tsx
pub fn account_of(state: ConnectorAccountsState, package_name: String) -> Option<ConnectorAccountEntry> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-connector-account/src/client/components.tsx
pub fn connector_account_badge_entry(props: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-connector-account/src/client/components.tsx
pub fn connector_account_activation_entry(props: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-connector-account/src/client/components.tsx
pub fn connector_account_toast_entry(arg_0: FaceProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-connector-account/src/client/index.ts
pub fn register_bundle(ctx: Context, face: ConnectorAccountFace, package_name: String, account: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-connector-account/src/client/index.ts
pub fn apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-connector-account/src/client/state.ts
pub fn open_authorization_page(url: Option<String>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-connector-account/src/client/state.ts
impl BrowserAccounts {
    pub fn new(ctx: Context, remote: Pick<serde_json::Value, String>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn follow(&self, key: String, id: ConnectorOperationId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn failed(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dismiss_notice(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn observe(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn show(&self, entries: Vec<ConnectorAccountEntry>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn track(&self, entry: ConnectorAccountEntry) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn notify(&self, notice: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn patch(&self, change: Partial<ConnectorAccountsState>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-connector-account/src/index.ts
pub fn registered_of<View>(registration: ConnectorAccountRegistration<View>) -> Registered {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-connector-account/src/index.ts
impl ConnectorAccounts {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, registration: ConnectorAccountRegistration<View>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn watch(&self, signal: AbortSignal) -> AsyncIterable<ConnectorAccountsView> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn start(&self, key: String, operation: String) -> ConnectorOperationId {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn cancel(&self, key: String, id: ConnectorOperationId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn account(&self, key: String) -> Registered {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn changed(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-context-menu/src/client/Button.tsx
pub fn context_menu_button(arg_0: FactoryComponentPropsOf<String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-context-menu/src/client/View.tsx
pub fn menu_entries(actions: Vec<MenuActionView>, catalog: Vec<ShortcutCatalogEntry>, render_slot: serde_json::Value) -> Vec<MenuEntry> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-context-menu/src/client/View.tsx
pub fn menu_overlay(arg_0: Props) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-context-menu/src/client/external-trigger.ts
pub fn is_context_menu_trigger(node: Node) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-context-menu/src/client/index.ts
pub fn apply(ctx: Context, config: SyncedConfig<ContextMenuConfig>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-context-menu/src/client/registry.ts
impl MenuRegistry {
    pub fn new(failed: serde_json::Value, timeout_ms: Option<serde_json::Value>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, input: MenuContribution<K>) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resolve(&self, target: ContextMenuTarget) -> MenuResolution {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish_kinds(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-context-menu/src/client/store.ts
pub fn create_menu_store() -> EngineStoreHandle<MenuState, MenuActions> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-context-menu/src/client/target-key.ts
pub fn menu_target_key(target: ContextMenuTarget) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-context-menu/src/client/trigger.ts
pub fn create_context_menu_bindings<Target>(open: serde_json::Value, active: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-context-menu/src/index.ts
pub fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-creation-recommendations/src/client/Card.tsx
pub fn key_of(keys: Vec<RecommendationKey>, value: String) -> Option<RecommendationKey> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-creation-recommendations/src/client/Card.tsx
pub fn location_picker(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-creation-recommendations/src/client/Card.tsx
pub fn page_card_body(arg_0: PageCardProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-creation-recommendations/src/client/info-store.ts
pub fn create_creation_info_store() -> SnapshotStore<bool> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-creation-recommendations/src/client/mount.ts
pub fn apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-creation-recommendations/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-directory-picker-browse/src/client/DirectoryBrowser.tsx
pub fn failure_text(error: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-directory-picker-browse/src/client/DirectoryBrowser.tsx
pub fn display_crumbs(listing: DirectoryListing, home_label: String) -> Vec<DirectoryEntry> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-directory-picker-browse/src/client/DirectoryBrowser.tsx
pub fn separator_of(listing: DirectoryListing) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-directory-picker-browse/src/client/DirectoryBrowser.tsx
pub fn level_directory(listing: DirectoryListing) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-directory-picker-browse/src/client/DirectoryBrowser.tsx
pub fn draft_directory(listing: DirectoryListing, draft: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-directory-picker-browse/src/client/DirectoryBrowser.tsx
pub fn read_draft(listing: DirectoryListing, draft: String, scanned: Option<ScannedDirectory>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-directory-picker-browse/src/client/DirectoryBrowser.tsx
pub fn visible_entries(entries: Vec<DirectoryEntry>, selected_path: Option<String>, show_hidden: bool, filter_prefix: Option<String>) -> Vec<DirectoryEntry> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-directory-picker-browse/src/client/DirectoryBrowser.tsx
pub fn level_column(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-directory-picker-browse/src/client/DirectoryBrowser.tsx
pub fn directory_browser(arg_0: DirectoryBrowserProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-directory-picker-browse/src/client/flow.ts
pub fn browse_directory_flow(props: serde_json::Value) -> ReactElement {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-directory-picker-browse/src/client/index.ts
pub fn apply(ctx: ClientContext) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-directory-picker-browse/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-directory-picker-native/src/client/flow.ts
pub fn native_directory_flow(props: serde_json::Value) -> Option<ReactElement> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-directory-picker-native/src/client/index.ts
pub fn apply(ctx: ClientContext) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-directory-picker-native/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/DockSurface.tsx
pub fn always() -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/DockSurface.tsx
pub fn hit_test(root: HTMLElement, x: f64, y: f64, tab_id: TabId, can_split: bool, fits: std::collections::HashMap<PaneId, HalvesFit>, drop_zones: String) -> Option<DropTarget> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/DockSurface.tsx
pub fn dragged_sizes(drag: DividerDrag, x: f64, y: f64, minimum: f64) -> Vec<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/DockSurface.tsx
pub fn same_sizes(a: Vec<f64>, b: Vec<f64>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/DockSurface.tsx
pub fn surface(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/DockSurface.tsx
pub fn dock_surface(props: DockSurfaceProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/DockSurface.tsx
pub fn dock_layout(props: DockLayoutProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/FloatLayer.tsx
pub fn dragged_rect(drag: FloatDrag, x: f64, y: f64) -> FloatRect {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/FloatLayer.tsx
pub fn same_rect(a: FloatRect, b: FloatRect) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/FloatLayer.tsx
pub fn raised(state: LayoutState, pane_id: PaneId) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/FloatLayer.tsx
pub fn float_bounds() -> FloatBounds {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/FloatLayer.tsx
pub fn reduced_motion() -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/FloatLayer.tsx
pub fn sample_drawn(samples: Vec<DrawnSample>, t: f64, rect: FloatRect) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/FloatLayer.tsx
pub fn release_velocity(samples: Vec<DrawnSample>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/FloatLayer.tsx
pub fn float_style(rect: FloatRect, lifted: bool) -> CSSProperties {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/FloatLayer.tsx
pub fn use_float_gestures(state: LayoutState, intents: DockIntents) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/FloatLayer.tsx
pub fn float_header(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/FloatLayer.tsx
pub fn float_layer(arg_0: FloatLayerProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/PaneTree.tsx
pub fn pane_tree(arg_0: PaneTreeProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/TabLayout.tsx
pub fn tab_host(arg_0: TabHostProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/TabLayout.tsx
pub fn tab_layout(props: LayoutProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/TabMenu.tsx
pub fn place_menu(anchor: HTMLElement, menu: HTMLElement) -> CSSProperties {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/TabMenu.tsx
pub fn tab_menu(arg_0: TabMenuProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/TabPanel.tsx
pub fn split_glyph() -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/TabPanel.tsx
pub fn zone_glyph(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/TabPanel.tsx
pub fn dock_hint(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/TabPanel.tsx
pub fn chip_to_focus(key: String, tabs: Vec<TabId>, tab_id: TabId) -> Option<TabId> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/TabPanel.tsx
pub fn selects(key: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/TabPanel.tsx
pub fn hidden_sides(r#box: HTMLElement) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/TabPanel.tsx
pub fn use_strip_scroll_fades(r#box: RefObject<Option<HTMLDivElement>>, tabs: Vec<TabId>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/TabPanel.tsx
pub fn jump_to(element: HTMLElement, left: f64) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/TabPanel.tsx
pub fn use_active_chip_in_view(r#box: RefObject<Option<HTMLDivElement>>, chips: std::collections::HashMap<TabId, HTMLElement>, tabs: Vec<TabId>, active_tab_id: Option<TabId>, pane_id: PaneId, offsets: Option<std::collections::HashMap<PaneId, f64>>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/TabPanel.tsx
pub fn split_blocked_title(labels: serde_json::Value, block: SplitBlock) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/TabPanel.tsx
pub fn tab_strip(arg_0: TabStripProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/TabPanel.tsx
pub fn pane_drop_hints(arg_0: Pick<TabPanelProps, String>) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/TabPanel.tsx
pub fn tab_panel(arg_0: TabPanelProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/TabTitle.tsx
pub fn tab_title(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/measure.ts
pub fn rect_of(element: Option<Element>) -> Rect {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/measure.ts
pub fn px(value: String) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/measure.ts
pub fn pane_elements(root: HTMLElement) -> Vec<(PaneId, HTMLElement)> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/measure.ts
pub fn chip_minimum(root: HTMLElement) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/measure.ts
pub fn divider_size(root: HTMLElement) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/measure.ts
pub fn split_control_footprint(pane: HTMLElement) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/measure.ts
pub fn measure_pane_fits(root: HTMLElement, split_hidden_when_blocked: serde_json::Value) -> std::collections::HashMap<PaneId, HalvesFit> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/measure.ts
pub fn fit_of(fits: std::collections::HashMap<PaneId, HalvesFit>, pane_id: PaneId) -> HalvesFit {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/measure.ts
pub fn same_fits(a: std::collections::HashMap<PaneId, HalvesFit>, b: std::collections::HashMap<PaneId, HalvesFit>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/pointer.ts
pub fn capture_pointer(element: HTMLElement, pointer_id: f64) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/pointer.ts
pub fn follow_pointer(element: HTMLElement, pointer_id: f64, followers: PointerFollowers) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/components/pointer.ts
pub fn use_gesture(reset: serde_json::Value) -> BeginGesture {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/constraints.ts
pub fn dock_pane_count(state: LayoutState) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/constraints.ts
pub fn can_split(state: LayoutState) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/constraints.ts
pub fn zone_at(x: f64, y: f64, edge: f64) -> DockZone {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/constraints.ts
pub fn zone_split(zone: DockZone) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/constraints.ts
pub fn clamp_sizes(sizes: Vec<f64>, minimum: serde_json::Value) -> Vec<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/controller.ts
impl DockController {
    pub fn new(options: DockControllerOptions) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn ops(&self) -> Vec<LayoutOp> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn build_snapshot(&self) -> DockSnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn commit(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn state(&self) -> LayoutState {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn mint(&self) -> Mint {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn run(&self, ops: Vec<LayoutOp>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_expanded(&self, expanded: bool) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn toggle_expanded(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_mode(&self, mode: DockMode) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn split_pane(&self, pane_id: Option<PaneId>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn add_tab(&self, pane_id: PaneId) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn open_content(&self, input: OpenContentInput) -> TabId {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn duplicate_tab(&self, tab_id: TabId) -> TabId {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn close_tab(&self, tab_id: TabId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn focus_tab(&self, tab_id: TabId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn focus_pane(&self, pane_id: PaneId) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reorder_tab(&self, tab_id: TabId, index: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn place_tab(&self, tab_id: TabId, to_pane_id: PaneId, index: f64) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn drop_tab(&self, tab_id: TabId, target_pane_id: PaneId, zone: DockZone) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn float_tab(&self, tab_id: TabId, rect: Option<FloatRect>) -> PaneId {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn unfloat_pane(&self, pane_id: PaneId, to_pane_id: Option<PaneId>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn move_float(&self, pane_id: PaneId, x: f64, y: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resize_float(&self, pane_id: PaneId, rect: FloatRect) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn resize_split(&self, split_id: SplitId, sizes: Vec<f64>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn undo(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn redo(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn active_dock_pane_id(&self) -> PaneId {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-dockkit/src/engine/geometry.ts
pub fn contains_point(rect: Rect, x: f64, y: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/geometry.ts
pub fn zone_in_rect(rect: Rect, x: f64, y: f64, edge: f64) -> DockZone {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/geometry.ts
pub fn insertion_index(tab_rects: Vec<Rect>, x: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/geometry.ts
pub fn halves_fit(measure: PaneMeasure, minimums: SplitMinimums) -> HalvesFit {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/geometry.ts
pub fn passed_threshold(start_x: f64, start_y: f64, x: f64, y: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/geometry.ts
pub fn divider_sizes(sizes: Vec<f64>, index: f64, delta: f64) -> Vec<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/geometry.ts
pub fn moved_rect(rect: FloatRect, dx: f64, dy: f64) -> FloatRect {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/geometry.ts
pub fn resized_rect(rect: FloatRect, dx: f64, dy: f64, min: Size) -> FloatRect {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/geometry.ts
pub fn clamp_axis(value: f64, min: f64, max: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/geometry.ts
pub fn legal_float_rect(rect: FloatRect, bounds: FloatBounds) -> FloatRect {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/geometry.ts
pub fn resist(overflow: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/geometry.ts
pub fn resisted_rect(desired: FloatRect, bounds: FloatBounds) -> FloatRect {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/geometry.ts
pub fn unresist(displacement: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/geometry.ts
pub fn unresisted_rect(drawn: FloatRect, bounds: FloatBounds) -> FloatRect {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/geometry.ts
pub fn bounded_resize(rect: FloatRect, bounds: FloatBounds, min: Size) -> FloatRect {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/geometry.ts
pub fn float_rect_at(x: f64, y: f64, size: Size) -> FloatRect {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/initial.ts
pub fn create_id_minter(seed: serde_json::Value) -> IdMinter {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/initial.ts
pub fn create_initial_state(minter: IdMinter, make_initial_tab: Option<TabFactory>, mode: DockMode) -> LayoutState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn focus_snapshot(state: LayoutState, pane_ids: Vec<PaneId>) -> LayoutOp {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn raise(floats: Vec<PaneId>, pane_id: PaneId) -> Vec<PaneId> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn reseat_focus(state: LayoutState, removed_pane_id: PaneId) -> LayoutState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn empty_dock_pane(id: PaneId) -> PaneNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn assert_free_node(state: LayoutState, id: NodeId) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn assert_free_tab(state: LayoutState, id: TabId) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn apply_split(state: LayoutState, op: Extract<LayoutOp, serde_json::Value>) -> ApplyResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn apply_merge(state: LayoutState, op: Extract<LayoutOp, serde_json::Value>) -> ApplyResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn apply_open_tab(state: LayoutState, op: Extract<LayoutOp, serde_json::Value>) -> ApplyResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn apply_insert_tab(state: LayoutState, op: Extract<LayoutOp, serde_json::Value>) -> ApplyResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn apply_close_tab(state: LayoutState, op: Extract<LayoutOp, serde_json::Value>) -> ApplyResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn apply_insert_pane(state: LayoutState, op: Extract<LayoutOp, serde_json::Value>) -> ApplyResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn apply_move_tab(state: LayoutState, op: Extract<LayoutOp, serde_json::Value>) -> ApplyResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn apply_reorder_tab(state: LayoutState, op: Extract<LayoutOp, serde_json::Value>) -> ApplyResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn apply_focus_tab(state: LayoutState, op: Extract<LayoutOp, serde_json::Value>) -> ApplyResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn apply_focus_pane(state: LayoutState, op: Extract<LayoutOp, serde_json::Value>) -> ApplyResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn apply_resize(state: LayoutState, op: Extract<LayoutOp, serde_json::Value>) -> ApplyResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn apply_float(state: LayoutState, op: Extract<LayoutOp, serde_json::Value>) -> ApplyResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn apply_unfloat(state: LayoutState, op: Extract<LayoutOp, serde_json::Value>) -> ApplyResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn reshape_float(state: LayoutState, pane: PaneNode, rect: FloatRect) -> LayoutState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn apply_move_float(state: LayoutState, op: Extract<LayoutOp, serde_json::Value>) -> ApplyResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn apply_resize_float(state: LayoutState, op: Extract<LayoutOp, serde_json::Value>) -> ApplyResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn apply_restore_focus(state: LayoutState, op: Extract<LayoutOp, serde_json::Value>) -> ApplyResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn apply_op(state: LayoutState, op: LayoutOp) -> ApplyResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/operations.ts
pub fn replay(state: LayoutState, ops: Vec<LayoutOp>) -> LayoutState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/planner.ts
pub fn find_pane_content_tab(state: LayoutState, pane_id: PaneId, content_id: String, kind: Option<String>) -> Option<TabId> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/planner.ts
pub fn find_content_tab(state: LayoutState, content_id: String, kind: Option<String>) -> Option<TabId> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/planner.ts
pub fn active_dock_pane_id(state: LayoutState) -> PaneId {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/planner.ts
pub fn tab_into(source: PaneNode, tab_id: TabId, to_pane_id: PaneId, index: f64) -> LayoutOp {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/planner.ts
pub fn plan_set_expanded(state: LayoutState, expanded: bool) -> Vec<LayoutOp> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/planner.ts
pub fn plan_set_mode(state: LayoutState, mode: DockMode) -> Vec<LayoutOp> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/planner.ts
pub fn plan_split_pane(state: LayoutState, mint: Mint, pane_id: Option<PaneId>, make_pane_tab: Option<TabFactory>) -> Vec<LayoutOp> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/planner.ts
pub fn plan_add_tab(state: LayoutState, mint: Mint, pane_id: PaneId, make_tab: Option<TabFactory>) -> Vec<LayoutOp> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/planner.ts
pub fn plan_open_content(state: LayoutState, mint: Mint, input: OpenContentInput) -> PlannedTab {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/planner.ts
pub fn plan_duplicate_tab(state: LayoutState, mint: Mint, tab_id: TabId) -> PlannedTab {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/planner.ts
pub fn plan_place_tab(state: LayoutState, tab_id: TabId, to_pane_id: PaneId, index: f64) -> Vec<LayoutOp> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/planner.ts
pub fn plan_drop_tab(state: LayoutState, mint: Mint, tab_id: TabId, target_pane_id: PaneId, zone: DockZone, make_tab: Option<TabFactory>) -> Vec<LayoutOp> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/planner.ts
pub fn plan_float_tab(state: LayoutState, mint: Mint, tab_id: TabId, rect: Option<FloatRect>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/planner.ts
pub fn plan_unfloat_pane(state: LayoutState, pane_id: PaneId, to_pane_id: Option<PaneId>) -> Vec<LayoutOp> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/planner.ts
pub fn plan_resize_split(split_id: SplitId, sizes: Vec<f64>, minimum: Option<f64>) -> Vec<LayoutOp> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/planner.ts
pub fn plan_settle(state: LayoutState, mint: Mint, make_tab: Option<TabFactory>) -> Vec<LayoutOp> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/sequence.ts
pub fn is_focus_op(op: LayoutOp) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/sequence.ts
pub fn is_focus_entry(history: History, index: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/sequence.ts
pub fn can_step_back(history: History) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/sequence.ts
pub fn can_step_forward(history: History) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/sequence.ts
pub fn recorded_ops(history: History) -> Vec<LayoutOp> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/sequence.ts
pub fn record(history: History, state: LayoutState, ops: Vec<LayoutOp>) -> HistoryStep {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/sequence.ts
pub fn step_back(history: History, state: LayoutState) -> Option<HistoryStep> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/sequence.ts
pub fn step_forward(history: History, state: LayoutState) -> Option<HistoryStep> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/sequence.ts
impl Sequencer {
    pub fn new(initial: LayoutState) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn state(&self) -> LayoutState {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn history(&self) -> History {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn ops(&self) -> Vec<LayoutOp> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn cursor(&self) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn can_undo(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn can_redo(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispatch(&self, op: LayoutOp) -> LayoutState {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispatch_all(&self, ops: Vec<LayoutOp>) -> LayoutState {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn undo(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn redo(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-dockkit/src/engine/spring.ts
pub fn step_spring(axis: SpringAxis, target: f64, dt_seconds: f64) -> SpringAxis {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/spring.ts
pub fn launch_velocity(position: f64, target: f64, velocity: f64, reach: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/spring.ts
pub fn spring_settled(axis: SpringAxis, target: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn assert_never(value: Never, what: String) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn get_node(state: LayoutState, id: NodeId) -> LayoutNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn get_pane(state: LayoutState, id: NodeId) -> PaneNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn get_split(state: LayoutState, id: NodeId) -> SplitNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn get_tab(state: LayoutState, id: TabId) -> TabRecord {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn float_rect(pane: PaneNode) -> FloatRect {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn float_index(state: LayoutState, id: PaneId) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn only_tab_id(pane: PaneNode) -> TabId {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn find_parent(state: LayoutState, id: NodeId) -> Option<SplitNode> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn find_tab_pane(state: LayoutState, tab_id: TabId) -> PaneNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn dock_pane_ids(state: LayoutState) -> Vec<PaneId> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn normalize_sizes(sizes: Vec<f64>) -> Vec<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn entries_of<K, V>(record: Readonly<std::collections::HashMap<K, V>>) -> Vec<(K, V)> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn keys_of<K>(record: Readonly<std::collections::HashMap<K, serde_json::Value>>) -> Vec<K> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn with_nodes(state: LayoutState, updates: Readonly<std::collections::HashMap<NodeId, Option<LayoutNode>>>) -> LayoutState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn with_tabs(state: LayoutState, updates: Readonly<std::collections::HashMap<TabId, Option<TabRecord>>>) -> LayoutState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn insert_at<T>(items: Vec<T>, index: f64, value: T) -> Vec<T> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn remove_at<T>(items: Vec<T>, index: f64) -> Vec<T> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn neighbour_tab_id(tabs: Vec<TabId>, removed_index: f64) -> Option<TabId> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn pane_with_tabs(pane: PaneNode, tabs: Vec<TabId>, active_tab_id: Option<TabId>) -> PaneNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn replace_in_parent(state: LayoutState, target_id: NodeId, replacement_id: NodeId) -> LayoutState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn descend(state: LayoutState, choose: Option<serde_json::Value>) -> PaneId {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn first_dock_pane_id(state: LayoutState) -> PaneId {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-dockkit/src/engine/tree.ts
pub fn top_right_pane_id(state: LayoutState) -> PaneId {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-entry-customization/src/client/EntryMenuContent.tsx
pub fn entry_menu_content(arg_0: EntryMenuContentProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-entry-customization/src/client/index.ts
pub fn apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-entry-customization/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-goal/src/client/GoalBar.tsx
pub fn active_label(activation: Option<GoalActivation>, t: TranslateNS<String>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-goal/src/client/GoalBar.tsx
pub fn goal_bar(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-goal/src/client/GoalBar.tsx
pub fn goal_dock(arg_0: GoalDockProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-goal/src/client/GoalCommandReference.tsx
pub fn goal_command_reference(arg_0: UserTextNodeProps<String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-goal/src/client/activation-source.ts
pub fn same_snapshot(left: GoalActivationSnapshot, right: GoalActivationSnapshot) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-goal/src/client/activation-source.ts
pub fn active_ref(projection: Option<GoalProjection>) -> Option<GoalRef> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-goal/src/client/activation-source.ts
pub fn create_goal_activation_source(deps: GoalActivationDeps) -> HostObservable<GoalActivationSnapshot> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-goal/src/client/goal-command-input.ts
pub fn goal_command_text(event: SessionEvent<String>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-goal/src/client/goal-command-input.ts
pub fn goal_command_input_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-goal/src/client/goal-command-input.ts
pub fn goal_command_input_definition_start(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-goal/src/client/goal-command-input.ts
pub fn goal_command_input_definition_update(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-goal/src/client/goal-command-input.ts
pub fn goal_command_input_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-goal/src/client/index.ts
pub fn apply(ctx: ClientContext) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-goal/src/client/user-text-rules.ts
pub fn goal_command_reference_rule_match(text: serde_json::Value, from: serde_json::Value, context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-goal/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-input-trigger/src/client/MenuView.tsx
pub fn option_id(source: String, index: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-input-trigger/src/client/MenuView.tsx
pub fn menu_view(arg_0: MenuViewProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-input-trigger/src/client/controller.ts
pub fn dismissed_hit(dismissed: DismissedHit, hit: TriggerHit) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-input-trigger/src/client/controller.ts
impl InputTriggerController {
    pub fn new(deps: InputTriggerControllerDeps) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn track(&self, draft: String, caret: f64, guard: TriggerGuard, draft_rev: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn toggle_source(&self, source: String, hit: TriggerHit) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn pick(&self, source: String, index: f64, action: PickAction) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn pick_crumb(&self, source: String, index: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn hover(&self, source: String, index: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn arbitrate(&self, key: ArbitrateKey, composing: bool) -> ArbitrateOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn on_space(&self) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn serialize_reference(&self, source: String, r#ref: String, signal: AbortSignal) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn open_reference(&self, source: Option<String>, reference: Pick<ReferenceInsert, String>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn adjudicate(&self, line: String, signal: AbortSignal, envelope: SubmitEnvelope) -> PickOutcome {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn resolve_claim(&self, token: String, signal: AbortSignal) -> Option<CommandClaim> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn source_removed(&self, source: InputTriggerSource) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn source_added(&self, source: InputTriggerSource) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dismiss(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh_open_menu(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn project(&self) -> ClientSessionContext {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn execute(&self, outcome: PickOutcome, span: serde_json::Value) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh_lexicon(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn watch_lexicon(&self, source: InputTriggerSource, projection: ClientSessionContext) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn fetch_candidates(&self, hit: TriggerHit, roster: Vec<InputTriggerSource>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn stop_fetch(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn settle(&self, src: InputTriggerSource, candidate: InputTriggerCandidate, hit: TriggerHit, action: PickAction) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh_headers(&self, hit: TriggerHit, roster: Vec<InputTriggerSource>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_headers(&self, next: std::collections::HashMap<String, Vec<InputTriggerCrumb>>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn remember_dismissed(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn clear_launcher(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reduce(&self, ev: MenuEvent) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-input-trigger/src/client/index.ts
pub fn apply(ctx: ClientContext) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-input-trigger/src/client/service.ts
impl InputTriggerService {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register_source(&self, src: InputTriggerSource) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn session_of(&self, actx: ClientContext) -> InputTriggerController {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn sessions(&self) -> ISessions {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-input-trigger/src/core/detect.ts
pub fn boundary_ok(draft: String, index: f64, char: TriggerChar) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-input-trigger/src/core/detect.ts
pub fn detect_trigger(draft: serde_json::Value, caret: serde_json::Value, guard: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-input-trigger/src/core/menu.ts
pub fn seed_groups(state: MenuState, sources: Vec<Pick<InputTriggerSource, String>>) -> MenuState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-input-trigger/src/core/menu.ts
pub fn closed(state: MenuState) -> MenuState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-input-trigger/src/core/menu.ts
pub fn first_highlight(groups: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-input-trigger/src/core/menu.ts
pub fn valid_highlight(highlight: serde_json::Value, groups: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-input-trigger/src/core/menu.ts
pub fn positions(groups: serde_json::Value) -> Vec<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-input-trigger/src/core/menu.ts
pub fn all_ready_empty(groups: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-input-trigger/src/core/menu.ts
pub fn menu_reduce(state: serde_json::Value, ev: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-input-trigger/src/core/menu.ts
pub fn exact_match(groups: serde_json::Value, source: serde_json::Value, name: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-input-trigger/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-layout/src/client/AppFrame.tsx
pub fn center_column(props: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-layout/src/client/AppFrame.tsx
pub fn main_panel(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-layout/src/client/AppFrame.tsx
pub fn rightbar_column(props: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-layout/src/client/AppFrame.tsx
pub fn drag_handle(props: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-layout/src/client/AppFrame.tsx
pub fn app_frame(arg_0: AppFrameProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-layout/src/client/DocumentTitle.tsx
pub fn document_title(arg_0: DocumentTitleProps) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-layout/src/client/columns.ts
pub fn clamp_width(px: f64, min: f64, max: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-layout/src/client/columns.ts
pub fn compute_columns(viewport: f64, sidebar: f64, rightbar: f64, collapsed_width: serde_json::Value, centered_sidebar: serde_json::Value) -> Columns {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-layout/src/client/index.ts
pub fn apply(ctx: ClientContext) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-layout/src/client/service.ts
impl LayoutController {
    pub fn new(panels: PanelActions, has_main_panel: serde_json::Value, panel_info: HostObservable<PanelInfo>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn select_panel(&self, panel_id: Option<MainPanelId>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn begin_navigation(&self) -> AbortSignal {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn toggle_sidebar(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn open_rightbar(&self, track: bool, fullscreen: bool) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn close_rightbar(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-layout/src/client/stores.ts
pub fn create_layout_store() -> EngineStoreHandle<LayoutState, LayoutActions> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-layout/src/client/theme-presenter.ts
impl ThemePresenter {
    pub fn new() -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn start(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn apply(&self, snapshot: ThemeSnapshot) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh_theme_color(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-layout/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-model-selection/src/client/ModelSelect.tsx
pub fn model_select(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-model-selection/src/client/catalog.ts
impl ModelCatalogDirectory {
    pub fn reasoning_for(&self, selection: ModelSelection) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn new(ctx: ClientContext) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn load(&self) -> ModelCatalog {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn invalidate(&self, clear: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reset_generation(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-model-selection/src/client/directory.ts
impl ModelDirectory {
    pub fn new(sessions: Pick<serde_json::Value, String>, session_id: SessionId, available: serde_json::Value, catalog: ModelCatalogDirectory, projected: ObservableSnapshot<serde_json::Value>, is_blank: serde_json::Value, track: Option<TrackProductEvent>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn load(&self) -> ModelDirectoryState {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn select(&self, selection: ModelSelection) -> RemoteResult<()> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reset_connected(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn assert_available(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn sync_inputs(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-model-selection/src/client/directory.ts
pub fn model_selection_projection(value: serde_json::Value) -> Option<ModelSelectionProjection> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-model-selection/src/client/index.ts
pub fn row_id(provider_id: String, model_id: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-model-selection/src/client/index.ts
pub fn options_of(directory: ModelDirectoryState, t: TranslateNS<String>) -> Vec<SelectOption> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-model-selection/src/client/index.ts
pub fn selection_of(state: ModelDirectoryState, id: String) -> Option<ModelSelection> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-model-selection/src/client/index.ts
pub fn apply(ctx: ClientContext) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-model-selection/src/client/provider-order.ts
pub fn order_model_providers<T>(groups: Vec<T>) -> Vec<T> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-model-selection/src/client/service.ts
impl ModelDirectoryResolver {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn directory_for(&self, session_id: SessionId) -> ModelDirectory {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-model-selection/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-permission-presets/src/client/PermissionRow.tsx
pub fn permission_row(arg_0: PermissionRowProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-permission-presets/src/client/PermissionSelect.tsx
pub fn permission_glyph(value: String, surface: String) -> Option<ReactNode> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-permission-presets/src/client/PermissionSelect.tsx
pub fn permission_label(value: String, name: String, t: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-permission-presets/src/client/PermissionSelect.tsx
pub fn option_badge(value: String, t: serde_json::Value) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-permission-presets/src/client/PermissionSelect.tsx
pub fn option_description(option: PresetOption, t: serde_json::Value) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-permission-presets/src/client/PermissionSelect.tsx
pub fn permission_select(arg_0: PermissionSelectProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-permission-presets/src/client/catalog.ts
impl PermissionCatalogDirectory {
    pub fn new(ctx: ClientContext) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn invalidate(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn refresh(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn load(&self) -> PermissionCatalog {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn sync_generation(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn start_read(&self, generation_id: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn accepts(&self, epoch: f64, generation_id: f64) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-permission-presets/src/client/index.ts
pub fn selection_of(session: Option<SessionFace>) -> Option<PermissionSelection> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-permission-presets/src/client/index.ts
pub fn options_of(catalog: PermissionCatalog, current_value: String, t: TranslateNS<serde_json::Value>) -> Vec<SelectOption> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-permission-presets/src/client/index.ts
pub fn apply(ctx: ClientContext) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-permission-presets/src/client/presentation.ts
pub fn display_preset_name(name: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-permission-presets/src/client/presentation.ts
pub fn display_permission_preset(value: String, name: String, t: Option<serde_json::Value>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-permission-presets/src/client/settings-store.ts
pub fn permission_default_of(view: SettingsNamespaceView, catalog: PermissionCatalog) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-permission-presets/src/client/settings-store.ts
impl PermissionPresetSettingsController {
    pub fn new(describe_face: SettingsDescribeFace, ctx: ClientContext, catalog: Pick<PermissionCatalogDirectory, String>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn load(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn select(&self, preset: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn derive(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn fail(&self, error: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-permission-presets/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-plan/src/client/PlanCard.tsx
pub fn plan_cards(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-plan/src/client/PlanCard.tsx
pub fn plan_review_open(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-plan/src/client/PlanModeControl.tsx
pub fn plan_chip(arg_0: PlanChipProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-plan/src/client/PlanPreview.tsx
pub fn plan_preview(arg_0: PlanPreviewProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-plan/src/client/PlanPreview.tsx
pub fn plan_title(arg_0: PropsRuntime<String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-plan/src/client/failure-line.ts
pub fn plan_failure_line(t: TranslateNS<String>, failure: RemoteFailure) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-plan/src/client/index.ts
pub fn apply(ctx: ClientContext) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-plan/src/client/plan-definition.ts
pub fn plan_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-plan/src/client/plan-definition.ts
pub fn plan_definition_start(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-plan/src/client/plan-definition.ts
pub fn plan_definition_update(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-plan/src/client/plan-definition.ts
pub fn plan_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-plan/src/client/plan-resource.ts
pub fn plan_resource_provider(remote: Pick<serde_json::Value, String>) -> ResourceProvider<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-plan/src/client/plan.ts
pub fn record(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-plan/src/client/plan.ts
pub fn submitted_plan(event: serde_json::Value) -> Option<SubmittedPlan> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-plan/src/client/plan.ts
pub fn plan_address(target: PlanAddress) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-plan/src/client/plan.ts
pub fn parse_plan_address(address: String) -> Option<PlanAddress> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-plan/src/client/review-preview.ts
pub fn review_preview_address(session_id: SessionId, request_key: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-plan/src/client/review-preview.ts
pub fn is_review_preview_address(address: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-plan/src/client/review-store.ts
pub fn create_plan_review_store() -> EngineStoreHandle<PlanReviewState, PlanReviewActions> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-plan/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/AnimatedRows.tsx
pub fn same_rows(previous: AnimatedRowsProps, next: AnimatedRowsProps) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/AnimatedRows.tsx
pub fn visible_viewport(list: HTMLElement) -> Viewport {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/AnimatedRows.tsx
pub fn intersects(row: DOMRect, viewport: Viewport) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/AnimatedRows.tsx
impl AnimatedRows {
    pub fn get_snapshot_before_update(&self, previous: AnimatedRowsProps) -> Option<RowSnapshot> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn component_did_update(&self, previous: AnimatedRowsProps, state: serde_json::Value, snapshot: Option<RowSnapshot>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn component_will_unmount(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn read_positions(&self) -> std::collections::HashMap<String, RowPosition> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn r#move(&self, element: HTMLElement, keyframes: Vec<Keyframe>, duration: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn cancel_movements(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn remove_exit(&self, key: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn clear(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn render(&self) -> ReactNode {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-primitives/src/BrandWordmark.tsx
pub fn brand_wordmark(arg_0: BrandWordmarkProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/Checkbox.tsx
pub fn checkbox(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/CodeFileIcon.tsx
pub fn code_file_icon(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/CodeToolbar.tsx
pub fn code_toolbar(arg_0: CodeToolbarProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/CommandText.tsx
pub fn command_text(arg_0: CommandTextProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/ConfigField.tsx
pub fn config_field(props: ConfigFieldProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/ConnectionIndicator.tsx
pub fn connection_indicator(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/DetailDocument.tsx
pub fn detail_document_state(read: DetailDocumentRead) -> DetailDocumentState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/DetailDocument.tsx
pub fn use_detail_document_labels(copy: DetailDocumentCopy) -> DetailDocumentLabels {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/DetailDocument.tsx
pub fn detail_document(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/DiffBlock.tsx
pub fn assert_never(value: Never) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/DiffBlock.tsx
pub fn local_hunks(diff: DiffHunk) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/DiffBlock.tsx
pub fn diff_totals(diffs: Vec<DiffHunk>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/DiffBlock.tsx
pub fn build_rows(diffs: Vec<DiffHunk>) -> Vec<DiffRow> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/DiffBlock.tsx
pub fn content_lines(text: String) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/DiffBlock.tsx
pub fn copy_text(rows: Vec<DiffRow>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/DiffBlock.tsx
pub fn diff_block(arg_0: DiffBlockProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/FileTypeIcon.tsx
pub fn basename(path: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/FileTypeIcon.tsx
pub fn file_extension(path: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/FileTypeIcon.tsx
pub fn classify_file_type(path: String, context: Option<FileTypeProjectContext>) -> ClassifiedFileType {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/FileTypeIcon.tsx
pub fn file_glyph(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/FileTypeIcon.tsx
pub fn folder_glyph(arg_0: IconProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/FileTypeIcon.tsx
pub fn spreadsheet_glyph(arg_0: IconProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/FileTypeIcon.tsx
pub fn glyph(r#type: TraditionalFileType, size: f64, class_name: Option<String>) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/FileTypeIcon.tsx
pub fn assert_never(value: Never) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/FileTypeIcon.tsx
pub fn file_type_icon(props: FileTypeIconProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/FishLogo.tsx
pub fn fish_logo(arg_0: IconProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/FoldToggle.tsx
pub fn fold_toggle(arg_0: FoldToggleProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/HoverCard.tsx
pub fn hover_card(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/HoverCardGroup.tsx
pub fn hover_card_group(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/ImageLightbox.tsx
pub fn image_lightbox(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/ImagePreview.tsx
pub fn image_preview(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/ImagePreview.tsx
pub fn preview(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/InlineEditor.tsx
pub fn inline_editor(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
pub fn value_copy_menu_items(labels: JsonTreeLabels) -> Vec<MenuEntry> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
pub fn object_copy_menu_items(labels: JsonTreeLabels) -> Vec<MenuEntry> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
pub fn create_copy_store() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
pub fn json_copy_action(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
pub fn is_expandable_value(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
pub fn entries_of(value: serde_json::Value) -> Vec<(String, serde_json::Value)> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
pub fn bracket_of(value: serde_json::Value) -> (String, String) {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
pub fn preview_primitive(value: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
pub fn preview_value(value: serde_json::Value, depth: f64) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
pub fn primitive_value(value: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
pub fn field_text(field: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
pub fn path_id(path: JsonPath) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
pub fn claim_focus(button: HTMLElement) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
pub fn move_focus(button: HTMLElement, direction: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
pub fn node_field(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
pub fn json_string(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
pub fn json_tree_node(arg_0: JsonTreeNodeProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
pub fn formatted_path(path: JsonPath) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
pub fn copy_text(target: RowTarget, mode: CopyMode) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/JsonTree.tsx
pub fn json_tree(arg_0: JsonTreeProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/LinkIcon.tsx
pub fn classify_link_path(path: String) -> LinkIconKind {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/LinkIcon.tsx
pub fn photo_glyph(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/LinkIcon.tsx
pub fn paper_doc_glyph(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/LinkIcon.tsx
pub fn paper_glyph(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/LinkIcon.tsx
pub fn assert_never(value: Never) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/LinkIcon.tsx
pub fn link_icon_artwork(arg_0: WeightedLinkIconProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/LinkIcon.tsx
pub fn link_icon_regular(props: LinkIconProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/LinkIcon.tsx
pub fn link_icon_medium(props: LinkIconProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/Marquee.tsx
pub fn travel(text: HTMLElement) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/Marquee.tsx
pub fn rest(text: HTMLElement) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/Marquee.tsx
pub fn use_hover_marquee(text: RefObject<Option<HTMLElement>>, arg_1: HoverMarqueeOptions) -> HoverMarquee {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/Menu.tsx
pub fn menu_item_button(arg_0: MenuItemButtonProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/Menu.tsx
pub fn menu_buttons(container: Option<HTMLElement>) -> Vec<HTMLButtonElement> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/Menu.tsx
pub fn menu(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/MenuGroup.tsx
pub fn menu_group(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/MenuGroup.tsx
pub fn observe_sticky_menu_groups(viewport: HTMLElement) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/MenuRow.tsx
pub fn menu_row(arg_0: MenuRowProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/MenuRow.tsx
pub fn menu_icon_columns(entries: Vec<MenuEntry>, contextual: bool) -> ReadonlySet<MenuEntry> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/MenuRow.tsx
pub fn render_menu_decoration(entry: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/Modal.tsx
pub fn modal(arg_0: ModalProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/PathLabel.tsx
pub fn path_label(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/PermissionIcon.tsx
pub fn read_only_artwork(arg_0: PermissionIconArtworkProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/PermissionIcon.tsx
pub fn workspace_write_artwork(arg_0: PermissionIconArtworkProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/PermissionIcon.tsx
pub fn full_access_artwork(arg_0: PermissionIconArtworkProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/PermissionIcon.tsx
pub fn auto_review_artwork(arg_0: PermissionIconArtworkProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/PermissionIcon.tsx
pub fn permission_icon_read_only_regular(props: IconProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/PermissionIcon.tsx
pub fn permission_icon_read_only_medium(props: IconProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/PermissionIcon.tsx
pub fn permission_icon_workspace_write_regular(props: IconProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/PermissionIcon.tsx
pub fn permission_icon_workspace_write_medium(props: IconProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/PermissionIcon.tsx
pub fn permission_icon_full_access_regular(props: IconProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/PermissionIcon.tsx
pub fn permission_icon_full_access_medium(props: IconProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/PermissionIcon.tsx
pub fn permission_icon_auto_review_regular(props: IconProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/PermissionIcon.tsx
pub fn permission_icon_auto_review_medium(props: IconProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/Pill.tsx
pub fn pill(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/QuotePreview.tsx
pub fn quote_mark_icon(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/QuotePreview.tsx
pub fn quote_preview(arg_0: QuotePreviewProps) -> JSX::Element {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/ReadBlock.tsx
pub fn render_spans(spans: Vec<HighlightSpan>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/ReadBlock.tsx
pub fn read_block(arg_0: ReadBlockProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/ReferenceIcon.tsx
pub fn reference_icon_artwork(arg_0: WeightedReferenceIconProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/ReferenceIcon.tsx
pub fn reference_icon_regular(props: ReferenceIconProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/ReferenceIcon.tsx
pub fn reference_icon_medium(props: ReferenceIconProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/RiskConfirmation.tsx
pub fn risk_confirmation(arg_0: RiskConfirmationProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/SearchBlock.tsx
pub fn copy_text(props: SearchBlockProps) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/SearchBlock.tsx
pub fn shown_count(props: SearchBlockProps) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/SearchBlock.tsx
pub fn summary_text(props: SearchBlockProps, shown: f64, truncated: bool, total: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/SearchBlock.tsx
pub fn to_rows(props: SearchBlockProps, collapsed: ReadonlySet<f64>) -> Vec<SearchRow> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/SearchBlock.tsx
pub fn row_key(row: SearchRow) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/SearchBlock.tsx
pub fn search_block(props: SearchBlockProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/SearchField.tsx
pub fn search_field(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/SegmentedControl.tsx
pub fn is_walk_key(key: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/SegmentedControl.tsx
pub fn walk<Value>(options: Vec<SegmentedControlOption<Value>>, from: f64, key: WalkKey) -> Option<SegmentedControlOption<Value>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/SegmentedControl.tsx
pub fn segmented_control<Value>(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/SegmentedTabs.tsx
pub fn segmented_tabs<Value>(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/ShortcutKeys.tsx
pub fn shortcut_keys(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/SiteGlyph.tsx
pub fn site_icon(href: String) -> Option<SimpleIcon> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/SiteGlyph.tsx
pub fn site_glyph(arg_0: SiteGlyphProps) -> Option<ReactElement> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/StateDot.tsx
pub fn sync_spinner(element: Option<SVGSVGElement>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/StateDot.tsx
pub fn pin_spinner(element: SVGSVGElement) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/StateDot.tsx
pub fn state_dot(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/SubmenuPanel.tsx
pub fn anchors(submenu: ReturnType<serde_json::Value>, hidden: bool) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/SubmenuPanel.tsx
pub fn submenu_panel(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/Switch.tsx
pub fn switch(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/Tag.tsx
pub fn tag(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/TerminalBlock.tsx
pub fn prompt_label(cwd: String, home: Option<String>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/TerminalBlock.tsx
pub fn status_text(exit_code: Option<f64>, signal: Option<String>, labels: TerminalBlockLabels) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/TerminalBlock.tsx
pub fn run_state(running: bool, exit_code: Option<f64>, signal: Option<String>, labels: TerminalBlockLabels) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/TerminalBlock.tsx
pub fn render_line(line: AnsiLine) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/TerminalBlock.tsx
pub fn terminal_block(arg_0: TerminalBlockProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/TextShimmer.tsx
pub fn text_content(arg_0: Pick<TextShimmerProps, String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/Toast.tsx
pub fn toast(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/Tooltip.tsx
pub fn clipped(anchor: HTMLElement) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/Tooltip.tsx
pub fn tooltip(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/UserMessageBubble.tsx
pub fn user_message_bubble(arg_0: UserMessageBubbleProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/WebBlock.tsx
pub fn safe_href(url: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/WebBlock.tsx
pub fn link_label(url: String, title: Option<String>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/WebBlock.tsx
pub fn safe_link(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/WebBlock.tsx
pub fn source_item(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/WebBlock.tsx
pub fn web_search_block(arg_0: WebSearchBlockProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/WebBlock.tsx
pub fn web_fetch_block(arg_0: WebFetchBlockProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/WebBlock.tsx
pub fn web_block(props: WebBlockProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/ZoomControls.tsx
pub fn stepped_zoom(zoom: f64, direction: serde_json::Value) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/ansi.ts
pub fn is_wide(char: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/ansi.ts
pub fn fold_sgr(state: SgrState, params: String) -> SgrState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/ansi.ts
pub fn open_sgr(state: SgrState) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/ansi.ts
pub fn same_sgr(a: SgrState, b: SgrState) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/ansi.ts
pub fn replay_line(line: String, entry_sgr: SgrState) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/ansi.ts
pub fn apply_cursor_movements(text: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/ansi.ts
pub fn sanitize(text: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/ansi.ts
pub fn resolve_style(chunk: AnsiChunk) -> Option<CSSProperties> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/ansi.ts
pub fn parse_ansi_lines(text: String) -> Vec<AnsiLine> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/clipboard.ts
pub async fn write_with_clipboard_api(text: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/clipboard.ts
pub async fn write_clipboard(text: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/code-file-types.ts
pub fn basename(path: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/code-file-types.ts
pub fn is_code_file_type(r#type: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/code-file-types.ts
pub fn is_link_code_extension(extension: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/code-file-types.ts
pub fn classify_code_file_type(name: String, extension: String, context: Option<FileTypeProjectContext>) -> Option<CodeFileType> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/code-highlighting.ts
pub fn use_code_highlighter(language: Option<String>) -> CodeHighlighter {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/darwin-desktop.ts
pub fn is_darwin_desktop() -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/file-size.ts
pub fn file_size_text(bytes: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/focus.ts
pub fn is_mobile_device() -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/focus.ts
pub fn focus_without_ring(element: HTMLElement, options: Option<FocusOptions>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/guide-artwork.tsx
pub fn guide_artwork_browser(arg_0: IconProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/guide-artwork.tsx
pub fn guide_artwork_files(arg_0: IconProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/head-tail-cap.ts
pub fn head_tail_cap(total: f64, max_lines: f64, expanded: bool) -> HeadTailCap {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/icons/artwork.ts
pub fn icon_symbol_id(glyph: IconGlyph, weight: IconWeight) -> IconSymbolId {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/icons/index.tsx
pub fn product_icon(glyph: IconGlyph, weight: IconWeight) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/icons/index.tsx
pub fn apps_add_icon(weight: IconWeight) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/icons/shared-artwork.tsx
pub fn chat_lines_outline_artwork(arg_0: WeightedArtworkProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/icons/shared-artwork.tsx
pub fn globe_outline_artwork(arg_0: WeightedArtworkProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/icons/shared-artwork.tsx
pub fn code_brackets_artwork(arg_0: WeightedArtworkProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/icons/shared-artwork.tsx
pub fn browse_outline_artwork(arg_0: WeightedArtworkProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/icons/shared-artwork.tsx
pub fn folder_close_artwork(arg_0: WeightedArtworkProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/image-drag.ts
pub fn use_image_drag(actions: FileDragActions, src: String, name: String, original: Option<File>, resource_address: Option<String>) -> ImageGestures {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/input-modality.ts
pub fn publish() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/input-modality.ts
pub fn pointer_modality() -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/input-modality.ts
pub fn touch_modality() -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/keyboard-composition.ts
pub fn observe_composition(document: Document) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/CodeBlock.tsx
pub fn render_diff_row(row: DiffRow, index: f64, tokens: Option<Vec<HighlightSpan>>) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/CodeBlock.tsx
pub fn render_line(line: Vec<HighlightSpan>, index: f64) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/CodeBlock.tsx
pub fn code_block(arg_0: CodeBlockProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/FenceBlocks.tsx
pub fn fence_code_block(arg_0: FenceCodeBlockProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/FenceBlocks.tsx
pub fn fence_math_block(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/JsonBlock.tsx
pub fn json_block(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/MarkdownDelegate.tsx
pub fn markdown_delegate_provider(arg_0: MarkdownDelegateProviderProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/MarkdownDelegate.tsx
pub fn use_markdown_delegate() -> MarkdownDelegate {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/MarkdownText.tsx
pub fn render_settled(text: String, labels: MarkdownLabels, file_mentions: Option<MarkdownFileMentions>, path_images: Option<MarkdownPathImages>, omit_html: bool) -> Vec<ReactNode> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/MarkdownText.tsx
impl StreamingRenderer {
    pub fn new(labels: MarkdownLabels, omit_html: bool) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn render(&self, text: String) -> Vec<ReactNode> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-primitives/src/markdown/cjkFriendlyStrong.ts
pub fn is_cjk_character(code: Option<f64>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/cjkFriendlyStrong.ts
pub fn tokenize_cjk_friendly_attention(effects: serde_json::Value, ok: serde_json::Value, nok: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/cjkFriendlyStrong.ts
pub fn cjk_friendly_strong() -> Extension {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/copy-tex.ts
pub fn closest_formula(node: Node) -> Option<Element> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/copy-tex.ts
pub fn copy_katex_as_tex(event: ClipboardEvent, root: HTMLElement) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/diff-fence.ts
pub fn is_diff_fence_language(lang: Option<String>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/diff-fence.ts
pub fn hunk_remainder(raw: String) -> Option<HunkRemainder> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/diff-fence.ts
pub fn is_diff_meta(raw: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/diff-fence.ts
pub fn header_language(raw: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/diff-fence.ts
pub fn parse_diff_fence(code: String) -> DiffFence {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/diff-fence.ts
pub fn is_diff_content(row: DiffRow) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/diff-fence.ts
pub fn diff_fence_tokens(diff: DiffFence) -> Option<std::collections::HashMap<f64, Vec<HighlightSpan>>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/file-link.ts
pub fn is_explicit_file_path(value: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/file-link.ts
pub fn parse_file_link(value: String) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/highlight.ts
pub fn patch_go_grammar(grammars: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/highlight.ts
pub fn patch_perl_grammar(grammars: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/highlight.ts
pub fn grammar_for_hint(lang: Option<String>) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/highlight.ts
pub fn supports_highlighting(lang: Option<String>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/highlight.ts
pub fn create_highlighter() -> HighlighterCore {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/highlight.ts
pub fn highlighter() -> HighlighterCore {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/highlight.ts
pub fn subscribe_grammar_loaded(listener: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/highlight.ts
pub fn grammar_load_count() -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/highlight.ts
pub fn ensure_grammar(resolved: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/highlight.ts
pub fn highlight_to_html(code: String, lang: Option<String>) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/highlight.ts
pub fn span_style(token: ThemedToken) -> CSSProperties {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/highlight.ts
pub fn line_spans(line: Vec<ThemedToken>) -> Vec<HighlightSpan> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/highlight.ts
impl StreamingHighlightSession {
    pub fn reset(&self, resolved: Option<String>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn tokenize(&self, resolved: String, text: String) -> Vec<Vec<ThemedToken>> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn update_frame(&self, code: String, lang: Option<String>) -> Option<StreamingHighlightFrame> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn update(&self, code: String, lang: Option<String>) -> Option<Vec<Vec<HighlightSpan>>> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-primitives/src/markdown/highlight.ts
pub fn highlight_lines(code: String, lang: Option<String>) -> Option<Vec<Vec<HighlightSpan>>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/incremental.ts
pub fn block_key(node: RootContent, base: f64, index: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/incremental.ts
pub fn line_terminator_end(text: String, start: f64) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/incremental.ts
pub fn committable_line_prefix_length(text: String) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/incremental.ts
pub fn trailing_line_terminator(text: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/incremental.ts
pub fn contains_closing_fence(text: String, marker: String, marker_length: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/incremental.ts
pub fn advance_point(point: serde_json::Value, appended: String, preceded_by_carriage_return: bool) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/incremental.ts
impl IncrementalMarkdownParser {
    pub fn new(parse: serde_json::Value) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn fence_value(&self, state: Pick<OpenFenceState, String>, text: String) -> Option<String> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn open_fence_state(&self, text: String, base: f64, tail: Vec<PositionedBlock>, frozen: Vec<PositionedBlock>) -> Option<OpenFenceState> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn update_open_fence(&self, state: OpenFenceState, text: String, previous_text: String) -> Option<IncrementalBlocks> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn update(&self, text: String) -> IncrementalBlocks {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-primitives/src/markdown/katex.tsx
pub fn style_object(css: String) -> CSSProperties {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/katex.tsx
pub fn dom_to_react(node: ChildNode, key: f64) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/katex.tsx
pub fn render_tex_to_react(value: String, display_mode: bool) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/local-image-syntax.ts
pub fn recover_local_images(root: Root, source: String) -> Root {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/mathCompatibility.ts
pub fn previous_backslash(code: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/mathCompatibility.ts
pub fn tokenize_backslash_math_text(effects: serde_json::Value, ok: serde_json::Value, nok: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/mathCompatibility.ts
pub fn create_math_flow(marker: f64, open_marker: f64, close_marker: f64, multiline: bool) -> Construct {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/mathCompatibility.ts
pub fn tokenize_non_lazy_continuation(effects: serde_json::Value, ok: serde_json::Value, nok: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/mathCompatibility.ts
pub fn math_compatibility() -> Extension {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/parse.ts
pub fn parse_gfm(text: String) -> Root {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/parse.ts
pub fn parse_gfm_with_math(text: String) -> Root {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/plain-text.ts
pub fn inline_text(node: MarkdownNode) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/plain-text.ts
pub fn compact_inline(text: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/plain-text.ts
pub fn block_text(node: MarkdownNode) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/plain-text.ts
pub fn find_first_paragraph(node: MarkdownNode) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/plain-text.ts
pub fn full_text(root: MarkdownNode) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/plain-text.ts
pub fn extract_markdown_plain_text(markdown: String, options: MarkdownPlainTextOptions) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/quote-text.ts
pub fn format_quote_text(text: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn sanitize_url(url: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn remote_image_url(url: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn vocabulary_image_url(url: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn image_source(url: String, path_images: Option<MarkdownPathImages>, load: f64) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn next_image_load() -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn fresh_image_url(url: String, load: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn create_reference_targets() -> ReferenceTargets {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn collect_reference_targets(nodes: Vec<Md::RootContent>, targets: ReferenceTargets) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn render_blocks(blocks: Vec<PositionedBlock>, context: MarkdownRenderContext) -> Vec<ReactNode> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn wrap_block_children(elements: Vec<ReactNode>, edges: bool) -> Vec<ReactNode> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn render_block_entries(blocks: Vec<Md::RootContent>, context: MarkdownRenderContext) -> Vec<BlockEntry> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn render_children(nodes: Vec<Md::RootContent>, context: MarkdownRenderContext) -> Vec<ReactNode> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn render_node(node: Md::RootContent, key: Key, context: MarkdownRenderContext) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn render_code(node: Md::Code, key: Key, context: MarkdownRenderContext) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn markdown_fence_seat(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn list_loose(list: Md::List) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn list_item_loose(item: Md::ListItem) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn render_list(node: Md::List, key: Key, context: MarkdownRenderContext) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn render_list_item(item: Md::ListItem, loose: bool, key: Key, context: MarkdownRenderContext) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn render_table(node: Md::Table, key: Key, context: MarkdownRenderContext) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn render_table_row(row: Md::TableRow, cell_tag: String, align: Option<Vec<Md::AlignType>>, key: Key, context: MarkdownRenderContext) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn anchor_wraps_only_images(children: Vec<Md::PhrasingContent>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn render_safe_link(href: String, children: Vec<ReactNode>, key: Key, glyph: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn markdown_anchor(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn render_anchor(url: String, children: Vec<ReactNode>, key: Key, glyph: serde_json::Value, streaming: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn markdown_file_link(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn inline_code_http_url(value: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn render_image(url: String, alt: String, key: Key, context: MarkdownRenderContext) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn markdown_image(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn loaded_markdown_image(arg_0: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn reference_suffix(node: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn render_link_reference(node: Md::LinkReference, key: Key, context: MarkdownRenderContext) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn render_image_reference(node: Md::ImageReference, key: Key, context: MarkdownRenderContext) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn render_footnote_reference(node: Md::FootnoteReference, key: Key, context: MarkdownRenderContext) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/render.tsx
pub fn render_footnote_section(context: MarkdownRenderContext) -> Option<ReactNode> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/useViewportHighlighting.ts
pub fn noop() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/useViewportHighlighting.ts
impl HighlightViewport {
    pub fn observe(&self, element: Element, activate: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release_empty_observer(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-primitives/src/markdown/useViewportHighlighting.ts
pub fn use_viewport_highlighting(target: RefObject<Element>, lang: Option<String>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/windows-path-destinations.ts
pub fn is_windows_path(raw: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/windows-path-destinations.ts
pub fn exit_destination(this: CompileContext, token: Token) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/markdown/windows-path-destinations.ts
pub fn windows_path_destinations() -> Extension {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/menu-submenu-position.ts
pub fn submenu_needs_page(parent: DOMRect, width: f64, viewport_width: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/overlay-top-margin.ts
pub fn overlay_top_margin(min: f64, anchor: Option<serde_json::Value>, gap: serde_json::Value) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/plugin-artwork.tsx
pub fn use_artwork_id() -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/plugin-artwork.tsx
pub fn plugin_artwork_terminal(arg_0: IconProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/plugin-artwork.tsx
pub fn plugin_artwork_loop(arg_0: IconProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/plugin-artwork.tsx
pub fn plugin_artwork_subagent(arg_0: IconProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/plugin-artwork.tsx
pub fn plugin_artwork_search(arg_0: IconProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/plugin-artwork.tsx
pub fn plugin_artwork_default(arg_0: IconProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/pointer-grace.ts
pub fn use_pointer_grace(close: serde_json::Value) -> PointerGrace {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/relative-time.ts
pub fn relative_time(at: f64, now: f64) -> RelativeTime {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/settings-form/SettingsForm.tsx
pub fn settings_form(props: SettingsFormProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/settings-form/fields.tsx
pub fn settings_value_field(props: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/settings-form/fields.tsx
pub fn settings_secret_field(props: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/settings-form/form-model.ts
pub fn settings_number_field(field: String) -> SettingsFieldSpec {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/settings-form/form-model.ts
pub fn settings_text_field(field: String) -> SettingsFieldSpec {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/settings-form/form-model.ts
impl<T> SettingsFormModel<T> {
    pub fn new(scope: SettingsFormScope<T>, specs: Vec<SettingsFieldSpec>, secrets: Vec<SettingsSecretSpec>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn bind(&self, project: serde_json::Value) -> SnapshotStore<S> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn shell(&self) -> SettingsFormShell {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn field(&self, field: String) -> SettingsFieldState {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn actions(&self) -> SettingsFormActions {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn save(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn plan(&self) -> Vec<PlannedWrite> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn stage(&self, field: String, edit: StagedEdit) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn spec(&self, field: String) -> SettingsFieldSpec {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot_of(&self) -> SettingsFormScopeSnapshot<T> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn section_value(&self, field: String) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn base_value(&self, field: String) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn user_layer(&self) -> Option<std::collections::HashMap<String, serde_json::Value>> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn stored(&self, field: String) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-primitives/src/tooltip-placement.ts
pub fn place_tooltip(input: PlacementInput) -> TooltipPlacement {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/use-clipboard-copy.ts
pub fn use_clipboard_copy(text: String) -> ClipboardCopyState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/useAnchoredMaxHeight.ts
pub fn use_anchored_max_height(r#ref: RefObject<HTMLElement>, cap: f64, signal: serde_json::Value, margin: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts
pub fn use_dismiss_on_outside_pointer(root: RefObject<Option<HTMLElement>>, open: bool, set_open: serde_json::Value, portal: Option<RefObject<Option<HTMLElement>>>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/useMenuSubmenu.ts
pub fn menu_hover_allowed(event: serde_json::Value) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/useMenuSubmenu.ts
pub fn use_menu_submenu(options: serde_json::Value) -> MenuSubmenu {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/useModalLayer.ts
pub fn close_top_modal(document: Document) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/useModalLayer.ts
pub fn is_behind_modal(anchor: Option<HTMLElement>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/useModalLayer.ts
pub fn use_modal_layer(dialog: RefObject<Option<HTMLElement>>, open: bool, on_close: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/useRowDragPreview.ts
pub fn use_row_drag_preview(class_name: String, inherited_properties: Option<Vec<serde_json::Value>>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/user-text.tsx
pub fn user_text_run(arg_0: UserTextRunProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-primitives/src/user-text.tsx
pub fn reference_chip(arg_0: ReferenceChipProps) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-reference/src/client/FileReference.tsx
pub fn file_reference(arg_0: FileReferenceProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-reference/src/client/FileReference.tsx
pub fn folder_reference(arg_0: FolderReferenceProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-reference/src/client/context-menu.ts
pub fn register_reference_menu(ctx: Context, t: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-reference/src/client/index.ts
pub fn apply(ctx: ClientContext) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-reference/src/client/index.ts
pub fn absolute_mention(mention: String, directory: Option<String>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-reference/src/client/index.ts
pub fn crumbs_for(query: String, quoted: bool, drilled: bool, t: Translate) -> Option<Vec<InputTriggerCrumb>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-reference/src/client/index.ts
pub fn directory_value(label: String, mention: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-reference/src/client/index.ts
pub fn file_candidate(candidate: FileReferenceCandidate, preserve_quote: bool, with_location: bool, t: Translate) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-reference/src/client/index.ts
pub fn session_candidate(candidate: SessionReferenceMentionCandidate, label: String, updated_at: f64, now: f64, home: Option<String>, section: String, t: Translate) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-reference/src/client/index.ts
pub fn parse_candidate(value: Option<String>) -> Option<ReferenceCandidateValue> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-reference/src/client/path-presence.ts
pub fn presence_of(result: RemoteResult<WorkspaceFileStat>) -> Option<PathPresence> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-reference/src/client/path-presence.ts
pub fn create_path_presence(stat: PathStat) -> PathPresenceSources {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-reference/src/client/user-text-rules.ts
pub fn mention_path(mention: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-reference/src/client/user-text-rules.ts
pub fn next_path(text: String, from: f64, folder: bool) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-reference/src/client/user-text-rules.ts
pub fn file_reference_rule_match(text: serde_json::Value, from: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-reference/src/client/user-text-rules.ts
pub fn folder_reference_rule_match(text: serde_json::Value, from: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-reference/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-secret-mask/src/client/SecretText.tsx
pub fn eye_glyph(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-secret-mask/src/client/SecretText.tsx
pub fn masked_text(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-secret-mask/src/client/SecretText.tsx
pub fn secret_text(arg_0: SecretTextProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-secret-mask/src/client/credential-formats.ts
pub fn prefixed(literal: String, shape: f64, run: f64, min: f64, max: serde_json::Value) -> CredentialFormat {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-secret-mask/src/client/credential-masks.ts
impl CredentialMasks {
    pub fn masked(&self, text: String, kind: f64, plain: bool, start: f64, end: f64) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn marks(&self, count: f64) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn marks_then(&self, count: f64, code: f64) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn key_block(&self, text: String, start: f64, end: f64) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn range(&self, text: String, start: f64, end: f64) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn lines(&self, text: String, start: f64, end: f64) -> String {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-secret-mask/src/client/credential-scanner.ts
pub fn is_wide_space(code: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-secret-mask/src/client/credential-scanner.ts
pub fn run_end(pattern: RegExp, text: String, start: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-secret-mask/src/client/credential-scanner.ts
impl CredentialScanner {
    pub fn new(tables: FormatTables) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn r#match(&self, text: String, from: f64) -> Option<UserTextNode<String>> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn slot(&self, index: f64) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_word_at(&self, index: f64) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_user_code(&self, code: f64) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn literal_ending_at(&self, end: f64) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn key_run_end(&self, start: f64) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn memo_run_end(&self, pattern: RegExp, start: f64, slot: f64) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn next_digit(&self, start: f64) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn label_end(&self, start: f64) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn key_block_end(&self, at: f64) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn scheme_before(&self, at: f64) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn address_password(&self, at: f64) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn address_before(&self, from: f64) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn prefixed_end(&self, literal: f64, at: f64) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-secret-mask/src/client/format-tables.ts
pub fn format_tables() -> FormatTables {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-secret-mask/src/client/format-tables.ts
pub fn build_tables() -> FormatTables {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-secret-mask/src/client/format-tables.ts
pub fn char_classes() -> Uint16Array {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-secret-mask/src/client/format-tables.ts
pub fn overlap(literal: String, literals: Vec<String>) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-secret-mask/src/client/format-tables.ts
pub fn ending_tables(literals: Vec<String>) -> Pick<FormatTables, String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-secret-mask/src/client/format-tables.ts
pub fn escape(literal: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-secret-mask/src/client/format-tables.ts
pub fn alternation(literals: Vec<String>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-secret-mask/src/client/index.ts
pub fn apply(ctx: ClientContext) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-secret-mask/src/client/secret-rule.ts
pub fn create_secret_rule() -> UserTextRule<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-secret-mask/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-status/src/client/acknowledge.ts
pub fn install_reading_acknowledgements(ctx: Context, sessions: Pick<ISessions, String>, reading: Pick<SessionReadModel, String>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-status/src/client/index.ts
pub fn apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-status/src/client/model.ts
impl SessionReadModel {
    pub fn new(remote: Pick<serde_json::Value, String>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn replace(&self, items: Vec<SessionReadState>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn accept(&self, item: SessionReadState) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn disconnected(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn mark(&self, session_id: SessionId, unread: bool) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn acknowledge(&self, session_id: SessionId, through_turn: f64, clear_manual: bool) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn send(&self, session_id: SessionId, action: SessionReadAction) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-session-status/src/client/read.ts
pub fn install_reading(ctx: Context, status: UiSessionStatus) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-status/src/client/status.ts
impl UiSessionStatus {
    pub fn new(ctx: Context, sessions: Pick<ISessions, String>, pending_interactions: HostObservable<std::collections::HashMap<SessionId, SessionPendingInteraction>>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn mark(&self, session_id: SessionId, unread: bool) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn observe_running(&self, session_id: SessionId, running: bool) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn reconcile_status(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn follow_main_view(&self, list: SessionListState) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish_status(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-session-status/src/client/status.ts
pub fn view_visible() -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-status/src/client/status.ts
pub fn watch_view_visibility(changed: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-status/src/client/status.ts
pub fn same_session_status(left: SessionStatusSnapshot, right: SessionStatusSnapshot) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-session-status/src/feed.ts
impl SessionReadFollower {
    pub fn signal(&self) -> AbortSignal {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn push(&self, frame: ChangedFrame) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn close(&self, failure: Option<Error>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn read(&self, signal: AbortSignal) -> AsyncIterable<ChangedFrame> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-session-status/src/index.ts
impl SessionStatusService {
    pub fn new(ctx: Context) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn service_init(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn mark(&self, session_id: SessionId, action: SessionReadAction) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn follow(&self, signal: AbortSignal) -> AsyncIterable<SessionReadFrame> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn follow_access(&self, follower: SessionReadFollower, signal: AbortSignal) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn assert_open(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn complete(&self, session_id: SessionId, turn: f64, failed: bool) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn view(&self, session_id: SessionId, record: SessionReadRecord) -> SessionReadState {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self, session_id: SessionId, record: SessionReadRecord) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn unavailable(&self, cause: serde_json::Value) -> RemoteError {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-shortcuts/src/client/Editor.tsx
pub fn shortcut_editor(arg_0: EditorProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-shortcuts/src/client/Icons.tsx
pub fn shortcut_icon(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-shortcuts/src/client/Reference.tsx
pub fn shortcuts_row(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-shortcuts/src/client/Reference.tsx
pub fn shortcut_reference(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-shortcuts/src/client/feedback.ts
pub fn shortcut_read_failure(config: ShortcutConfigSnapshot, runtime: ShortcutRuntime, t: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-shortcuts/src/client/feedback.ts
pub fn shortcut_failure(result: ShortcutSaveResult, catalog: Vec<Pick<ShortcutCatalogEntry, String>>, t: serde_json::Value, runtime: ShortcutRuntime) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-shortcuts/src/client/fixed.ts
pub fn fixed_commands(t: serde_json::Value) -> Vec<ShortcutFixedCommand> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-shortcuts/src/client/index.ts
pub fn apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-shortcuts/src/client/store.ts
pub fn create_shortcuts_store() -> EngineStoreHandle<State, Actions> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-shortcuts/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-slots/src/index.ts
pub fn resolve_slot_label(label: Option<SlotLabel>) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-slots/src/index.ts
pub fn hoc_cell(entry: StoredEntry) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-slots/src/index.ts
impl SlotCore {
    pub fn new() -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn factory(&self, name: String) -> Option<StoredFactory> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn factory_version(&self, name: String) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn subscribe_factory(&self, name: String, listener: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_factory_live(&self, definition: StoredFactory) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, options: serde_json::Value, component: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, options: serde_json::Value, component: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, options: ErasedOptions, component: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn is_live(&self, entry: StoredEntry) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn entries(&self, key: String) -> Vec<StoredEntry> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn entries_of_slot(&self, key: String) -> Vec<StoredEntry> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn spec(&self, key: K) -> Option<SlotSpec<serde_json::Value>> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn spec_dynamic(&self, key: String) -> Option<SlotSpec<SlotEntryDef>> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot(&self, root: Option<String>) -> Vec<LiveCompositionNode> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn declaration_epoch(&self, key: String) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn subscribe(&self, key: String, r#fn: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn subscribe_declaration(&self, key: String, r#fn: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get_version(&self, key: String) -> f64 {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn on_mutate(&self, r#fn: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn report_entry_error(&self, key: String, entry: StoredEntry, error: serde_json::Value, info: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn report_factory_error(&self, name: String, registration: serde_json::Value, error: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn on_entry_error(&self, r#fn: serde_json::Value) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release_entry(&self, entry: StoredEntry) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn release_children(&self, children: Option<Readonly<std::collections::HashMap<String, SlotSpec<SlotEntryDef>>>>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn record(&self, key: String) -> SlotRecord {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn factory_record(&self, name: String) -> FactoryRecord {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn mark_factory_dirty(&self, record: FactoryRecord) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn mark_dirty(&self, key: String, rec: SlotRecord) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn notify_declaration(&self, rec: SlotRecord) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn flush(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-slots/src/renderer.ts
pub fn standard_hook_prop_name(name: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-slots/src/renderer.ts
impl StaleAuthorizationError {

}


// source: packages/client/ui-slots/src/renderer.ts
impl SlotOwnershipError {

}


// source: packages/client/ui-theme/src/boot-theme.ts
pub fn boot_theme_style(preference: ThemePreference) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/boot-theme.ts
pub fn boot_theme_body_script(preference: ThemePreference, font_sizes: FontSizes, font_families: FontFamilies) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/boot-theme.ts
pub fn boot_theme_injections(preference: ThemePreference, font_sizes: FontSizes, font_families: FontFamilies) -> Vec<IndexInjection> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/client/AppearanceRow.tsx
pub fn appearance_row(arg_0: AppearanceRowComponentProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/client/FontFamilyRow.tsx
pub fn font_family_row(arg_0: FontFamilyRowComponentProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/client/FontSettingsGroup.tsx
pub fn font_settings_group(arg_0: FontSettingsGroupProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/client/FontSizeRow.tsx
pub fn font_size_row(arg_0: FontSizeRowComponentProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/client/icon-sprite.ts
pub fn to_symbol(id: String, markup: String) -> SVGSymbolElement {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/client/icon-sprite.ts
pub fn install_icon_sprite(ctx: Context, icons: Option<IconReplacements>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/client/index.ts
impl ThemeRuntime {
    pub fn new(ctx: ClientContext, host: ConfigForm<ThemeSettings>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn get_theme(&self) -> ThemeSnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn export_inspect_tokens(&self) -> Vec<ThemeTokenInspection> {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_theme(&self, id: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_font_size(&self, role: FontRole, px: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn adjust_font_sizes(&self, delta: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_font_family(&self, role: FontRole, value: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn write(&self, operation: serde_json::Value) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn adopt(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn register(&self, definition: ThemeDefinition) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn override_tokens(&self, source: String, tokens: ThemeTokenOverrides) -> serde_json::Value {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn build_snapshot(&self) -> ThemeSnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn compose_active(&self, active: ThemeDefinition) -> ThemeDefinition {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn publish(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-theme/src/client/index.ts
pub fn bootstrap_preference() -> ThemePreference {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/client/index.ts
pub fn bootstrap_font_sizes() -> FontSizes {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/client/index.ts
pub fn bootstrap_font_families() -> FontFamilies {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/client/index.ts
pub fn durable_font_families(section: ThemeSettings) -> FontFamilies {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/client/index.ts
pub fn validate_overrides(source: String, tokens: ThemeTokenOverrides) -> ThemeTokenOverrides {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/client/index.ts
pub fn validate_icons(arg_0: ThemeDefinition) -> Option<IconReplacements> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/client/index.ts
pub fn dynamic_token(name: String) -> ThemeTokenInspection {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/client/index.ts
pub fn install_font_size_shortcuts(ctx: ClientContext, adjust: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/client/index.ts
pub fn apply(ctx: ClientContext) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/client/settings-store.ts
pub fn create_appearance_row_store() -> EngineStoreHandle<AppearanceRowState, AppearanceRowActions> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/client/settings-store.ts
pub fn create_font_row_store() -> EngineStoreHandle<FontRowState, FontRowActions> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/client/styles.ts
pub fn install_theme_styles(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/index.ts
pub fn apply(ctx: Context, config: Config) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/theme-settings.ts
pub fn font_family_variable(kind: FontRole) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/theme-settings.ts
pub fn font_size_schema(spec: FontSizeSpec) -> Z<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/theme-settings.ts
pub fn section_font_sizes(section: ThemeSettings) -> FontSizes {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/theme-settings.ts
pub fn is_font_size(role: FontRole, px: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/theme-settings.ts
pub fn normalize_font_family(value: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-theme/src/theme-settings.ts
pub fn is_theme_preference(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/apply.ts
pub fn apply(ctx: ClientContext) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/ToolCallTree.tsx
pub fn tool_call_phase(block: ToolCallBlock) -> ToolCallPhaseProps {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/ToolCallTree.tsx
pub fn call_name(call: ToolCallPhaseProps) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/ToolCallTree.tsx
pub fn tool_call_tree(arg_0: ToolTreeProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/components/AskQuestionCard.tsx
pub fn ask_question_card(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/components/ExitCodeBadge.tsx
pub fn exit_code_badge(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/components/QuestionToolRow.tsx
pub fn question_tool_row(arg_0: QuestionToolRowProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/components/ToolDetails.tsx
pub fn detail_item(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/components/ToolDetails.tsx
pub fn tool_details(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/components/ToolRow.tsx
pub fn stop_link_click(event: MouseEvent<HTMLAnchorElement>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/components/ToolRow.tsx
pub fn file_target_link(arg_0: FileTargetLinkProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/components/ToolRow.tsx
pub fn state_status(state: ToolRowState, t: TranslateNS<String>) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/file-menu.ts
pub fn tool_file_inject(ctx: Context) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/auto-review-denial.ts
pub fn normalize_auto_review_reason(reason: Option<String>) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/auto-review-denial.ts
pub fn localize_auto_review_denial(denial: AutoReviewDenial, t: TranslateNS<String>) -> AutoReviewDenialPresentation {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/control-details-model.ts
pub fn arg(args: std::collections::HashMap<String, serde_json::Value>, key: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/control-details-model.ts
pub fn receipt(title: String, badge: NonNullable<serde_json::Value>, t: DetailTranslate, fields: serde_json::Value, description: Option<String>) -> ToolDetailsModel {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/control-details-model.ts
pub fn team_task_items(value: serde_json::Value, t: DetailTranslate) -> Vec<DetailItem> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/control-details-model.ts
pub fn agent_list(text: String, json: serde_json::Value, t: DetailTranslate) -> Option<ToolDetailsModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/control-details-model.ts
pub fn job_list(text: String, t: DetailTranslate) -> Option<ToolDetailsModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/control-details-model.ts
pub fn terminal_list(text: String, t: DetailTranslate) -> Option<ToolDetailsModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/control-details-model.ts
pub fn lsp_details(args: std::collections::HashMap<String, serde_json::Value>, text: String, t: DetailTranslate) -> Option<ToolDetailsModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/control-details-model.ts
pub fn subagent_details(args: std::collections::HashMap<String, serde_json::Value>, text: Option<String>, meta: serde_json::Value, t: DetailTranslate) -> Option<ToolDetailsModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/control-details-model.ts
pub fn control_details(name: String, args: std::collections::HashMap<String, serde_json::Value>, text: String, json: serde_json::Value, t: DetailTranslate) -> Option<ToolDetailsModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/detail-model-shared.ts
pub fn detail_record(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/detail-model-shared.ts
pub fn nonempty(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/detail-model-shared.ts
pub fn detail_json(text: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/detail-model-shared.ts
pub fn detail_badge(status: String, t: DetailTranslate) -> NonNullable<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/detail-model-shared.ts
pub fn detail_label(key: String, t: DetailTranslate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/detail-model-shared.ts
pub fn scalar(value: serde_json::Value, t: DetailTranslate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/detail-model-shared.ts
pub fn inspection_items(value: serde_json::Value, t: DetailTranslate, depth: serde_json::Value) -> Vec<DetailItem> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/detail-model-shared.ts
pub fn detail_list(items: Vec<DetailItem>, summary: String, t: DetailTranslate) -> ToolDetailsModel {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/details-card-model.ts
pub fn count(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/details-card-model.ts
pub fn format_date(date: Date, locale: String, fallback: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/details-card-model.ts
pub fn todos_detail(args: std::collections::HashMap<String, serde_json::Value>, t: Translate) -> Option<ToolDetailsModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/details-card-model.ts
pub fn goal_detail(value: serde_json::Value, t: Translate) -> Option<ToolDetailsModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/details-card-model.ts
pub fn interval(seconds: f64, t: Translate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/details-card-model.ts
pub fn short_time(time: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/details-card-model.ts
pub fn weekday_text(days: serde_json::Value, t: Translate) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/details-card-model.ts
pub fn schedule_item(value: serde_json::Value, t: Translate, locale: String) -> Option<DetailItem> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/details-card-model.ts
pub fn single(item: Option<DetailItem>) -> Option<ToolDetailsModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/details-card-model.ts
pub fn deleted_task(value: serde_json::Value, t: Translate) -> Option<ToolDetailsModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/details-card-model.ts
pub fn details_card_model(block: ToolCallBlock, t: Translate, locale: String) -> Option<ToolDetailsModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/diff-card-model.ts
pub fn narrow_diffs(diffs: serde_json::Value) -> Option<Vec<DiffHunk>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/diff-card-model.ts
pub fn intended_diff(block: ToolCallBlock) -> Option<IntendedDiff> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/diff-card-model.ts
pub fn applied_diffs(meta: serde_json::Value) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/diff-card-model.ts
pub fn diff_card_model(block: ToolCallBlock) -> Option<DiffCardModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/image-card-model.ts
pub fn positive_integer(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/image-card-model.ts
pub fn is_image_media_type(value: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/image-card-model.ts
pub fn image_meta(meta: serde_json::Value) -> Option<ImageMeta> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/image-card-model.ts
pub fn image_references(content: Vec<serde_json::Value>) -> Option<Vec<ImageAttachmentRef>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/image-card-model.ts
pub fn extra_texts(content: Vec<serde_json::Value>) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/image-card-model.ts
pub fn fully_rendered(content: Vec<serde_json::Value>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/image-card-model.ts
pub fn image_card_model(block: ToolCallBlock) -> Option<ImageCardModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/inspection-details-model.ts
pub fn date_text(value: serde_json::Value, locale: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/inspection-details-model.ts
pub fn cordis_details(name: String, args: std::collections::HashMap<String, serde_json::Value>, value: serde_json::Value, t: DetailTranslate) -> Option<ToolDetailsModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/inspection-details-model.ts
pub fn workflow_details(name: String, args: std::collections::HashMap<String, serde_json::Value>, text: String, t: DetailTranslate) -> Option<ToolDetailsModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/inspection-details-model.ts
pub fn text_fields(text: String, t: DetailTranslate, locale: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/inspection-details-model.ts
pub fn search_details(name: String, text: String, t: DetailTranslate, locale: String) -> Option<ToolDetailsModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/inspection-details-model.ts
pub fn event_read_details(text: String, t: DetailTranslate, locale: String) -> Option<ToolDetailsModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/inspection-details-model.ts
pub fn trace_details(name: String, text: String, t: DetailTranslate, locale: String) -> Option<ToolDetailsModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/inspection-details-model.ts
pub fn inspection_details(name: String, args: std::collections::HashMap<String, serde_json::Value>, text: String, json: serde_json::Value, t: DetailTranslate, locale: String) -> Option<ToolDetailsModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/office-card-model.ts
pub fn complete_text(block: ToolCallBlock, key: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/office-card-model.ts
pub fn office_row_model(tool_name: String, block: ToolCallBlock, cwd: Option<String>, home: Option<String>) -> OfficeRowModel {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/primitive-labels.ts
pub fn code_toolbar_labels(t: T) -> CodeToolbarLabels {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/primitive-labels.ts
pub fn markdown_labels(t: T) -> MarkdownLabels {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/primitive-labels.ts
pub fn diff_block_labels(t: T) -> DiffBlockLabels {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/primitive-labels.ts
pub fn read_block_labels(t: T) -> ReadBlockLabels {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/primitive-labels.ts
pub fn search_block_labels(t: T) -> SearchBlockLabels {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/primitive-labels.ts
pub fn web_block_labels(t: T) -> WebBlockLabels {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/raw-tool-call.ts
pub fn parsed_tool_call(block: ToolCallBlock) -> Option<ParsedToolCall> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/raw-tool-call.ts
pub fn single_result_text(block: ToolResultNode) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/read-card-model.ts
pub fn positive_integer(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/read-card-model.ts
pub fn valid_read_call(block: ToolCallBlock) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/read-card-model.ts
pub fn read_meta(meta: serde_json::Value) -> Option<ReadMeta> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/read-card-model.ts
pub fn read_call_line(block: ToolCallBlock) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/read-card-model.ts
pub fn read_card_model(block: ToolCallBlock, session_cwd: Option<String>, home: Option<String>) -> Option<ReadCardModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/recorded-path.ts
pub fn recorded_absolute_path(meta: serde_json::Value, field: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/search-card-model.ts
pub fn valid_search_call(block: ToolCallBlock) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/search-card-model.ts
pub fn valid_include(include: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/search-card-model.ts
pub fn search_files(value: serde_json::Value) -> Option<Vec<SearchFileGroup>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/search-card-model.ts
pub fn flatten_content(content: Vec<serde_json::Value>) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/search-card-model.ts
pub fn search_card_model(block: ToolCallBlock) -> Option<SearchCardModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts
pub fn terminal_block_labels(t: TranslateNS<String>) -> TerminalBlockLabels {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts
pub fn localize_terminal_card_model(model: TerminalCardModel, t: TranslateNS<String>) -> LocalizedTerminalCardModel {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts
pub fn terminal_failed(model: TerminalCardModel) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts
pub fn terminal_exit_label(model: Option<TerminalCardModel>, t: TranslateNS<String>) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts
pub fn resolve_terminal_cwd(workdir: Option<String>, session_cwd: Option<String>) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts
pub fn normalize_segments(path: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts
pub fn collapse(body: String, rooted: bool, separator: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts
pub fn shell_call(name: String, args: std::collections::HashMap<String, serde_json::Value>) -> Option<ShellCall> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts
pub fn is_background_shell_call(block: ToolCallBlock) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts
pub fn is_settled_persistent_shell_call(block: ToolCallBlock) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts
pub fn is_spilled_shell_call(block: ToolCallBlock) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts
pub fn terminal_send_call(name: String, args: std::collections::HashMap<String, serde_json::Value>) -> Option<TerminalSendCall> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts
pub fn parse_exit_status(text: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/terminal-card-model.ts
pub fn terminal_card_model(block: ToolCallBlock, session_cwd: Option<String>) -> Option<TerminalCardModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/todo-diff-model.ts
pub fn todo_diff_model(block: ToolCallBlock, baseline: Option<TodoBaseline>, has_more: bool, t: TranslateNS<String>) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/todo-history.ts
pub fn todo_write_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/todo-history.ts
pub fn todo_write_definition_start(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/todo-history.ts
pub fn todo_write_definition_update(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/todo-history.ts
pub fn todo_write_definition_publication() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/todo-history.ts
pub fn todo_call_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/todo-history.ts
pub fn todo_call_definition_start(context: serde_json::Value, r#match: serde_json::Value, reader: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/todo-history.ts
pub fn todo_call_definition_update(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/todo-history.ts
pub fn todo_call_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/todo-history.ts
pub fn todo_history_view_create() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/todo-history.ts
pub fn register_todo_history(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/tool-call-model.ts
pub fn classify_tool(tool_name: String) -> ToolRowVariant {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/tool-call-model.ts
pub fn tool_title_key(tool_name: String) -> ToolTitleKey {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/tool-call-model.ts
pub fn derive_auto_review_denial(block: ToolCallBlock) -> Option<AutoReviewDenial> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/tool-call-model.ts
pub fn result_text(node: ToolResultNode, format_image: Option<serde_json::Value>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/tool-call-model.ts
pub fn parse_args(args_raw: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/tool-call-model.ts
pub fn first_line(text: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/tool-call-model.ts
pub fn pick_string(args: std::collections::HashMap<String, serde_json::Value>, keys: Vec<String>) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/tool-call-model.ts
pub fn derive_summary(variant: ToolRowVariant, args_raw: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/tool-call-model.ts
pub fn argument_summary(variant: ToolRowVariant, args: ToolArgs, cwd: Option<String>, home: Option<String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/tool-call-model.ts
pub fn patch_summary(args: ToolArgs, cwd: Option<String>, home: Option<String>) -> PatchSummary {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/tool-call-model.ts
pub fn derive_file_path(variant: ToolRowVariant, args_raw: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/tool-call-model.ts
pub fn format_tool_body(variant: ToolRowVariant, args_raw: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/tool-call-model.ts
pub fn tool_row_model(tool_name: String, block: ToolCallBlock, cwd: Option<String>, home: Option<String>, format_image: Option<serde_json::Value>) -> ToolRowModel {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/web-card-model.ts
pub fn valid_web_call(block: ToolCallBlock) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/web-card-model.ts
pub fn web_sources(value: serde_json::Value) -> Option<Vec<WebSource>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/web-card-model.ts
pub fn web_card_model(block: ToolCallBlock) -> Option<WebCardModelProps> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/models/web-card-model.ts
pub fn web_fetch_href(block: ToolCallBlock) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/GenericToolCard.tsx
pub fn generic_tool_card(arg_0: GenericToolCardProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx
pub fn is_record(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx
pub fn parse_json(text: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx
pub fn answer_entries(text: String) -> Option<Vec<AskUserQuestionAnswerItem>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx
pub fn queued_answer_entries(message: serde_json::Value, call_id: String) -> Option<Vec<AskUserQuestionAnswerItem>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx
pub fn option_entries(value: serde_json::Value) -> Option<Vec<AskUserQuestionOption>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx
pub fn question_entries(args_raw: String) -> Option<Vec<AskUserQuestionItem>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx
pub fn pair_answers(questions: Vec<AskUserQuestionItem>, answers: Vec<AskUserQuestionAnswerItem>) -> Option<Vec<AnsweredQuestion>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx
pub fn answered_presentation(questions: Option<Vec<AskUserQuestionItem>>, answers: Vec<AskUserQuestionAnswerItem>, t: serde_json::Value) -> AnswerPresentation {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx
pub fn answered_summary(text: String, t: serde_json::Value) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx
pub fn is_pending_result(text: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx
pub fn ask_question_row(arg_0: AskQuestionRowProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/ask-question-row.tsx
pub fn ask_question_toolview_apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/bash-sample.tsx
pub fn state_status(state: ToolRowState, t: serde_json::Value) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/bash-sample.tsx
pub fn bash_toolview_sample_apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/details-row.tsx
pub fn detail_icon(tool_name: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/details-row.tsx
pub fn subagent_summary(block: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/details-row.tsx
pub fn details_row(arg_0: DetailsRowProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/details-row.tsx
pub fn details_toolview_apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/file-mutation-row.tsx
pub fn content_kilobytes(block: serde_json::Value) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/file-mutation-row.tsx
pub fn file_mutation_row(arg_0: FileMutationRowProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/file-mutation-row.tsx
pub fn file_mutation_toolview_apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/office-row.tsx
pub fn office_row(arg_0: OfficeRowProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/office-row.tsx
pub fn office_toolview_apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/plan-summary.ts
pub fn plan_summary(todos: Vec<PlanItemLike>) -> PlanSummary {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/read-family-row.tsx
pub fn read_family_row(arg_0: ReadFamilyRowProps, card: ReadFamilyCard, get_trigger_props: serde_json::Value) -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/read-image-row.tsx
pub fn read_image_row(props: ReadImageRowProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/read-image-row.tsx
pub fn read_image_toolview_apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/read-row.tsx
pub fn read_row(props: ReadRowProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/read-row.tsx
pub fn read_toolview_apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/search-row.tsx
pub fn search_row(arg_0: SearchRowProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/search-row.tsx
pub fn search_toolview_apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/todo-row.tsx
pub fn is_item(value: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/todo-row.tsx
pub fn summarize(args_raw: Option<String>, t: serde_json::Value) -> Option<RowSummary> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/todo-row.tsx
pub fn todo_row(arg_0: TodoRowProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/todo-row.tsx
pub fn todo_toolview_apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/web-row.tsx
pub fn is_fetch_failure_code(code: String) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/web-row.tsx
pub fn web_row(arg_0: WebRowProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/client/tool/toolviews/web-row.tsx
pub fn web_toolview_apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-tool/src/index.ts
pub fn apply() -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryCell.tsx
pub fn trajectory_cell(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryGroupHeader.tsx
pub fn trajectory_group_header(arg_0: TrajectoryGroupHeaderProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn tool_wrench_icon() -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn information_icon() -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn compacted_icon() -> ReactNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn use_stable_virtual_row_structure(rows: Vec<TrajectoryVirtualRow<TableRecord>>) -> Vec<VirtualRowStructure> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn json_tree_labels(t: TrajectoryTranslate) -> JsonTreeLabels {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn markdown_labels(t: TrajectoryTranslate) -> MarkdownLabels {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn clamp_details_width(width: f64, split_width: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn default_tool_request_width(split_width: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn format_duration_ms(milliseconds: f64, t: TrajectoryTranslate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn format_started_at(timestamp: Option<f64>, t: TrajectoryTranslate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn click_selects_text(target: Node) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn started_at_value(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn total_time(metrics: AssistantMetricDetail, t: TrajectoryTranslate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn ttft(metrics: AssistantMetricDetail, t: TrajectoryTranslate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn generation_time(metrics: AssistantMetricDetail, t: TrajectoryTranslate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn throughput(metrics: AssistantMetricDetail, t: TrajectoryTranslate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn assistant_timing_panel(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn flatten_records(turns: Vec<TrajectoryTurnModel>) -> Vec<TableRecord> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn filter_records(records: Vec<TableRecord>, matches: ReadonlySet<f64>) -> Vec<TableRecord> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn request_key(turn: Option<f64>, group: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn request_identity(request: TrajectoryRequestNumber) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn index_request_boundaries(records: Vec<TableRecord>, request_groups: ReadonlySet<String>) -> std::collections::HashMap<String, f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn section_label(turn: Option<f64>, t: TrajectoryTranslate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn index_request_numbers(session_numbers: Option<Vec<TrajectoryRequestNumber>>) -> std::collections::HashMap<String, f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn index_request_boundary_runs(records: Vec<TableRecord>, request_groups: ReadonlySet<String>) -> std::collections::HashMap<f64, f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn summarize_turn(records: Vec<TableRecord>, request_groups: ReadonlySet<String>, t: TrajectoryTranslate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn collapse_turn_records(records: Vec<TableRecord>, collapsed_turns: ReadonlySet<f64>, request_groups: ReadonlySet<String>, t: TrajectoryTranslate) -> Vec<TableRecord> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn assistant_tool_calls(records: Vec<TableRecord>, assistant_index: f64) -> Vec<TableRecord> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn summarize_calls(records: Vec<TableRecord>, t: TrajectoryTranslate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn collapse_call_records(records: Vec<TableRecord>, collapsed_ids: ReadonlySet<String>, kind: String, t: TrajectoryTranslate) -> Vec<TableRecord> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn state_of(record: TableRecord) -> RecordState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn status_label(state: RecordState, t: TrajectoryTranslate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn request_error_message(request: Pick<TrajectoryRequestNumber, String>, t: TrajectoryTranslate) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn token_rows(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn input_total(usage: TrajectoryUsage) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn usage_rows(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn request_usage_panel(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn request_options(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn message_source_label(source: serde_json::Value, t: TrajectoryTranslate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn message_source(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn is_markdown_record(record: TableRecord) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn parent_records(records: Vec<TableRecord>, record: TableRecord) -> ParentRecords {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn markdown_source(record: TableRecord) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn detail_tabs(record: TableRecord) -> Vec<DetailTabItem> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn record_display_text(cell: TrajectoryCellProps, t: TrajectoryTranslate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn record_result_text(cell: TrajectoryCellProps) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn tool_call_text_parts(cell: TrajectoryCellProps, text: String) -> Option<ToolCallTextParts> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn is_tool_call_only(cell: TrajectoryCellProps, t: TrajectoryTranslate) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn record_presentation(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn record_list_text(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn markdown_fragment(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn source_blocks(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn record_attachments(blocks: Option<Vec<TrajectorySourceBlock>>, t: TrajectoryTranslate) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn record_attachments(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn assistant_tool_calls(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn tool_glyph() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn tool_catalog(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn prompt_diff_lines(before: String, after: String) -> Vec<PromptDiffLine> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn prompt_diff_section(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn system_prompt_diff(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn tool_output_blocks(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn markdown_record_content(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn record_timing(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn request_timing(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn record_payload(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn record_schema(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn parse_tool_schema(value: String) -> Option<ParsedToolSchema> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn parse_json_container(value: String) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn inspector_copy_button(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn program_input(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn program_output(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn overview_section(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTable.tsx
pub fn trajectory_table(arg_0: TrajectoryTableProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTimeline.tsx
pub fn assistant_timing_detail(metrics: Option<AssistantMetricDetail>) -> Pick<TimelineRecordDetail, String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTimeline.tsx
pub fn timeline_record_detail(cell: TrajectoryCellProps) -> TimelineRecordDetail {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTimeline.tsx
pub fn timeline_kind_label(kind: TrajectoryCellKind, t: TrajectoryTranslate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTimeline.tsx
pub fn format_recorded_time(timestamp: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTimeline.tsx
pub fn timeline_tooltip_label(kind: TrajectoryCellKind, detail: Option<TimelineRecordDetail>, t: TrajectoryTranslate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTimeline.tsx
pub fn ordered_range(left: f64, right: f64) -> FractionRange {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTimeline.tsx
pub fn clamp_fraction(value: f64) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTimeline.tsx
pub fn centered_range(center: f64, width: f64, minimum: f64, maximum: f64) -> FractionRange {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTimeline.tsx
pub fn range_fraction(range: TrajectoryTimeRange, start: f64, duration: f64, minimum: f64, maximum: f64) -> FractionRange {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTimeline.tsx
pub fn lane_labels(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTimeline.tsx
pub fn earlier_history_boundary(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryToolbar.tsx
pub fn trajectory_toolbar(arg_0: TrajectoryToolbarProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTurn.tsx
pub fn trajectory_turn(arg_0: TrajectoryTurnProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryTurnHeader.tsx
pub fn trajectory_turn_header(arg_0: TrajectoryTurnHeaderProps) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryView.tsx
pub fn contains_call(calls: Vec<ToolCallBlock>, call_id: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryView.tsx
pub fn last_cell_index(turns: Vec<TrajectoryTurnModel>) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryView.tsx
pub fn timeline_block(block: AssistantBlock) -> AssistantBlock {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryView.tsx
pub fn partial_structure_signature(partial: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryView.tsx
pub fn request_usage(value: serde_json::Value) -> Option<TrajectoryUsage> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryView.tsx
pub fn add_usage(total: Option<TrajectoryUsage>, usage: Option<TrajectoryUsage>) -> Option<TrajectoryUsage> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/TrajectoryView.tsx
pub fn trajectory_view(arg_0: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/code-program.ts
pub fn is_program_tool(name: Option<String>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/code-program.ts
pub fn record(value: serde_json::Value) -> Option<std::collections::HashMap<String, serde_json::Value>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/code-program.ts
pub fn parse_record(value: Option<String>) -> Option<std::collections::HashMap<String, serde_json::Value>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/code-program.ts
pub fn recorded_language(schema_raw: Option<String>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/code-program.ts
pub fn code_program(cell: TrajectoryCellProps) -> Option<CodeProgram> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/duration-store.ts
pub fn create_trajectory_duration_store() -> SnapshotStore<bool> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/index.ts
pub fn apply(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn layout_entry_order(entry: OrderedLayoutEntry) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn input_cell_detail(node: InputNode, t: TrajectoryTranslate) -> Pick<TrajectoryCellProps, String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn derive_trajectory_layout(input: TrajectoryLayoutInput, t: TrajectoryTranslate) -> Vec<TrajectoryTurnModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn append_trajectory_partial_layout(turns: Vec<TrajectoryTurnModel>, partial: serde_json::Value, last_index: f64, t: TrajectoryTranslate) -> Vec<TrajectoryTurnModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn attach_tool_schema(laid: LaidCell, call_schemas: Option<serde_json::Value>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn to_turn_model(turn: Option<f64>, entry: TurnBucket, t: TrajectoryTranslate) -> TrajectoryTurnModel {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn first_cell_index(turn: TrajectoryTurnModel) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn group_description(laid: Vec<LaidCell>, t: TrajectoryTranslate) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn format_group_duration(seconds: f64, t: TrajectoryTranslate) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn duration_seconds(later: f64, earlier: Option<f64>) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn finite_time(time: Option<f64>) -> Option<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn expand_assistant(node: AssistantMessageNode, start_index: f64, prev_abs_time: Option<f64>, results: std::collections::HashMap<String, ToolResultNode>, call_starts: std::collections::HashMap<String, f64>, calls: std::collections::HashMap<String, ToolCallBlock>, t: TrajectoryTranslate, opts: Option<serde_json::Value>) -> Vec<LaidCell> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn summarize_assistant_activity(blocks: Vec<AssistantBlock>, t: TrajectoryTranslate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn prompt_change_label(change: RequestPromptChange, t: TrajectoryTranslate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn assistant_source_block(block: AssistantBlock) -> TrajectorySourceBlock {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn source_block(value: serde_json::Value) -> TrajectorySourceBlock {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn image_block_count(content: Vec<serde_json::Value>) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn file_block_count(content: Vec<serde_json::Value>) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn stringify_source_value(value: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn input_placement(following_assistant: Option<AssistantMessageNode>, partial: serde_json::Value, location: Option<ConversationLocation>, fallback_turn: f64) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn index_following_assistants(nodes: serde_json::Value) -> Vec<Option<AssistantMessageNode>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn enclosing_prompt_turn(nodes: serde_json::Value, seq: f64, partial: serde_json::Value) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn first_visible_turn(nodes: serde_json::Value, partial: serde_json::Value) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn attach_usage(cell: TrajectoryCellProps, usage: Option<UsageLike>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn index_results(nodes: serde_json::Value) -> std::collections::HashMap<String, ToolResultNode> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn index_assistant_call_ids(nodes: serde_json::Value) -> ReadonlySet<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn collect_call_ids(turns: std::collections::HashMap<f64, TurnBucket>) -> std::collections::HashSet<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn with_sub_calls(laid_list: Vec<LaidCell>, t: TrajectoryTranslate) -> Vec<LaidCell> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn expand_sub_calls(subs: Option<Vec<ToolCallBlock>>, start_index: f64, t: TrajectoryTranslate) -> Vec<LaidCell> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn summarize_call(name: String, args_raw: String) -> Pick<TrajectoryCellProps, String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn summarize_result(node: ToolResultNode, t: TrajectoryTranslate) -> Pick<TrajectoryCellProps, String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn result_as_text(result: Option<Pick<TrajectoryCellProps, String>>) -> Pick<TrajectoryCellProps, String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn detail_result(node: ToolResultNode, t: TrajectoryTranslate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn detail_content(content: Vec<serde_json::Value>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn detail_reasoning(content: Vec<serde_json::Value>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn preview_content(content: Vec<serde_json::Value>) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/layout.ts
pub fn preview_content_property(content: Vec<serde_json::Value>) -> Pick<TrajectoryCellProps, String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/string-wrapping-store.ts
pub fn create_trajectory_string_wrapping_store() -> SnapshotStore<bool> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/timeline.ts
pub fn format_timeline_offset(milliseconds: f64, t: TrajectoryTranslate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/timeline.ts
pub fn lane_for(kind: TrajectoryCellKind) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/timeline.ts
pub fn finite(value: Option<f64>) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/timeline.ts
pub fn cell_range(cell: TrajectoryCellProps) -> Option<TrajectoryTimeRange> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/timeline.ts
pub fn derive_trajectory_timeline(turns: Vec<TrajectoryTurnModel>, mode: TrajectoryTimelineMode) -> Option<TrajectoryTimelineModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/timeline.ts
pub fn derive_timed_timeline(turns: Vec<TrajectoryTurnModel>, actual_duration: bool, compress_idle: bool) -> Option<TrajectoryTimelineModel> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/timeline.ts
pub fn trajectory_timeline_focus_indexes(turns: Vec<TrajectoryTurnModel>, range: TrajectoryTimeRange, mode: TrajectoryTimelineMode) -> ReadonlySet<f64> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn initial_state(turn: f64, step: f64, start_seq: f64, start_time: f64, started: bool) -> AssistantState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn compact_blocks(blocks: Vec<Option<AssistantBlock>>) -> Vec<AssistantBlock> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn block_is_visible(block: Option<AssistantBlock>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn count_visible_blocks(blocks: Vec<AssistantBlock>) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn has_interruption_evidence(blocks: Vec<AssistantBlock>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn add_usage(current: Option<UsageValue>, next: UsageValue) -> UsageValue {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn update_chunk(state: AssistantState, chunk: StreamChunk, seq: f64, time: f64) -> AssistantState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn settle_timing(state: AssistantState, event: SessionEvent<String>) -> AssistantState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn settle_message(state: AssistantState, r#match: ConversationMatch, event: SessionEvent<String>) -> AssistantState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn closed_boundary(context: ConversationNodeContext<AssistantState>) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn fallback_state(context: ConversationNodeContext<AssistantState>) -> Option<AssistantState> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn final_node(state: AssistantState, context: ConversationNodeContext<AssistantState>) -> Option<AssistantMessageNode> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn assistant_request(state: AssistantState, node: Option<AssistantMessageNode>, boundary: Option<serde_json::Value>) -> Option<Extract<RequestView, serde_json::Value>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn trajectory_assistant_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn trajectory_assistant_definition_start(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn trajectory_assistant_definition_update(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn trajectory_assistant_definition_publication(r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn trajectory_assistant_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn trajectory_turn_end_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn trajectory_turn_end_definition_start(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn trajectory_turn_end_definition_update(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn trajectory_turn_end_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-assistant-definition.ts
pub fn register_trajectory_assistant_definition(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-compaction-definition.ts
pub fn checkpoint_id(event: serde_json::Value) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-compaction-definition.ts
pub fn event_compaction_id(event: serde_json::Value) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-compaction-definition.ts
pub fn request_from_state(state: CompactionState) -> Option<Extract<RequestView, serde_json::Value>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-compaction-definition.ts
pub fn trajectory_compaction_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-compaction-definition.ts
pub fn trajectory_compaction_definition_start(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-compaction-definition.ts
pub fn trajectory_compaction_definition_update(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-compaction-definition.ts
pub fn trajectory_compaction_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-compaction-definition.ts
pub fn trajectory_session_end_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-compaction-definition.ts
pub fn trajectory_session_end_definition_start(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-compaction-definition.ts
pub fn trajectory_session_end_definition_update(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-compaction-definition.ts
pub fn trajectory_session_end_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-compaction-definition.ts
pub fn register_trajectory_compaction_definitions(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-definition-common.ts
pub fn trajectory_node(context: ConversationNodeContext, anchor_seq: f64, data: TrajectoryContribution) -> TrajectoryConversationViewNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-event-projection.ts
pub fn as_record(value: serde_json::Value) -> Option<std::collections::HashMap<String, serde_json::Value>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-event-projection.ts
pub fn read_string(record: std::collections::HashMap<String, serde_json::Value>, key: String) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-event-projection.ts
pub fn collect(source: std::collections::HashMap<String, serde_json::Value>, member: String, field: String) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-event-projection.ts
pub fn joined(names: Vec<String>) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-event-projection.ts
pub fn context_form(source: serde_json::Value) -> Option<KnownContextForm> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-event-projection.ts
pub fn context_producer(source: serde_json::Value) -> ContextProducerView {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-event-projection.ts
pub fn to_assistant_blocks(content: Vec<ContentBlock>) -> Vec<AssistantBlock> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-event-projection.ts
pub fn to_assistant_block(block: ContentBlock) -> AssistantBlock {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-event-projection.ts
pub fn empty_assistant_block(block_type: String) -> AssistantBlock {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-event-projection.ts
pub fn display_failure(failure: serde_json::Value) -> DisplayFailure {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-event-projection.ts
pub fn is_token_delta(chunk: StreamChunk) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-message-definitions.ts
pub fn materialize_pending(state: PendingState) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-message-definitions.ts
pub fn without_inserted(claimed: ReadonlySet<String>, inserted: Vec<String>) -> ReadonlySet<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-message-definitions.ts
pub fn apply_splice(previous: Option<ConversationPreviousContext<InboxState>>, splice: InboxSplice) -> InboxState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-message-definitions.ts
pub fn trajectory_inbox_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-message-definitions.ts
pub fn trajectory_inbox_definition_start(context: serde_json::Value, r#match: serde_json::Value, reader: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-message-definitions.ts
pub fn trajectory_inbox_definition_update(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-message-definitions.ts
pub fn trajectory_inbox_definition_publication() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-message-definitions.ts
pub fn trajectory_message_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-message-definitions.ts
pub fn trajectory_message_definition_start(context: serde_json::Value, r#match: serde_json::Value, reader: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-message-definitions.ts
pub fn trajectory_message_definition_update(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-message-definitions.ts
pub fn trajectory_message_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-message-definitions.ts
pub fn register_trajectory_message_definitions(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-preview.ts
pub fn trajectory_preview_text(text: String) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-record.ts
pub fn trajectory_record_id(cell: TrajectoryCellProps) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-record.ts
pub fn format_duration_millis(milliseconds: Option<f64>, t: TrajectoryTranslate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-record.ts
pub fn format_elapsed_seconds(seconds: Option<f64>, t: TrajectoryTranslate) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-request-header-definition.ts
pub fn trajectory_system_message_definition(inspect: SystemPromptInspector) -> ConversationNodeDefinition<TrajectorySystemMessageState> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-request-header-definition.ts
pub fn trajectory_request_header_definition(inspect: RequestPromptInspector) -> ConversationNodeDefinition<TrajectoryRequestHeaderState> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-request-header-definition.ts
pub fn register_trajectory_request_header_definition(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-search-index.ts
pub fn searchable_json(value: serde_json::Value) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-search-index.ts
pub fn same_sources(left: Vec<String>, right: Vec<String>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-search-index.ts
pub fn markdown_preview(cell: TrajectoryCellProps) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-search-index.ts
pub fn result_preview(cell: TrajectoryCellProps) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-search-index.ts
pub fn record_sources(turn: Option<f64>, group: String, cell: TrajectoryCellProps) -> Vec<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-search-index.ts
impl TrajectorySearchIndex {
    pub fn update(&self, layouts: Vec<Vec<TrajectoryTurnModel>>) -> bool {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn search(&self, query: String) -> Option<ReadonlySet<String>> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-trajectory/src/client/trajectory-snapshot-builder.ts
pub fn step_key(turn: f64, step: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-snapshot-builder.ts
pub fn header_step_key(header: TrajectoryRequestHeaderState) -> Option<String> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-snapshot-builder.ts
pub fn header_for(request: AssistantRequest, headers_by_step: std::collections::HashMap<String, StepHeaders>, previous: Option<TrajectoryRequestHeaderState>) -> Option<StepHeaders> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-snapshot-builder.ts
pub fn apply_header(request: AssistantRequest, header: Option<StepHeaders>, include_change: bool) -> AssistantRequest {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-snapshot-builder.ts
pub fn with_request_config(node: AssistantMessageNode, prompt: Option<ConversationPromptSnapshot>) -> AssistantMessageNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-snapshot-builder.ts
pub fn capture_schemas(block: ToolCallBlock, tools_by_name: std::collections::HashMap<String, ToolSchema>, output: std::collections::HashMap<String, ToolSchema>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-snapshot-builder.ts
pub fn index_tools(tools: Vec<ToolSchema>) -> std::collections::HashMap<String, ToolSchema> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-snapshot-builder.ts
pub fn interrupt_compactions(requests: Vec<RequestView>, boundaries: Vec<serde_json::Value>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-snapshot-builder.ts
pub fn apply_turn_errors(requests: Vec<RequestView>, endings: Vec<serde_json::Value>) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-snapshot-builder.ts
impl TrajectorySnapshotBuilder {
    pub fn replace(&self, input: serde_json::Value) -> TrajectorySnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn apply(&self, input: serde_json::Value) -> TrajectorySnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn snapshot(&self) -> TrajectorySnapshot {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn rebuild_contributions(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/ui-trajectory/src/client/trajectory-snapshot-builder.ts
pub fn trajectory_view_definition_tool_call_focus(call_id: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-snapshot-builder.ts
pub fn trajectory_view_definition_create() -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-snapshot-builder.ts
pub fn register_trajectory_conversation_view(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-tool-definition.ts
pub fn root_call(r#match: ConversationMatch) -> StartedToolCall {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-tool-definition.ts
pub fn root_result(r#match: ConversationMatch, previous: Option<StartedToolCall>) -> Option<ToolResultNode> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-tool-definition.ts
pub fn location_turn(r#match: ConversationMatch) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-tool-definition.ts
pub fn location_step(r#match: ConversationMatch) -> f64 {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-tool-definition.ts
pub fn child_call(r#match: ConversationMatch, data: DispatchData) -> StartedToolCall {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-tool-definition.ts
pub fn child_result(r#match: ConversationMatch, data: DispatchData, previous: Option<ToolCallBlock>) -> ToolResultNode {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-tool-definition.ts
pub fn accepts_edge(state: ToolState, parent: String, child: String) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-tool-definition.ts
pub fn update_dispatch(state: ToolState, r#match: ConversationMatch) -> ToolState {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-tool-definition.ts
pub fn interruption(context: ConversationNodeContext<ToolState>) -> Option<serde_json::Value> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-tool-definition.ts
pub fn project_call(state: ToolState, call_id: String, interrupted_at: Option<serde_json::Value>, visited: serde_json::Value, depth: serde_json::Value) -> Option<ToolCallBlock> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-tool-definition.ts
pub fn fallback_state(context: ConversationNodeContext<ToolState>) -> Option<ToolState> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-tool-definition.ts
pub fn trajectory_tool_definition_match(event: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-tool-definition.ts
pub fn trajectory_tool_definition_start(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-tool-definition.ts
pub fn trajectory_tool_definition_update(context: serde_json::Value, r#match: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-tool-definition.ts
pub fn trajectory_tool_definition_build_view_node(context: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-tool-definition.ts
pub fn register_trajectory_tool_definition(ctx: Context) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-virtual-rows.ts
pub fn trajectory_virtual_record_key(record: VirtualizableTrajectoryRecord) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/trajectory-virtual-rows.ts
pub fn group_trajectory_virtual_rows<T>(records: Vec<T>) -> Vec<TrajectoryVirtualRow<T>> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/client/watch-tool-result.ts
pub fn create_tool_result_watcher(remote: Pick<ClientRemote, String>, session_id: SessionId, report: serde_json::Value) -> WatchToolResult {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/index.ts
pub fn empty_results() -> LiveResults {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/ui-trajectory/src/index.ts
impl SessionToolResults {
    pub fn new(ctx: Context, config: Config) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn for_session(&self, session: Session) -> LiveResults {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn for_request(&self, request: SessionToolResultRequest) -> LiveResults {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn watch(&self, request: SessionToolResultRequest, signal: AbortSignal) -> AsyncIterable<SessionToolResultValue> {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/web/src/apply-injections.ts
pub fn assert_never(row: Never) -> Never {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/web/src/apply-injections.ts
pub async fn apply_index_injections(rows: Vec<IndexInjection>, load_script: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/web/src/boot-client.ts
pub async fn boot_client(options: ClientBootOptions) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/web/src/boot-client.ts
pub async fn assert_entries_active(ctx: Context, modules: Pick<ClientModuleLoader, String>, warn: serde_json::Value) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/web/src/boot-client.ts
pub fn entry_noun(count: f64) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/web/src/boot-client.ts
pub async fn activation_failure(fiber: Pick<Fiber, String>) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/web/src/boot-page.ts
pub fn div(class_name: Option<String>, text: Option<String>) -> HTMLDivElement {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/web/src/boot-page.ts
impl BootPage {
    pub fn new(container: HTMLElement) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_total(&self, total: f64) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn set_state(&self, id: String, state: LoaderEntryState) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn fail(&self, message: String) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn render(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub fn update_progress(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/web/src/boot.ts
impl AppWebEntry {
    pub fn new(container: HTMLElement, seams: Option<BootSeams>) -> Self {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn run(&self, on_failure: Option<serde_json::Value>) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn dispose(&self) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
    pub async fn prefetch_immediate_tier(&self, modules: ClientModuleSystem) -> () {
        todo!("port exact TypeScript method body from migration IR")
    }
}


// source: packages/client/web/src/mount.ts
pub async fn mount_client(ctx: Context, container: HTMLElement) -> () {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/web/src/seed.ts
pub fn compiled_module(id: String, namespace: serde_json::Value) -> DshClientModuleManifest {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/web/src/seed.ts
pub fn platform(id: String, exports: std::collections::HashMap<String, serde_json::Value>) -> DshClientModuleManifest {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/web/src/seed.ts
pub fn get_static_modules() -> Vec<DshClientModuleManifest> {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/web/src/window-drag/recall.ts
pub fn install_window_drag_recall(options: WindowDragRecallOptions) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/web/src/window-drag/recall.ts
pub fn read_box(row: Element) -> String {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/web/src/window-drag/recall.ts
pub fn touches_rows(record: MutationRecord, rows: Iterable<Element>) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/web/src/window-drag/recall.ts
pub fn default_schedule_frame(frame: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/web/src/window-drag/recall.ts
pub fn default_watch_box(row: Element, changed: serde_json::Value) -> serde_json::Value {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/web/src/window-drag/regions.ts
pub fn contains_point(rect: RegionRect, x: f64, y: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}


// source: packages/client/web/src/window-drag/regions.ts
pub fn is_draggable_at(regions: Vec<RegionRect>, x: f64, y: f64) -> bool {
    todo!("port exact TypeScript body from migration IR")
}

