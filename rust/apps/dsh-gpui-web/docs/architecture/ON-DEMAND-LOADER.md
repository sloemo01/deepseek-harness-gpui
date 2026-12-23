# On-demand plugin loader — design for approval

Status: **proposal, awaiting user approval** (run-to-end step 4 gate). No loader code exists yet.

## Measured inputs (goal 11, packaged-adjacent release binary)

| number | value | consequence |
|---|---:|---|
| worker baseline RSS (0 plugins) | 152.7 MiB | one shared worker is cheap; N workers would multiply this |
| worker per-plugin delta (synthetic) | ~6 KiB/plugin | synthetic plugins execute no JS — real market plugins cost more, unknown how much |
| cold input.ready, 0 → 500 synthetic plugins | 1148 → 1117 ms (compat) | flat only because synthetic plugins run nothing; real plugins cost startup time in compat mode |
| warm input.ready | 171–195 ms everywhere | warm start already beats the 477 ms opencode-rune bar |
| tree RSS 0 → 500 plugins | 328.6 → 344.3 MiB | installed-package discovery cost is small; activation cost is the real target |

Two honest caveats from the measurement report: the plugin cohort is synthetic (empty packages), so
per-plugin deltas say nothing about real activation cost; and the opencode-rune bars are recorded
numbers, not a same-machine rerun.

## The problem

Today every active plugin loads at boot: its JavaScript is evaluated and its `apply` runs inside the
shared compatibility worker before the first turn can start. Startup time and memory therefore scale
with the number of installed real plugins — unacceptable at market scale (~29.6k plugins, users
install dozens). The wartime requirement: startup constant regardless of plugin count.

## Design

### Lifecycle: asleep → wake → cool → kill

1. **asleep** — the plugin never loads at boot. Its contributions (tools, commands, static prompt
   sections) are served by *stand-ins* built from a **recording** of its registrations, captured on a
   previous run when the plugin was awake. The plugin consumes zero JS memory.
2. **wake** — the first use that needs the live plugin (its tool is called, its command invoked, an
   event it hooks fires) loads and applies it for real, then replays any registrations that changed
   versus the recording. While waking, the invoking call blocks (bounded by the wake latency budget,
   below); other sessions are unaffected.
3. **cool** — after an idle interval the plugin's caches are trimmed and GC-able state dropped, but
   it stays loaded and its hooks stay live.
4. **kill** — after a longer idle the worker drops the plugin entirely: it returns to asleep, and a
   fresh recording of its registrations replaces the old one. Logins survive because tokens live in
   the credential store, not plugin memory.

### Wake mechanics: slot adoption (implemented, repro-proven 12/12)

The wake never removes the stand-in surface. Stand-ins stay installed while the owner activates;
the activation envelope carries `asleepOwnerId` and each real registration that meets its own
stand-in **adopts the slot in place** — same registry position, no collision error, no gap in the
entries surface, and no change event when nothing actually changed (Map re-set of an existing key
preserves insertion order). After a successful wake only the stand-ins the activation did *not*
adopt are disposed — their disappearance means the recording was stale, which the host's capture
comparison treats as invalidating independently. A failed wake therefore needs no restore path:
nothing was ever removed, the promise resets, and the next invoke retries. Properties proven in the
worker repro harness:

- the invoking call returns the live tool's own result after the wake completes;
- the stand-in's callback id is always released (adopted or not) — a stale stand-in callback can
  never be invoked twice or leak;
- `unregisterAsleep` mid-wake cancels the wake: the caller rejects with `wake of X was cancelled
  by unregister` instead of activating a plugin the host already disabled, and the fake uid-null
  fiber is removed with the registration;
- `registerAsleep` colliding with a live registration throws the oracle's already-registered error
  rather than silently skipping — a half-mounted surface is a loud failure;
- stand-in output shape follows the capture: `output.render` exists exactly when the original had
  one (`hasRender`), `presentationMeta` likewise — consumers feature-detecting them see no
  difference.

### Runtime guard (the correctness heart) — implemented, advisor-audited

The guard is **flag-by-default**, not a deny-list: every service method a plugin reaches during
`apply` notes a violation unless the exact surface is replay-safe. Replay-safe means the stand-in
machinery serves the registration from data: `tools.register`, `commands.register`,
`systemPrompt.section` (static text only), plus `logger.*` — without the logger exemption the
near-universal loaded-log idiom would collapse the asleep tier, and its only cost is log lines
appearing at wake instead of boot. Allow-listed calls run inside a suppression scope so their
internal follow-on service calls do not flag. Interception wraps services at the service-resolution
funnel with a memoizing proxy; methods always bind the raw target so private fields and
`this`-chaining see pre-proxy receivers.

