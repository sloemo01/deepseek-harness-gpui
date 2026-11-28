# Integration readiness: API/host lane

This support analysis covers the Rust migration branches for `api`, `host`, `sdk`,
`acp`, `credentials`, and `account`. It is intentionally read-only validation and
integration planning: no production implementation files, manifests, lockfiles,
ownership files, or TypeScript oracle files were changed, and no `cargo`/`rustc`
compilation was run.

Primary inputs:

- rewrite checkout: `/Users/devin/repos/deepseek-harness-gpui` (`main`, read-only)
- implementation ref: `origin/devin/lane-api-model` at `6a3eb7fa64eb0faaebaef6a136174c38ae1a6936`
- TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` (read-only)
- ownership copy: `../../ownership/dsh-ownership-report.json`

## Artifacts

| Artifact | Purpose |
| --- | --- |
| `integration-inventory.json` | 29 scoped units with owner, oracle source files, main/branch implementation state, LOC, and internal dependency evidence |
| `integration-order.json` | Recommended integration phases and explicit prerequisites |
| `wire-contract-risks.json` | Concrete wire-contract mismatches and parity risks, with verified/inference labels |
| `manifest-conflicts.json` | Existing and predicted Cargo manifest/lockfile integration conflicts plus ownership overlap |
| `compile-assembly-blockers.json` | Static compile-assembly/runtime-assembly blockers; none is claimed as rustc-verified |
| `scan_integration_api_host.py` | Self-contained read-only scanner/validator used to regenerate inventory and validation evidence |
| `validation-report.json` | Scanner output. `pass` means the cited static evidence was confirmed, not that the migration is correct |

Regenerate the scanner outputs without compilation:

```sh
python3 scan_integration_api_host.py
```

The script was syntax-checked with `python3 -m py_compile` and then executed. It
writes only `integration-inventory.json` and `validation-report.json` in this
owned support directory.

## Inventory summary

Verified by `integration-inventory.json`:

- 29 relevant target scopes are owned by `api-model` (19) or `vm1-api-surface` (10).
- On current `main`, 25 are placeholders, 3 are implemented, and 1 is metadata-only.
- On `origin/devin/lane-api-model`, 18 are placeholders, 10 are implemented, and 1 is metadata-only.
- Implemented on `lane-api-model`: `account/deepseek-auth u004a`, `api/gateway u001`,
  `api/session-controller u002`, `credentials/authorization u005b`,
  `credentials/credentials-local u005b`, `credentials/credentials u007a`,
  `host/authentication-desktop u007a`, `host/plugin-inventory u008c`,
  `sdk/client u011b`, and `sdk/protocol u004c`.
- `vm1-api-surface` owns the principal unfinished integration surface:
  workspace controller/files, ACP, open-in-app, deepseek-account, SDK client/server,
  remote-access, job-controller, and host webserver.

## Critical verified findings

1. **`/api/remote.mux` cannot currently be hosted.** `rust/crates/host/src/lib.rs:95-99`
   mounts only `/health` and unary `/api/{*endpoint}`; `rust/crates/host/src/rpc.rs:114-123`
   explicitly rejects endpoint `remote.mux`. Meanwhile `rust/crates/api/gateway/src/units/u001/README.md:23-24`
   says HTTP admission, WebSocket upgrade, and mux socket creation are external
   connection/webserver responsibilities.

2. **Unary envelope validation diverges.** `rust/crates/host/src/rpc.rs:255-280`
   validates `type`, `rpcId`, and `method`, but not required `payload`. The oracle
   requires payload at `packages/client/connection/src/rpc-schema.ts:35-40`, and
   the completed Rust gateway does likewise at `rust/crates/api/gateway/src/unary.rs:175-180`.

3. **Credential authorization has a real runtime mismatch.** On
   `origin/devin/lane-api-model`, authorization calls
   `self.credentials.modify_record(&key, &mut mutate)` at
   `rust/crates/credentials/authorization/src/units/u005b/mod.rs:464-466`.
   The only local provider implementation explicitly returns `INVALID_CREDENTIAL`
   from that method at `rust/crates/credentials/credentials-local/src/units/u005b/mod.rs:1063-1080`
   and directs callers to provider-specific `modify_record_async` at lines 1098-1110.
   This blocks authorization commit and downstream account flows even if the crates compile.

4. **SDK client ownership overlaps implementation already present in `api-model`.**
   Ownership assigns `rust/crates/sdk/client/src/units/u011b` to `vm1-api-surface`,
   but `lane-api-model` already contains `README.md` and `mod.rs` there. This is the
   highest-priority merge-order hazard in the lane.

5. **SDK protocol vocabulary is incomplete.** The oracle declares
   `session.query.completed` at `packages/sdk/protocol/src/types.ts:199-213`; no
   corresponding type/token exists in the inspected Rust `sdk/protocol` unit. SDK server
   integration should not start on top of that omission.

6. **Host webserver is the central missing assembly unit.** `host/webserver u007c`
   is a vm1-owned placeholder, while the oracle webserver declares the key integration
   events `webserver/entry-url`, `webserver/authorize`, `webserver/request`,
   `webserver/upgrade`, and `webserver/index-inject` at
   `packages/host/webserver/src/index.ts:42-95`.

## Important inference-level risks

These are supported by cited facts but still require owner decisions or runtime tests:

- Peer/Rpc identity currently has parallel representations: bare `String` aliases in
  `dsh-core` and branded wrappers in gateway `u001`. Choose one canonical boundary before
  composing webserver/controllers.
- Rust SDK client process launch appears narrower than the TypeScript oracle (no `env`
  option or same-version manifest resolution in the inspected implementation). This may
  be intentional native simplification, but no decision evidence was found.
- ACP has no evident Rust representation of the external `@agentclientprotocol/sdk`
  schema. Hand-rolling it would be a significant wire-drift risk.
- Gateway `u001` documents externally visible parity gaps for permessage-deflate and
  binary/multipart attachments at `README.md:43-44`; these must be explicit acceptance
  or implementation requirements for webserver integration.

## Recommended integration order

The detailed machine-readable version is in `integration-order.json`.

1. Freeze ownership and adjudicate the `sdk/client u011b` overlap.
2. Stabilize foundational wire/domain seams: gateway `u001`, session-controller `u002`,
   credentials `u007a`, SDK protocol `u004c`, and canonical Peer/Rpc/event/service facades.
3. Resolve the credentials write seam (`modify_record` versus `modify_record_async`) and bind
   credential event fan-out.
4. Implement host webserver/connection transport, mount `/api/remote.mux`, and replace or
   adapt divergent host unary validation.
5. Implement remote-access `u009a` before exposing non-owner remote calls.
6. Integrate workspace/workspace-files/job/settings/terminal/remotes controllers.
7. Integrate account after credentials, authorization, and webserver/browser-flow dependencies.
8. Complete SDK protocol vocabulary, then SDK server, then validate SDK client process/stdio.
9. Integrate ACP last, after the external schema decision and core domain facades are stable.

## Validation limits

- No broad build, workspace check, or even crate-level compilation was run, in accordance
  with the resource/ownership constraints. Therefore this report does **not** prove that
  `lane-api-model` compiles.
- `vm1-api-surface` is marked running in ownership data. Its live worktree was not used as
  evidence; this report relies on the copied ownership metadata plus visible git refs.
- Validation-script `pass` status means expected evidence for the analyzed risks is present.
  It is an evidence guard, not a correctness certification.
