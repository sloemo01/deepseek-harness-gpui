# fleet52 lane `usage-panel-dismiss-residual` evidence

- Exact central candidate: `c9ff5b7565c004d124b2c523119c712b01256938`
- TypeScript/React oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`, clean at validation time
- Validation window: `2026-11-29T10:03-10:05Z`
- Verdict: **FAIL — 4 user-visible defects**

This lane did not blindly copy fleet45 or fleet51 conclusions. Every counted predicate was recomputed from immutable exact-candidate objects with `git show c9ff5b7565c004d124b2c523119c712b01256938:path` by `validate_static.py`; results are in `mechanical_compare.json` and `validate_static.stdout.json`. As an additional freshness check, the exact relevant candidate files are byte-identical to central43a8/fleet51 (`changed_since_fleet51=false` for `usage.rs`, `turn_tail.rs`, `controls.rs`, `main.rs`, `format.rs`, and legacy `u115a/view.rs`), while they differ materially from fleet45/fleet48. That identity explains why the same architectural verdict applies, but the evidence here is the new exact-candidate extraction.

## Artifact index

- `result.json` — final machine-readable verdict and fleet45 overlap classification.
- `defects.json` — exact defect reproduction steps and references.
- `pass-fail-matrix.json` — behavior matrix.
- `mechanical_compare.json` — exact-candidate predicates, hashes, and line references.
- `binary-verification.json` and `build-manifest-copy.json` — runtime freshness verification.
- `runtime-lock.json` and `runtime-lock-final.json` — serialized runtime lock observations.
- `validate_static.py`, `validate_static.stdout.json`, `commands.txt` — reproducible static extraction/check commands.
- `excerpts/` — small numbered exact-candidate and oracle source excerpts. No binaries, target dirs, node_modules, payload caches, or extraction trees were copied.

## Binary freshness / runtime serialization

`/Users/devin/dsh-fleet52-runtime/build-manifest.json` is present, exact, and fresh for the required candidate:

- manifest candidate: `c9ff5b7565c004d124b2c523119c712b01256938`
- built at: `2026-11-29T09:59:45.796335+00:00`
- verified at: `2026-11-29T10:03:03.045400Z`
- `dsh` sha256 `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40`, size `58411904` — matched manifest
- `dsh-gpui` sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`, size `59335840` — matched manifest

No `dsh`/`dsh-gpui` process was launched. `/tmp/dsh52-runtime-lock` was present and owned by other lanes at both checks: `composer-icons-geometry-residual` at `2026-11-29T10:03:03Z` and `sync-session-multiclient-residual` at `2026-11-29T10:04:12Z` (`runtime-lock-final.json`). Per lane rules this lane never steals another lane's lock. Runtime rows are therefore blocked/not run. This is not a product-runtime claim; the counted failures are direct consequences of immutable exact-candidate state wiring (there is no code path that removes `usage_open_turns` for outside pointer or Escape), so static proof is decisive. The structured-output `binary_built_at` is empty because this is static-only/blocked validation, even though binary freshness was verified above.

## Exact commands

Representative exact commands are recorded in `commands.txt`; the extraction script implements binary hashing and JSON emission without copying large runtime state. Key commands/forms:

```sh
git -C /Users/devin/repos/deepseek-harness-gpui cat-file -t c9ff5b7565c004d124b2c523119c712b01256938
git -C /Users/devin/repos/deepseek-harness-gpui diff --name-only 94dca89161d346718661593dcac0d0b06be36273 c9ff5b7565c004d124b2c523119c712b01256938 -- rust/crates/client/ui-chat/src/units/u116b rust/apps/dsh-gpui/src/main.rs rust/crates/client/ui-chat/src
git -C /Users/devin/repos/deepseek-harness-gpui show c9ff5b7565c004d124b2c523119c712b01256938:rust/crates/client/ui-chat/src/units/u116b/usage.rs
git -C /Users/devin/repos/deepseek-harness-gpui show c9ff5b7565c004d124b2c523119c712b01256938:rust/crates/client/ui-chat/src/units/u116b/turn_tail.rs
git -C /Users/devin/repos/deepseek-harness-gpui show c9ff5b7565c004d124b2c523119c712b01256938:rust/crates/client/ui-chat/src/units/u116b/controls.rs
git -C /Users/devin/repos/deepseek-harness-gpui show c9ff5b7565c004d124b2c523119c712b01256938:rust/apps/dsh-gpui/src/main.rs
shasum -a 256 /Users/devin/dsh-fleet52-runtime/dsh /Users/devin/dsh-fleet52-runtime/dsh-gpui
python3 validate_static.py
```

## Oracle comparison and pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| Behavior | Verdict at exact c9ff5b75 |
|---|---|
| Detail row set/order/content, optional facts, compact/exact token formatting, cache-hit rounding, reasoning suffix | PASS |
| Usage action appears only after turn closing data and only in detailed performance mode | PASS |
| Trigger activates on completed click, not mouse-down; press-drag-release-away does not toggle | PASS — fleet45 D6 fixed |
| Same-trigger click toggles open panel closed | PASS |
| Outside pointerdown/click dismisses panel | **FAIL — UP52-D1** |
| Plain unmodified Escape dismisses panel | **FAIL — UP52-D2** |
| Sibling mouse or keyboard activation leaves exactly one usage panel open | **FAIL — UP52-D3** |
| Panel clamps/flips within viewport and scrolls long content | **FAIL — UP52-D4** |
| Clicking inside the open panel does not itself dismiss it | PASS |
| Session selection/replacement clears stale usage panels | PASS |
| Runtime GUI probe | blocked/not run due to serialized lock ownership; static wiring decisive |

