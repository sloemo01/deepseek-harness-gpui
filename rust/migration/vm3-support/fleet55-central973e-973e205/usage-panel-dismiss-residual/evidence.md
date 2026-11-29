# fleet55 lane `usage-panel-dismiss-residual` evidence

- Exact central candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`
- TypeScript/React oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`, clean at validation time: `True`
- Validation window: `2026-11-29T12:18-12:23Z`
- Verdict: **FAIL — 4 user-visible defects**

This lane did not blindly copy fleet54 conclusions. `validate_static.py` re-extracted immutable exact-candidate objects with `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:path`, recomputed every predicate, mechanically compared the oracle, enumerated every `usage_open_turns` mutation, and wrote `mechanical_compare.json` plus numbered excerpts. `diff-4e9c-relevant.txt` is supplementary freshness evidence: the usage/turn-tail/controls/format/u115a files and the raw Escape/drawer/stats/toggle/shell-mouse blocks are exact-equal to fleet54 even though `main.rs` changed elsewhere for the post-fleet54 surfaces. The conclusions here come from newly recomputed exact-candidate predicates.

## Artifact index

- `result.json` — final machine-readable verdict and fleet45 overlap classification.
- `defects.json` — exact defect reproduction steps and references.
- `pass-fail-matrix.json` — behavior matrix.
- `mechanical_compare.json` — exact-candidate predicates, hashes, line references, oracle facts, complete `usage_open_turns` inventory.
- `binary-verification.json` and `build-manifest-copy.json` — runtime freshness verification.
- `runtime-lock.json` and `runtime-lock-final.json` — serialized runtime lock observations.
- `validate_static.py`, `validate_static.stdout.json`, `validate_static.stderr.log`, `write_results.py`, `commands.txt` — reproducible extraction/check commands.
- `diff-4e9c-relevant.txt` — exact relevant-file/block equality versus immediate fleet54 baseline.
- `excerpts/` — small numbered exact-candidate, immutable fleet45-overlap, and oracle source excerpts. No binaries, target dirs, node_modules, payload caches, or extraction trees were copied.
- No screenshots: no GUI/app process was launched because the serialized runtime lock was owned by another lane; static wiring is decisive for counted failures.

## Binary freshness / runtime serialization

`/Users/devin/dsh-fleet55-runtime/build-manifest.json` is present and exact for the required candidate:

