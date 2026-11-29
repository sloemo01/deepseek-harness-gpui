# fleet50 file-rwe-tools-residual — candidate 2af33fae601a4cfcadca2582fa313f4737286564

Lane: file-rwe-tools-residual. Revalidation of fleet45 RWE-01..08 at exact central candidate 2af33fae.
Oracle: /Users/devin/repos/deepseek-harness @ 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.

## Architecture shift since fleet45 (decisive context)

At fleet45 candidate 94dca89 the web/desktop command plane registered native Rust
read/write/edit reimplementations (backend.rs native_fs_tool). At 2af33fae those native
registrations are REMOVED:

- `git show 2af33fae:rust/apps/web/src/backend.rs:2557` — `_builtin_tool_registrations: vec![bash_registration]`; grep for `native_fs_tool`/`FsTool` in backend.rs yields zero production hits.
- File tools now reach a native `ToolRegistry` only through the legacy-oracle mirror: oracle TS plugins (`@deepseek-ai/dsh-fs-local`, `dsh-fs-observation-policy`, `dsh-fs-sandbox`, `dsh-tool-fs`) execute inside the Node compatibility worker and `ctx.tools.register` captures mirror into a native registry (commit 836067b87 "Wire legacy JS tooling into BrowserBackend command plane"; factories.rs:962-978; js_mirror.rs).
- CRITICAL WIRING QUESTION: `BrowserBackendOptions.legacy_tools` defaults to `None` (backend.rs:1794) and the production desktop path (`rust/apps/dsh/src/desktop_remote.rs:762-765`) never sets it, nor does any other production caller (git grep legacy_tools: only backend.rs). The booted profile mirrors legacy captures into the BOOT's own registry (factories.rs:971), while the command plane resolves tools from the backend-private registry (`composer.rs:1922 registry.resolve_for_agent`). Runtime probe determines whether read/write/edit appear on the production tool wire at all.

## Static defect disposition (see static-analysis.json for full citations)

- RWE-03 durable presentation metadata: RESIDUAL, broadened — js_mirror.rs:282 hard-codes `presentation_meta: None` for every mirrored tool; pipeline.rs:911-917 emits meta only from presentation_meta. No read path/offset/lines/totalLines/lang, no write/edit diffs in durable events. GPUI u127a/cards.rs:153-224 still consumes meta.diffs (settled edit => no diff card; write falls back to intended create-diff; read loses lines/lang).
- RWE-04 system-prompt guidance: RESIDUAL — worker captures prompt sections (node_worker.rs:3367 activation.promptSectionCaptures) but no consumer of prompt_section_captures exists anywhere outside rust/crates/cordis/src/js_bridge; native SystemPrompt never receives read/write/edit guidance.
- RWE-06 observation ownership: CHANGED mechanism — oracle keys observation by session object identity (oracle fs-observation-policy/src/index.ts:25-40, WeakMap). Worker invoke shim builds a FRESH agent and session object per tool invocation (node_worker.rs handleInvoke ~5896-5908, Object.assign copies) instead of the identity-stable mirrorAgent cache (node_worker.rs:2424). Cross-call prior-observation cannot match unless re-stabilized elsewhere.
- RWE-01/02/05/07: execution semantics are now the oracle JavaScript itself in-worker (streaming, byte-cap footer inference, per-target provider locks, JS substring truncation), so the fleet45 native-reimplementation defects no longer apply to the mirrored path; runtime verifies end-to-end.
- RWE-08 sandbox escalation wire: undetermined statically — schema fields gate on ctx.fs.sandboxMode in-worker (oracle tool-fs/src/sandbox.ts:43-48); depends on composed worker entries.

## Runtime probe

See runtime-analysis.json / runtime-rwe-durable-events.json once the serialized probe completes.
Probe: write probe.py -> read -> edit alpha->omega -> overwrite write -> ranged read -> byte-capped read of capped.txt -> read of 10MiB+1 big.txt, through the real desktop-host unary RPC wire with NVIDIA NIM, plus DSH_TOOL_TRACE_LOG wire capture.

