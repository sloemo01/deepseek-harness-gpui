# fleet51 usage-panel-dismiss-residual evidence

Lane: `usage-panel-dismiss-residual`  
Exact central candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`  
TypeScript/React oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (clean)  
Validation window: `2026-11-29T09:24-09:31Z`  
Verdict: **FAIL — 4 user-visible defects**

This lane did **not** blindly copy fleet45. The exact candidate implementation changed materially: `usage.rs`, `turn_tail.rs`, `controls.rs`, `main.rs`, and legacy `u115a/view.rs` hashes all differ from fleet48/fleet45, while the shared token-format implementation is unchanged (`mechanical_compare.json`). The central43a8 rewrite removed the prior u116b gesture state machine and replaced it with a bare shell-owned `BTreeSet` toggle. That change fixes the old mouse-down trigger-timing defect but regresses outside and Escape dismissal.

## Artifact index

- `result.json` — final machine-readable verdict and fleet45 overlap classification.
- `defects.json` — exact defect reproduction steps and references.
- `pass-fail-matrix.json` — behavior matrix.
- `mechanical_compare.json` — exact-candidate predicates, hashes, and line references.
- `binary-verification.json` and `build-manifest-copy.json` — runtime freshness verification.
- `runtime-lock.json` and `runtime-lock-final.json` — serialized runtime lock observations.
- `validate_static.py`, `validate_static.stdout.json`, `commands.txt` — reproducible static extraction/check commands.
- `excerpts/` — small numbered exact-candidate and oracle source excerpts. No binaries, target dirs, node_modules, payload caches, or extraction trees were copied.

## Runtime freshness / serialization record

The manifest is present and exact for the required candidate:

- candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`
- built at: `2026-11-29T09:24:01.185045+00:00`
- verified at: `2026-11-29T09:29:52Z` approximately (exact value in `binary-verification.json`)
- `dsh` sha256 `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3`, size `58126752` — matched manifest
- `dsh-gpui` sha256 `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`, size `59335840` — matched manifest

No `dsh`/`dsh-gpui` process was launched. At `2026-11-29T09:29:52.019179Z`, `/tmp/dsh51-runtime-lock` was present and owned by `lane=memory-payload-node-attribution pid=79016 acquired=2026-11-29T09:29:33Z`; subsequent checks through `2026-11-29T09:32:29.708496Z` still showed other lane owners (`runtime-lock-final.json`). Per lane rules this lane never steals another lane's lock. Because the counted failures are direct consequences of immutable exact-candidate state wiring (there is no code path that can remove `usage_open_turns` on outside pointer or Escape), the static proof is decisive; runtime rows are marked blocked/not run rather than invented. `result.json` therefore uses empty `binary_built_at` as required for static-only validation even though the binary freshness metadata above was verified.

## Exact-source oracle comparison

Small numbered excerpts are in `excerpts/`; the important comparisons are:

### Content — PASS

Oracle `TurnUsagePanel.tsx:68-104` emits rows in this order when present: provider/model routes, cache hit, input, cache read, cache write, output with reasoning suffix. Candidate `rust/crates/client/ui-chat/src/units/u116b/usage.rs:40-111` projects the same optional rows in the same order, and `usage.rs:113-197` renders the same title/total/rule/details structure. Oracle formatting is in `token-format.ts`; candidate `u115a/format.rs` re-exports `dsh_client_ui_core::chat::format`, whose implementation is byte-identical to fleet48 (`mechanical_compare.json hash_compare.format`).

### Completed-turn timing and detailed-mode gate — PASS

Oracle `TurnTailNodeView.tsx:47-76` returns before action rendering when `closing === null` and passes `usageAction` only for detailed mode with `tokenUsage`. Candidate `turn_tail.rs:157-174` returns before `usage_action` when `data.closing` is absent and constructs it only when `model.detailed_usage` and `data.token_usage` exist.

### Trigger click timing — PASS; fleet45 D6 fixed

Oracle uses a button `onClick` (`TurnUsagePanel.tsx:42-48`). Candidate `controls.rs:29-35` uses `.on_click` and non-held Enter/Space, with no `on_mouse_down` activation. `main.rs:20142-20143` toggles insert/remove only after that click callback. Thus fleet45 D6 (mouse-down close / press-drag-away close) is fixed at central43a8.

### Outside dismissal — FAIL, UP51-D1

Oracle closes on outside `pointerdown` (`useDismissOnOutsidePointer.ts:24-32`) and treats both trigger root and portaled panel as inside (`stat-dialog.ts:28-33`). Candidate `usage.rs:243-251` only wraps the fixed panel in `gpui::deferred`; it has no `on_mouse_down_out` or other close callback. Root shell mouse handling at `main.rs:20697-20714` updates input modality and closes only the language menu. `mechanical_compare.json` enumerates every `usage_open_turns` mutation: construction, session replacement clears, trigger toggle, and capacity eviction. No outside gesture can clear it. Reproduction: open the panel, press/click a genuinely outside transcript/composer/chrome location; it remains open.