Violation families, all pinning resident (the host treats unknown names as resident, so additions
are additive-safe):

| family | examples |
|---|---|
| context topology | `ctx.on/once` (with the event name), `ctx.provide`, `ctx.inject`, `ctx.plugin`, `ctx.accessor`, `ctx.mixin`, `ctx.set`, `ctx.intercept`, `ctx.extend`, `ctx.emit` during apply |
| service calls | `service:<name>.<method>` for everything not allow-listed — reads included, because peer-state reads can change the registration set next boot |
| capture shape | `capture:tools.when`, `capture:tools.description`, `capture:tools.functionMember`, `capture:commands.functionMember`, `capture:systemPrompt.dynamicText`, `capture:agentPresets.functionMember` — functions outside the positions wake-on-use carries would replay mutated through `sanitizeJson` |
| closure-driven captures with no stand-in path | `capture:llmAdapter`, `capture:llmDirectory`, `capture:webIndexTap`, `capture:webUpgrade`, `capture:webRoute`, `capture:commands.fileReceiptResolver` |
| OS resources live at settle | `node.timer`, `node.socket`, `node.server`, `node.fsWatch`, `node.childProcess`, `node.worker` |
| network use during apply, alive or not | `node.networkUse` — a completed fetch leaves nothing at settle, yet the registration set may have come from the remote response |
| file reads outside the package tree | `node.fsReadOutside` — interception lives in the ESM loader hooks (named imports of builtins snapshot their bindings, so monkeypatching cannot work); reads inside the package tree are registration-time asset loads and stay clean |
| process-level effects | `process.listener`, `globalThis.write` |
| post-settle registrations | `guard/lateViolation` push — a fire-and-forget continuation registering after settle means the recording never saw it; the host discards the recording and classifies resident permanently. Listener callbacks are exempt: session-lazy rows wake before any event they react to, and asleep-tier rows have no listeners |

Function-member scanning is depth-bounded and cycle-safe, with per-surface allow-lists for the
positions wake-on-use carries (`execute`, `output.render`, `output.presentationMeta` for tools;
`handler` for commands). Agent presets scan with an empty allow-list — pure-data presets may still
sleep.

### Accepted differences (advisor audit, documented not fixed)

- **`process.env`, clock, and randomness reads** during apply are invisible to every interception
  layer. A plugin deciding registrations from them produces recordings keyed on nothing. Env values
  rarely change between boots; the rest is genuinely undetectable without instrumenting the
  language.
- **Per-boot housekeeping** — temp-file cleanup, migrations, update checks, telemetry — runs at
  first use instead of boot when the plugin sleeps. Most such plugins flag anyway through the fs
  and network rules.
- **Direct imports between plugins and shared dependency singletons** are invisible to the guard
  (no `ctx` call involved). The host-side static check — a plugin whose package another installed
  plugin imports stays resident — belongs to the classifier, not the guard.
- **Open fire-and-forget host calls at settle** (advisor priority 6) are not yet detected; the
  common apply-awaiting case never settles, so no recording exists to be wrong.
