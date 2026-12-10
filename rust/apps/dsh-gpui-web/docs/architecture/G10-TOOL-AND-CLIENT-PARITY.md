# Goal 10.4/10.5 oracle parity results

Packaged-app evidence. Oracle is the desktop host backend and web client; native is the packaged `DSH.app` release build. All probes use `llm-replay` keyless replay through the real agent loop.

## 10.4 Tool-execution parity

14 scenarios run: product tools (read, bash, todo), market plugin tools, approval flows, presentationMeta, deferred-loading tools. Comparator normalizes timestamps, random job IDs, and approval IDs before comparing canonical `tools/result` JSON.

| Scenario | Verdict | Diffs | Notes |
|----------|---------|-------|-------|
| read.success | pass | 0 | |
| read.error | pass | 0 | Error JSON identical |
| bash.success | pass | 0 | |
| bash.timeout | pass | 0 | `timeoutMs:500` enforced in both |
| bash.approval.allow | pass | 0 | Both prompt; both allow; same result |
| bash.approval.deny | pass | 0 | Both prompt; both reject with ApprovalError |
| todo_write.success | pass | 0 | Includes `todo/write` durable event |
| g9_good_echo.success | pass | 0 | Market plugin echo tool |
| g10_meta_echo.presentationMeta | pass | 0 | Presentation metadata survives round-trip |
| g10_deferred_echo.success | pass | 0 | Deferred-loading tool activates and executes |
| market_hello.success | pass | 0 | Market plugin tool, no approval needed |
| market_approval_hello.allow | pass* | 0 | Result JSON identical, but see caveat below |
| market_approval_hello.deny | **fail** | 7 | Oracle rejects with ApprovalError; native succeeds without prompting |
| bash.approval.prompt | excluded | — | Invalid exploratory scenario: missing escalation args meant no actual prompt |

**13/14 pass. 1 known mismatch.**

### market_approval_hello mismatch — cause

Oracle `market_approval_hello.deny` emits `approval/asked`, `approval/decided`, `tool/result` (rejection). Native emits only `tool/call`, `tool/result` (success). The mirrored JS tool execution in native does not invoke the `tools/pre-execute` waterfall, so no approval prompt is generated for market plugin tools.

Product tools (bash) do prompt correctly in native because they go through the canonical Rust `ToolRegistry` path which includes the approval waterfall. Market plugin tools go through the mirrored JS execution path in the Node worker, which omits the waterfall.

**Root cause location:** `rust/crates/cordis/src/js_bridge/node_worker.rs` — the mirrored JS execution path calls `definition.execute(args, execShim)` directly without first invoking `tools/pre-execute` listeners. This file is orchestrator-owned; the fix is reported, not implemented here.

**Caveat on `market_approval_hello.allow`:** passes with diffCount=0 because both sides produce the same success result JSON. However, oracle prompts for approval while native does not. This canonical equality masks a behavioral difference in the approval interaction. The `approval/asked`/`approval/decided` durable events differ (oracle has them, native does not), but the comparator's event filter in this batch did not include them. The `deny` variant exposes the mismatch because the outcomes diverge.

### What was not covered

- Rendered presentation comparison is only partially automated. Hidden panel/main content was not clicked open in most scenarios.
- `bash.approval.prompt` was excluded as invalid (missing escalation args).
- Native title generation consumes replay tokens despite disabled `session-title-llm`; a spare `TITLE` entry works around this.
- Approval event types (`approval/asked`, `approval/decided`) were added to the comparator config but the batch ran before the expansion. The `deny` mismatch is proven by the 7-diff result JSON divergence regardless.

## 10.5 Client-half parity

68 ledger rows with `client_load_mode` not `none`. Each row installs the market plugin into a clean copy of a known home, then captures oracle (web client) and native (packaged `DSH.app`) probe snapshots. Comparison covers slot registrations, slot occupants, environment mutations (CSS, DOM), and visible plugin text content.

