# fleet50 lane `usage-panel-dismiss-residual` evidence

- Exact candidate: `2af33fae601a4cfcadca2582fa313f4737286564` (`Keep browser resize observers safe across session navigation`, commit timestamp `2026-11-29 00:37:51 -0800`).
- Rust clone: `/Users/devin/repos/deepseek-harness-gpui`; TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Static analysis used immutable candidate objects only (`git show 2af33...:path`, `git grep <commit>`). The mutable parent checkout was not used as evidence.
- No product source was edited; no commit/push/PR/branch switch; no cargo build, broad tests, dependency install, worktree, or GUI launch.

## Runtime freshness / blockage

`/Users/devin/dsh-fleet50-runtime/build-manifest.json` was absent at `2026-11-29T08:42:38Z` and again at `2026-11-29T08:44:54Z`; `/Users/devin/dsh-fleet50-runtime`, `/Users/devin/dsh-fleet50-build.log`, and `/Users/devin/dsh-fleet50-build.exit` were also absent. See `logs/runtime-blocked.json`.

Consequences:

- No stale fleet49/fleet48/fleet45 binary was used.
- No binary sha256/mtime, launch time, or interaction screenshot exists. `binary_built_at` is empty because this is static-only evidence.
- No `dsh`/GUI process was launched, so `/tmp/dsh50-runtime-lock` was not acquired. There was no process tree to kill and no temp runtime state to clean.
- Runtime interaction is therefore **blocked**, but the counted defects are still **fail** results because immutable source wiring proves the oracle divergence. The missing runtime is not counted as a product defect.

## Live render path

The production path is live: `main.rs` imports `transcript_tail_rows` (`main.rs:115`), constructs `TurnTailInteraction` (`main.rs:19951-19965`), and passes it into `render_row_with_interactions` (`main.rs:19978-19985`); `u115a/transcript.rs:1814-1829` calls `u116b/turn_tail.rs::render_turn_tail_node`, which embeds `render_turn_usage_panel` at `u116b/turn_tail.rs:161-170`. See `excerpts/candidate-live-render-path-numbered.txt`.

## Mechanical candidate/fleet45 comparison

Machine-readable output: `mechanical_compare.json`; raw stdout copy: `logs/mechanical_compare.stdout.json`; source excerpts in `excerpts/`.

Important hashes/markers:

- Candidate `u116b/usage.rs` sha256 `8d326c48faecfce8c923ed44b8667c12396ed7fe6beca441810b0ab2b831d51d`; fleet45 version sha256 `5d9f7f10c340e12d19cc6c9cc64a2646cd40e26a3f65399a8da4d4552c49c0b5` — not byte-identical.
- fleet45 had `.on_mouse_down_out` and a `CloseOutside` gesture machine; candidate has neither (`central_removed_outside_gesture_machine=true`).
- fleet45's `close_stats_popover_on_escape` region cleared `usage_open_turns`; candidate's does not (`central_removed_usage_escape_clear=true`).
- Candidate `close_stats_popover_on_escape` has only its definition reference and is not registered as a listener.
- Candidate `escape_key_down` does not clear `usage_open_turns`.
- Candidate panel has fixed `.bottom(px(36.0))`/`.left(px(0.0))` placement and no viewport clamp, fallback, maximum height, or scrolling.

The exact diff is preserved in `excerpts/usage-controls-fleet45-to-candidate.diff`.

## Oracle references