- manifest candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`
- built at: `2026-11-29T12:16:25.255056+00:00`
- verified at: `2026-11-29T12:19:30.521232Z`
- `dsh` sha256 `df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b`, size `60532864`, mtime `2026-11-29T12:16:25.071842Z` — matched manifest sha256/size
- `dsh-gpui` sha256 `4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a`, size `60422256`, mtime `2026-11-29T12:16:25.150272Z` — matched manifest sha256/size

No `dsh`/`dsh-gpui`/app process was launched. `/tmp/dsh55-runtime-lock` was present at the initial check and final check (`2026-11-29T12:23:28.707556Z`); final owner data: `lane=stop-click-cancel-residual
pid=60989
acquired_at=2026-11-29T12:23:09.939727Z`. The pid is not visibly alive in the final probe, but the lock directory remains owned by another lane and this lane never steals or removes another lane's lock. Runtime rows are therefore blocked/not run. This is not a product-runtime pass claim; the counted failures are direct consequences of immutable exact-candidate state wiring. The complete exact-source `usage_open_turns` occurrence/mutation set is construction/field initialization (`main.rs:4598`, `6224`), session replacement/selection clears (`10764`, `11940`, `20516`), trigger toggle/removal/capacity eviction (`20098-20105`), and read/projection (`19938`, `20128`). No outside-pointer or Escape path mutates it. The structured-output `binary_built_at` is empty because this is static-only/runtime-blocked validation, even though binary freshness was verified above.

## Exact commands

Representative exact commands are recorded in `commands.txt`; the extraction script implements binary hashing and JSON emission without copying large runtime state. Key forms:

```sh
git -C /Users/devin/repos/deepseek-harness-gpui show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:rust/crates/client/ui-chat/src/units/u116b/usage.rs
git -C /Users/devin/repos/deepseek-harness-gpui show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:rust/crates/client/ui-chat/src/units/u116b/turn_tail.rs
git -C /Users/devin/repos/deepseek-harness-gpui show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:rust/crates/client/ui-chat/src/units/u116b/controls.rs
git -C /Users/devin/repos/deepseek-harness-gpui show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:rust/apps/dsh-gpui/src/main.rs
git -C /Users/devin/repos/deepseek-harness-gpui grep -n usage_open_turns 973e20525b92dc7cd03d9f693c4dac30531dc9eb -- rust/apps/dsh-gpui/src/main.rs
shasum -a 256 /Users/devin/dsh-fleet55-runtime/dsh /Users/devin/dsh-fleet55-runtime/dsh-gpui
python3 validate_static.py
```

## Oracle comparison and pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| Behavior | Verdict at exact 973e2052 |
|---|---|
| Detail row set/order/content, optional facts, compact/exact token formatting, cache-hit rounding, reasoning suffix | PASS (static exact-source oracle match) |
| Usage action appears only after turn closing data and only in detailed performance mode | PASS |
| Trigger activates on completed click, not mouse-down; press-drag-release-away does not toggle | PASS — fleet45 D6 fixed |
| Same-trigger click toggles open panel closed | PASS |
| Outside pointerdown/click dismisses panel | **FAIL — UP55-D1** |
| Plain unmodified Escape dismisses panel | **FAIL — UP55-D2** |
| Sibling mouse or keyboard activation leaves exactly one usage panel open | **FAIL — UP55-D3** |
| Panel clamps/flips within viewport and scrolls long content | **FAIL — UP55-D4** |
| Clicking inside the open panel does not itself dismiss it | PASS |
| Session selection/replacement clears stale usage panels | PASS |
| Runtime GUI probe | blocked/not run due to serialized lock ownership; static wiring decisive |

### Content — PASS

Oracle `TurnUsagePanel.tsx:68-104` emits rows in this order when present: provider/model routes, cache hit, input, cache read, cache write, output with reasoning suffix. Candidate `rust/crates/client/ui-chat/src/units/u116b/usage.rs:40-111` projects the same optional rows in the same order, and `usage.rs:113-197` renders the same title/total/rule/details structure. Oracle formatting is `token-format.ts:9-98`; candidate `rust/crates/client/ui-core/src/chat/format.rs:8-123` implements the same compact scaling, exact grouping, positive-tie percentage rounding, and near-100% distinguishing precision.

### Completed-turn timing and detailed-mode gate — PASS

Oracle `TurnTailNodeView.tsx:47-50` returns before action rendering when `closing === null` and `:74-76` passes `usageAction` only for detailed mode with `tokenUsage`. Candidate `turn_tail.rs:157-174` returns before `usage_action` when `data.closing` is absent and constructs it only when `model.detailed_usage` and `data.token_usage` exist. `rust/apps/dsh-gpui/src/main.rs:19932-19938` derives the detailed-mode boolean from the same `ui-chat/performanceUsage` setting.

### Trigger click timing — PASS; fleet45 D6 fixed

Oracle uses a button `onClick` (`TurnUsagePanel.tsx:42-48`). Candidate `controls.rs:29-35` uses `.on_click` and non-held Enter/Space, with no `on_mouse_down` activation. `rust/apps/dsh-gpui/src/main.rs:20094-20111` toggles insert/remove only after that click callback. Thus fleet45 D6 (mouse-down close / press-drag-away close) remains fixed at exact 973e2052.

## Defects

Full details and reproduction steps are in `defects.json`.

1. **UP55-D1 moderate — outside pointer/click dismissal is absent.** Oracle closes on outside `pointerdown` and treats both trigger root and portaled panel as inside (`useDismissOnOutsidePointer.ts:24-32`, `stat-dialog.ts:28-33`), with capture-phase click closure at `stat-dialog.ts:39-47`. Candidate `rust/crates/client/ui-chat/src/units/u116b/usage.rs:244-252` only wraps the fixed panel in `gpui::deferred`; it has no `on_mouse_down_out` or other close callback. Root shell mouse handling at `rust/apps/dsh-gpui/src/main.rs:20648-20667` updates input modality and closes only the language menu. `mechanical_compare.json` enumerates every `usage_open_turns` occurrence; no outside gesture can clear it. This is **residual unchanged from fleet54** and remains a **new regression/reintroduction relative to fleet45**.
2. **UP55-D2 moderate — Escape never dismisses TurnUsagePanel.** Oracle closes on document keydown with `e.key === 'Escape'` (`stat-dialog.ts:34-47`). Candidate `escape_key_down` (`rust/apps/dsh-gpui/src/main.rs:9561-9572`) delegates only to `close_drawer_surface`; that function (`rust/apps/dsh-gpui/src/main.rs:10662-10687`) handles terminal shell menu, settings, sidebar-more, and drawer state, with no usage state. `close_stats_popover_on_escape` (`rust/apps/dsh-gpui/src/main.rs:7635-7643`) only clears composer stats, not turn usage. This is **residual unchanged from fleet54** and remains a **new regression relative to fleet45 basic Escape behavior**; fleet45 D7 edge filtering is stale/superseded because even the plain path is broken.
3. **UP55-D3 minor — sibling trigger activation leaves multiple panels open.** Oracle explicitly requires keyboard activation of a sibling to close the first dialog before the sibling opens (`stat-dialog.ts:28-31`) and implements it with capture-phase click closure (`stat-dialog.ts:39-47`). Candidate stores open panels in multi-member `BTreeSet<u32>` (`main.rs:4598`). The toggle at `rust/apps/dsh-gpui/src/main.rs:20094-20111` inserts/removes only the activated turn and never clears siblings; the `MAX_RESIDENT_TURN_TAILS` eviction is capacity management, not exclusivity. This is **residual from fleet45/fleet54**, broadened because outside dismissal is absent.
4. **UP55-D4 moderate — panel placement lacks viewport clamping, flip fallbacks, and scrolling.** Oracle CSS supplies viewport-derived `max-height`, `overflow-y: auto`, viewport insets, anchor clamps, and `position-try` fallbacks (`stat-dialog.module.css:24-34,106-149`). Candidate `rust/crates/client/ui-chat/src/units/u116b/usage.rs:244-252` remains fixed at `.absolute().bottom(px(36.0)).left(px(0.0))` with no max height, overflow scrolling, clamping, or flip fallback. This is **residual unchanged from fleet45/fleet54**.

Uncounted wiring-trap note: fleet45 D5 legacy u115a usage implementation remains present at `u115a/view.rs:1136` while the u115a turn tail delegates to u116b at `u115a/view.rs:1242`. It remains a maintenance trap but is not counted as a separate user-visible defect, matching prior accounting.

## Fleet45 overlap classification

| fleet45 item | exact 973e2052 classification |
|---|---|
| D1 outside pointer dismissal | **residual unchanged from fleet54; still a new regression/reintroduction relative to fleet45** as UP55-D1 |
| D2 basic Escape dismissal | **residual unchanged from fleet54; still a new regression relative to fleet45** as UP55-D2 |
| D3 sibling exclusion | **residual and broadened** as UP55-D3 |
| D4 placement/clamping/flip/scroll | **residual unchanged** as UP55-D4 |
| D5 legacy u115a dead implementation | residual maintenance trap, still not counted |
| D6 trigger press close | **fixed** by click-only activation in `controls.rs:29-35` |
| D7 filtered Escape edges | **stale/superseded** by UP55-D2 because plain Escape no longer closes at all |

## Constraints compliance

No product source files were edited; no commits, pushes, PRs, branch switches, cargo builds, broad test suites, dependency installs, or extra worktrees. Exact candidate source was read using immutable `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:path`, not the mutable parent checkout. No GUI/app process was launched and no runtime temp state was created by this lane. Artifacts are small source excerpts, JSON, scripts, and text logs only.