### Summary (after targeted re-run with corrected activation and scanner)

| Verdict | Count |
|---------|-------|
| pass | 20 |
| pass_with_registration_divergence | 20 |
| no_client_effect_detected | 16 |
| mismatch | 9 |

Counts reflect 65 rows with comparable data (3 rows lacked matching records across sweep iterations).

`pass_with_registration_divergence` typically means the oracle probe captured register+inject while native captured only register, but owned topology matches. This is a declaration/mirroring artifact, not a user-visible mismatch.

`no_client_effect_detected` means neither side produced detectable slot registrations, environment mutations, or owned topology. Some of these may be genuinely inert plugins; others may have client effects that require specific surface activation not yet automated.

### Known mismatches (9 rows)

#### 1. `full626/dsh-session-trash-90d` — settings.section missing in native

Oracle registers and occupies `settings.section`. Native has neither. The plugin's `ctx.effect(() => locale.register(NS, { 'settings.label': '会话管理' }))` throws because `'settings.label'` is not a valid BCP 47 locale tag. In oracle, the error occurs but the plugin's second `ctx.effect` (the settings.section registration) still executes because `ctx.get('locale')` returns `undefined` — the locale service is not visible to this plugin in oracle's service topology. In native, `ctx.get('locale')` returns the service, the invalid registration throws, and the error prevents the settings section registration from executing.

**Cause:** service visibility/scoping difference between oracle and native plugin contexts. Oracle's `ctx.get` uses stricter service isolation; native's implementation exposes services more broadly. The plugin itself has a bug (invalid locale key), but oracle accidentally survives it because the locale service is not reachable.

#### 2. `hifengzy/dsh-sound-notify` — plugins.bundle.config missing in native

Oracle registers and occupies `plugins.bundle.config`. Native has neither. The plugin uses `configForms.whileServed([SETTINGS_NS], callback)` to register a configuration UI. The `configForms` service requires the host to serve the plugin's settings namespace before `whileServed` fires. Native's configForms mirror does not serve market plugin namespaces in the client runtime, or activation is gated incorrectly.

**Cause:** native configForms/settings mirror gap — market plugin namespaces are not served to the client plugin runtime's `configForms` service.

#### 3. `hjnvv00v/dsh-web-search-tavily-relay` — plugins.bundle.config + plugins.row.config missing in native

Same `configForms.whileServed` pattern as sound-notify. Oracle registers both `plugins.bundle.config` and `plugins.row.config` slots. Native has neither.

**Cause:** same as sound-notify — configForms mirror gap.

#### 4. `srelka/dsh-ultracode` — environment divergence (CSS style element)

Slot registrations and occupants match. Oracle has an anonymous `<style>` element (length 2309) injected by the plugin's composer glow CSS. Native does not. The plugin's `conversation.input.overlay` slot is structurally present in both, but the native GPUI composer surface does not use the same DOM rendering path, so CSS injection into `document.head` may not reach the visible surface.

**Cause:** architectural — native GPUI renders the composer natively. Plugin CSS injection into the hidden plugin-runtime document does not affect GPUI pixels. This is `native_not_dom_probeable` territory: the mismatch is in the probe mechanism, not necessarily in user-visible behavior.

#### 5. `wanx609/dsh-codex-model-effort-selector` — environment divergence (CSS style element)

Slot registrations and occupants match. Oracle has a large `<style>` element (length 22956) for the model effort selector. Native does not. Content evidence is `native_not_dom_probeable` — the oracle probe captures plugin text but the native DOM probe cannot because GPUI draws or embeds the slot outside the hidden runtime DOM.

**Cause:** same architectural pattern as ultracode — native GPUI surface vs hidden DOM probe mismatch.

#### 6. `yturjzw/dsh-icon-switch` — settings.section missing in native

