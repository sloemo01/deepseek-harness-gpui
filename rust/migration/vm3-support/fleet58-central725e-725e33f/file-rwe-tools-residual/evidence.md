# fleet58 validation evidence — `file-rwe-tools-residual`

Lane: `file-rwe-tools-residual`  
Candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b`  
Oracle checkout used for comparison: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/file-rwe-tools-residual`

## Verdict

**FAIL — five lane-relevant read/write/edit defects are mechanically residual at the exact candidate.** One fleet57-adjacent metadata defect is materially changed and likely fixed statically, but runtime execution could not confirm it because fleet58 model admission/turn startup currently prevents any model turn from reaching a tool call in this probe.

The lane did **not** blindly copy fleet57 conclusions. Exact-candidate static comparison was regenerated with `git show 725e33f29b3c3e336fa9aade145c7de68d95701b:<path>` and oracle files. Runtime evidence was gathered only from binaries whose hashes and mtimes exactly matched `/Users/devin/dsh-fleet58-runtime/build-manifest.json`.

## Runtime provenance

`binary-verification.json` records:

- manifest candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b`
- manifest build time: `2026-11-29T14:26:27.184922+00:00`
- `dsh` sha256: `2aa1f7631932042c4711bfa7c48a591510971c5f549df3a08cf832cda88dafcd`
- `dsh` size: `62089632`
- `dsh` mtime: `2026-11-29T14:26:26.971022+00:00`
- `dsh-gpui` sha256: `fb7cb4cc59fa7c844358fdfc349efc51b2ca603557947d4196e1d37af945eeda`
- `dsh-gpui` size: `60798768`
- `dsh-gpui` mtime: `2026-11-29T14:26:27.045220+00:00`

`runtime-source-worktree-verification.txt` records `/Users/devin/dsh-central-baea` at exactly the candidate and clean relevant payload files.

Final runtime attempt timestamps:

- lock acquired: `2026-11-29T14:50:26.090416Z`
- backend launch: `2026-11-29T14:50:26.114850Z`
- backend ready: `2026-11-29T14:50:38.200956Z`
- event collection finished: `2026-11-29T14:50:42.366019Z`
- screenshot time: none — this was a headless `desktop-host` JSON-RPC probe, not a GUI window; the reason is recorded in `runtime-evidence.jsonl`.

The shared runtime lock `/tmp/dsh58-runtime-lock` was acquired by mkdir only by the probe and released only after backend shutdown. Earlier probe-correction invocations were terminated while still waiting and never owned the lock. No other lane's lock was stolen.

## Runtime blocker / limitation

The runtime probe reached the backend, created a session, received `permission/preset`, `sandbox/mode`, `approval/policy`, `request/header`, and durable turn events, but **zero read/write/edit calls occurred**.

Exact durable facts in `runtime-rwe-durable-events.json` and `runtime-event-analysis.json`:

- `tool_event_count: 0`
- `rwe_call_count: 0`
- `rwe_result_count: 0`
- both turns end with:
  - `code: INVALID_RETRY_POLICY`
  - `message: retryPolicy: unknown key "initialDelayMs"`
- request config remained `deepseek-official` / `deepseek-flash` / `reasoningEffort: high`
- `session/selectModel` attempts for NVIDIA models returned `session/model-unavailable` (`session-select-model-response.json`)

This is a broader candidate runtime admission/model-start defect, not counted as an RWE defect. It means dynamic execution, actual durable filesystem effects, dynamic `presentationMeta` persistence, sandbox approval behavior, and card-level runtime rendering are **unproven**, not passed. The static mechanical defects below are nevertheless independent and exact.

## Positive/changed evidence

### 1. Embedded TypeScript oracle payload is exact where checked

`candidate-oracle-typescript-hashes.json` records byte-identical hashes for the checked embedded TypeScript oracle payload files and the oracle repository. This supports using direct oracle file/line comparisons without hand-waving.

### 2. `presentationMeta` capture/projection materially changed after fleet57

Exact candidate evidence:

- worker capture now records metadata presence:
  - `rust/crates/cordis/src/js_bridge/node_worker.rs:3188-3199`
  - line 3198: `hasPresentationMeta: typeof definition.output?.presentationMeta === 'function'`
- worker invokes it:
  - `rust/crates/cordis/src/js_bridge/node_worker.rs:6528-6530`
  - `return sanitizeJson(definition.output?.presentationMeta?.(args, value)) ?? null;`
- Rust mirror projects it:
  - `rust/crates/core/tools/src/units/u022a/js_mirror.rs:308-317`
- pipeline writes it to durable result metadata:
  - `rust/crates/core/tools/src/units/u022b/pipeline.rs:911-919`

Conclusion: fleet57 metadata concern is **changed/likely fixed statically**. Dynamic confirmation is blocked by the runtime turn-start failure above, so it is not claimed as runtime-proven.

### 3. Wire schemas exist for read/write/edit

`runtime-wire-schemas.json` shows model-facing tool schemas were present in the runtime request header, including escalation fields for write/edit:

- read properties: `file_path`, `limit`, `offset`
- write properties: `content`, `file_path`, `justification`, `sandbox_permissions`
- edit properties: `file_path`, `justification`, `new_string`, `old_string`, `replace_all`, `sandbox_permissions`

This is wire presence only; it does not imply execution parity.

## Counted lane defects

### RWE-03-presenters — residual: tool presenters cannot cross JS bridge

Oracle `defineTool` preserves presentation/concurrency metadata in `packages/core/tools/src/schema.ts:568-574` and `590-630`. Oracle read/write/edit presenters exist at:

- `packages/fs/tool-fs/src/read.ts:174-208`
- `packages/fs/tool-fs/src/write.ts:136-152`
- `packages/fs/tool-fs/src/edit.ts:153-168`

Exact candidate capture block `rust/crates/cordis/src/js_bridge/node_worker.rs:3188-3206` captures name/description/schema/output metadata and now `hasPresentationMeta`, but omits `presentCall`, `presentResult`, and `isConcurrencySafe`. `rust/crates/core/tools/src/units/u022a/js_mirror.rs:333-335` then hardcodes:

- `is_concurrency_safe: None`
- `present_call: None`
- `present_result: None`

Impact: host/tool presentation behavior cannot be oracle-equivalent for read/write/edit. GPUI card derivations depend on persisted metadata (`gpui-card-meta-excerpts.txt`), so absent or incomplete presentation projection is user-visible.

Classification: **residual** (not newly introduced; metadata half was fixed but presenter half remains).

### RWE-NEW-02 — residual: read concurrency safety cannot cross bridge

Oracle read declares `isConcurrencySafe` at `packages/fs/tool-fs/src/read.ts:137`. The exact candidate does not capture or reconstruct it:

- omitted from `node_worker.rs:3188-3206`
- `js_mirror.rs:333` sets `is_concurrency_safe: None`

Impact: read loses oracle scheduling/parallelism semantics. This is a mechanical mismatch independent of runtime model behavior.

Classification: **residual**.

### RWE-NEW-03 — residual transport defect: astral/UTF-16 truncation can silently drop tool results

Oracle read truncation intentionally uses UTF-16 code-unit slicing and can preserve a lone surrogate at a boundary:

- `packages/fs/tool-fs/src/read-render.ts:69-70`, `141-144`

`node-json-surrogate-proof.json` proves the exact constructed truncation case: UTF-16 unit 1999 is hex `d83d`, followed by an ASCII suffix, and JavaScript `JSON.stringify` emits escaped `\ud83d` rather than replacement characters.

Candidate worker framing writes JavaScript JSON lines but Rust parses them using strict `serde_json` and silently drops unparsable frames:

- `rust/crates/cordis/src/js_bridge/node_worker.rs:313-325`
- `serde_json::from_str::<Value>(trimmed).ok()`
- `let Some(frame) = frame else { continue; };`

The vendored serde excerpt (`serde-json-surrogate-excerpt.txt`) states UTF-8 strings require paired surrogates and error otherwise.

Impact: a read result containing a boundary lone surrogate can be dropped without an error frame or durable failure, causing lost tool responses/hangs rather than oracle-visible truncated content. This was not runtime-reproduced because no tool calls occurred, but the mechanism is exact and cross-language.

Classification: **residual transport defect**.

### RWE-NEW-05 — residual: tool error identity/model-facing text is not oracle-preserved except special sandbox rejection

Oracle pipeline preserves structured error identity/message/name/code in `packages/core/tools/src/pipeline.ts:669-738`. Oracle filesystem sandbox mapping preserves structured `FS_SANDBOX_DENIED` while rendering `[sandbox: file access denied under <mode> mode]` plus escalation hint in `packages/fs/tool-fs/src/sandbox.ts:117-145`.

Candidate worker wire error serializes only kind/message/stack/specifier:

- `rust/crates/cordis/src/js_bridge/node_worker.rs:7486-7495`

Candidate host wraps invocation failure as transport:

- `rust/crates/cordis/src/js_bridge/node_worker.rs:1042-1044`
- message becomes `tool invocation failed: ...`
- displayed through `rust/crates/cordis/src/js_bridge/mod.rs:242-243` as `JS bridge transport error: ...`

A narrow new special case preserves only sandbox escalation rejection:

- `node_worker.rs:6597-6601`
- `js_mirror.rs:274-276`

Impact: invalid argument errors, filesystem errors, and ordinary tool failures lose oracle error `name`/`code` and receive transport-wrapped model-facing text. Typed sandbox rejection is improved but the general oracle contract remains broken.

Classification: **residual/changed narrowly, not fixed**.

### RWE-04 — residual and runtime-confirmed: read/write/edit system prompt guidance absent in desktop composition

Oracle read/write/edit guidance exists at:

- `packages/fs/tool-fs/src/read.ts:69-76`
- `packages/fs/tool-fs/src/write.ts:63-72`
- `packages/fs/tool-fs/src/edit.ts:77-84`

Candidate desktop composition strips the booted profile down to tools/agents/commands/approval/event broker/provider settings and does not carry `systemPrompt` or `js_bridge`:

- `rust/apps/dsh/src/desktop.rs:192-226`

The full-profile system prompt attach branch exists only in `open_with_profile` when a profile is supplied:

- `rust/apps/web/src/backend.rs:2708-2710`

But `open_with_options` passes no profile:

- `rust/apps/web/src/backend.rs:2467-2472`

Runtime confirms the externally visible result: the first durable `system/message` in the final probe has `content_count: 0`, `sections: []`, `text_length: 0`, and no read/write/edit guidance. See `runtime-event-analysis.json` and `runtime-rwe-durable-events.json`.

Impact: the model does not receive oracle filesystem-tool usage guidance. This directly affects correct use of read/write/edit and durable behavioral parity.

Classification: **residual, runtime-confirmed**.

## Adjacent evidence not counted in lane defect count

`apply-patch-preset-drift.txt` records the Rust standard preset exposing `applyPatch: true` while oracle exposes `applyPatch: false`. This is adjacent file-writing behavior, but not one of the direct read/write/edit residual defects counted here.

The runtime `INVALID_RETRY_POLICY` and NVIDIA `session/model-unavailable` issues are broader model admission/startup defects. They are documented as runtime blockers but not counted as RWE defects.

## Dynamic matrix status

Because the runtime produced zero tool invocations, these items are explicitly **not proven** rather than passed:

- write invalid-argument error shape
- outside-workspace denial and approval retry behavior
- write/read/edit durable file effects
- actual persisted `result.meta` values for read/write/edit
- capped-read footer/text shape
- big-read `FS_TOO_LARGE` shape
- astral truncation transport failure in vivo
- native/GPUI read/diff card rendering from real events

## Artifact index

Key machine-readable artifacts:

- `result.json` — final lane verdict and defect count
- `pass-fail-matrix.json` — matrix of fixed/residual/unproven rows
- `static-analysis.json` — exact mechanical static findings
- `runtime-postprocess.json` — postprocessed final runtime facts
- `runtime-wire-schemas.json` — extracted read/write/edit wire schemas
- `runtime-event-analysis.json` — final event analysis
- `runtime-rwe-durable-events.json` — durable final event subset
- `runtime-deepseek-failure-durable-events.json` — first reproduction of `INVALID_RETRY_POLICY`
- `binary-verification.json` — exact runtime binary/manifest verification
- `commands.log` — exact command/timestamp audit
- `host.stderr.log` — retained redacted host log; URL token redacted

No binaries, node_modules, target directories, extracted payload caches, or large isolated-home runtime state were copied into this artifact directory.
