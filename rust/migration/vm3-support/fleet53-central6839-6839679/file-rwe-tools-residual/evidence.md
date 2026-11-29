# fleet53 file-rwe-tools-residual validation evidence

Lane: `file-rwe-tools-residual`  
Candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`  
Oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail** — production file tools now reach the model wire, but four oracle divergences remain.

## Scope and freshness

- Exact candidate source was inspected with `git show 6839679c8d6163bd9a392e397c242a1b385b661f:<path>`; no source checkout was mutated.
- Binary manifest: `/Users/devin/dsh-fleet53-runtime/build-manifest.json` names the exact candidate and `built_at` `2026-11-29T10:56:56.692688+00:00`.
- Verified hashes (see `binary-verification.txt`):
  - `dsh` sha256 `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0`
  - `dsh-gpui` sha256 `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed`
- This lane never stole `/tmp/dsh53-runtime-lock`; repeated acquisitions were busy (`lock-attempts.log`), so it did **not** launch its own process tree.
- Runtime wire evidence therefore uses exact-candidate serialized cross-lane evidence from `stop-click-cancel-residual`: lock owner pid 18931 acquired `2026-11-29T11:05:39.700881Z`, verified the exact manifest binaries at `2026-11-29T11:01:36Z`, launched `/Users/devin/dsh-fleet53-runtime/dsh-gpui` at `2026-11-29T11:05:39.702328Z`, and collected the session at `2026-11-29T11:06:12Z` before killing its tree. The extracted compact facts are in `cross-lane-runtime-wire-extraction.json`; original source artifact is fleet53 `stop-click-cancel-residual/session-events-excerpt.txt`.
- No screenshot is claimed by this lane because it did not own a GUI process; JSON/log evidence is machine-readable and sufficient for the wire defects.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| surface | result | evidence |
|---|---:|---|
| exact binary freshness | pass | hashes match exact manifest |
| exact-source static oracle comparison | pass | `candidate-rwe-excerpts.txt`, `oracle-rwe-excerpts.txt` |
| production read/write/edit wire presence | pass | runtime request/header seq 7 includes `read`, `write`, `edit` |
| write/edit escalation schema under sandbox composition | **fail** | runtime write/edit schemas omit `sandbox_permissions` and `justification` while bash includes both |
| read/write/edit system-prompt guidance | **fail** | runtime `system/message` has `sections: []` and zero content |
| durable read/write/edit presentation metadata and presenters | **fail** | static mechanical bridge loss |
| read concurrency classification | **fail** | static mechanical bridge loss |
| normal write/read/edit filesystem effects | not proven | no owned tool-turn runtime obtained |
| large-file streaming / byte cap / astral semantics | changed, not runtime-proven | production implementation is now the oracle legacy closure rather than fleet45 native implementation |
| mutation serialization / observation owner identity | changed/static-improved | exact oracle provider closure; worker agent/session identity mirror is stable per generation |

## Fixed or changed since fleet45/fleet52

### RWE-NEW-01 — file tools missing from production wire: fixed at 6839679c

Fleet52 saw production direct desktop wire tools exactly `[bash]`. At this candidate:

- `rust/apps/dsh/src/desktop.rs:168-193` obtains booted `ToolRegistry` and `LiveAgentRegistry` and passes them into `install_desktop_remote`.
- `rust/apps/dsh/src/desktop_remote.rs:751-765` converts those to `ProfileTooling` for the backend.
- `rust/apps/web/src/backend.rs:2559-2590` uses profile tooling rather than the fresh bash-only registry.
- Exact runtime `request/header` seq 7 at time `1795950359740` includes `read`, `write`, `edit`, `read_image`, `glob`, `grep`, and the rest of the production tool surface (`cross-lane-runtime-wire-extraction.json`).

### Fleet45 native implementation defects RWE-01/RWE-02/RWE-07/RWE-05: changed architecture, not blindly carried forward

The old Rust `tool-fs` module remains in source, but exact-source grep found no production references to `Operation::Read`, `Operation::Write`, `Operation::Edit`, or `FsTool::new` outside that module/tests. Production now admits and mirrors the oracle legacy packages: `@deepseek-ai/dsh-fs-local`, `@deepseek-ai/dsh-fs-sandbox`, and `@deepseek-ai/dsh-tool-fs` are marked legacy admissions in `rust/crates/boot/app-boot/src/units/u093a/inventory.rs` (excerpt lines 407-414 and 619), and base composition rows are mechanically identical to oracle `packages/bundle/base/cordis.patch.yml:298-307,551-554`. Thus the fleet45 native read-cap, astral truncation, and per-instance serialization defects are stale as direct implementation claims. End-to-end large-file behavior is not claimed because no owned file-tool runtime turn was obtained.

### RWE-06 — unstable observation owner identity: changed/static-improved, production policy still disabled

At exact candidate `node_worker.rs:2559-2670` memoizes `mirrorAgent` and session facts rather than constructing a fresh agent/session object for each call; `handleInvoke` at `node_worker.rs:6238-6257` re-resolves the live agent and reuses that mirror. This fixes the fleet52 fresh-identity mechanism. However, base production composition still has `fs-observation-policy` disabled (`oracle/cordis.patch.yml` rows 298-300), so observation-policy behavior is not a production oracle mismatch. It remains relevant only to compositions that enable that optional row.

## Confirmed residual defects

### 1. RWE-08 residual/changed, critical — write/edit do not expose the oracle sandbox-escalation wire and behave as if the mounted filesystem is nonconfining

Runtime wire facts (`cross-lane-runtime-wire-extraction.json`):

- `write` parameters properties are exactly `content`, `file_path`.
- `edit` parameters properties are exactly `file_path`, `new_string`, `old_string`, `replace_all`.
- Neither contains `sandbox_permissions` nor `justification`.
- The same request's native `bash` tool **does** contain `sandbox_permissions` and `justification`, proving sandbox escalation vocabulary is active in the deployment.

Oracle expectations:

- `packages/fs/tool-fs/src/sandbox.ts:44-50` constructs escalation modes from `ctx.fs.sandboxMode` and fails loudly if a confining fs lacks `sandboxPolicy`.
- `packages/fs/tool-fs/src/sandbox.ts:60-72` emits the two schema fields.
- `packages/fs/tool-fs/src/write.ts:84` and `packages/fs/tool-fs/src/edit.ts:98` spread those fields whenever `sandbox.escalationModes.length > 0`.
- Oracle production base mounts `@deepseek-ai/dsh-fs-sandbox` at `packages/bundle/base/cordis.patch.yml:551-554`; candidate base does the same at `rust/crates/bundle/base/oracle/cordis.patch.yml:551-554`.

Impact: write/edit cannot request or audit one-shot wider file access through the model wire, and their runtime schema diverges from oracle/bash sandbox semantics. Whether caused by `sandboxMode` being lost through the JS service boundary or by a wrong effective provider composition, the externally visible product wire is wrong.

Reproduction: inspect any first production model `request/header` in a serialized exact-candidate desktop session; compare `tools[name=write].parameters.properties` and `tools[name=edit].parameters.properties` with `tools[name=bash].parameters.properties` and oracle schema construction.

### 2. RWE-04 residual, major — read/write/edit prompt guidance still does not reach the model

Runtime exact-candidate session `system/message` seq 4 has:

```json
{"source":{"kind":"system-prompt","sections":[]},"content_count":0,"text":""}
```

Oracle guidance is explicit:

- read guidance at `packages/fs/tool-fs/src/read.ts:69-76`: use read rather than cat/sed/head/tail and use offset/limit.
- write guidance at `packages/fs/tool-fs/src/write.ts:63-72`.
- edit guidance at `packages/fs/tool-fs/src/edit.ts:77-84`.

Candidate static code now contains a plausible merge path: `composer.rs:946-1003` receives worker `promptSections` and calls `merge_worker_prompt`, while `assemble_prompt` uses `self.system_prompt.assemble(Some(self.agent.scope_key()))`. Nevertheless the exact runtime durable model input is still empty. The cross-lane stop session was an independent session on the exact candidate and had no hidden workspace prompt overlay; bash-jobs lane evidence also showed only generic identity/persona sections, not file-tool guidance.

Impact: the model is not told to prefer file tools or how to continue bounded reads, regressing tool choice and large-file behavior even though schemas exist.

### 3. RWE-03 residual, major — presentation metadata/presenters are mechanically dropped across the JS mirror, so durable meta and replay cards cannot match oracle

Oracle behavior:

- read persists `path`, `offset`, `lines`, `totalLines`, and optional `lang` in `presentationMeta` at `packages/fs/tool-fs/src/read.ts:125-132`; read-card model consumes `lang`/line metadata at `packages/client/ui-tool/src/client/tool/models/read-card-model.ts:49-118`.
- write/edit compute `diffs` in `presentationMeta` at `write.ts:104-110` and `edit.ts:114-118`; diff-card model consumes durable `diffs` at `diff-card-model.ts:102-118`.
- write/edit provide `presentCall`/`presentResult` at `write.ts:136-151` and `edit.ts:153-167`.

Candidate bridge facts at exact 6839679c:

- `node_worker.rs:2968-2988` tool capture serializes only callback id, routing key, name, description, parameters, output schema, timeout, deferLoading, and hasRender.
- `rust/crates/cordis/src/js_bridge/mod.rs:421-442` `JsToolCapture` has no presentation/presenter/concurrency fields.
- `rust/crates/core/tools/src/units/u022a/js_mirror.rs:303-316` reconstructs definitions with `presentation_meta: None`, `present_call: None`, and `present_result: None`.
- `pipeline.rs:911-919` can derive durable result metadata only when `presentation_meta` exists.

Impact: even if oracle closures compute metadata internally, the native executor cannot call it. Durable read/write/edit result meta loses `lang` and `diffs`, and GPUI/replay presentation cannot mechanically match the TypeScript oracle.

### 4. RWE-NEW-02 residual, minor — read concurrency-safety classification is dropped

Oracle read declares `isConcurrencySafe: () => true` at `packages/fs/tool-fs/src/read.ts:136-137`. The same capture/mirror omissions above leave `is_concurrency_safe: None` in `js_mirror.rs:313`. Impact is scheduling/presentation metadata fidelity rather than correctness of a single call.

## Runtime gaps / non-claims

Because the runtime lock remained occupied by other lanes, this lane did not perform the exact seven-step file mutation probe or inspect durable filesystem effects. Therefore it does **not** claim pass/fail for ordinary read/write/edit execution, large-file streaming, byte-cap continuation footers, astral truncation, or actual sandbox enforcement. Those need a later serialized probe. Static architecture makes them materially different from fleet45 (oracle legacy closures rather than dead native implementation), but runtime evidence is required before calling them fixed.

## Artifact inventory

- `binary-verification.txt` — exact manifest/hash/mtime evidence.
- `cross-lane-runtime-wire-extraction.json` — compact exact-candidate wire/system-prompt facts.
- `static-analysis.json` — machine-readable static conclusions.
- `pass-fail-matrix.json` — machine-readable matrix.
- `candidate-rwe-excerpts.txt` — exact `git show` excerpts with line numbers.
- `oracle-rwe-excerpts.txt` — oracle excerpts with line numbers.
- `commands.log`, `lock-attempts.log`, `start.timestamp`, `end.timestamp`.
- `drive_desktop_host.py` — prepared runtime probe, not executed by this lane because the lock was never acquired.

No product source was edited, committed, pushed, or branch-switched. No binaries, payload caches, node_modules, target dirs, or large runtime state were copied into artifacts.