This is a **new regression/reintroduction** relative to fleet45, where D1 was classified fixed.

### Escape dismissal — FAIL, UP51-D2

Oracle closes on every document keydown with `e.key === 'Escape'` (`stat-dialog.ts:34-47`). Candidate `escape_key_down` (`main.rs:9727-9737`) delegates only to `close_drawer_surface`; that function (`main.rs:10828-10852`) handles terminal shell menu, settings, sidebar-more, and drawer state, with no usage state. `close_stats_popover_on_escape` (`main.rs:7807-7814`) only clears composer stats, not turn usage. Reproduction: open the panel and press plain unmodified Escape; it remains open.

This is a **new regression** relative to fleet45 basic Escape behavior. Fleet45 D7 filtered-context edges are stale/superseded because even the plain path is broken now.

### Sibling exclusion — FAIL, UP51-D3

Oracle comments explicitly require keyboard activation of a sibling to close the first dialog before the sibling opens (`stat-dialog.ts:28-31`), implemented by capture-phase click closure at `stat-dialog.ts:39-47`. Candidate stores open panels in multi-member `BTreeSet<u32>` (`main.rs:4751`). The toggle at `main.rs:20138-20155` inserts/removes only the activated turn and never clears siblings; the `MAX_RESIDENT_TURN_TAILS` eviction is capacity management at 256, not exclusivity. Reproduction: open turn 1 usage, then activate turn 2 usage by mouse or keyboard; both remain open.

This is **residual from fleet45**, broadened because even mouse sibling activation now leaves the first panel open due to UP51-D1.

### Placement/clamping/scrolling — FAIL, UP51-D4

Oracle CSS supplies viewport-derived `max-height`, `overflow-y: auto`, viewport insets, anchor clamps, and `position-try` fallbacks (`stat-dialog.module.css:24-34,106-149`). Candidate `usage.rs:243-251` remains fixed at `.absolute().bottom(px(36.0)).left(px(0.0))` with no max height, overflow scrolling, clamping, or flip fallback. Reproduction: open a long route/content panel or one near a viewport edge; it can clip/overflow instead of flip/clamp/scroll.

This is **residual unchanged** from fleet45 D4.

### Session replacement — PASS

Candidate clears `usage_open_turns` on new session/session selection/session id replacement (`main.rs:10929-10931`, `main.rs:12104-12107`, `main.rs:20556-20563`). This does not mitigate the missing in-session outside/Escape dismissal.

## Fleet45 overlap classification

| fleet45 item | central43a8 classification |
|---|---|
| D1 outside pointer dismissal | **new regression/reintroduced** as UP51-D1 |
| D2 basic Escape dismissal | **new regression** as UP51-D2 |
| D3 sibling exclusion | **residual and broadened** as UP51-D3 |
| D4 placement/clamping/flip/scroll | **residual unchanged** as UP51-D4 |
| D5 legacy u115a dead implementation | residual maintenance trap, still not counted; `usage_lines` remains in `u115a/view.rs:1136-1187`, while the u115a turn tail delegates to u116b at `view.rs:1242-1254` |
| D6 trigger press close | **fixed** by click-only activation in `controls.rs:29-35` |
| D7 filtered Escape edges | **stale/superseded** by UP51-D2; plain Escape no longer closes at all |

## Pass/fail matrix summary

| Behavior | Verdict |
|---|---|
| Detail row set/order/content, optional facts, formatting, reasoning suffix | PASS |
| Usage action only after completion and only in detailed mode | PASS |
| Trigger activation at click time, not mouse-down | PASS |
| Same-trigger click toggles closed | PASS |
| Outside pointerdown/click dismissal | FAIL — UP51-D1 |
| Plain Escape dismissal | FAIL — UP51-D2 |
| Sibling activation leaves exactly one panel open | FAIL — UP51-D3 |
| Viewport clamping/flip/scrolling | FAIL — UP51-D4 |
| Click inside panel does not itself close | PASS |
| Session replacement clears stale usage panels | PASS |
| Runtime GUI probe | blocked/not run; lock owned by another lane, static wiring decisive |

## Constraints compliance

No product source files were edited; no commits, pushes, PRs, branch switches, cargo builds, broad test suites, dependency installs, or extra worktrees. Exact candidate source was read using `git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:path`, not the mutable parent checkout. No GUI/app process was launched and no temporary runtime state was created by this lane. Artifacts are small source excerpts, JSON, scripts, and text logs only.