## Runtime evidence (2026-11-29T09:02Z, serialized under /tmp/dsh50-runtime-lock)

Binary: /Users/devin/dsh-fleet50-runtime/dsh sha256 d2f7da81d0f264f50e8178990d841dba2b2f0a37f4696bedb2e5aa564042a370, built_at 2026-11-29T08:51:23Z, verified against build-manifest.json (binary-verification.txt). Launch 09:02:17Z, host ready 09:02:33Z, turn settled 09:02:35Z. Temp root /tmp/dsh50-rwe-* cleaned by driver.

### Decisive findings

1. **request/header durable event tools = [bash] ONLY** (runtime-events.jsonl session-events-page). tool-chain-trace.jsonl model_request position=1/1 tool_count=1, single bash function schema. read/write/edit do not exist on the production wire.
2. The model (nvidia/nemotron-3.5-bolt-e4b, real NIM API) hallucinated `file` tool call {operation:write,path:probe.py}; dispatch admitted_tools=["bash"]; tool_outcome is_error `unknown tool "file"`. probe.py never created. Turn settled in 2 seconds with zero file effects.
3. system/message durable event: content=[], source={kind:system-prompt,sections:[]} — completely empty system prompt.
4. host-stderr.log: 215 composition entries, 172 legacy entries, 171 active plugins. The legacy activation escape report includes `fs-sandbox` but NOT `tool-fs`, `fs-local`, or `fs-observation-policy` — the oracle file-tool plugin chain never activated even in the boot runtime.
5. host-stderr.log WARN: permission plugin failed during apply: "the mounted bash executor does not confine (no sandboxMode) — presets bundle a sandbox mode, so composing this plugin over an unconfined executor is a misconfiguration". Also "session-checkpoint-policy requires injected service sessions" — the same worker inject-starvation pattern.

### Static root-cause chain for RWE-09 (all citations exact-candidate unless oracle)

- rust/apps/web/src/backend.rs:2557 builtin registrations = bash only; fleet45 native file-tool registrations removed.
- rust/apps/web/src/backend.rs:1794 legacy_tools default None; rust/apps/dsh/src/desktop_remote.rs:762-765 production construction never sets it; git grep legacy_tools: no other production caller.
- oracle packages/bundle/base/cordis.patch.yml:553-554: composition mounts fs-sandbox INSTEAD of fs-local; no fs-local entry exists in the base composition.
- oracle packages/fs/fs-sandbox/src/index.ts:56: `static inject = ['sandboxPolicy']`.
- 2af33fae:rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs:665,669: sandbox-local/sandbox-policy have NATIVE factories; native factories always win over legacy (runtime_boot.rs:292-313), so no worker-local sandboxPolicy ever publishes.
- node_worker.rs: zero occurrences of sandboxPolicy — no bridge projection; worker inject gating deliberately excludes bare native names (node_worker.rs:2260-2271).
- Consequence: ctx.fs never exists in-worker; tool-fs inject ['tools','fs','systemPrompt','workingDirectory'] (oracle tool-fs/src/index.ts:27) never fires; no read/write/edit register anywhere.

## Defect classification vs fleet45

- NEW critical: RWE-09 file tools absent from production wire.
- residual-broadened: RWE-03 (mirror presentation_meta:None — no durable metadata possible).
- residual: RWE-04 (runtime-confirmed empty system prompt; captures never consumed).
- residual: RWE-08 (sandbox chain broken, runtime-confirmed).
- stale/mechanism-removed: RWE-01, RWE-02, RWE-05, RWE-07 (native reimplementation gone).
- stale/not-reproducing: RWE-06 (oracle ships fs-observation-policy disabled:true; latent per-invocation session-identity risk documented).

## Commands

See commands.log-style evidence inline: driver drive_desktop_host.py + run_locked.sh (exact scripts preserved in artifacts); binary verification in binary-verification.txt; trace in tool-chain-trace.jsonl; durable extraction in durable-session-tool-events.jsonl; full probe event log in runtime-events.jsonl.
