#!/usr/bin/env python3
"""Static/oracle validation for the web backend composition lane.

Reads the immutable central f8938518b0 Rust checkout, the isolated patched
worktree, and the TypeScript oracle. It intentionally uses no cargo artifacts.
"""
import json, re
from pathlib import Path

CENTRAL = Path('/Users/devin/dsh-main-f893')
WORKTREE = Path('/Users/devin/dsh5-lane-web-backend-composition-validation')
ORACLE = Path('/Users/devin/repos/deepseek-harness')
OUT = Path(__file__).parent


def lines(path):
    return path.read_text().splitlines()

def numbered_containing(path, needle):
    return [i for i, line in enumerate(lines(path), 1) if needle in line]

def extract_remote_methods(path):
    src = lines(path)
    out = []
    i = 0
    while i < len(src):
        line = src[i]
        m = re.search(r'@Remote(?:\(\s*[\'\"]([^\'\"]+)[\'\"]\s*\)|\(\s*\{[^)]*\}\))?', line)
        if m:
            exposed = m.group(1)
            # The implementation method is normally on the next nonblank line.
            implementation = None
            for j in range(i + 1, min(i + 5, len(src))):
                mm = re.match(r'\s*(?:async\s+)?\*?\s*([A-Za-z_$][\w$]*)\s*\(', src[j])
                if mm and mm.group(1) not in {'if', 'for', 'while', 'switch'}:
                    implementation = mm.group(1)
                    break
            out.append({'wire': exposed or implementation, 'implementation': implementation, 'line': i + 1})
        i += 1
    return out

def rust_registrations(path):
    text = path.read_text()
    pairs = re.findall(
        r'register_(?:unary|stream)\s*\(\s*&mut dispatcher\s*,\s*"([^"]+)"\s*,\s*"([^"]+)"',
        text,
        flags=re.S,
    )
    return sorted({f'{namespace}/{method}' for namespace, method in pairs})

def has(path, needle):
    return needle in path.read_text()

session_oracle = ORACLE / 'packages/api/session-controller/src/index.ts'
workspace_oracle = ORACLE / 'packages/api/workspace-controller/src/index.ts'
backend = WORKTREE / 'rust/apps/web/src/backend.rs'
ts_mux = ORACLE / 'packages/api/gateway/src/client/stream-client.ts'
rust_mux_central = CENTRAL / 'rust/crates/api/gateway/src/units/u001/client_stream.rs'
rust_mux_patch = WORKTREE / 'rust/crates/api/gateway/src/units/u001/client_stream.rs'
browser_mux_central = CENTRAL / 'rust/crates/client/web/src/webclient/transport/websocket.rs'
browser_mux_patch = WORKTREE / 'rust/crates/client/web/src/webclient/transport/websocket.rs'
composition = WORKTREE / 'rust/crates/client/web/src/webclient/composition.rs'
webhost = WORKTREE / 'rust/apps/web/src/webhost/mod.rs'
webserver_rs = WORKTREE / 'rust/crates/host/webserver/src/units/u007c/server.rs'

session = extract_remote_methods(session_oracle)
workspace = extract_remote_methods(workspace_oracle)
registrations = set(rust_registrations(backend))

def coverage(rows, prefix):
    answer = []
    for row in rows:
        wire = row['wire']
        name = f'{prefix}/{wire}' if wire else None
        answer.append({**row, 'method': name, 'implemented_in_rust_backend': name in registrations if name else False})
    return answer

session_cov = coverage(session, 'session')
workspace_cov = coverage(workspace, 'workspace')
missing_session = sorted(x['method'] for x in session_cov if not x['implemented_in_rust_backend'])
missing_workspace = sorted(x['method'] for x in workspace_cov if not x['implemented_in_rust_backend'])

# Oracle facts: the mux never calls maintain() inside lost() or the connection
# failure branch. Exact line windows make this easy to audit mechanically.
ts_lines = lines(ts_mux)
oracle_lost_start = next(i for i, x in enumerate(ts_lines) if 'private lost(' in x)
oracle_lost_end = next(i for i in range(oracle_lost_start + 1, len(ts_lines)) if re.match(r'\s{2}(?:private |async |await |open\(|reconnect\(|start\()', ts_lines[i]))
oracle_lost_window = '\n'.join(ts_lines[oracle_lost_start:oracle_lost_end])
oracle_no_self_reconnect_in_lost = 'this.maintain()' not in oracle_lost_window

central_native = rust_mux_central.read_text()
patched_native = rust_mux_patch.read_text()
central_browser = browser_mux_central.read_text()
patched_browser = browser_mux_patch.read_text()

def connecting_failure_block(src):
    pos = src.find('WebSocket failed to open')
    return src[max(0, pos - 300):pos + 700] if pos >= 0 else ''

transport_uses = {}
for symbol in ['BrowserWebSocketMux', 'BrowserFetchUnary', 'BrowserRecoveryDriver']:
    uses = []
    for p in (WORKTREE / 'rust/crates/client/web/src').rglob('*.rs'):
        if 'transport/' not in str(p) and symbol in p.read_text():
            uses.extend(numbered_containing(p, symbol))
            if uses:
                uses = [f'{p}:{n}' for n in uses]
                break
    transport_uses[symbol] = uses

