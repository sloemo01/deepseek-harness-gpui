# Harness auth/admission matrix

Lane: `harness-auth-admission`  
Oracle inspected read-only: `/Users/devin/repos/deepseek-harness`  
Rust target scanned read-only: `/Users/devin/repos/deepseek-harness-gpui`

This directory is support/validation material only. It does not implement any migration unit.

## Interpretation boundary

The lane wording “local/remote/desktop/web/API surfaces” is not a named matrix in the TypeScript oracle. This artifact uses the following working mapping, explicitly an inference:

- **local**: headless CLI and in-process owner operation;
- **web**: browser access to the Web Host, including local loopback and public deployments;
- **desktop**: the Electron/Desktop shell talking to its owned Host;
- **remote**: browser sign-in through QR or owner-approved pairing;
- **API**: `/connect` HTTP/WebSocket clients plus SDK and ACP stdio automation;
- **experimental non-owner counterexample**: LiveShare `share-viewer`.

Do not treat that grouping as user-specified terminology. The rows in `auth-admission-matrix.json` label this distinction.

## Verdict matrix

| Surface | Initial admission | Resulting principal | Post-admission access | Revocation/expiry shape |
|---|---|---|---|---|
| Local headless CLI | Process invocation; no network listener or wire credential | No Remote Peer; operationally local owner | Local validation/permission policy; no remote-access decision | Process exit |
| In-process owner peer | Host code creates Peer directly; no wire field can choose principal | `owner` | Owner bypasses remote-access checks | Creator/Peer disposal aborts streams |
| Web local browser | Per-process 256-bit launch token in root URL; valid token mints signed v1 `dsh-auth-*` cookie | shared `owner` Peer | Full owner access; exact routes owner-only | Cookie expiry/signing-key replacement; no per-browser revocation list |
| Web public/remote deployment | Same token flow where link is available; source trust requires loopback/bind IP/trusted host | same as issuer | Full owner access | Same as issuer; TLS is deployment-owned |
| Remote QR | Anonymous login page + POST of owner-generated one-use 256-bit ticket; Host stores digest only | shared Remote `owner` Peer | Full owner access | One use/expiry/cancel/replacement; issued cookies not revoked by cancellation |
| Remote pairing | Anonymous strict JSON routes using browser-generated UUID+secret; owner compares display code and approves | shared Remote `owner` Peer | Full owner access | First owner decision wins; tickets process-local and expire; issued cookies survive ticket loss |
| Desktop | Private parent-generated 32-byte base64url secret sent once over parent IPC; shell attaches `dsh-desktop-session` | Desktop plugin `owner` Peer | Full owner access | Host/plugin lifetime; credential never enters renderer cookie jar |
| API `/connect` | Same launch token at exact `/connect`; optional `interactions=answer\|none`; v2 signed cookie carries independent Peer id | independent `owner` Peer per API connection | Owner access; interactions affect forwarded events only | Exactly one mux socket per Peer; close/error/upgrade failure revokes id; cookie expiry |
| SDK stdio | No wire credential/authenticate handshake; launcher controls stdio | no Remote Peer | Protocol validation, runtime readiness, permissions/approvals | Shutdown/disposal/EOF |
| ACP stdio | Explicitly none: `authMethods: []`; `authenticate` immediately succeeds | no Remote Peer | Trusted-controller ACP surface with schema/permission checks | Bridge/session disposal |
| Experimental LiveShare | Relay-asserted viewer identity triple admitted by relay/share policy | non-owner `share-viewer` | Resource/role/condition-based RemoteAccess policy | Share stop/expiry/viewer admission loss and owner policy invalidation |

## Cross-cutting security order

Verified oracle order:

