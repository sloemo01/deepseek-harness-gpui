# fleet53 lane `usage-panel-dismiss-residual` evidence

- Exact central candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`
- TypeScript/React oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`, clean at validation time
- Validation window: `2026-11-29T10:58-11:01Z`
- Verdict: **FAIL — 4 user-visible defects**

This lane did not blindly copy fleet45/fleet52 conclusions. `validate_static.py` re-extracted immutable exact-candidate objects with `git show 6839679c8d6163bd9a392e397c242a1b385b661f:path`, recomputed every predicate, mechanically compared the oracle, enumerated every `usage_open_turns` mutation, and wrote `mechanical_compare.json` plus numbered excerpts. As an additional freshness check, `diff-c9ff-relevant.txt` is empty for the relevant files versus fleet52 and `mechanical_compare.json` shows their hashes unchanged since c9ff5b75; that identity explains continuity but is not the evidence itself.

## Artifact index

- `result.json` — final machine-readable verdict and fleet45 overlap classification.
- `defects.json` — exact defect reproduction steps and references.
- `pass-fail-matrix.json` — behavior matrix.
- `mechanical_compare.json` — exact-candidate predicates, hashes, line references, oracle facts.
- `binary-verification.json` and `build-manifest-copy.json` — runtime freshness verification.
- `runtime-lock.json` and `runtime-lock-final.json` — serialized runtime lock observations.
- `validate_static.py`, `validate_static.stdout.json`, `logs/validate_static.stdout.json`, `commands.txt` — reproducible extraction/check commands.
- `diff-c9ff-relevant.txt` — empty relevant-path diff versus the immediate prior fleet52 candidate.
- `excerpts/` — small numbered exact-candidate and oracle source excerpts. No binaries, target dirs, node_modules, payload caches, or extraction trees were copied.
- No screenshots: no GUI/app process was launched because the serialized runtime lock was owned by another lane; static wiring is decisive for counted failures.

## Binary freshness / runtime serialization

`/Users/devin/dsh-fleet53-runtime/build-manifest.json` is present and exact for the required candidate:

