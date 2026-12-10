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

### Runtime guard (the correctness heart)

A plugin that starts lazy gets a `ctx` exposing only lazy-safe services. During `apply`, Node side
effects (timers, sockets, fs watches, child processes) are observed. Anything outside the lazy-safe
set — an event hook, `ctx.on(...)`, a timer, a `ctx.provide` others consume — **promotes the plugin
to resident, at once and permanently for that plugin version**. The static classifier (wrong ≥16%
of the time) is only a conservative pre-filter: a plugin it calls eager never starts lazy. The guard,
never the classifier, decides correctness.

### Service map (to be encoded as data)

| service | lazy-safe? | why |
|---|---|---|
| `tools.register` | yes | registration is data; replayable from a recording |
| `commands.register` | yes | same |
| static `systemPrompt` sections | yes | same |
| `sessionController` reads | yes | passive reads go through host service calls |
| event hooks / `ctx.on(...)` | no | needs a live listener |
| timers, sockets, fs watches, subprocesses | no | live OS resources |
| `ctx.provide` consumed by others | no | other plugins depend on the live object |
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

## What this does not change

The compat-mode fallback stays: if the loader misbehaves for any plugin, that plugin runs resident
exactly as today. Worst case is today's behavior, never worse.