1. **Route policy**: exact routes are `anonymous`, `required`, or `deny`; missing policy defaults to `required` (`packages/host/webserver/src/index.ts:94-111,780-794`).
2. **Source trust precedes credentials** for both anonymous and credential routes: valid `Host`; no wildcard authority; loopback/bind IP/trusted host; `sec-fetch-site: cross-site` rejected; attached `Origin` must be same authority (`packages/client/connection/src/api-request-trust.ts:121-150,160-176`; listener in `packages/client/connection/src/rpc-host.ts:87-95,117-120`). Source rejection is 403. This is not identity.
3. **Credential providers run in order** after source trust. First live Peer wins; provider exceptions fall through; exception without success is 503, ordinary failure is 401 (`packages/client/connection/src/authentication.ts:36-56`).
4. **Peer principal is Host-selected**, not wire-selected (`packages/typert/protocol/src/types.ts:450-477`). Token, Desktop, Remote browser, and `/connect` all create `owner` Peers in the inspected production oracle.
5. **Exact Fetch routes bypass Gateway and are owner-only** (`packages/client/connection/src/rpc-host.ts:151-158,196-203`).
6. **Gateway owner bypass / non-owner decision**: owner is never checked. Non-owner calls validate endpoint/arguments, resolve all resources, and call `remoteAccess.decide` before lookup/context activation; invalid resources use `resource-invalid`, refusals throw `remote-access/denied` (`packages/api/gateway/src/index.ts:769-803`). Non-owner event forwarding is all-or-nothing (`packages/api/gateway/src/index.ts:592-613`).
7. **RemoteAccess rule**: owner and `remoteAccess/follow` are allowed; otherwise every resource needs a binding whose role contains the action and whose condition allows. No policy/binding denies; policy failure collapses to `policy-failed` (`packages/api/remote-access/src/index.ts:183-221`). List filtering uses the same endpoint action per resource (`:224-244`).

`interactions=answer` is not a permission grant. It only enables forwarded-event participation; `/connect` defaults to `none` (`packages/typert/protocol/src/types.ts:476-477`; `packages/api/gateway/src/index.ts:474-481,511-516,559-562`; `packages/host/authentication-token/src/browser-auth.ts:368-386`).

## Machine-readable artifacts

- `auth-admission-matrix.json`: detailed matrix, cross-cutting invariants, evidence, negative findings, and confidence/inference labels.
- `auth-admission-matrix.csv`: one row per surface for review/filtering.
- `rust-scan-report.json`: generated heuristic scan of the current Rust/GPUI checkout.

## Checker scripts

Run from any directory:

```sh
python3 validate_auth_admission_matrix.py [/path/to/deepseek-harness]
python3 scan_rust_auth_admission.py [/path/to/deepseek-harness-gpui] [--output report.json]
```

`validate_auth_admission_matrix.py` is a static consistency validator. It checks matrix shape, CSV correspondence, oracle file/line citations, and exact source markers. It passed on 2026-11-28.

`scan_rust_auth_admission.py` is intentionally heuristic: it scans stable markers in Rust source and must not be treated as proof of behavior or parity. A `partial` result means only some markers exist; for required seams, both `missing` and `partial` are reported as not present.

## Current Rust/GPUI scan result

Generated scan summary:

- `present`: desktop private credential seam, fixed principal/Peer seam, non-owner Gateway access-decision seam.
- `missing` or `partial` required seams: Token v1 browser cookie, `/connect` v2 independent API Peer flow, Remote cookie provider, QR one-use login, owner-approved pairing, browser source-trust fence, ordered provider authentication.
- `missing` optional/experimental seam: LiveShare `share-viewer` policy.
- SDK/ACP crates exist but the heuristic did not find the oracle readiness/no-authentication behavior markers.

Important qualification: the scan is lexical. In particular, `partial` can mean adjacent types exist without the oracle flow being implemented. For example, `/connect` and `interactions` concepts exist in the Gateway seam, but the scan did not find the quoted `/connect` exchange route or cookie implementation in `rust/crates/host/authentication-token` (whose unit file is currently a 3-line module placeholder at scan time).

## Most important migration invariants

These are the highest-risk facts a Rust implementation must preserve:

1. Never accept a principal from request JSON, cookies, pairing, QR, ACP, SDK, or headers. Host-side admission constructs the Peer.
2. Do not turn `interactions` into authorization.
3. Apply source trust before credentials even on anonymous login/pairing/static routes.
4. Preserve the distinction between browser shared Peers and independently revocable `/connect` API Peers.
5. Preserve exact status ordering: source untrusted 403; invalid credentials 401; verifier failure 503; duplicate API mux 409; exact non-owner routes 403.
6. Owner bypass is total; non-owner authorization is all-resources-allow before lookup activation.
7. Remote/QR/pairing are intentionally owner-access sign-in mechanisms, not delegated limited roles. LiveShare is the only observed non-owner production principal extension and is experimental.
8. SDK/ACP stdio trust is process-control trust, not wire authentication; do not accidentally invent incompatible credentials.
