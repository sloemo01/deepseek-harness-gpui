# fleet56 file-rwe-tools-residual evidence

Candidate: `71192adb8480ad4c6102f808a241edc620829e61`  
Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/file-rwe-tools-residual`  
Verdict: **fail — 6 counted defects**. Generated at `2026-11-29T13:33:07.042566Z`.

## Runtime provenance

- Manifest/build: `2026-11-29T13:05:31.842708+00:00`; binary verification at `2026-11-29T13:06:52.425611Z`; both `dsh` and `dsh-gpui` sha256/size match `/Users/devin/dsh-fleet56-runtime/build-manifest.json` exactly.
- Serialized lock acquired: `2026-11-29T13:23:50.531537Z`; owner/pid written under `/tmp/dsh56-runtime-lock` and released at the end.
- Launched: `2026-11-29T13:23:50.581019Z` as `/Users/devin/dsh-fleet56-runtime/dsh desktop-host /Users/devin/dsh-central-baea <isolated-profile>` from an isolated workspace.
- Backend ready: `2026-11-29T13:24:04.333670Z`; collection finished: `2026-11-29T13:29:17.777960Z`; shutdown return code `0`.
- Screenshot: not applicable; this lane uses the headless desktop-host RPC/durable-event surface, not a GPUI window.
- Temp tree `/tmp/dsh56-rwe-fehlis6e` was removed; the lock was released before another lane acquired it.

## Exact runtime facts

- First durable `system/message` seq 7: `content_count=0`, `sections=[]`, `text_length=0`; no read/write/edit guidance.
- `request/header` seq 10 exposes read/write/edit. Schemas: read `['file_path', 'limit', 'offset']`, write `['content', 'file_path']`, edit `['file_path', 'new_string', 'old_string', 'replace_all']`. Bash in the same header has `sandbox_permissions` and `justification`. `apply_patch` is also exposed.
- Durable mutation pairs: write seq 17/18, edit seq 27/28, write seq 32/33, outside write seq 65/66 all fail with `JS_TOOL_INVOCATION_FAILED` and `this.ctx.sandboxPolicy.resolve is not a function`. `probe.py` does not exist afterward; the outside target does not exist.
- Successful reads: capped seq 42/43 and big seq 47/48. Both durable results have `meta: null`.
- capped read tail: `(Output capped. Showing lines 1-1248. Use offset=1249 to continue.)`.
- big read of 10 MiB + 1 byte succeeds with `(Showing lines 1-1 of 1310721. Use offset=2 to continue.)`; no `FS_TOO_LARGE`.
- astral read seq 52/54 fails after 300 seconds: `Error: JS bridge transport error: node worker timed out after 300s during invoke`.
- `request/context` seq 11 is present with provider/model; this is additive post-fleet55 context/cache accounting evidence, not a fix for any RWE defect.

## Static oracle comparison

Static inspection used `git show 71192adb8480ad4c6102f808a241edc620829e61:path` only, never the mutable parent branch. `candidate-rwe-excerpts.txt` and `oracle-rwe-excerpts.txt` contain line-numbered excerpts.

1. Oracle prompt guidance exists at `packages/fs/tool-fs/src/read.ts:69-76`, `write.ts:63-72`, and `edit.ts:77-84`. Desktop production still does not attach the full profile `systemPrompt`/JS bridge: `rust/apps/dsh/src/desktop_remote.rs:792-812` calls `BrowserBackend::open_with_options`; `rust/apps/web/src/backend.rs:2462-2473` hardcodes profile `None`; the `with_system_prompt`/`with_js_bridge` calls are inside the full-profile branch at `backend.rs:2681-2688`; `composer.rs:2439` otherwise starts with `SystemPrompt::new()`.
2. Oracle write/edit schema spreads sandbox escalation fields at `write.ts:84`, `edit.ts:98`, defined at `sandbox.ts:44-72`. Runtime confirms their absence.
3. Oracle metadata exists at `read.ts:122-134`, `write.ts:104-110`, `edit.ts:114-118`; `defineTool` preserves metadata/presenters/concurrency at `packages/core/tools/src/schema.ts:568-574,590-594,614-630`. Candidate capture `node_worker.rs:3131-3142` omits them; Rust capture `js_bridge/mod.rs:421-442` has no fields; mirror `js_mirror.rs:296-313` hardcodes `presentation_meta`, `is_concurrency_safe`, `present_call`, `present_result` to `None`; durable pipeline `pipeline.rs:909-919` therefore writes null meta.
4. `sandbox-policy` is native at `sandbox_factories.rs:317-323,668-674`. The worker's projection list `node_worker.rs:5132-5205` has no method projection for it, while lookup falls through to a methodless `{}` at `node_worker.rs:5237-5247`. Runtime confirms the resulting failure.
5. Oracle UTF-16 truncation uses `substring` and preserves lone surrogates (`read-render.ts:69-70,141-144`). Candidate JS writes `JSON.stringify` at `node_worker.rs:7322`; Rust drops unparsable frames at `node_worker.rs:303-315`; exact locked `serde_json` 1.0.154 rejects lone leading surrogates (`serde-json-surrogate-excerpt.txt`).
6. GPUI card models still require the missing metadata (`u127a/cards.rs:153-225,276-330`; `u127b/cards.rs:73-127`), and those files are byte-identical to fleet55. Post-fleet55 transcript changes concern question replies/turn-error rows and do not recover read/write/edit metadata.

## Defects

### RWE-NEW-01 — write/edit omit sandbox escalation schema

Classification: **residual**; counted.

Evidence: runtime-summary.json analysis.wire_schema_properties; oracle packages/fs/tool-fs/src/write.ts:84, edit.ts:98, sandbox.ts:44-72; candidate runtime bash schema contrast

Reproduction: Launch the exact verified binary as desktop-host in an isolated standard workspace-write session; inspect durable request/header seq 10. write has only content,file_path; edit only file_path,new_string,old_string,replace_all; bash in the same header has sandbox_permissions and justification.

### RWE-NEW-04 — write/edit cannot execute because sandboxPolicy is methodless in the legacy JS worker

Classification: **residual**; counted.

Evidence: runtime-summary.json rwe_pairs seq 17/18, 27/28, 32/33, 65/66; candidate rust/crates/cordis/src/js_bridge/node_worker.rs:5132-5205,5237-5247; native sandbox service rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:317-323,668-674; oracle write.ts:118 edit.ts:124 fs-sandbox/src/index.ts:55-67

Reproduction: In the exact runtime session ask the model to write probe.py. Every write/edit result is JS_TOOL_INVOCATION_FAILED with “this.ctx.sandboxPolicy.resolve is not a function”; probe.py is absent afterward. The outside-workspace write fails the same way before reaching containment policy.

### RWE-04 — read/write/edit system-prompt guidance absent

Classification: **residual**; counted.

Evidence: runtime-summary.json first_system content_count=0 sections=[] text_length=0; oracle read.ts:69-76 write.ts:63-72 edit.ts:77-84; candidate desktop_remote.rs:792-812, backend.rs:2462-2473,2681-2688, composer.rs:2439

Reproduction: Inspect the first durable system/message seq 7 in the exact standard session: content_count=0, sections=[], text_length=0. Statically, desktop production passes only profile_tooling through open_with_options, which hardcodes profile None; systemPrompt/jsBridge attachment is inside the full-profile branch, so composition keeps the default empty SystemPrompt.

### RWE-03 — presentation metadata and presenters are dropped, so durable result meta is always absent

Classification: **residual with changed mechanism**; counted.

Evidence: runtime-summary.json rwe_result_meta_values all null; candidate node_worker.rs:3131-3142, js_bridge/mod.rs:421-442, js_mirror.rs:296-313, pipeline.rs:909-919; oracle read.ts:122-134 write.ts:104-110 edit.ts:114-118 core/tools/src/schema.ts:568-574,590-594,614-630

Reproduction: Complete successful read calls for capped.txt or big.txt and inspect durable tool/result: meta is null. The exact capture/mirror chain serializes neither presentationMeta nor presenters and hardcodes the native facets to None.

### RWE-NEW-02 — read isConcurrencySafe is dropped by JS capture/mirror

Classification: **residual**; counted.

Evidence: oracle read.ts:137 and core/tools/src/schema.ts:626-630; candidate node_worker.rs:3131-3142 omits the facet, js_mirror.rs:310 hardcodes is_concurrency_safe None

Reproduction: Static exact-source inspection: no runtime wire/scheduling facet can appear because it is never captured from the oracle tool definition.

### RWE-NEW-03 — astral UTF-16 boundary read output drops the bridge response and times out for 300 seconds

Classification: **residual with changed transport mechanism**; counted.

Evidence: runtime-summary.json astral_read_result text “node worker timed out after 300s”; oracle read-render.ts:69-70,141-144; candidate node_worker.rs:303-315,7322; rust/Cargo.lock:11997-12000 serde_json 1.0.154 and serde-json-surrogate-excerpt.txt

Reproduction: Create a line whose 2000th UTF-16 unit is a high surrogate (1999 ASCII chars then an astral character), read offset 1 limit 1. Exact runtime result seq 54 is JS_TOOL_INVOCATION_FAILED after a 300-second node-worker timeout.

### RWE-ADJ-01 — standard preset exposes apply_patch contrary to oracle config

Classification: **residual adjacent wire drift**; adjacent/not counted.

Evidence: candidate rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:27-30 applyPatch true vs oracle packages/bundle/web-app/presets/standard.patch.yml:27-31 applyPatch false; runtime wire includes apply_patch

Reproduction: Compare exact preset YAML and inspect first durable request/header tool list.

## Fleet45 overlap

| item | fleet56 classification |
|---|---|
| RWE-01_large_file_streaming | fixed externally: exact runtime big.txt 10MiB+1 read succeeded without FS_TOO_LARGE |
| RWE-02_byte_cap_footer | fixed externally: exact runtime capped read emitted oracle Output capped footer |
| RWE-03_result_meta | residual: all exact runtime RWE result meta values null; bridge drops all presentationMeta mechanically |
| RWE-04_system_prompt | residual: exact runtime first system message empty; desktop composition still excludes full-profile systemPrompt |
| RWE-05_mutation_serialization | stale architecture/not proven: oracle fs service owns per-target mutation serialization, but write currently fails earlier through sandboxPolicy projection |
| RWE-06_observation_owner_identity | stale architecture/not proven: observation-policy row remains disabled and old native implementation is not the production path |
| RWE-07_astral_truncation | residual changed mechanism: exact runtime bridge timeout after 300s |
| RWE-08_sandbox_escalation | residual and worsened: schema still absent and write/edit execution fails before policy resolution |

## Artifact index

- `result.json`, `pass-fail-matrix.json` — machine-readable verdicts.
- `binary-verification.json` — exact binary hashes, sizes, mtimes, build time, verification time.
- `runtime-summary.json`, `runtime-event-analysis.json`, `runtime-rwe-durable-events.json`, `runtime-live-extraction.json` — exact runtime facts.
- `runtime-evidence.jsonl` — compacted lifecycle plus first/final event pages; duplicate intermediate polling bodies removed after extraction.
- `runtime_probe.py`, `runtime-probe.stdout.log`, `runtime-probe.stderr.log`, `runtime-probe.exitcode`, `host.stderr.log`, `host-log-excerpt.txt` — execution provenance/logs.
- `static-analysis.json`, `static_validate.py`, `candidate-rwe-excerpts.txt`, `oracle-rwe-excerpts.txt`, `serde-json-surrogate-excerpt.txt`, `candidate-vs-fleet55-file-hashes.json` — exact-source/oracle evidence.
- `commands.log` — command provenance.

No binaries, node_modules, isolated-home payload caches, `.tmp` extraction trees, target directories, or large runtime state are present. Temporary runtime state was deleted.
