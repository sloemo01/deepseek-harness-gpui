# fleet57 file-rwe-tools-residual evidence

Candidate: `4265dcaee0524760e053106a80a1dab890e3831f`  
Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/file-rwe-tools-residual`  
Verdict: **fail — 5 counted residual/newly visible defects**. Generated at `2026-11-29T14:00:36.899878Z`.

## Runtime provenance

- Manifest/build: `2026-11-29T13:44:49.602918+00:00`; binary verification at `2026-11-29T13:48:52.101877Z`; both `dsh` and `dsh-gpui` sha256/size match `/Users/devin/dsh-fleet57-runtime/build-manifest.json` exactly (`binary-verification.json`).
- Serialized lock acquired: `2026-11-29T13:45:42.362089Z`; owner/pid written under `/tmp/dsh57-runtime-lock` and released by the probe. The lock was later legitimately acquired by another lane after release.
- Launched: `2026-11-29T13:45:42.368151Z` as `/Users/devin/dsh-fleet57-runtime/dsh desktop-host /Users/devin/dsh-central-baea <isolated-profile>` from an isolated workspace.
- Backend ready: `2026-11-29T13:45:58.219352Z`; collection finished: `2026-11-29T13:52:00.543148Z`; shutdown return code `0`; probe exit `0`.
- Screenshot: not applicable; this lane uses the headless desktop-host RPC/durable-event surface, not a GPUI window.
- Temp tree `/tmp/dsh57-rwe-u6fhheyv` was removed by the probe. The transient host web token in `host.stderr.log` is redacted.

## Exact runtime facts

- Candidate freshness is visible in the durable stream: post-fleet56 `session/title` and `session/title-llm-request` events are present.
- First durable `system/message` seq 7: `content_count=0`, `sections=[]`, `text_length=0`; no read/write/edit guidance.
- `request/header` exposes read/write/edit. Schemas: read `['file_path', 'limit', 'offset']`, write `['content', 'file_path', 'justification', 'sandbox_permissions']`, edit `['file_path', 'justification', 'new_string', 'old_string', 'replace_all', 'sandbox_permissions']`. This fixes fleet56 RWE-NEW-01: write/edit now include `sandbox_permissions` and `justification`; the enum is exactly `workspace-write`/`danger-full-access` and the descriptions match the oracle (`runtime-wire-schemas.json`).
- In-workspace mutation execution is fixed: write seq 22/23 creates `probe.py`; edit seq 37/38 replaces `alpha` with `omega`; overwrite seq 42/43 succeeds. The probe captured `probe_file_exists=true`, content exactly `omega\nbeta\ndelta\n`, and `filesystem_effect_matches=true` before cleanup.
- The justification-only failures at seq 18, 33, and 76 make the correct oracle validation decision: oracle `sandbox.ts:79-100` documents/rejects a non-empty justification without a mode. Their representation is nevertheless defective: candidate text begins `Error: JS bridge transport error: tool invocation failed: invalid escalation…` and durable error identity is `HarnessError`/`JS_TOOL_INVOCATION_FAILED`; the oracle should expose `Error: invalid escalation: justification is only valid together with sandbox_permissions` plus `SandboxEscalationError`/`SANDBOX_ESCALATION_INVALID_ARGUMENT`.
- Successful reads include probe seq 47/48, capped seq 52/53, and big seq 57/58. Every durable RWE result lacks `meta` (`rwe_result_meta_values` all null; result keys only `message/step/turn` or `error/message/step/turn`).
- capped read tail: `(Output capped. Showing lines 1-1248. Use offset=1249 to continue.)`.
- big read of 10 MiB + 1 byte succeeds with `(Showing lines 1-1 of 1310721. Use offset=2 to continue.)`; no `FS_TOO_LARGE`.
- astral read seq 62/64 fails after 300 seconds: `Error: JS bridge transport error: node worker timed out after 300s during invoke`.
- Outside-workspace probe: first write seq 75/76 used justification without a mode and was correctly rejected. The model then requested `danger-full-access` at seq 80, producing `approval/asked` seq 81. The headless probe has no approval answerer, so the write remained pending and the outside file did not exist at collection time. This proves the escalation approval path is reached; it does not test no-escalation denial.
- `terminal_main_observed=false` in `runtime-summary.json` is a collection timeout artifact caused by the 300-second astral timeout; durable `turn/end` seq 69 exists. `terminal_outside_observed=false` is the unanswered approval, not established product evidence of a hang.
- `apply_patch` remains on the wire even though the oracle standard preset disables it.

## Static oracle comparison

Static inspection used `git show 4265dcaee0524760e053106a80a1dab890e3831f:path` only, never the mutable parent branch. `candidate-rwe-excerpts.txt` and `oracle-rwe-excerpts.txt` contain line-numbered excerpts. `static-review.json` is the corrected fleet57 interpretation; the adapted fleet56 `static_validate.py` is retained as a mechanical artifact but its old sandboxPolicy conclusion is superseded by the new candidate projection and runtime proof.

1. Oracle prompt guidance exists at `packages/fs/tool-fs/src/read.ts:69-76`, `write.ts:63-72`, and `edit.ts:77-84`. Desktop production still does not attach the full profile `systemPrompt`/JS bridge: `rust/apps/dsh/src/desktop_remote.rs:844-849` calls `BrowserBackend::open_with_options`; `rust/apps/web/src/backend.rs:2462-2466` hardcodes profile `None`; the `with_system_prompt`/`with_js_bridge` calls are inside the full-profile branch at `backend.rs:2681-2686`; `composer.rs:2439` otherwise starts with `SystemPrompt::new()`.
2. Oracle metadata exists at `read.ts:122-134`, `write.ts:104-110`, `edit.ts:114-118`; `defineTool` preserves metadata/presenters/concurrency at `packages/core/tools/src/schema.ts:568-574,590-594,614-630`. Candidate capture `node_worker.rs:3144-3154` omits them; Rust capture `js_bridge/mod.rs:428-442` has no fields; mirror `js_mirror.rs:296-313` hardcodes `presentation_meta`, `is_concurrency_safe`, `present_call`, `present_result` to `None`; durable pipeline `pipeline.rs:909-919` therefore writes no meta.
3. The post-fleet56 sandbox repair is real: `node_worker.rs:978-1013` obtains and passes a per-call `sandboxPolicy`; `node_worker.rs:5148-5168` installs a resolving projection; `sandbox_factories.rs:316-335` provides `sandboxPolicyDefaults`; `agent_plane_bridge.rs:63-87` serves `sandboxPolicy/toolSnapshot`. Runtime mutation success confirms it.
4. Oracle UTF-16 truncation uses `substring` and preserves lone surrogates (`read-render.ts:69-70,141-144`). Candidate JS writes `JSON.stringify` at `node_worker.rs:7351-7358`; Rust drops unparsable frames at `node_worker.rs:303-315`; exact locked `serde_json` 1.0.154 rejects lone leading surrogates (`serde-json-surrogate-excerpt.txt`).
5. GPUI card models still require the missing metadata (`u127a/cards.rs:153-225,276-330`; `u127b/cards.rs:73-127`). `js_bridge/mod.rs`, `js_mirror.rs`, `pipeline.rs`, `composer.rs`, `backend.rs`, both card files, and both preset files are byte-identical to fleet56 (`candidate-vs-fleet56-file-hashes.json`). `desktop_remote.rs` changed only for remote-connection endpoints, not this composition seam.
6. Oracle `validateEscalationArgs` throws `SandboxEscalationError` with `SANDBOX_ESCALATION_INVALID_ARGUMENT` (`packages/sandbox/sandbox/src/escalation.ts:88-100`), and the oracle tool pipeline preserves `error.message` plus HarnessError name/code (`packages/core/tools/src/pipeline.ts:669-705,732-738`). Candidate `node_worker.rs:1020-1029` wraps worker failure as transport, `node_worker.rs:7357-7367` serializes only kind/message/stack/specifier, and `js_mirror.rs:135-137,221-238` rewrites every execution failure as `JS_TOOL_INVOCATION_FAILED`.
7. Adjacent preset drift remains: candidate `standard.patch.yml:30` has `applyPatch: true`; oracle `standard.patch.yml:31` has `applyPatch: false`.

## Fixed since fleet56

### RWE-NEW-01 — write/edit sandbox escalation schema now matches oracle

Classification: **fixed at 4265dcae**.

Evidence: runtime-wire-schemas.json: write properties content,file_path,justification,sandbox_permissions; edit properties file_path,justification,new_string,old_string,replace_all,sandbox_permissions; enum exactly [workspace-write,danger-full-access], descriptions match oracle sandbox.ts:60-72; fleet56 runtime omitted both fields

### RWE-NEW-04 — write/edit execute through the new sandboxPolicy projection and produce exact filesystem effects

Classification: **fixed at 4265dcae for in-workspace mutations**.

Evidence: runtime write seq 22/23, edit seq 37/38, overwrite seq 42/43 succeed; probe_file_content exactly omega\nbeta\ndelta\n and filesystem_effect_matches=true; candidate node_worker.rs:978-1013,5148-5168, sandbox_factories.rs:316-335, agent_plane_bridge.rs:63-87. The outside-workspace escalation reaches approval/asked seq 81 rather than the former methodless-service error.

## Residual defects

### RWE-04 — read/write/edit system-prompt guidance absent

Classification: **residual**; counted.

Evidence: runtime-summary.json analysis.first_system content_count=0 sections=[] text_length=0; oracle packages/fs/tool-fs/src/read.ts:69-76 write.ts:63-72 edit.ts:77-84; candidate rust/apps/dsh/src/desktop_remote.rs:844-849, rust/apps/web/src/backend.rs:2462-2466,2681-2686, rust/crates/api/session-controller/src/units/u002/composer.rs:2439

Reproduction: Launch the exact verified binary as desktop-host in an isolated standard workspace-write session; inspect durable system/message seq 7. It has no content blocks or sections, while the oracle registers read/write/edit guidance. Statically the desktop path passes profile_tooling through open_with_options, which hardcodes profile None; with_system_prompt is only in the unused full-profile branch, so the composer default SystemPrompt::new() remains empty.

### RWE-03 — presentation metadata and presenters are dropped, so durable result meta is absent

Classification: **residual**; counted.

Evidence: runtime-summary.json rwe_result_meta_values all null and result keys lack meta; candidate rust/crates/cordis/src/js_bridge/node_worker.rs:3144-3154, rust/crates/cordis/src/js_bridge/mod.rs:428-442, rust/crates/core/tools/src/units/u022a/js_mirror.rs:296-313, rust/crates/core/tools/src/units/u022b/pipeline.rs:909-919; oracle read.ts:122-134 write.ts:104-110 edit.ts:114-118 packages/core/tools/src/schema.ts:568-574,590-594,614-630; GPUI consumers u127a/cards.rs:153-225,276-330 and u127b/cards.rs:73-127

Reproduction: Complete successful read/write/edit calls in the exact runtime session and inspect durable tool/result seq 23, 28, 38, 43, 48, 53, or 58: every result has only message/step/turn and no meta. The exact capture/mirror chain serializes neither presentationMeta nor presenters and hardcodes the native facets to None, so replayed GPUI read/diff cards cannot recover oracle metadata.

### RWE-NEW-02 — read isConcurrencySafe is dropped by JS capture/mirror

Classification: **residual**; counted.

Evidence: oracle read.ts:137 and packages/core/tools/src/schema.ts:626-630; candidate node_worker.rs:3144-3154 omits the facet and js_mirror.rs:310 hardcodes is_concurrency_safe None

Reproduction: Static exact-source inspection: no runtime wire/scheduling facet can appear because it is never captured from the oracle tool definition. This is unchanged from fleet56; js_mirror.rs and the decisive capture struct are byte-identical to fleet56.

### RWE-NEW-03 — astral UTF-16 boundary read output drops the bridge response and times out for 300 seconds

Classification: **residual**; counted.

Evidence: runtime-summary.json astral_read_result text node worker timed out after 300s for seq 62/64; oracle read-render.ts:69-70,141-144; candidate node_worker.rs:303-315,7351-7358; rust/Cargo.lock:11997-12000 serde_json 1.0.154 and serde-json-surrogate-excerpt.txt

Reproduction: Create a line whose 2000th UTF-16 unit is a high surrogate (1999 ASCII chars then an astral character), read offset 1 limit 1. Exact runtime result seq 64 is JS_TOOL_INVOCATION_FAILED after a 300-second node-worker timeout.

### RWE-NEW-05 — write/edit oracle errors are wrapped as bridge transport failures, losing coded identity and model-facing text

Classification: **newly visible residual**; counted.

Evidence: runtime seq 18/33/76 text begins “Error: JS bridge transport error: tool invocation failed: invalid escalation…” and durable error is {name: HarnessError, code: JS_TOOL_INVOCATION_FAILED}; oracle validateEscalationArgs throws SandboxEscalationError code SANDBOX_ESCALATION_INVALID_ARGUMENT at packages/sandbox/sandbox/src/escalation.ts:88-100, oracle pipeline preserves error.message plus HarnessError name/code at packages/core/tools/src/pipeline.ts:669-705,732-738; candidate node_worker.rs:1020-1029 wraps worker errors as transport, 7357-7367 serializes only kind/message/stack/specifier, and js_mirror.rs:135-137,221-238 rewraps every failure as JS_TOOL_INVOCATION_FAILED

Reproduction: Call write or edit with a non-empty justification but no sandbox_permissions. Oracle semantics reject the pairing, but the model-facing text should be “Error: invalid escalation: justification is only valid together with sandbox_permissions” with durable error name SandboxEscalationError/code SANDBOX_ESCALATION_INVALID_ARGUMENT. Exact runtime seq 18, 33, and 76 instead expose the bridge-transport prefix and JS_TOOL_INVOCATION_FAILED.

### RWE-ADJ-01 — standard preset exposes apply_patch contrary to oracle config

Classification: **residual adjacent wire drift**; adjacent/not counted.

Evidence: candidate rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:30 applyPatch true vs oracle packages/bundle/web-app/presets/standard.patch.yml:31 applyPatch false; runtime-wire-schemas.json includes apply_patch

Reproduction: Compare exact preset YAML and inspect first durable request/header tool list.

## Fleet45 overlap

| item | fleet57 classification |
|---|---|
| RWE-01_large_file_streaming | fixed externally: exact runtime big.txt 10MiB+1 read succeeded without FS_TOO_LARGE |
| RWE-02_byte_cap_footer | fixed externally: exact runtime capped read emitted oracle Output capped footer |
| RWE-03_result_meta | residual: all exact runtime RWE result meta values absent/null; bridge still drops all presentationMeta mechanically |
| RWE-04_system_prompt | residual: exact runtime first system message empty; desktop composition still excludes full-profile systemPrompt |
| RWE-05_mutation_serialization | not proven in either direction: ordinary mutations now execute and persist exactly, but this lane did not run a concurrent same-target race probe |
| RWE-06_observation_owner_identity | stale architecture/not proven: no new production-path evidence in this lane |
| RWE-07_astral_truncation | residual: exact runtime bridge timeout after 300s |
| RWE-08_sandbox_escalation | fixed for schema and in-workspace policy execution: write/edit schemas now advertise both escalation fields; writes/edits execute through sandboxPolicy; escalation reaches approval/asked. Outside denial without escalation remains untested because the model escalated and no approval answerer was attached |

## Artifact index

- `result.json`, `pass-fail-matrix.json` — machine-readable verdicts.
- `binary-verification.json` — exact binary hashes, sizes, mtimes, build time, verification time.
- `runtime-summary.json`, `runtime-event-analysis.json`, `runtime-rwe-durable-events.json`, `runtime-wire-schemas.json` — exact runtime facts.
- `runtime-evidence.jsonl` — compacted lifecycle plus first/final event pages; duplicate intermediate polling bodies removed after extraction.
- `runtime_probe.py`, `runtime-probe.stdout.log`, `runtime-probe.stderr.log`, `runtime-probe.exitcode`, `host.stderr.log`, `host-log-excerpt.txt` — execution provenance/logs.
- `static-analysis.json`, `static_validate.py`, `static_validate.stdout.json`, `static-review.json`, `candidate-rwe-excerpts.txt`, `oracle-rwe-excerpts.txt`, `serde-json-surrogate-excerpt.txt`, `candidate-vs-fleet56-file-hashes.json` — exact-source/oracle evidence.
- `commands.log` — command provenance.

No binaries, node_modules, isolated-home payload caches, `.tmp` extraction trees, target directories, or large runtime state are present. Temporary runtime state was deleted.