- **Wake time counts against the invoking call's timeout** — the caller experiences one bounded
  latency (wake budget 2s, then the tool's own timeoutMs), matching what a user waiting on the
  first use would expect. The oracle has no equivalent split to mirror.
- **Open-code summary of direction:** whenever the guard cannot know, the plugin is resident.
  Resident is exactly today's behavior, so a guard miss can never be worse than the pre-loader
  status quo — but the hardened design makes misses rare and visible.

### Service map (encoded as data in `lazy_map.rs`)

| service | lazy-safe? | why |
|---|---|---|
| `tools.register` | wake-on-use | registration is data; execute wakes the owner. `when` or non-string description pins resident |
| `commands.register` | wake-on-use | same, `handler` carried |
| static `systemPrompt` sections | yes | pure data; dynamic text pins resident |
| `sessionController` reads | **no** | read values can change the registration set next boot; until read values enter the recording key, resident |
| event hooks / `ctx.on(...)` | no (session-scoped: session-lazy) | needs a live listener; session events get the slot machinery |
| timers, sockets, fs watches, subprocesses | no | live OS resources |
| `ctx.provide` consumed by others | no | consumers read the live object synchronously; no lazy resolution hook exists |
| message/session projections with folding | no | folding must run per event |
| interceptors | no | must intercept live traffic |

### Send-once config channel

Each worker receives the loader's entry configs once per boot, not per row. This fixes ultracode
(it needs `options.config` and `ctx.baseUrl` in `ctx.loader.entries()`) without the per-boot cost:
shipping configs in per-row `loader` JSON would cost ~8.6 MB in Rust plus ~4.6 MB in the worker per
boot. The oracle has 52 entries with config, 68,673 bytes total; `!!js` nodes appear as `__jsExpr`
keys. This channel is independent of the rest of the design and is built first — its proof is the
ultracode sweep row turning compatible.

### Worker topology: shared, not per-plugin — kill means worker recycling

One shared compatibility worker, as today. Per-plugin workers would multiply the 152.7 MiB baseline
cost catastrophically for zero benefit.

**Measured revision of the kill step (2026-12-10, reproducible in the worker repro harness):** the
approved design assumed killing a plugin inside the shared worker frees its memory. Measurement
disproves it: activating kards-pilot costs +2.4 MiB worker RSS; after dispose plus triple-forced
GC the reclaimed memory is zero — the ES module cache pins everything a plugin ever loaded, and
Node cannot evict modules. In-place kill is therefore worthless. The honest implementation of the
approved kill-after-idle step is **worker recycling**: the worker process exists only while at
least one plugin is awake; when every awake plugin has cooled past its idle threshold, the host
disposes all activations and terminates the worker. The next wake spawns a fresh worker — measured
cold boot plus first activation: 37-42ms, negligible against the 2s wake budget. Memory becomes
proportional to awake plugins only, and boot is zero-worker. Consequences (advisor-reviewed): a
session-lazy plugin holds per-session state, so recycling only happens while no session is live;
one resident plugin pins the worker permanently — accepted, since resident plugins are awake by
correctness regardless.

**Second measured architecture fact (2026-12-10):** `dsh host ready` fires before plugin activation
even starts — native already activates in the background, demand-driven. The loader's wins are
therefore (a) no worker spawn and no plugin CPU in the boot window at all, (b) memory proportional
to use, (c) session-creation latency gating only on what the session actually needs.

## Proposed answers to the open questions

1. **Wake latency budget:** 2 seconds for a first tool call; if wake exceeds it the call fails with
   a retriable error rather than hanging the turn. (Oracle plugins load in tens to hundreds of ms in
   practice.)
2. **Recording validity:** invalidated by plugin version change, config change, or DSH version
   change — the recording key includes all three.
3. **Idle thresholds:** cool after 5 minutes idle, kill after 30 minutes; both tunable in settings,
   and the kill threshold can be disabled entirely for a keep-everything-resident mode.
4. **Stand-in behavior while waking:** block the invoking call only; never error spuriously, never
   queue-and-drop.

## Build order (one pushed commit each, each with a test and a packaged check)

(a) send-once config channel → ultracode row flips compatible; (b) service map as data; (c) runtime
guard; (d) asleep + wake using the existing registration snapshots; (e) cool; (f) kill after idle
and re-wake; (g) RAM re-measurement with goal 11's exact method, plus a goal-10 baseline rerun to
prove market compatibility did not drop.

## Architecture note: two stand-in implementations (2026-12-10 audit)

The production asleep path is **host-side**: `mount_lazy_row`/`LazyRow` in `js_bridge/mod.rs` mirrors
stand-ins natively with `lazy\x1f` placeholder callback ids, activates the row on first use inside
`live_callback` (single-flighted by the live mutex), validates the live registrations against the
recording (`same_registrations`; mismatch promotes the row to eager), and translates placeholder →
live callback ids per invoke. The worker never holds asleep state.

The worker-side `registerAsleep`/`installStandIn`/`wakeAsleepOwner` machinery (including the
slot-adoption rework of 2026-12-10) is **not on the production path** — no host caller exists. It is
inert dead code, repro-proven in isolation, retained temporarily because removal surgery touches the
live register paths; final assembly decides whether to excise it. Any future host-mirror path
(scoped captures, sections, routes — the recording format already captures them) supersedes both.

## What this does not change

The compat-mode fallback stays: if the loader misbehaves for any plugin, that plugin runs resident
exactly as today. Worst case is today's behavior, never worse.
