# Web backend composition validation
Baseline: `f8938518b0aef7fad1ef40e23f1ceb00ab0d680c`
## Typed transport
- `oracle_mux_lost_lines`: `[372, 386]`
- `oracle_lost_omits_self_maintain`: `True`
- `central_native_mux_self_maintains_after_open_failure`: `True`
- `central_native_mux_self_maintains_after_loss`: `True`
- `patched_native_mux_connection_failure_self_maintain_removed`: `True`
- `patched_native_mux_loss_self_maintain_removed`: `True`
- `central_browser_open_frame_failure_leaks_stream_registration`: `True`
- `patched_browser_open_frame_failure_removes_stream_registration`: `True`
- `central_browser_uses_lifetime_established_once_for_attempt_failure`: `True`
- `patched_browser_distinguishes_current_attempt_from_open_socket_loss`: `True`
- `oracle_client_composition_reconnect_hook`: `/Users/devin/repos/deepseek-harness/packages/api/gateway/src/client/index.ts:181-183 calls streams.reconnect() from onReconnectRequested when the mux carrier is in use`
- `rust_client_remote_invoker_construction_sites`: `[]`
- `rust_on_reconnect_requested_consumer_sites`: `[]`
## API coverage
- Session oracle methods: 8/25 implemented in integrated Rust backend. Missing: `session/attachment, session/canOpenWorkspacePath, session/events, session/fork, session/initializeDefaultModel, session/modelCatalog, session/observeEvent, session/observeProjections, session/observeState, session/openWorkspacePath, session/page, session/search, session/selectModel, session/state, session/updateQueue, session/wait, session/workspacePathApplications`
- Workspace oracle methods: 8/11 implemented. Missing: `workspace/delete, workspace/insertBefore, workspace/insertSessionBefore`
## Webserver composition
- `rust_webhost_routes`: `{'health': True, 'connect': True, 'remote_mux': True, 'unary_api': True}`
- `generic_webserver_facade_exists`: `True`
- `generic_webserver_has_config_surface`: `True`
- `generic_webserver_has_no_socket_listener_implementation`: `True`
- `integrated_axum_host_tls_is_none_only`: `True`
- `integrated_axum_host_rejects_websocket_compression_config`: `True`
