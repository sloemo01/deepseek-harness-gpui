# fleet54 file read/write/edit validation — central `4e9cc501`

Lane: `file-rwe-tools-residual`  
Candidate commit: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`  
Oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Validation type: read-only evidence collection. No product source was edited, committed, pushed, or branch-switched.

## Binary/runtime provenance

`binary-verification.json` records the exact manifest facts:

- runtime manifest: `/Users/devin/dsh-fleet54-runtime/build-manifest.json`
- manifest candidate commit: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`
- binary build time: `2026-11-29T11:33:17.537254+00:00`
- `dsh` sha256: `694fafc98efc8008d6109e12cfacbee27c808d8d3ca8ed21ce19aa149c188c58`
- `dsh-gpui` sha256: `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0`
- runtime source worktree `/Users/devin/dsh-central-baea` was at the exact candidate when checked

Exact cross-lane runtime evidence was reused from `stop-click-cancel-residual` (`cross-lane-runtime-wire-extraction.json`). That lane held `/tmp/dsh54-runtime-lock` from `2026-11-29T11:38:02.009213Z` to `2026-11-29T11:38:37.248501Z`; its launch was `2026-11-29T11:38:02.011793Z` and collection `2026-11-29T11:38:36.014737Z`. This lane's own serialized desktop-host probe is recorded separately in `runtime_probe.py`, `lock-attempts.log`, and runtime JSON/logs when completed. No lock was stolen.

## Mechanical oracle comparison

### Production composition is the oracle legacy plugin path

Exact candidate `rust/crates/bundle/base/oracle/cordis.patch.yml:302-306` injects `@deepseek-ai/dsh-tool-fs` with `activation: auto` and `mode: runtime`, matching oracle `packages/bundle/base/cordis.patch.yml:302-306`. Exact candidate `:551-554` injects `@deepseek-ai/dsh-fs-sandbox`, matching oracle `:551-554`.

The old fleet45 native modules are still inventory rows (`rust/crates/boot/app-boot/src/units/u093a/inventory.rs:403-405`, `:411-413`, `:619-621`), but production read/write/edit execute through the captured oracle legacy JS closures. Therefore direct fleet45 implementation defects are stale-architecture claims rather than current production proof until reproduced through the bridge.

## Findings

### Fixed: production read/write/edit wire presence

Cross-lane exact-candidate runtime `request/header` seq 7 advertises 42 tools, including `read`, `write`, and `edit` (`cross-lane-runtime-wire-extraction.json:22-112`). This confirms the fleet53 fixed presence verdict remains fixed at `4e9cc501`.

### Residual defect RWE-NEW-01 — write/edit sandbox escalation schema is absent

Oracle expectation:

- `packages/fs/tool-fs/src/write.ts:84` appends `sandbox.schemaFields()` when escalation modes exist.
- `packages/fs/tool-fs/src/edit.ts:98` does the same.
- `packages/fs/tool-fs/src/sandbox.ts:44-72` enables escalation modes and defines `sandbox_permissions` plus `justification`.

Exact runtime wire facts:

- `write` properties are only `content,file_path`; no `sandbox_permissions` or `justification`.
- `edit` properties are only `file_path,new_string,old_string,replace_all`; no `sandbox_permissions` or `justification`.
- `bash` in the same header does have both escalation fields, proving the sandbox capability/modes exist in this deployment.

Reproduction: create any ordinary production session with the exact binary and inspect the first `request/header` tools array; compare `write`/`edit` properties with `bash`. This is externally visible without needing a denied file operation.

Impact: the model is not told that write/edit can request one-shot escalation. Even if execution policy plumbing exists, the oracle wire contract is absent and the model cannot use the escalation protocol for these tools.

Classification: residual from fleet53; unchanged at `4e9cc501`.

### Residual defect RWE-04 — read/write/edit system-prompt guidance does not reach the durable/model-facing prompt

Oracle expectation:

- `packages/fs/tool-fs/src/read.ts:69-76`: dynamic guidance says to use `read`, not shell cat/sed/head/tail, and use offset/limit.
- `packages/fs/tool-fs/src/write.ts:63-72`: read before overwriting and prefer edit for targeted changes.
- `packages/fs/tool-fs/src/edit.ts:77-84`: read before editing; old_string/new_string literal semantics; prefer enough context.

Exact runtime fact: first durable `system/message` seq 4 has `content_count: 0`, `sections: []`, empty text, and no read/write/edit guidance (`cross-lane-runtime-wire-extraction.json:12-21`).

Candidate plumbing exists: worker pre-step assembles prompt sections at exact candidate `rust/crates/cordis/src/js_bridge/node_worker.rs:7191-7201` and returns them at `:7219`; native merge machinery is `rust/crates/api/session-controller/src/units/u002/composer.rs:950` and `:1045-1096`. The presence of that plumbing makes the empty runtime result a behavioral mismatch, not merely a missing-design observation. The defect is broader than file tools, but it necessarily means the oracle RWE guidance did not reach the model.

Classification: residual from fleet53; still residual despite post-fleet53 prompt/readiness changes.

### Residual defect RWE-03 — presentation metadata and presenters are mechanically dropped

Oracle expectation:

- read `presentationMeta`: `packages/fs/tool-fs/src/read.ts:125-132` stores `path`, `offset`, structured `lines`, `totalLines`, `lang`.
- write `presentationMeta`: `packages/fs/tool-fs/src/write.ts:104-110` stores operation/path/diffs.
- edit `presentationMeta`: `packages/fs/tool-fs/src/edit.ts:114-118` stores path/diffs.
- write presenters: `packages/fs/tool-fs/src/write.ts:136-151`; edit presenters: `packages/fs/tool-fs/src/edit.ts:153-167`.
- oracle schema wrapper preserves these callbacks at `packages/core/tools/src/schema.ts:590-594` and `:614-629`.