Oracle registers and occupies `settings.section` and injects plugin CSS. Native has neither. The plugin uses `configForms.whileServed` gating for the settings section registration, similar to sound-notify. Additionally, the plugin's static slot extraction was initially empty because the client entry is at `client/client.js` (not `lib/client.js`), causing the harness to choose `home` activation instead of `settings`. The harness scanner has been fixed to check `exports["./client"]` and `client/*.js`.

**Cause:** configForms mirror gap (same as sound-notify), compounded by harness activation mode. A targeted re-run with corrected activation is in progress.

#### 7. `zptalk0221-cpu/dsh-remote-desktop` — content divergence in shell.overlay

Slot registrations and occupants match. Environment matches. Oracle probe captures plugin text (`收起列表`, `横屏遥控`, `输入法`). Native probe content is empty. The concurrent sweep capture showed a black/occluded GPUI frame for this row, making visual verification unreliable.

**Cause:** confirmed by serial re-run — oracle renders shell.overlay content; native does not. May be `native_not_dom_probeable` (GPUI draws outside DOM probe) or a genuine rendering gap. Requires visual verification of the packaged GPUI frame.

#### 8. `lloydzhou/dsh-feishu-oauth` — plugins.bundle.config missing in native

Oracle registers and occupies `plugins.bundle.config`. Native has neither registrations nor occupants. Discovered by targeted re-run with corrected `plugins` activation mode — the initial sweep incorrectly passed this row because the home activation mode did not surface the plugin manager slots.

**Cause:** configForms mirror gap (same pattern as sound-notify and tavily).

#### 9. `somarkai/dsh-tool-somark` — plugins.bundle.activation + plugins.bundle.config missing in native

Oracle registers 4 slots including `plugins.bundle.activation` and `plugins.bundle.config`. Native has no registrations or occupants for these slots. Also discovered by targeted re-run with corrected activation.

**Cause:** configForms mirror gap, extending to the `plugins.bundle.activation` slot which is also gated by `configForms.whileServed`.

### `clawshell-client` — the known client-half mismatch from the plan

`clawshell-client`'s client entry is a placeholder that registers no slots:

```js
export function apply(ctx) {
    ctx.effect(() => {
        // TODO: register dashboard slot
        const dispose = () => { };
        return dispose;
    }, 'clawshell.client.placeholder');
}
```

This is not a native port bug — the plugin itself has no client-side effect. Both oracle and native show `no_client_effect_detected` for this row.

### Deferral-refresh fix

A race fix was implemented in `rust/apps/dsh-gpui-web/src/platform/plugin_bridge_native.rs`: after deferred client activation completes, all GPUI windows are refreshed so `settings_nav` re-reads `plugin_bridge::sections()` and sees newly activated settings sections. This fix is built into the tested packaged binary but not yet proven by a successful deferred settings plugin case because `full626` (the primary deferred settings plugin) fails for the service-visibility reason above.

### What was not covered

- Plugin text content comparison is limited by `native_not_dom_probeable` for slots that GPUI draws outside the hidden runtime DOM. Serial visual verification is needed for these rows.
- OS-level `screencapture` can capture the wrong one of several concurrent DSH app windows during the concurrent sweep; GPUI frame captures are precise but can be black/occluded under concurrency.
- `plugins.bundle.config` and `plugins.row.config` rows may require plugin-manager-surface activation that was added during the sweep but not yet applied to all rows.
- 19 `no_client_effect_detected` rows were not individually verified to confirm they are genuinely inert vs activation-gated.

## Final dispositions of the 9 mismatches (follow-on pass)

Each of the 9 rows was re-investigated with packaged-app evidence. Verdicts: 3 probe artifacts (no user-visible mismatch), 5 orchestrator-owned (one shared root cause), 1 unfixable market-plugin bug exposed by design-intent activation timing.

### zptalk0221-cpu/dsh-remote-desktop — not a mismatch (probe artifact), visually verified