- manifest candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`
- built at: `2026-11-29T10:56:56.692688+00:00`
- verified at: `2026-11-29T10:58:49.642911Z`
- `dsh` sha256 `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0`, size `59119360` — matched manifest
- `dsh-gpui` sha256 `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed`, size `59335328` — matched manifest

No `dsh`/`dsh-gpui`/app process was launched. `/tmp/dsh53-runtime-lock` was present at the initial check and owned at final check (`2026-11-29T11:00:35Z`) by `commands-goal-plan-permission-residual`, live pid `96307`. Per lane rules this lane never steals another lane's lock. Runtime rows are therefore blocked/not run. This is not a product-runtime pass claim; the counted failures are direct consequences of immutable exact-candidate state wiring. In particular, the complete exact-source `usage_open_turns` mutation set is construction (`main.rs:6377`), session replacement/selection clears (`10930`, `12106`, `20563`), trigger toggle/removal (`20142-20149`), and read/projection (`19982`, `20172`). No outside-pointer or Escape path mutates it. The structured-output `binary_built_at` is empty because this is static-only/blocked validation, even though binary freshness was verified above.

## Exact commands

Representative exact commands are recorded in `commands.txt`; the extraction script implements binary hashing and JSON emission without copying large runtime state. Key forms:

```sh
git -C /Users/devin/repos/deepseek-harness-gpui show 6839679c8d6163bd9a392e397c242a1b385b661f:rust/crates/client/ui-chat/src/units/u116b/usage.rs
git -C /Users/devin/repos/deepseek-harness-gpui show 6839679c8d6163bd9a392e397c242a1b385b661f:rust/crates/client/ui-chat/src/units/u116b/turn_tail.rs
git -C /Users/devin/repos/deepseek-harness-gpui show 6839679c8d6163bd9a392e397c242a1b385b661f:rust/crates/client/ui-chat/src/units/u116b/controls.rs
git -C /Users/devin/repos/deepseek-harness-gpui show 6839679c8d6163bd9a392e397c242a1b385b661f:rust/apps/dsh-gpui/src/main.rs
git -C /Users/devin/repos/deepseek-harness-gpui diff --name-only c9ff5b7565c004d124b2c523119c712b01256938 6839679c8d6163bd9a392e397c242a1b385b661f -- rust/crates/client/ui-chat/src/units/u116b rust/crates/client/ui-chat/src/units/u115a rust/apps/dsh-gpui/src/main.rs rust/crates/client/ui-core/src/chat/format.rs
shasum -a 256 /Users/devin/dsh-fleet53-runtime/dsh /Users/devin/dsh-fleet53-runtime/dsh-gpui
python3 validate_static.py
```

## Oracle comparison and pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| Behavior | Verdict at exact 6839679c |
|---|---|
| Detail row set/order/content, optional facts, compact/exact token formatting, cache-hit rounding, reasoning suffix | PASS (static exact-source oracle match) |
| Usage action appears only after turn closing data and only in detailed performance mode | PASS |
| Trigger activates on completed click, not mouse-down; press-drag-release-away does not toggle | PASS — fleet45 D6 fixed |
| Same-trigger click toggles open panel closed | PASS |
| Outside pointerdown/click dismisses panel | **FAIL — UP53-D1** |
| Plain unmodified Escape dismisses panel | **FAIL — UP53-D2** |
| Sibling mouse or keyboard activation leaves exactly one usage panel open | **FAIL — UP53-D3** |
| Panel clamps/flips within viewport and scrolls long content | **FAIL — UP53-D4** |
| Clicking inside the open panel does not itself dismiss it | PASS |
| Session selection/replacement clears stale usage panels | PASS |
| Runtime GUI probe | blocked/not run due to serialized lock ownership; static wiring decisive |

### Content — PASS

Oracle `TurnUsagePanel.tsx:68-104` emits rows in this order when present: provider/model routes, cache hit, input, cache read, cache write, output with reasoning suffix. Candidate `rust/crates/client/ui-chat/src/units/u116b/usage.rs:40-111` projects the same optional rows in the same order, and `usage.rs:113-197` renders the same title/total/rule/details structure. Oracle formatting is `token-format.ts:9-98`; candidate `rust/crates/client/ui-core/src/chat/format.rs:8-123` implements the same compact scaling, exact grouping, positive-tie percentage rounding, and near-100% distinguishing precision.

### Completed-turn timing and detailed-mode gate — PASS

Oracle `TurnTailNodeView.tsx:47-50` returns before action rendering when `closing === null` and `:74-76` passes `usageAction` only for detailed mode with `tokenUsage`. Candidate `turn_tail.rs:157-174` returns before `usage_action` when `data.closing` is absent and constructs it only when `model.detailed_usage` and `data.token_usage` exist. `main.rs:19976-19981` derives the detailed-mode boolean from the same `ui-chat/performanceUsage` setting.

### Trigger click timing — PASS; fleet45 D6 fixed

Oracle uses a button `onClick` (`TurnUsagePanel.tsx:42-48`). Candidate `controls.rs:29-35` uses `.on_click` and non-held Enter/Space, with no `on_mouse_down` activation. `main.rs:20142-20144` toggles insert/remove only after that click callback. Thus fleet45 D6 (mouse-down close / press-drag-away close) remains fixed at exact 6839679c.

## Defects

Full details and reproduction steps are in `defects.json`.

1. **UP53-D1 moderate — outside pointer/click dismissal is absent.** Oracle closes on outside `pointerdown` and treats both trigger root and portaled panel as inside (`useDismissOnOutsidePointer.ts:24-32`, `stat-dialog.ts:28-33`), with capture-phase click closure at `stat-dialog.ts:39-47`. Candidate `usage.rs:243-251` only wraps the fixed panel in `gpui::deferred`; it has no `on_mouse_down_out` or other close callback. Root shell mouse handling at `main.rs:20697-20714` updates input modality and closes only the language menu. `mechanical_compare.json` enumerates every `usage_open_turns` mutation; no outside gesture can clear it. This is a **new regression/reintroduction relative to fleet45**, unchanged at exact source level since fleet52.
2. **UP53-D2 moderate — Escape never dismisses TurnUsagePanel.** Oracle closes on document keydown with `e.key === 'Escape'` (`stat-dialog.ts:34-47`). Candidate `escape_key_down` (`main.rs:9727-9737`) delegates only to `close_drawer_surface`; that function (`main.rs:10828-10852`) handles terminal shell menu, settings, sidebar-more, and drawer state, with no usage state. `close_stats_popover_on_escape` (`main.rs:7807-7814`) only clears composer stats, not turn usage. This is a **new regression relative to fleet45 basic Escape behavior**; fleet45 D7 edge filtering is stale/superseded because even the plain path is broken.
3. **UP53-D3 minor — sibling trigger activation leaves multiple panels open.** Oracle explicitly requires keyboard activation of a sibling to close the first dialog before the sibling opens (`stat-dialog.ts:28-31`) and implements it with capture-phase click closure (`stat-dialog.ts:39-47`). Candidate stores open panels in multi-member `BTreeSet<u32>` (`main.rs:4751`). The toggle at `main.rs:20138-20155` inserts/removes only the activated turn and never clears siblings; the `MAX_RESIDENT_TURN_TAILS` eviction is capacity management, not exclusivity. This is **residual from fleet45**, broadened because outside dismissal is absent.
4. **UP53-D4 moderate — panel placement lacks viewport clamping, flip fallbacks, and scrolling.** Oracle CSS supplies viewport-derived `max-height`, `overflow-y: auto`, viewport insets, anchor clamps, and `position-try` fallbacks (`stat-dialog.module.css:24-34,106-149`). Candidate `usage.rs:243-251` remains fixed at `.absolute().bottom(px(36.0)).left(px(0.0))` with no max height, overflow scrolling, clamping, or flip fallback. This is **residual unchanged from fleet45 D4**.

Uncounted wiring-trap note: fleet45 D5 legacy u115a usage implementation remains present at `u115a/view.rs:1136-1187`; the u115a turn tail delegates to u116b at `view.rs:1189-1254`, while the shell-driven path supplies shell-owned interaction through `render_row_with_interactions`. It remains a maintenance trap but is not counted as a separate user-visible defect, matching prior accounting.

## Fleet45 overlap classification

| fleet45 item | exact 6839679c classification |
|---|---|
| D1 outside pointer dismissal | **new regression/reintroduced** as UP53-D1 |
| D2 basic Escape dismissal | **new regression** as UP53-D2 |
| D3 sibling exclusion | **residual and broadened** as UP53-D3 |
| D4 placement/clamping/flip/scroll | **residual unchanged** as UP53-D4 |
| D5 legacy u115a dead implementation | residual maintenance trap, still not counted |
| D6 trigger press close | **fixed** by click-only activation in `controls.rs:29-35` |
| D7 filtered Escape edges | **stale/superseded** by UP53-D2 because plain Escape no longer closes at all |

## Constraints compliance

No product source files were edited; no commits, pushes, PRs, branch switches, cargo builds, broad test suites, dependency installs, or extra worktrees. Exact candidate source was read using immutable `git show 6839679c8d6163bd9a392e397c242a1b385b661f:path`, not the mutable parent checkout. No GUI/app process was launched and no runtime temp state was created by this lane. Artifacts are small source excerpts, JSON, scripts, and text logs only.
