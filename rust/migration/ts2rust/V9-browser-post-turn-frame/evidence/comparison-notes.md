# Original oracle vs Rust browser comparison

## Implemented parity surfaces

1. **Session title/top bar.** Before this change Rust always rendered an empty `cr-titleCluster` and an unconditional blank header. It now derives the selected `SessionRow`, terminal title, and upward-only subagent ancestry from live session state, renders parent crumb buttons and terminal plain-text crumb, and hides title chrome while the session is genuinely blank.
2. **Chat/Trajectory tabs.** Before there were no tabs. The active nonblank session now renders the fixed Chat and Trajectory registrations in oracle order, localized through `shell_copy.json`, with real selected-view state. Chat preserves the existing transcript; Trajectory renders typed rows projected from the existing bounded `BrowserTranscriptProjection` rather than a screenshot or static fixture.
3. **Environment panel.** Before there was no right-side session panel. The Chat view now has a docked-by-default session panel when the measured width inequality has room, overlay presentation when explicitly toggled without room, a flat-list toggle in header utilities, and a Working-folder row using projected `workingDirectory` first, session cwd second, workspace path third.
4. **Narrower content/composer axis.** Before Rust wrote an approximate `calc(100vw - occupied)` column value and did not publish composer or viewport measurements. It now uses ResizeObserver measurement and publishes exact pixel CSSOM lengths for column width, viewport width/height, and composer height; the existing oracle CSS computes the 680/64%/880 content width and +32 composer card maximum.
5. **Concrete model label and effort.** Before Rust stored only `(model,label)` and always used the default catalog row, with no effort span. It now resolves session `modelSelection.next` from the exact projection baseline, folds post-baseline `model/selection` events, keeps an optimistic local selection until the durable echo arrives, and renders catalog effort display names through `.ms-triggerEffort` (`high` -> `High` when catalog metadata says so).
6. **Turn/step counter.** Before `.ib-dock` was empty. It now renders the oracle activity pill in the composer dock using `sessionStats` as the whole-log baseline and a bounded post-baseline fold. Detailed mode shows `{turns} turns {steps} steps` plus optional decode speed; compact mode follows the oracle speed-only rule.

## Preserved central behavior

- `BrowserWebSocketMux`, follow generation cancellation, session-follow snapshots/events, live transcript projection, blank-session reuse, prompt cancellation, and terminal/browser/file right-sidebar logic were not replaced.
- Existing `BrowserUsagePanel` per-turn usage rendering is unchanged.
- The browser WASM dependency graph remains isolated: the new fold is browser-local JSON/typed-wire logic; no `dsh-prelude`, native LLM, session-stats, GPUI, or ui-trajectory dependency was added to `dsh-client-web` for wasm.
- Existing memory bounds remain in force. Transcript events/rows use the pre-existing bounded cache/projection. The live stats fold is recomputed over that bounded cache while whole-log counts come from the projection baseline; pending tool calls are additionally capped at 512 in each recomputation.

## Known differences from the full TypeScript oracle

- The Rust shell has no general slot registry for `conversation.session.header.actions`, lineage badges, context-menu button, view-pinning actions, or composer stat dialogs. The fixed chrome needed for the reported defects is real and state-driven, but plugin-contributed oracle slots are not yet composed.
- The activity pill is a plain reading. The oracle upgrades to a button with a timing dialog when llm/tool/ttft/decode facts exist.
- The Trajectory tab is a narrow typed transcript projection, not the full oracle trajectory ledger with virtualization, grouping, toolbar, inspector, and detailed timing/request schema tabs. The separate `dsh-client-ui-trajectory` crate currently depends on native prelude crates and therefore was not introduced into the browser WASM dependency graph.
- Project path display uses the absolute parent path. The oracle's host-aware home abbreviation was not available through the composed browser wire state.
- Panel dock fitness is computed from the same center/content/reserve arithmetic in Rust rather than by observing a CSS dock probe because the oracle slot/probe mechanism is not present in this shell.

## Runtime screenshot evidence

No real post-turn browser screenshot was captured in this lane: `DEEPSEEK_API_KEY` is absent in the execution environment, so a real model browser turn could not be produced safely or truthfully. The evidence therefore uses exact oracle source values, the Rust DOM/state implementation, CSS geometry, and validation commands. No mock screenshot fixture was added.