Exact candidate chain:

1. JS worker capture at `rust/crates/cordis/src/js_bridge/node_worker.rs:3132-3142` serializes only callback/routing/name/description/parameters/output schema/timeout/deferLoading/hasRender. It does not serialize `output.presentationMeta`, `presentCall`, `presentResult`, or `isConcurrencySafe`.
2. Rust capture struct `rust/crates/cordis/src/js_bridge/mod.rs:421-442` likewise has no field for those facets.
3. Native reconstruction `rust/crates/core/tools/src/units/u022a/js_mirror.rs:296-313` hardcodes `presentation_meta: None`, `is_concurrency_safe: None`, `present_call: None`, and `present_result: None`.
4. Durable pipeline `rust/crates/core/tools/src/units/u022b/pipeline.rs:909-919` writes `result.meta` only when `presentation_meta` exists.

`js_mirror.rs` and `pipeline.rs` are byte-identical to fleet53 (`candidate-vs-fleet53-file-hashes.json`). This is therefore not a speculative gap; the oracle metadata cannot cross the boundary.

Presentation impact is mechanically anchored by oracle card derivations:

- read cards require valid persisted metadata (`packages/client/ui-tool/src/client/tool/models/read-card-model.ts:49-118`).
- applied write/edit diff cards use persisted `meta.diffs` (`packages/client/ui-tool/src/client/tool/models/diff-card-model.ts:102-118`).

Candidate GPUI has analogous validation/derivation in `rust/crates/client/ui-tool/src/units/u127a/cards.rs:153-225` and `u127b/cards.rs:73-127`.

Reproduction: run any successful read/edit/write through the production legacy path and inspect durable `tool/result`; `meta` is necessarily absent even though the oracle executor produced it. A read card cannot derive because required metadata never persists; edit result diff presentation loses applied metadata; write is only partially masked by argument fallback.

Classification: residual from fleet53; unchanged at `4e9cc501`.

### Residual defect RWE-NEW-02 — read concurrency classification is dropped

Oracle `read.ts:137` declares `isConcurrencySafe: () => true`. The same capture/mirror chain above omits the callback and hardcodes native `is_concurrency_safe: None`. Consequently mirrored reads cannot carry the oracle concurrency-safe classification into native scheduling. Write/edit mutations do not have the same oracle exemption, so the defect is read-specific.

Classification: residual from fleet53; unchanged at `4e9cc501`.

## Fleet45 overlap classification

- `RWE-01` cap drift: **stale architecture / not current proof**. Production now executes oracle legacy closures; no owned runtime read result yet proves cap behavior at `4e9cc501`.
- `RWE-02` astral truncation drift: **stale architecture / not current proof**.
- `RWE-07` large-file streaming drift: **stale architecture / not current proof**.
- `RWE-05` mutation serialization/observation mismatch: **stale architecture / not current proof** for execution; ordinary mutation filesystem effects remain runtime-unproven unless the owned probe completed.
- `RWE-06` observation owner identity confusion: **changed/static improvement**. `mirrorAgent` is memoized in exact candidate `node_worker.rs`, while the production fs observation-policy row remains disabled in candidate and oracle. No direct runtime proof was collected in this lane.

## Runtime status for this lane

An exact-candidate desktop-host probe was prepared at `runtime_probe.py`. It verifies binary hashes, waits without launching any process, acquires `/tmp/dsh54-runtime-lock` only by atomic `mkdir` in a sub-minute gap, writes owner/pid, creates isolated `probe.py`, `capped.txt`, and a >10 MiB `big.txt` fixture, launches exactly `/Users/devin/dsh-fleet54-runtime/dsh desktop-host /Users/devin/dsh-central-baea <isolated-project>`, then uses `session/create`, `session/prompt`, and `session/events`. The requested sequence is write → read → edit → overwrite-write → ranged read → capped read → large-file read. It analyzes tool calls/results/meta, first system prompt, wire schema fields, and final filesystem content, then deletes only its own temporary tree.

`runtime-summary.json` is blocked-no-launch: the lock was owned by other lanes throughout the bounded wait, no dsh process was launched by this lane, and execution/effect rows remain unproven rather than falsely passed. Consult `lock-attempts.log`, `runtime-evidence.jsonl`, `runtime-probe.stdout.log`, and `runtime-probe.stderr.log`.

## Artifact index

- `binary-verification.json` / `.txt` — manifest, hashes, mtimes, build time.
- `cross-lane-runtime-wire-extraction.json` — exact-candidate wire/system-prompt facts reused from a serialized lane.
- `static-analysis.json` — exact candidate/oracle refs and capture/mirror chain.
- `candidate-vs-fleet53-file-hashes.json` — mechanical fleet53-to-candidate comparison for key files.
- `pass-fail-matrix.json` — machine-readable verdict matrix.
- `candidate-rwe-excerpts.txt`, `oracle-rwe-excerpts.txt` — line-numbered source excerpts.
- `runtime_probe.py` — exact owned probe implementation.
- `commands.log` — validation commands.
- Runtime outputs if completed: `runtime-summary.json`, `runtime-event-analysis.json`, `session-events-*.json`, host logs, `runtime-evidence.jsonl`.
