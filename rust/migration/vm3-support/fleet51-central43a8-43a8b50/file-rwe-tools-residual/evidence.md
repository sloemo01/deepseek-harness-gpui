# fleet51 `file-rwe-tools-residual` evidence

## Verdict

**FAIL** at exact candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`. The direct desktop backend no longer exposes `read`, `write`, or `edit` to the model at all. Runtime and static evidence agree: the production model wire contains only `bash`, the file-tool system-prompt guidance is empty, a model-hallucinated `file` call is durably rejected as `UNKNOWN_TOOL`, and no filesystem effect occurs.

This is not a blanket copy of fleet45. The implementation changed substantially: the Rust-native file-tool crate is now dead production code, while the candidate contains a legacy-JS oracle-tool bridge. That migration supersedes several fleet45 implementation-specific defects, but it is not correctly wired into the direct desktop command plane and introduces/retains bridge-level presentation, prompt, and observation-identity defects.

## Freshness, launch, serialization

- Manifest: `/Users/devin/dsh-fleet51-runtime/build-manifest.json`, candidate exactly `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`, build `2026-11-29T09:24:01.185045+00:00`.
- `binary-verification.txt`: both sha256 values matched at `2026-11-29T09:26:24Z`; `dsh` sha256 `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3`.
- Runtime lock `/tmp/dsh51-runtime-lock` was acquired by atomic mkdir at `2026-11-29T09:33:17Z` and released at `2026-11-29T09:33:22Z` (`lock-wait.log`). No other lane's lock was stolen.
- Host launched at `2026-11-29T09:33:17Z`, pid `63994`, binary `/Users/devin/dsh-fleet51-runtime/dsh`; ready at `2026-11-29T09:33:18Z` on `http://127.0.0.1:50073`; turn settled at `2026-11-29T09:33:20Z`.
- No GUI screenshot was taken: this lane exercises the desktop-host unary backend and durable/model wire. Runtime artifacts are `runtime-events-first-run.jsonl`, `runtime-rwe-durable-events-first-run.json`, `durable-session-tool-events.jsonl`, `host-stderr.log`, and `runtime-analysis.json`.
- Runtime caveat: `host-stderr.log` shows the shared default-home legacy payload cache contained stale absolute paths left by another fleet run. The absence verdict does **not** depend on that cache problem: the exact production source composes the direct backend with `presets: None` and a fresh registry containing only bash even if legacy activation succeeds. A second clean-cache probe was prepared but stopped before lock acquisition to avoid overwriting the completed first-run evidence and consuming scarce shared runtime time.

## Runtime proof

From `runtime-analysis.json` and `runtime-rwe-durable-events-first-run.json`:

1. `request/header` seq 6 has `tools` exactly `["bash"]`; `read`, `write`, and `edit` are all absent.
2. `system/message` seq 4 has `source: {"kind":"system-prompt","sections":[]}` and zero content blocks.
3. The model emitted a hallucinated tool call named `file` with write arguments. Durable `tool/call` seq 10 and `tool/result` seq 11 record `ToolNotFoundError` / `UNKNOWN_TOOL` and text `Error: unknown tool "file"`.
4. `probe.py` did not exist afterward (`workspace_file_exists=false`, `probe_content=null`). No write/edit filesystem effect occurred.
5. Durable extraction confirms only the unknown `file` call/result plus `turn/end`; there are no real `read`, `write`, or `edit` result events or presentation metadata to inspect.

An independent same-candidate fleet51 runtime excerpt (`cross-lane-runtime-corroboration.json`) shows the same wire facts: only `bash`, empty system prompt.

## Static production-composition proof

Exact candidate source was inspected with `git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:<path>`; excerpts are in `candidate-rwe-excerpts.txt` and hashes/registration greps in `source-identity-and-registration.txt`.

- `rust/apps/dsh/src/desktop_remote.rs:760-765` opens `BrowserBackend` with `compose_plugin_manager: false` and otherwise default options; `legacy_tools` remains `None`.
- `rust/apps/web/src/backend.rs:2469-2475` creates a fresh `ToolRegistry`, registers only the native bash tool, and activates optional legacy tooling only when `BrowserBackendOptions.legacy_tools` is explicitly supplied (production does not supply it).
- `rust/apps/web/src/command_plane.rs:895-902` constructs `NativeSessionServices` with `fs: None` and `presets: None`.
- `rust/apps/dsh/src/desktop.rs:173-177` obtains the profile `agentPresets` registry only for catalog endpoints; it is not passed into the command-plane composition.
- `source-identity-and-registration.txt` shows no production `FsTool`/`native_fs_tool` reference, and no production crate depends on `dsh-fs-tool-fs`; the old Rust implementation is unreachable dead code at this candidate.

## Defects

### RWE-NEW-01 — critical: read/write/edit absent from production model wire

**Status:** new/changed at 43a8b500, confirmed runtime + static.