- `packages/client/ui-chat/src/client/chat/TurnUsagePanel.tsx:31-58` — native button trigger plus portaled dialog driven by `useStatDialog`.
- `packages/client/ui-chat/src/client/chat/stat-dialog.ts:28-47` — outside-pointer dismissal, capture-click dismissal, and Escape dismissal.
- `packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts:24-31` — pointerdown outside root/portal closes.
- `packages/client/ui-chat/src/client/chat/stat-dialog.module.css:24-34,106-149` — viewport clamp, scrolling, and position-try fallbacks.
- `packages/client/ui-chat/tests/turn-usage-panel.client.spec.tsx:71-105` — oracle tests for Escape, outside pointerdown, and outside click dismissal.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| Behavior | Verdict at exact candidate |
|---|---|
| Detail row set/order/content, optional facts, compact/exact formatting, cache-hit rounding, reasoning suffix | PASS |
| Detailed-mode and closing/token-usage gating | PASS |
| Mouse trigger activation on completed click, not pointerdown | PASS |
| Trigger click toggles open state | PASS |
| Press-drag-release-away leaves an already-open panel open | PASS — fleet45 D6 fixed |
| Outside pointerdown closes panel | **FAIL — F50-D1 new regression** |
| Outside capture click without pointerdown closes panel | **FAIL — F50-D1/F50-D3** |
| Same-trigger completed click after outside close does not reopen | BLOCKED/indeterminate because outside close itself is absent |
| Plain unmodified Escape closes panel | **FAIL — F50-D2 residual/worsened** |
| Escape with modifiers/held/composition/terminal focus/modal states matches oracle | **FAIL — F50-D2 residual/worsened** |
| Keyboard activation of sibling trigger leaves exactly one panel open | **FAIL — F50-D3 residual** |
| Mouse activation of sibling trigger leaves exactly one panel open | **FAIL — regression from fleet45 mouse-sibling PASS** |
| Browser-native keyboard timing, especially Space keyup activation | **FAIL — F50-D5 residual/newly identified** |
| Panel clamps/flips within viewport and scrolls long content | **FAIL — F50-D4 residual unchanged** |
| Session switch/replacement clears stale usage panels | PASS |
| Runtime interaction confirmation | BLOCKED — exact fleet50 binary/manifest absent |

## Defects and overlap classification

Full detail and reproduction steps: `defects.json`.

1. **F50-D1 major — new regression**: open TurnUsagePanel is not dismissed by outside pointerdown or outside click. fleet45's outside-dismissal PASS is stale; the fleet45 `CloseOutside`/suppression machine was removed rather than repaired.
2. **F50-D2 major — residual/worsened**: Escape does not close usage panels at all. fleet45 D7 was already residual for filtered paths, but candidate removed even the plain-Escape usage clear.
3. **F50-D3 moderate — residual/worsened**: multiple turn-usage panels can stack. fleet45 D3 covered keyboard siblings; candidate's loss of outside dismissal makes mouse siblings stack too.
4. **F50-D4 moderate — residual/unchanged**: fixed absolute panel placement lacks viewport clamping, flip fallback, max height, and scrolling.
5. **F50-D5 minor — residual/newly identified**: Space activates on keydown rather than browser-native keyup because the candidate manually invokes both Enter and Space in `on_key_down`; the oracle is a native `<button>` with only `onClick`. fleet45's timing PASS was therefore stale/incorrect, although the implementation predates this candidate.

### Fixed fleet45 overlap

- **fleet45 D6 is fixed**: the candidate no longer closes the open panel on the trigger's pointerdown as an outside event. The trigger uses `.on_click` (`controls.rs:29`), so press-drag-release-away no longer closes without a completed click.

Uncounted note: candidate `usage.rs` changed dialog radius from fleet45's 16px to 12px while oracle CSS uses `--dsw-radius-lg` (`16px` in the oracle theme). This visual-shell mismatch is recorded here as context but not counted because this lane's counted scope is content/timing/click/Escape/outside dismissal and prior lane accounting did not count skin-token deviations independently.

## Exact artifact inventory

- `result.json` — final machine-readable verdict.
- `defects.json` — counted defects, classification, oracle/candidate references, reproduction steps.
- `pass-fail-matrix.json` — behavior matrix.
- `mechanical_compare.json` / `mechanical_compare.py` / `logs/mechanical_compare.stdout.json` — mechanical immutable-source comparison.
- `logs/runtime-blocked.json` — runtime freshness blockage and timestamps.
- `commands.txt` — exact command forms.
- `excerpts/` — small immutable candidate/oracle excerpts and the fleet45→candidate diff.
- `screenshots/` — intentionally empty because no exact runtime existed.

## Final classification

Lane status: **fail** at exact candidate `2af33fae601a4cfcadca2582fa313f4737286564`: five user-visible oracle divergences remain/open. Runtime validation is blocked by the absent exact fleet50 binary manifest, but runtime access is unnecessary to prove these wiring/state-machine defects; no runtime-only product claim is made.