### Content — PASS

Oracle `TurnUsagePanel.tsx:68-104` emits rows in this order when present: provider/model routes, cache hit, input, cache read, cache write, output with reasoning suffix. Candidate `rust/crates/client/ui-chat/src/units/u116b/usage.rs:40-111` projects the same optional rows in the same order, and `usage.rs:113-197` renders the same title/total/rule/details structure. Oracle formatting is `token-format.ts`; candidate `rust/crates/client/ui-core/src/chat/format.rs` is byte-identical to fleet45/fleet48 (`mechanical_compare.json hash_compare.format`).

### Completed-turn timing and detailed-mode gate — PASS

Oracle `TurnTailNodeView.tsx:47-76` returns before action rendering when `closing === null` and passes `usageAction` only for detailed mode with `tokenUsage`. Candidate `turn_tail.rs:157-174` returns before `usage_action` when `data.closing` is absent and constructs it only when `model.detailed_usage` and `data.token_usage` exist.

### Trigger click timing — PASS; fleet45 D6 fixed

Oracle uses a button `onClick` (`TurnUsagePanel.tsx:42-48`). Candidate `controls.rs:29-35` uses `.on_click` and non-held Enter/Space, with no `on_mouse_down` activation. `main.rs:20142-20143` toggles insert/remove only after that click callback. Thus fleet45 D6 (mouse-down close / press-drag-away close) is fixed at c9ff5b75.

## Defects

Full details and reproduction steps are in `defects.json`.

1. **UP52-D1 moderate — outside pointer/click dismissal is absent.** Oracle closes on outside `pointerdown` and treats both trigger root and portaled panel as inside (`useDismissOnOutsidePointer.ts:24-32`, `stat-dialog.ts:28-33`). Candidate `usage.rs:243-251` only wraps the fixed panel in `gpui::deferred`; it has no `on_mouse_down_out` or other close callback. Root shell mouse handling at `main.rs:20697-20714` updates input modality and closes only the language menu. `mechanical_compare.json` enumerates every `usage_open_turns` mutation: construction, session replacement clears, trigger toggle, and capacity eviction. No outside gesture can clear it. This is a **new regression/reintroduction relative to fleet45**.
2. **UP52-D2 moderate — Escape never dismisses TurnUsagePanel.** Oracle closes on document keydown with `e.key === 'Escape'` (`stat-dialog.ts:34-47`). Candidate `escape_key_down` (`main.rs:9727-9737`) delegates only to `close_drawer_surface`; that function (`main.rs:10828-10852`) handles terminal shell menu, settings, sidebar-more, and drawer state, with no usage state. `close_stats_popover_on_escape` (`main.rs:7807-7814`) only clears composer stats, not turn usage. This is a **new regression relative to fleet45 basic Escape behavior**; fleet45 D7 edge filtering is stale/superseded because even the plain path is broken.
3. **UP52-D3 minor — sibling trigger activation leaves multiple panels open.** Oracle explicitly requires keyboard activation of a sibling to close the first dialog before the sibling opens (`stat-dialog.ts:28-31`) and implements it with capture-phase click closure (`stat-dialog.ts:39-47`). Candidate stores open panels in multi-member `BTreeSet<u32>` (`main.rs:4751`). The toggle at `main.rs:20138-20155` inserts/removes only the activated turn and never clears siblings; the `MAX_RESIDENT_TURN_TAILS` eviction is capacity management, not exclusivity. This is **residual from fleet45**, broadened because outside dismissal is absent.
4. **UP52-D4 moderate — panel placement lacks viewport clamping, flip fallbacks, and scrolling.** Oracle CSS supplies viewport-derived `max-height`, `overflow-y: auto`, viewport insets, anchor clamps, and `position-try` fallbacks (`stat-dialog.module.css:24-34,106-149`). Candidate `usage.rs:243-251` remains fixed at `.absolute().bottom(px(36.0)).left(px(0.0))` with no max height, overflow scrolling, clamping, or flip fallback. This is **residual unchanged from fleet45 D4**.

Uncounted wiring-trap note: fleet45 D5 legacy u115a usage implementation remains present at `u115a/view.rs:1136-1187`; the u115a turn tail delegates to u116b at `view.rs:1242-1254`. It remains a maintenance trap but is not counted as a separate user-visible defect, matching prior accounting.

## Fleet45 overlap classification

| fleet45 item | exact c9ff5b75 classification |
|---|---|
| D1 outside pointer dismissal | **new regression/reintroduced** as UP52-D1 |
| D2 basic Escape dismissal | **new regression** as UP52-D2 |
| D3 sibling exclusion | **residual and broadened** as UP52-D3 |
| D4 placement/clamping/flip/scroll | **residual unchanged** as UP52-D4 |
| D5 legacy u115a dead implementation | residual maintenance trap, still not counted |
| D6 trigger press close | **fixed** by click-only activation in `controls.rs:29-35` |
| D7 filtered Escape edges | **stale/superseded** by UP52-D2 because plain Escape no longer closes at all |

## Constraints compliance

No product source files were edited; no commits, pushes, PRs, branch switches, cargo builds, broad test suites, dependency installs, or extra worktrees. Exact candidate source was read using immutable `git show c9ff5b7565c004d124b2c523119c712b01256938:path`, not the mutable parent checkout. No GUI/app process was launched and no runtime temp state was created by this lane. Artifacts are small source excerpts, JSON, scripts, and text logs only.
