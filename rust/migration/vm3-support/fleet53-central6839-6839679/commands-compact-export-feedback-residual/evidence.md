# fleet53 lane: commands/compact/export/feedback residual validation

- Lane: `commands-compact-export-feedback-residual`
- Central candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`
- TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Generated: `2026-11-29T11:11:20Z`
- Verdict: **fail — 8 open defects**
- Runtime: exact manifest binary used; no stale binary used.

## Runtime freshness and serialization

The manifest `/Users/devin/dsh-fleet53-runtime/build-manifest.json` names candidate `6839679c8d6163bd9a392e397c242a1b385b661f` and was built at `2026-11-29T10:56:56.692688+00:00`. The executed binary `/Users/devin/dsh-fleet53-runtime/dsh` matched the manifest sha256 exactly:

- expected/actual sha256: `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0`
- size: `59119360` bytes
- mtime epoch: `1795949816.4489248`
- launch: `2026-11-29T11:07:41.134882Z`
- ready: `2026-11-29T11:07:55.904348Z`
- measurement finish: `2026-11-29T11:07:56.029326Z`
- shutdown returncode: `0`

The lane waited for `/tmp/dsh53-runtime-lock`, acquired it at `2026-11-29T11:07:41Z`, wrote owner/pid, ran the whole measurement, killed/cleaned the process tree, and released at `2026-11-29T11:07:58Z` (`lock.log`). Temporary isolated home/workspace/payload state was deleted by `validate_runtime.py`; only small logs/JSON were copied.

## Fresh runtime observations

`session/create` returned HTTP `200`. Every exact GPUI-shaped unary `commands/execute` probe returned **HTTP 404** with null result:

| probe | status | oracle expectation |
|---|---:|---|
| `/compact` | 404 | fresh session success `No compactable history yet.` |
| `/export` | 404 | success `Session log download requested.` |
| `/export anywhere` | 404 | error `The Web /export command does not accept a path.` |
| blank `/feedback` | 404 | usage error |
| `/feedback fleet53 validation feedback` | 404 | success plus durable `feedback/record` |
| unmatched command | 404 | host admission `undefined`; surface `unknown or malformed command` |

No `command/run`, `command/done`, or feedback events were appended (`runtime-command-analysis.json`).

With the private desktop credential as `dsh-desktop-session`, both HEAD and GET `/api/session.export?...includeDescendants=true` returned **401 Unauthorized**. With an independently minted ordinary browser owner cookie, both HEAD and GET reached the route but returned **500 Internal Server Error**; GET body prefix was exactly `session log export failed to read the stored log`, with no ZIP magic/entries (`authenticated-export-archive-observation.json`).

## Exact-candidate static findings

1. `rust/apps/dsh-gpui/src/remote.rs:350-394` calls unary endpoint `commands/execute`; oracle client likewise calls `remote.commands.execute` (`packages/api/session-controller/src/client/sessions/session.ts:414-418`). Exact-candidate production backend registers only `commands/list` (`rust/apps/web/src/backend.rs:5405-5418`), and `git grep` found zero `commands/execute` matches in the production backend/router files. `desktop_remote.rs:822-842` derives external routes from dispatcher inventory, so the method is not externally composed.
2. The captured legacy command mirror still invokes JavaScript handlers with identity-only hollow `agent/session` objects (`rust/crates/interaction/commands/src/units/u007c/js_mirror.rs:63-92`). Oracle compact requires a real agent for `ctx.compaction.compactNow`, while feedback requires `invocation.agent.session.append`.
3. GPUI `execute_command_line` still drops the boolean success result and handles only errors (`rust/apps/dsh-gpui/src/main.rs:12295-12316`), so unmatched admission would remain invisible even if transport were restored. The correct `admit_outcome` helper exists in `rust/crates/client/ui-commands/src/units/u144b/surface.rs:601-623` but is not used by this path.
4. GPUI has zero `command/executed` and zero `session.export` matches; it lacks the oracle `/export` success hook (`packages/session-query/session-log-export/src/client/index.ts:62-84`) and HEAD/download controller (`client/controller.ts:113-126`).
5. GPUI’s menu item still writes fixed `$HOME/Downloads/dsh-session-log.json` (`rust/apps/dsh-gpui/src/main.rs:20353-20367`) instead of the oracle ZIP flow.
6. The web compatibility bridge still serializes complete responses through `await response.arrayBuffer()`/base64 (`rust/crates/cordis/src/js_bridge/node_worker.rs:4488-4512,6320-6352`), not the oracle bounded streaming archive. The native Rust archive remains non-oracle (`session.v2.jsonl`, version 2, in-memory stored ZIP) but is supporting/dead-path evidence rather than the primary active-route failure.
7. No production composition of `DesktopAuthenticationProvider` was found in `rust/apps/dsh/src/desktop.rs`, `desktop_remote.rs`, or `runtime_boot.rs`; oracle desktop-host explicitly composes it (`apps/desktop-host/src/index.ts:150-170`; `packages/host/authentication-desktop/src/index.ts:23-41`).

## Oracle source parity note

Relevant TypeScript oracle implementation files embedded in the candidate repository are byte-identical to the oracle checkout (`candidate-typescript-oracle-file-comparison.json`). Therefore failures are Rust/GPUI composition, transport, projection, and bridge behavior—not TypeScript source drift.

## fleet45 overlap classification

- **New:** CEF53-01 missing `commands/execute` route (fleet45 reached an implementation/unsupported fallback; now the production endpoint is absent).
- **Residual/changed mechanism:** CEF53-02 compact failure and CEF53-03 feedback failure. Fleet45’s exact unsupported/wrong-event runtime observations are stale because execution cannot reach them, but user-visible compact/feedback contracts remain broken and latent mirror defects persist.
- **Residual:** CEF53-04 unmatched admission dropped, CEF53-05 no export success hook, CEF53-06 fixed JSON download, CEF53-08 desktop-cookie 401.
- **Residual/changed active implementation:** CEF53-07 archive/export failure. Fleet45’s inactive-native-archive evidence is stale/superseded by the hybrid TypeScript route, but exact runtime now proves authenticated archive generation still fails and the bridge is not streaming-equivalent.

## Artifact index

- `defects.json` — eight exact defects with reproduction and oracle/candidate refs
- `pass-fail-matrix.json` — machine-readable matrix
- `runtime-summary.json`, `runtime-command-analysis.json`, `runtime-evidence.jsonl`
- `cef53-*-response.json`, `session-create-response.json`
- `export-route-observation.json`, `authenticated-export-archive-observation.json`
- `static-analysis.json`, `candidate-typescript-oracle-file-comparison.json`, blob comparisons
- `excerpts/` — small exact-candidate/oracle source excerpts
- `validate_runtime.py`, `run_when_lock_free.sh`, `commands.log`, `lock.log`, small host logs
