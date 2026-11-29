# fleet55 file read/write/edit validation — central `973e2052`

Lane: `file-rwe-tools-residual`  
Exact candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb` (`gpui-rust-rewrite` snapshot, commit time `2026-11-29T04:09:52-08:00`)  
TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Validation type: read-only evidence collection. No product source was edited, committed, pushed, branch-switched, or PRed.

## Binary/runtime provenance

`binary-verification.json` is exact and fresh:

- manifest: `/Users/devin/dsh-fleet55-runtime/build-manifest.json`
- manifest candidate: exact match `973e20525b92dc7cd03d9f693c4dac30531dc9eb`
- binary build time: `2026-11-29T12:16:25.255056+00:00`
- verification time: `2026-11-29T12:19:24.702918Z`
- `dsh` sha256 `df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b`, size 60,532,864, exact manifest match
- `dsh-gpui` sha256 `4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a`, size 60,422,256, exact manifest match
- runtime source worktree `/Users/devin/dsh-central-baea` was exactly the candidate when verified

Exact wire/system-prompt evidence was extracted from the serialized `bash-jobs-lifecycle-residual` desktop-host run, not from an old binary: launch `2026-11-29T12:18:30.573552Z`, ready `2026-11-29T12:18:45.195614Z`, finish `2026-11-29T12:19:02.440527Z`. The extraction is `cross-lane-runtime-wire-extraction.json`. That run's first events include the post-fleet54 live `permission/preset` (`workspace-write`), `sandbox/mode` (`workspace-write`), and `approval/policy` (`ask`) rows, so the sandbox surface is especially relevant at this candidate.

This lane's own serialized execution probe completed with exact binary/runtime contact. It waited for other lanes without stealing the lock, acquired `/tmp/dsh55-runtime-lock` at `2026-11-29T12:40:12.842014Z`, launched exact manifest `dsh` at `2026-11-29T12:40:12.848407Z`, reached control readiness at `2026-11-29T12:40:27.159134Z`, completed collection at `2026-11-29T12:45:40.691438Z`, shut down with return code 0, killed its process tree, removed only its temp tree, and released the lock. There is no screenshot because this was a headless desktop-host RPC probe (`screenshot_at:null`). The raw duplicate polling pages were compacted after extraction; complete final durable RWE rows are in `runtime-rwe-durable-events.json`, the final page is `session-events-final-response.json`, and the analysis is `runtime-summary.json` / `runtime-event-analysis.json`.

## Owned runtime results at exact candidate

The exact runtime wire again shows `write` only `content,file_path`, `edit` only `file_path,new_string,old_string,replace_all`, while `bash` has `sandbox_permissions` and `justification`. The first system message is empty (`content_count:0`, `sections:[]`, `text_length:0`). All nine RWE `tool/result` rows have `meta:null` (`runtime-summary.json`).

Tool execution results:

- `write probe.py` seq 16 failed at seq 17: `JS bridge transport error: tool invocation failed: this.ctx.sandboxPolicy.resolve is not a function`.
- `edit probe.py` seq 26 failed identically at seq 27.
- overwrite `write probe.py` seq 31 failed identically at seq 32.
- `probe.py` did not exist afterwards (`probe_file_exists:false`), so subsequent reads correctly reported not found; no write/edit durable filesystem effect occurred.
- Existing-file reads do execute: `capped.txt` succeeded and ended with exact oracle footer `(Output capped. Showing lines 1-1248. Use offset=1249 to continue.)`; `big.txt` (10 MiB + 1 byte) succeeded with `(Showing lines 1-1 of 1310721. Use offset=2 to continue.)` and no `FS_TOO_LARGE` failure.
- `astral.txt` was called at seq 51 and returned only after the bridge timeout at seq 53: `node worker timed out after 300s during invoke`, exactly matching the static lone-surrogate transport proof below.
- The outside-workspace write also hit the same `sandboxPolicy.resolve` failure before policy enforcement; the outside file did not exist afterwards. This proves fail-closed behavior in practice but does not validate the oracle's intended workspace-write denial path.

### RWE-NEW-04 — new/residual post-fleet54 execution regression: `sandboxPolicy` is an empty object inside the legacy JS worker, so write/edit cannot execute

Oracle write/edit call `sandbox.resolvePolicy` (`packages/fs/tool-fs/src/write.ts:118`, `edit.ts:124`); the sandbox helper requires `ctx.sandboxPolicy` when the mounted filesystem confines (`packages/fs/tool-fs/src/sandbox.ts:44-72`). Oracle `fs-sandbox` explicitly requires that service (`packages/fs/fs-sandbox/src/index.ts:56-67`). Exact candidate native composition does provide a Rust `sandboxPolicy` service (`rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:323`), but the legacy JS bridge context lookup has no method-bearing projection for it: exact candidate `rust/crates/cordis/src/js_bridge/node_worker.rs:5237-5247` returns live projections first, then sanitized data, and finally `{}` merely because the name is present in `serviceNames`. `sandboxPolicy` therefore exists but `.resolve` is not a function. Runtime confirms every write/edit fails before any filesystem mutation. This is distinct from the missing escalation schema: fixing the model-visible schema alone would not make write/edit work. Classification: **new post-fleet54 residual/runtime defect** (fleet54 ordinary write/edit execution succeeded; the exact regression point is within post-fleet54 service/preset work, not proven more narrowly here).

## Mechanical oracle comparison

### Production composition remains the oracle legacy-plugin path

Exact candidate `rust/crates/bundle/base/oracle/cordis.patch.yml:302-306` includes `@deepseek-ai/dsh-tool-fs` and `:551-554` includes `@deepseek-ai/dsh-fs-sandbox`, matching oracle `packages/bundle/base/cordis.patch.yml:302-306` and `:551-554`. Exact candidate inventory rows `rust/crates/boot/app-boot/src/units/u093a/inventory.rs:403-413` and `:619-621` are still legacy admissions. Cross-lane host log line 317 confirms `fs-sandbox` ran as a legacy module. Thus production read/write/edit execution is through captured oracle JS closures mirrored into Rust, not through the fleet45 native modules.

`candidate-vs-fleet54-file-hashes.json` shows every decisive fleet54 file in this lane is byte-identical at `973e2052`: base composition, inventory, JS worker/capture structs, mirror, pipeline, prompt composer, and GPUI read/diff card derivations. Any fleet54 conclusion depending only on those files is mechanically unchanged unless new runtime evidence contradicts it.

## Findings

### RWE-NEW-01 / fleet45 RWE-08 — residual: write/edit sandbox escalation schema is absent

Oracle expectation:

- `packages/fs/tool-fs/src/write.ts:84` spreads `sandbox.schemaFields()` when escalation modes exist.
- `packages/fs/tool-fs/src/edit.ts:98` does the same.
- `packages/fs/tool-fs/src/sandbox.ts:44-72` defines `sandbox_permissions` plus `justification` from the confining backend.

Exact candidate runtime facts (`cross-lane-runtime-wire-extraction.json`):

- `write` properties: only `content,file_path`; no `sandbox_permissions`, no `justification`.
- `edit` properties: only `file_path,new_string,old_string,replace_all`; no `sandbox_permissions`, no `justification`.
- `bash` in the same header has both escalation fields, and the session is explicitly `workspace-write` with `approval/policy=ask`.

Reproduction: start any ordinary production standard session with the exact binary and inspect the first durable `request/header` tools array. Compare the `write`/`edit` parameter properties with `bash`.

Impact: even if execution-policy plumbing exists, the model is not told the one-shot escalation protocol for file mutations. This is the same externally visible seam as fleet45 RWE-08, but through the current legacy-bridge architecture. Classification: **residual**, unchanged from fleet54.

### RWE-04 — residual: read/write/edit system-prompt guidance does not reach the durable/model-facing prompt

Oracle expectation:

- `packages/fs/tool-fs/src/read.ts:69-76` — use `read`, not shell cat/sed/head/tail; use offset/limit.
- `packages/fs/tool-fs/src/write.ts:63-72` — read before overwriting and prefer edit for targeted changes.
- `packages/fs/tool-fs/src/edit.ts:77-84` — read before editing.

Exact runtime fact: first durable `system/message` seq 7 has `content_count:0`, `sections:[]`, zero text, and none of the read/write/edit guidance (`cross-lane-runtime-wire-extraction.json`).

Candidate plumbing exists: worker pre-step assembly at exact candidate `rust/crates/cordis/src/js_bridge/node_worker.rs:7190-7219`, native merge at `rust/crates/api/session-controller/src/units/u002/composer.rs:950` and `:1045-1096`. The empty runtime result is therefore a behavioral mismatch, not absence of design. Classification: **residual**, unchanged from fleet54.

### RWE-03 — residual: presentation metadata and presenter facets are mechanically dropped before durable results

Oracle expectation:

- read `presentationMeta`: `packages/fs/tool-fs/src/read.ts:122-134` persists `path`, `offset`, structured `lines`, `totalLines`, and optional `lang`.
- write `presentationMeta`: `packages/fs/tool-fs/src/write.ts:104-110` persists operation/path/diffs.
- edit `presentationMeta`: `packages/fs/tool-fs/src/edit.ts:114-118` persists path/diffs.
- `defineTool` preserves those callbacks at `packages/core/tools/src/schema.ts:568-574,590-594`; presenters and concurrency are preserved at `:614-630`.

Exact candidate chain:

1. JS capture `rust/crates/cordis/src/js_bridge/node_worker.rs:3131-3142` serializes only callback/routing/name/description/parameters/output schema/timeout/deferLoading/hasRender. It omits `output.presentationMeta`, `presentCall`, `presentResult`, and `isConcurrencySafe`.
2. Rust capture struct `rust/crates/cordis/src/js_bridge/mod.rs:421-442` has no corresponding fields.
3. Native mirror `rust/crates/core/tools/src/units/u022a/js_mirror.rs:296-313` hardcodes `presentation_meta: None`, `is_concurrency_safe: None`, `present_call: None`, and `present_result: None`.
4. Durable pipeline `rust/crates/core/tools/src/units/u022b/pipeline.rs:909-919` writes `result.meta` only when `presentation_meta` exists.

This is mechanical, not speculative: oracle metadata cannot cross the boundary. GPUI read/diff derivations require it: `rust/crates/client/ui-tool/src/units/u127a/cards.rs:153-225,276-330` and `rust/crates/client/ui-tool/src/units/u127b/cards.rs:73-127`; oracle equivalents are `read-card-model.ts:49-118` and `diff-card-model.ts:102-118`.

Impact: replay-safe read cards cannot derive structured lines/lang; edit loses applied diff cards; write is only partially masked by argument fallback. Classification: **residual**, unchanged from fleet54.

### RWE-NEW-02 — residual: read concurrency classification is dropped

Oracle `packages/fs/tool-fs/src/read.ts:137` declares `isConcurrencySafe: () => true`; `defineTool` preserves it at `packages/core/tools/src/schema.ts:626-630`. The same capture/mirror chain above omits it and hardcodes native `is_concurrency_safe: None`. Mirrored reads therefore cannot carry oracle concurrency-safe classification into native scheduling. Classification: **residual**, unchanged from fleet54.

### RWE-ADJ-01 — residual adjacent wire drift: candidate standard preset exposes `apply_patch` contrary to oracle configuration

Exact candidate `rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:27-30` sets `applyPatch: true`; oracle `packages/bundle/web-app/presets/standard.patch.yml:27-31` sets `applyPatch: false` with the explicit comment that false drops `apply_patch` beside edit. Runtime wire confirms `apply_patch` is exposed in a standard session. This is adjacent to the edit/write mutation surface rather than one of the three named RWE tools, but it is a mechanical oracle wire mismatch in the same producer configuration. Classification: **residual from fleet54** (the same candidate value existed there), newly reported by this lane.

### RWE-NEW-03 — residual/new bridge defect: oracle astral-boundary read output cannot cross the JS/Rust JSON transport

Oracle read rendering intentionally truncates by UTF-16 `length`/`substring` (`packages/fs/tool-fs/src/read-render.ts:69-70`) and explicitly preserves lone surrogates (`:141-144`). For a line whose 2000th UTF-16 unit is the high surrogate of an astral character, the correct oracle result contains that lone high surrogate plus the truncation suffix. The candidate worker serializes every successful bridge response with JavaScript `JSON.stringify` at exact candidate `rust/crates/cordis/src/js_bridge/node_worker.rs:7322`; JavaScript emits a lone surrogate as an escaped `\ud800` sequence. The candidate Rust reader parses each worker frame with `serde_json::from_str::<Value>(trimmed).ok()` and silently drops unparsable frames at exact candidate `node_worker.rs:303-315`. Exact locked dependency `serde_json` 1.0.154 rejects lone leading surrogates (`rust/Cargo.lock:11992-11994`; registry source `serde_json-1.0.154/src/error.rs:298,378-379`, test expectation `tests/test.rs:1095`). Consequently the response frame is not merely lossy: it is dropped, the pending invocation never receives it, and the call can only end through timeout/worker retirement. This is distinct from fleet45's native truncation defect: the oracle closure computes the documented string, but the migration transport cannot represent it. Classification: **new residual transport defect at the current architecture**, statically proven; runtime confirmation blocked by shared-lock contention (see runtime summary).

## Fleet45 overlap classification

| fleet45 item | fleet55 classification | reason |
|---|---|---|
| RWE-08 sandbox escalation/policy seam | **residual and worsened** as RWE-NEW-01 plus RWE-NEW-04 | exact runtime wire still omits escalation fields, and every write/edit now fails because `ctx.sandboxPolicy` is a methodless empty object inside the JS worker |
| RWE-01 large-file streaming | **externally fixed** | exact runtime read of 10 MiB + 1 byte succeeded with line-window continuation and no `FS_TOO_LARGE` |
| RWE-02 byte-cap footer | **externally fixed** | exact runtime capped read ended `(Output capped. Showing lines 1-1248. Use offset=1249 to continue.)` |
| RWE-03 metadata omission | **residual with changed mechanism** | fleet45 omitted selected fields; current bridge drops all presentation metadata mechanically |
| RWE-04 prompt guidance | **residual** | exact runtime first system message remains empty |
| RWE-05 per-call mutation serialization | **stale architecture / not a current production proof** | production is now the oracle `SandboxedFileSystem`/`LocalFileSystem` legacy service path (`fs-sandbox/src/index.ts:47-67`, `fs-local/src/index.ts:108-146`), not per-call native providers; no concurrent mutation race proof was needed for the defects above |
| RWE-06 observation owner identity | **stale architecture / not a current production proof** | candidate and oracle both carry the observation-policy row disabled; the old native agent-id implementation is not the production path |
| RWE-07 astral truncation | **residual with changed mechanism** as RWE-NEW-03 | oracle JS computes the documented lone-surrogate boundary string, but exact candidate `serde_json` frame parsing rejects and silently drops the bridge response |

## Artifact index

- `binary-verification.json` — exact manifest/binary hashes, sizes, mtimes, build time, verification time.
- `candidate-vs-fleet54-file-hashes.json` — byte identity/drift comparison for decisive files.
- `cross-lane-runtime-wire-extraction.json` — exact-candidate first wire/system facts from a serialized runtime lane.
- `cross-lane-host-log-excerpt.txt` — legacy fs-sandbox and permission-composition log lines.
- `static-analysis.json` — mechanical exact candidate/oracle chain.
- `candidate-rwe-excerpts.txt`, `oracle-rwe-excerpts.txt` — line-numbered source excerpts.
- `runtime_probe.py` — exact owned probe implementation.
- `runtime-evidence.jsonl` (compacted), `runtime-summary.json`, `runtime-event-analysis.json`, `runtime-rwe-durable-events.json`, session response JSON — completed serialized runtime evidence.
- `pass-fail-matrix.json`, `result.json`, `commands.log` — machine-readable verdicts and command provenance.

No binaries, node_modules, payload caches, target directories, or large runtime state are copied. Screenshots are not applicable because this lane uses the serialized headless desktop-host RPC surface rather than driving a GPUI window.