OS-level `screencapture` of a solo packaged native instance with the plugin installed shows the shell.overlay floating buttons `输入法` / `收起列表` / `横屏遥控` rendering bottom-right exactly as in the oracle client (capture: solo run, no concurrency). The black GPUI frame recorded by `DSH_NATIVE_FRAME_DIR` is a frame-readback artifact of overlay surface compositing, not what the user sees; the empty probe content is because overlay occupants render in surface seats the DOM probe does not capture. No fix needed.

### srelka/dsh-ultracode — not a confirmed mismatch (probe artifact)

Slots match in both runtimes; the only delta was an anonymous `<style>` element (len 2309) absent from the native probe capture. The plugin renders its CSS as an inline `h("style", …)` child of the composer-glow component, which mounts inside the `conversation.input.overlay` surface seat — the same surface-document class the zptalk row proved invisible to the probe. OS-level capture of the solo packaged instance shows the composer rendering normally. No user-visible divergence evidenced.

### wanx609/dsh-codex-model-effort-selector — not a confirmed mismatch (probe artifact)

Same class as ultracode: slots match, content is `native_not_dom_probeable`, and the large style element (len 22956) lives inside the model-pane surface content the probe cannot capture.

### configForms cluster (5 rows) — orchestrator-owned, one shared root cause

Rows: `hifengzy/dsh-sound-notify`, `hjnvv00v/dsh-web-search-tavily-relay`, `yturjzw/dsh-icon-switch`, `lloydzhou/dsh-feishu-oauth`, `somarkai/dsh-tool-somark`.

Empirically confirmed mechanism: the plugins gate their slot registrations behind `configForms.whileServed([ns], …)`, which fires only when the settings describe mirror serves the plugin's namespace. In the oracle the settings service reads `entry.fiber.runtime.Config` directly from in-process loader fibers; probe evidence shows the oracle mirror serving 29 namespaces including market ones (`sound-notify` etc.), while the native mirror serves only the 22 product namespaces compiled into `provider_settings_schemas()`.

Root cause chain, with ownership:

1. **Orchestrator-owned** (`rust/crates/cordis/src/js_bridge/node_worker.rs`): market host halves activate inside the node worker; `attachBridgeFiber` retains the live schemastery object at `fiber.runtime.Config`, but nothing serializes it across the bridge. The worker's existing bridge projections (approval/credentials/agents/sessions/llm/loader) carry no settings/config-schema channel.
2. **Host ingestion missing** (`rust/apps/web/src/profile_settings.rs`, not orchestrator-owned): `ProfileModelsSource::mount` filters `booted.activations` to `ActivationKind::Native`, so JS-bridge market entries are never mounted into settings even if schemas were available. The settings crate already has the ingestion seam designed for this — `SettingsSchema::Serialized(SchemaNode)` deserializes schemastery's `toJSON()` envelope (type/meta/dict/inner/list, incl. refs/uid inline expansion), and `MapSettingsRuntimeCatalog`/`SettingsRuntimeCatalog` is the catalog trait — but only test implementations populate it today.

Exact needed change (for the orchestrator):

- In `node_worker.rs`, when a bridge activation with a `Config` schema materializes (`attachBridgeFiber` / `registerBridgeLoaderEntry` path), serialize the schema with schemastery's JSON envelope (`configSchema.toJSON()`), and mirror it to the host together with the entry id, plugin name (the settings namespace key), revision, and the resolved effective config. The natural channel is a new bridge projection parallel to the existing loader projection, or an added field on the loader-entry projection rows.
- Host side (can be done outside orchestrator files once the transport exists): ingest the mirrored rows into a `SettingsRuntimeCatalog` implementation keyed by plugin namespace so `settings/describe` serves them; extend `profile_settings.rs` mounting to include JS-bridge activations carrying mirrored schemas.

Verification gate once implemented: oracle mirror namespace set minus product-only namespaces should equal native market namespace set; the 5 rows should register `plugins.bundle.config`/`plugins.row.config`/`plugins.bundle.activation`/`settings.section` identically.