Oracle composition places `@deepseek-ai/dsh-tool-fs` in the standard preset (`rust/crates/bundle/web-app/oracle/presets/standard.patch.yml:27-31`, matching the TypeScript oracle). The candidate direct desktop backend never connects that preset/tool registry to the agent. Reproduce by launching desktop-host, creating a session, and prompting write/read/edit. The durable request header contains only bash; file tools cannot be invoked and no file effect occurs.

### RWE-03 — major residual/changed: presentation metadata and presenters are dropped by the JS mirror

Oracle refs:

- `packages/fs/tool-fs/src/read.ts:125-132` persists path/offset/lines/totalLines/lang.
- `packages/fs/tool-fs/src/write.ts:104-110` persists operation/path/diffs.
- `packages/fs/tool-fs/src/edit.ts:114-118` persists path/diffs.
- `packages/client/ui-tool/src/client/tool/models/diff-card-model.ts` and `read-card-model.ts` consume those fields/presenters for replay-safe cards.

Candidate refs:

- `rust/crates/cordis/src/js_bridge/mod.rs:419-430` `JsToolCapture` carries no `presentationMeta`, `presentCall`, or `presentResult` facet.
- `rust/crates/core/tools/src/units/u022a/js_mirror.rs:273-290` constructs the mirrored native definition with `presentation_meta: None`, `project_content: None`, `present_call: None`, and `present_result: None`.

Thus even after wiring activation correctly, write/edit diffs, read language/window metadata, and live result presenters cannot cross the bridge. This is the changed successor of fleet45 RWE-03.

### RWE-04 — major residual: no file-tool prompt guidance reaches the model

Oracle refs: `packages/fs/tool-fs/src/read.ts:69-76`, `write.ts:63-72`, and `edit.ts:77-84` register read/write/edit guidance sections.

Candidate facts:

- The direct native turn composition defaults to `Arc::new(SystemPrompt::new())` (`rust/crates/api/session-controller/src/units/u002/composer.rs:2207-2210`).
- The JS worker captures `ctx.systemPrompt.section` calls (`rust/crates/cordis/src/js_bridge/node_worker.rs:3361-3373`), but repository-wide grep finds no production consumer of `prompt_section_captures` outside the bridge data structure/worker.
- Runtime confirms the externally visible result: empty `sections` and zero content in `system/message`.

### RWE-06 — major residual/changed: observation owner identity is unstable across bridged calls

Oracle `packages/fs/fs-observation-policy/src/index.ts:23-40` uses a `WeakMap` keyed by the exact `actor.agent.session` object. The candidate bridge reconstructs a fresh plain `session` object and a fresh containing `agent` object for every invocation (`rust/crates/cordis/src/js_bridge/node_worker.rs:5898-5908`). Consequently, even within one live agent/session, a read and a later edit do not share object identity, so observation state cannot satisfy the oracle policy. This is the changed successor of fleet45 RWE-06.

## fleet45 overlap classification

- **RWE-08 sandbox schema/enforcement:** changed/unresolved. The unfenced native implementation is no longer wired, but replacement file tools are absent; sandbox behavior cannot be exercised end-to-end.
- **RWE-01 large-file streaming:** changed/superseded. The defective native implementation is dead production code; absence is not proof of a fixed user-visible tool.
- **RWE-02 byte-cap footer:** changed/superseded for the same reason.
- **RWE-03 metadata/cards:** residual in bridge form.
- **RWE-04 prompt guidance:** residual; runtime confirmed empty prompt.
- **RWE-05 mutation serialization:** changed/unresolved. Exact oracle fs-local would serialize if correctly composed, but production tools are absent.
- **RWE-06 observation owner:** residual in bridge identity form.
- **RWE-07 astral truncation:** changed/unresolved. The oracle JS renderer uses substring semantics, but bridge Unicode fidelity and end-to-end behavior cannot be exercised while tools are absent.

## Pass/fail matrix

| Check | Result | Evidence |
|---|---|---|
| Exact binary manifest commit/hash | pass | `binary-verification.txt` |
| Runtime lock serialization | pass | `lock-wait.log` |
| Model wire contains read/write/edit | **fail** | only `bash` in `runtime-analysis.json` |
| File-tool guidance present | **fail** | empty `system/message` |
| Real write/read/edit durable effects | **fail** | unknown `file`; no `probe.py` |
| Presentation metadata/presenter projection | **fail** | mirror fields are `None` |
| Stable observation owner identity | **fail** | fresh session object per invocation |
| Large-file/window behavior | blocked by absence | classified changed, not fixed |

## Commands and cleanup

Exact high-level commands are in `commands.log`; the complete driver is `drive_desktop_host.py` and serialized wrapper `run_locked.sh`. Static extraction used only `git show`/`git grep` against exact commit `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`; no source file was edited and no branch was switched. The driver removed its `/tmp/dsh51-rwe-*` runtime root. No binary, node_modules tree, target directory, extraction tree, or payload cache was copied into artifacts.