result = {
  'baseline_commit': 'f8938518b0aef7fad1ef40e23f1ceb00ab0d680c',
  'oracle_checkout': str(ORACLE),
  'central_rust_checkout': str(CENTRAL),
  'patched_worktree': str(WORKTREE),
  'typed_transport': {
    'oracle_mux_lost_lines': [oracle_lost_start + 1, oracle_lost_end],
    'oracle_lost_omits_self_maintain': oracle_no_self_reconnect_in_lost,
    'central_native_mux_self_maintains_after_open_failure': 'retry = self.wait_for_reconnect;' in central_native,
    'central_native_mux_self_maintains_after_loss': 'if lost {\n            self.maintain();' in central_native,
    'patched_native_mux_connection_failure_self_maintain_removed': 'retry = self.wait_for_reconnect;' not in patched_native,
    'patched_native_mux_loss_self_maintain_removed': 'if lost {\n            self.maintain();' not in patched_native,
    'central_browser_open_frame_failure_leaks_stream_registration': 'streams.delete' not in central_browser and 'self.state.borrow_mut().streams.remove(&stream_id);' not in central_browser,
    'patched_browser_open_frame_failure_removes_stream_registration': 'self.state.borrow_mut().streams.remove(&stream_id);' in patched_browser,
    'central_browser_uses_lifetime_established_once_for_attempt_failure': '!self.wait_for_reconnect || !state.established_once' in central_browser,
    'patched_browser_distinguishes_current_attempt_from_open_socket_loss': '!was_open || !state.wait_for_reconnect' in patched_browser,
    'transport_symbols_referenced_outside_transport_modules': transport_uses,
    'oracle_client_composition_reconnect_hook': '/Users/devin/repos/deepseek-harness/packages/api/gateway/src/client/index.ts:181-183 calls streams.reconnect() from onReconnectRequested when the mux carrier is in use',
    'rust_client_remote_invoker_construction_sites': [str(p) for p in (WORKTREE / 'rust').rglob('*.rs') if 'ClientRemoteInvoker' in p.read_text() and not str(p).endswith('client_remote.rs')],
    'rust_on_reconnect_requested_consumer_sites': [str(p) for p in (WORKTREE / 'rust').rglob('*.rs') if 'on_reconnect_requested:' in p.read_text() and 'crates/client/connection/src' not in str(p)],
  },
  'api_coverage': {
    'rust_backend_registrations': sorted(registrations),
    'session_oracle_count': len(session_cov),
    'session_implemented_count': sum(x['implemented_in_rust_backend'] for x in session_cov),
    'session_missing': missing_session,
    'workspace_oracle_count': len(workspace_cov),
    'workspace_implemented_count': sum(x['implemented_in_rust_backend'] for x in workspace_cov),
    'workspace_missing': missing_workspace,
    'session_detail': session_cov,
    'workspace_detail': workspace_cov,
  },
  'webserver_composition': {
    'rust_webhost_routes': {
      'health': 'route("/health"' in webhost.read_text(),
      'connect': 'route("/connect"' in webhost.read_text(),
      'remote_mux': 'route("/api/remote.mux"' in webhost.read_text(),
      'unary_api': 'route("/api/{*endpoint}"' in webhost.read_text(),
    },
    'generic_webserver_facade_exists': webserver_rs.exists(),
    'generic_webserver_has_config_surface': all(x in webserver_rs.read_text() for x in ['pub tls: Option<TlsConfig>', 'pub compression: WebCompression', 'pub fn render_index', 'pub async fn read_resource']),
    'generic_webserver_has_no_socket_listener_implementation': not any(x in webserver_rs.read_text() for x in ['TcpListener', 'hyper::', 'axum::serve']),
    'integrated_axum_host_tls_is_none_only': 'tls: None' in webhost.read_text(),
    'integrated_axum_host_rejects_websocket_compression_config': 'permessage-deflate is not configurable' in webhost.read_text(),
  },
  'paths': {
    'ts_mux': str(ts_mux),
    'native_mux_central': str(rust_mux_central),
    'native_mux_patch': str(rust_mux_patch),
    'browser_mux_central': str(browser_mux_central),
    'browser_mux_patch': str(browser_mux_patch),
    'rust_backend': str(backend),
    'rust_webhost': str(webhost),
    'rust_webserver_facade': str(webserver_rs),
  }
}
(OUT / 'web-backend-composition-validation.json').write_text(json.dumps(result, indent=2) + '\n')

md = []
md.append('# Web backend composition validation\n')
md.append(f"Baseline: `{result['baseline_commit']}`\n")
md.append('## Typed transport\n')
for k, v in result['typed_transport'].items():
    if k != 'transport_symbols_referenced_outside_transport_modules':
        md.append(f'- `{k}`: `{v}`\n')
md.append('## API coverage\n')
md.append(f"- Session oracle methods: {result['api_coverage']['session_implemented_count']}/{result['api_coverage']['session_oracle_count']} implemented in integrated Rust backend. Missing: `{', '.join(missing_session)}`\n")
md.append(f"- Workspace oracle methods: {result['api_coverage']['workspace_implemented_count']}/{result['api_coverage']['workspace_oracle_count']} implemented. Missing: `{', '.join(missing_workspace)}`\n")
md.append('## Webserver composition\n')
for k, v in result['webserver_composition'].items():
    md.append(f'- `{k}`: `{v}`\n')
(OUT / 'web-backend-composition-validation.md').write_text(''.join(md))
print(json.dumps({'json': str(OUT/'web-backend-composition-validation.json'), 'markdown': str(OUT/'web-backend-composition-validation.md'), 'missing_session': len(missing_session), 'missing_workspace': len(missing_workspace)}, indent=2))