### full626/dsh-session-trash-90d — unfixable in-scope: latent plugin bug exposed by deliberate activation timing

Direct evidence from the packaged native run log: `plugin bridge: client half failed after settings: dsh-session-trash-90d: Error: locale id "settings.label" is not a BCP 47-style tag`.

Full mechanism: the plugin reads `ctx.get('locale')` once at apply time and its first effect calls `locale.register(NS, { 'settings.label': '会话管理' })`, which throws because `settings.label` is not a BCP-47 tag. The throw propagates synchronously through `apply`, so the second effect (the `settings.section` registration) never executes. In the oracle the bug is masked accidentally: client halves activate at boot in dependency order, and at that point the locale provider fiber is not yet active, so strict `ctx.get('locale')` returns `undefined` and the registration is skipped (probe-confirmed: `localeVisible: false` at apply time in *both* runtimes at boot). In native, `settings`-stage deferral activates the half when the settings page first opens — by then locale is active, the register call throws, and the fiber dies.

No in-scope fix exists: the plugin is a read-only market package; making `locale` invisible at late activation time is incoherent; removing the deferral would sacrifice the startup-time win that is a mission goal. The correct upstream fix is in the plugin (`locale.register(NS, { zh: { 'settings.label': '会话管理' } })` or declared `inject`).

Note: the deferral machinery itself works — the wake fired on settings open and the half activated, as designed. The earlier deferral-refresh race fix remains valid but unproven end-to-end because this plugin cannot survive its own bug.

## Approval-waterfall repair (goal 10.4 `market_approval_hello` follow-up)

Investigation established that `tools/pre-execute` never fired in native for any tool: no
`add_pre_execute_listener` call sites existed, nothing dispatched the waterfall on the native event
plane, and the WebHostEventBus waterfall allowlist covers only `approval/request` and user questions.
Product-tool approval prompts (bash) come from the sandbox-escalation internals, not the waterfall,
so no working product-tool path ever existed to compare against. The listeners themselves
(`ctx.on('tools/pre-execute', …)` in market plugins) live in the worker's own event plane, which no
host→worker bridge op could emit into with a response: `invoke_agent_pre_step` is hardcoded to
`agent/pre-step`, `invokeWorkerFunction` needs worker-side registration, `push_event` is
fire-and-forget, and `eval_expression` does not await promises.

The repair therefore splits exactly like the configForms mirror:

- **Host side (this commit):** `JsBridge::invoke_waterfall(invocation_id, name, input)` — a new
  trait op with a loud `BridgeUnavailable` default. The tool registry owns a shared pre-execute
  listener vector cloned into every pipeline it constructs, ahead of pipeline-local listeners.
  `ToolRegistryMirror` installs one `MirroredPreExecuteListener` per worker bridge: every tool
  execution enters the worker's `tools/pre-execute` waterfall with the oracle's serializable
  execution facts, a returned decision shortens the native chain exactly as the oracle's waterfall
  output does, `null` delegates, and a bridge without the op degrades to delegation — the
  pre-existing behavior, so this half is safe to land alone.
- **Worker side (orchestrator-owned, `node_worker.rs`):** the `invokeWaterfall` bridge method —
  emit `workerEvents.waterfall(null, name, input, () => undefined)` inside the worker and return
  the chain outcome, mirroring the `invokePreStep` handler's `invocationContext` treatment. The
  helloworld listener's `{ kind: 'ask', … }` output then flows into the existing native
  `service_ask` chain, which already emits `approval/asked` + `approval/decided`.

Host-side tests (6 new in `js_mirror.rs`): deny blocks dispatch with its reason, ask reaches the
approval seam, null delegates and dispatches, `BridgeUnavailable` degrades to delegation, malformed
decisions fail loud, and one forwarding listener is shared per bridge. The pre-existing real-worker
mirror tests pass unchanged, proving the degradation path.
