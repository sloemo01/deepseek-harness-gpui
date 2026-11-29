# fleet52 `file-rwe-tools-residual` evidence

## Verdict

**FAIL** at exact candidate `c9ff5b7565c004d124b2c523119c712b01256938`. The direct desktop backend still does not expose `read`, `write`, or `edit` to the model at all. Exact-candidate runtime wire evidence shows `tools` exactly `["bash"]`; exact candidate static composition explains why: desktop production creates a fresh command-plane registry, registers native bash, and never connects the booted profile's legacy-JS `tool-fs` registry to the agent command plane.

This is not copied from fleet45/fleet51. The implementation has changed shape again: the old Rust-native `FsTool` implementation is unreachable dead production code, while c9ff5b75 contains an improved scoped/disposing JS mirror. That mirror still drops presentation metadata/presenters, prompt sections, stable observation-owner identity, and read concurrency classification even if the wiring defect is fixed.

## Freshness, runtime serialization, and timing

- Manifest: `/Users/devin/dsh-fleet52-runtime/build-manifest.json`, `candidate_commit` exactly `c9ff5b7565c004d124b2c523119c712b01256938`.
- Binary build time: `2026-11-29T09:59:45.796335+00:00`.
- Local verification time: `2026-11-29T10:05:53Z`; `dsh` sha256 `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40`, `dsh-gpui` sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`; both match the manifest (`binary-verification.txt`).
- This lane did **not** launch a `dsh`/GUI process. It waited for `/tmp/dsh52-runtime-lock` from `2026-11-29T10:07:55Z` to `2026-11-29T10:12:22Z`, never acquired it, and stopped the waiter without stealing another lane's lock (`lock-wait.log`).
- Runtime corroboration is exact-candidate and serialized: `sync-session-multiclient-residual` acquired the same fleet52 lock at `2026-11-29T10:03:52Z` (pid 20994) and released it at `10:04:17Z`; it launched the manifest-verified `dsh` at `10:03:52Z`, ready `10:03:53Z`. Small relevant durable wire events are copied into `cross-lane-runtime-corroboration.json` with provenance; source `runtime-result.json` sha256 `524e3d6b09bf02bdbdf269fb85e13eb85ddee9903032840a7142cf5cd3dae5c5`.
- Screenshot time: none. This lane concerns model wire/durable events/results/presentation derivation; the decisive wire evidence is backend durable data, not pixels.

Runtime caveat: the corroborating turn ended with provider `AUTH` because that lane did not have a usable model credential. This does not weaken the wire facts: `system/message` and `request/header` are durable before provider dispatch, and the static production composition independently proves the same tool inventory.

## Runtime proof

From `cross-lane-runtime-corroboration.json`:

1. `request/header` seq 7 has `tools` exactly `["bash"]`; no `read`, `write`, or `edit` tool is advertised.
2. `system/message` seq 5 has `source: {"kind":"system-prompt","sections":[]}` and `content: []`.
3. Therefore no oracle-conformant file-tool invocation, result metadata, presentation card, or filesystem mutation can occur through the production model surface.

## Static production-composition proof

Exact candidate source was inspected only with `git show c9ff5b7565c004d124b2c523119c712b01256938:<path>`; see `candidate-rwe-excerpts.txt` and `source-identity-and-registration.txt`.

- `rust/apps/dsh/src/desktop.rs:168-193` passes llm/default-model/agent-preset/permission/plugin-manager services into `install_desktop_remote`, but no booted `ToolRegistry`.
- `rust/apps/dsh/src/desktop_remote.rs:751-765` opens `BrowserBackend` with `compose_plugin_manager: false` and otherwise default options.
- `rust/apps/web/src/backend.rs:1831-1845` defines `legacy_tools` but defaults it to `None`.
- `rust/apps/web/src/backend.rs:2523-2530` creates `Arc::new(ToolRegistry::new())`, registers only the native bash tool unconditionally, and activates legacy tooling only when `legacy_tools` is explicitly `Some`.
- `rust/apps/web/src/backend.rs:2543-2553` passes that fresh registry into `TurnCompositionServices::nvidia_nim_with_api_key_resolver`.
- `rust/apps/web/src/command_plane.rs:895-902` builds `NativeSessionServices` with `fs: None` and `presets: None`.
- Repository-wide exact grep finds no production `FsTool` use and no production Cargo dependency on `dsh-fs-tool-fs`; the fleet45 Rust-native implementation is unreachable.

Oracle composition requires these tools: TypeScript oracle `packages/bundle/base/cordis.patch.yml:303-309` and `packages/bundle/web-app/presets/standard.patch.yml:28-33` mount `@deepseek-ai/dsh-tool-fs` and `tool-fs-search`; `packages/bundle/base/cordis.patch.yml:551-555` mounts the sandboxed filesystem provider.

## Defects at c9ff5b75

### RWE-NEW-01 — critical: read/write/edit are absent from the production model wire

**Status:** new/changed successor of the fleet45 implementation defects; runtime-confirmed at c9ff5b75.

The oracle standard composition includes file tools, but production desktop wires a fresh registry containing only bash. Reproduce by launching the exact desktop host, creating a session, prompting any file operation, and inspecting durable `request/header`: only bash is present. Because the model cannot see valid read/write/edit definitions, no oracle-conformant invocation or durable filesystem effect is possible.

### RWE-03 — major residual/changed: presentation metadata and presenters are dropped by the JS mirror

Oracle refs:

- `packages/fs/tool-fs/src/read.ts:125-132` persists `path/offset/lines/totalLines/lang`.
- `packages/fs/tool-fs/src/write.ts:104-110` persists `operation/path/diffs`.
- `packages/fs/tool-fs/src/edit.ts:114-118` persists `path/diffs`.
- `write.ts:136-151`, `edit.ts:153-167`, and `read.ts:174-205` provide call/result presenters.

Candidate refs:

- `rust/crates/cordis/src/js_bridge/node_worker.rs:2837-2847` captures only callback/routing/name/description/parameters/output schema/timeout/deferLoading/hasRender.
- `rust/crates/cordis/src/js_bridge/mod.rs:421-442` `JsToolCapture` has no presentation facet.
- `rust/crates/core/tools/src/units/u022a/js_mirror.rs:269-286` hard-codes `presentation_meta: None`, `present_call: None`, `present_result: None`.
- `rust/crates/core/tools/src/units/u022b/pipeline.rs:911-919` therefore stores `meta=None`.
- GPUI `rust/crates/client/ui-tool/src/units/u127a/cards.rs:153-224,227-249` derives settled diff/read cards from exactly the missing `meta.diffs`, `meta.lines`, and `meta.lang`.

Thus even after correcting RWE-NEW-01, replay-safe edit diffs, actual update-write hunks, read line windows, and syntax language cannot reach durable presentation state.

### RWE-04 — major residual: no file-tool system-prompt guidance reaches the model

Oracle refs: `read.ts:69-76`, `write.ts:63-72`, `edit.ts:77-84` register scope-aware sections.

Candidate facts:

- `rust/crates/api/session-controller/src/units/u002/composer.rs:2200-2210` creates a fresh empty `SystemPrompt` for the direct command plane.
- No production desktop path calls `with_system_prompt` (`source-identity-and-registration.txt`).
- Worker prompt sections are serialized as `JsActivation.prompt_section_captures` (`js_bridge/mod.rs:805-830`), but activation mirrors tools/commands/web/llm only; no prompt-section consumer exists (`js_bridge/mod.rs:1472-1488` and grep evidence).
- Runtime confirms the user-visible result: empty `sections` and zero content blocks.

### RWE-06 — major residual/changed: observation owner identity is unstable across bridged calls

Oracle `packages/fs/fs-observation-policy/src/index.ts:21-40` derives the owner as the exact `actor.agent.session` object and keys state in object identity semantics.

Candidate `rust/crates/core/tools/src/units/u022a/js_mirror.rs:141-166` serializes session facts, while `rust/crates/cordis/src/js_bridge/node_worker.rs:6014-6024` reconstructs a fresh plain `session` object and a fresh containing `agent` object for every invocation. Even in one live session, a read and subsequent edit do not share object identity, so oracle observation state cannot match.

### RWE-NEW-02 — minor: read concurrency-safety classification is dropped

Oracle `packages/fs/tool-fs/src/read.ts:136-137` declares read concurrency-safe. The c9 capture omits `isConcurrencySafe`; the mirror sets `is_concurrency_safe: None` (`js_mirror.rs:283`), and the native pipeline treats absent classifiers as exclusive (`pipeline.rs:280-282`). After wiring the bridge, concurrent reads would serialize contrary to the oracle.

## fleet45 overlap classification

| fleet45 item | c9ff5b75 status | Rationale |
|---|---|---|
| RWE-08 sandbox bypass/escalation omission | **changed/unresolved** | the unfenced native implementation is dead production code, but replacement file tools are absent; sandbox behavior cannot be exercised end-to-end |
| RWE-01 large-file streaming | **changed/unresolved** | defective native implementation is unreachable; absence is not proof of a fixed user-visible replacement |
| RWE-02 byte-cap footer | **changed/unresolved** | same reason |
| RWE-03 metadata `lang`/`diffs` | **residual** | bridge drops presentationMeta/presenters |
| RWE-04 prompt guidance | **residual** | runtime empty prompt plus missing capture consumer |
| RWE-05 mutation serialization | **changed/unresolved** | exact oracle fs-local would serialize if correctly composed, but production tools are absent |
| RWE-06 observation ownership | **residual** | bridge reconstructs fresh owner objects per invocation |
| RWE-07 astral truncation | **changed/unresolved** | oracle JS renderer would apply only after correct wiring; not runtime-proven |

## Pass/fail matrix

| Check | Result | Evidence |
|---|---:|---|
| Binary manifest exact candidate and sha256/mtime | PASS | `binary-verification.txt` |
| Runtime serialization rules obeyed by this lane | PASS | `lock-wait.log`; no launch, no stolen lock |
| Exact same-candidate serialized runtime wire corroboration | PASS | `cross-lane-runtime-corroboration.json` |
| Model wire contains read/write/edit | **FAIL** | tools exactly `[bash]` |
| File-tool guidance present | **FAIL** | `sections=[]`, `content=[]` |
| Production registry composition connected | **FAIL** | static refs above |
| Presentation metadata/presenter projection | **FAIL** | mirror fields hard-coded `None` |
| Stable observation owner identity | **FAIL** | fresh object per invocation |
| Read concurrency classification | **FAIL** | bridge drops classifier |
| Ordinary write/read/edit filesystem effects | BLOCKED BY ABSENCE | no valid model-visible tool exists |
| Large-file/window/astral behavior | BLOCKED BY ABSENCE | classified changed, not fixed |

## Artifact index

- `result.json` — machine-readable lane result.
- `static-analysis.json` — structured matrix, defects, oracle/candidate refs, fleet45 classification.
- `cross-lane-runtime-corroboration.json` — small exact-candidate runtime wire excerpt and provenance.
- `binary-verification.txt` — manifest and actual binary hashes/mtimes.
- `candidate-rwe-excerpts.txt`, `oracle-rwe-excerpts.txt` — exact source excerpts with line numbers.
- `source-identity-and-registration.txt` — exact grep/hash evidence.
- `commands.log` — command families used.
- `run_locked.sh`, `drive_desktop_host.py`, `lock-wait.log` — serialization waiter evidence; the driver was prepared but not launched.

No binaries, node_modules, payload caches, target directories, extraction trees, or large runtime state were copied. No `/tmp/dsh52-rwe-*` runtime root exists; no product source was edited, committed, pushed, or branch-switched.
