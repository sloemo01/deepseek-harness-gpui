# Plugin load mode (EAGER / LAZY)

The oracle imports and applies every enabled plugin's Host half at startup.
Lazy activation (WALLS Wall 7) is an optimisation on top of that and must not
be observable, so the classifier is built to keep plugins eager unless proven
otherwise.

## What is recorded (plugin-tier-index, schema 2)

Per package with a Host entry:

- `load_mode`:
  - `eager`: load at startup, exactly like the oracle.
  - `lazy_candidate`: the static scan found no boot evidence, and the package has entry points of its own (commands, tools, model providers or route prefixes). It is still loaded eagerly.
  - `lazy`: reserved for a recorded activation trace. The scan never sets it.
- `boot_evidence`: why the package stays eager.
  - `event-hook`: subscribes to `x/y` events.
  - `interceptor`: `.intercept`, `registerInterceptor` or `registerMessageProjection`.
  - `timer`: `setInterval` or cron.
  - `watcher`: file-system watchers.
  - `listener`: `createServer`, a WebSocket server, `process.on` or `.listen(<port>)`.
  - `service-provider`: `.provide('…')`, `.plugin(` or `.effect(`.
  - `global-patch`: prototype or `globalThis` assignment, or loader patching.
  - `index-inject`: pushes Web client index rows at boot.
  - `opaque`: `eval`, `new Function`, a dynamic `import()`, or Host source the scan could not read.
  - `no-entry-point`: nothing that could wake it.
- `always_load`: the user's per-plugin override. Carried across refreshes.
- `promoted_eager`: a runtime promotion after boot-dependent behaviour. Carried across refreshes and kept when the version changes.

`effective_load_mode()` returns eager whenever `always_load` or `promoted_eager` is set.

## Why the scan only vetoes

A lexical scan can prove a hook is present. It cannot prove a hook is absent:
bundlers rename `ctx`, and code can build event names dynamically. Matching
code therefore keeps a package eager, while a clean scan yields only
`lazy_candidate`.

`lazy` will come from an on-device trace of what `apply()` did during a normal
eager load. A package qualifies only if every recorded registration can be
replayed. Plugin code under `client/` and `client.*` files is excluded, because
the Node worker never loads it.

## Behaviour today

Unchanged: every row still activates at boot
(`activate_with_bridge_provider`). The fields are data only.

## Still to build before anything loads lazily

1. An activation trace in the node worker that wraps `ctx` during `apply()`, keyed by digest.
2. A persisted registration snapshot (tool schemas, slash commands, model picker rows, settings entries). The host replays it so that entry points are visible before the plugin loads, as they are in the oracle.
3. A deferred-row path in the loader, plus promotion on observed boot dependence.
4. Idle teardown. Deferred from v1: an activated plugin stays loaded, because unloading drops in-memory state.

## Measured split

Measured on 2026-12-08 over the installed third-party packages on the test VM (4 packages):

| package | mode | evidence |
|---|---|---|
| @michengai/dsh-codex-ui | eager | event-hook, service-provider, no-entry-point |
| dsh-claude-style | eager | event-hook, timer, listener, service-provider, opaque, no-entry-point |
| dsh-liang-skin | eager | service-provider, no-entry-point |
| dsh-wallpaper-engine | eager | timer, listener, service-provider, no-entry-point |

A market-wide split was not measured. The committed market scan data holds only
aggregate counts plus a per-repo bucket and dependency tags, and no per-repo
Host source or signals were kept. Producing the split needs a new scan, which
the never-rescan rule forbids unless the user lifts it.
