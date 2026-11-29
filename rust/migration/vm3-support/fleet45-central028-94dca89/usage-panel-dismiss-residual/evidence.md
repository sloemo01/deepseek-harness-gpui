# fleet45 lane `usage-panel-dismiss-residual` evidence

- Exact candidate: `94dca89161d346718661593dcac0d0b06be36273` (`devin/vm3-central6eebbc-ui-validation`, central028 integration).
- Oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Static analysis used immutable candidate objects only (`git show 94dca...:path`), never the mutable parent checkout.
- fleet44 baseline `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/usage-panel-dismiss-residual/result.json` was revalidated mechanically, not copied.

## Binary freshness

`/Users/devin/dsh-fleet45-runtime/build-manifest.json` is present and exact for the required candidate. Recorded in `build-manifest-copy.json`, `logs/binary-verification.json`, and (for the runtime probe) `logs/binary-verification-runtime.json`.

- Manifest candidate: `94dca89161d346718661593dcac0d0b06be36273`
- Built at: `2026-11-29T06:01:22.763363+00:00`
- `dsh` sha256: `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e` (matches)
- `dsh-gpui` sha256: `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f` (matches)

## Mechanical freshness since fleet44

`mechanical_compare.json` is the decisive fleet44 overlap check:

- `rust/crates/client/ui-chat/src/units/u116b/usage.rs` is **byte-identical** between fleet44 candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` and fleet45 candidate `94dca89161d346718661593dcac0d0b06be36273` (sha256 `5d9f7f10c340e12d19cc6c9cc64a2646cd40e26a3f65399a8da4d4552c49c0b5`).
- The exact `main.rs` regions for `close_stats_popover_on_escape`, `escape_key_down`, production usage dispatch wiring, and root capture/pointer listeners are also byte-identical; only line numbers shifted.
- Therefore the central028 visual parity merge did **not** repair or alter the usage-dismissal state machine. The four fleet44 open defects are residual unless contradicted by runtime; none are fixed by source changes.

## Exact commands

```sh
mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/usage-panel-dismiss-residual
cat /Users/devin/dsh-fleet45-runtime/build-manifest.json
shasum -a 256 /Users/devin/dsh-fleet45-runtime/dsh /Users/devin/dsh-fleet45-runtime/dsh-gpui
stat -f '%N %Sm %z' /Users/devin/dsh-fleet45-runtime/dsh /Users/devin/dsh-fleet45-runtime/dsh-gpui
git -C /Users/devin/repos/deepseek-harness-gpui cat-file -t 94dca89161d346718661593dcac0d0b06be36273
git -C /Users/devin/repos/deepseek-harness-gpui log -1 --format='%H%n%ci%n%s' 94dca89161d346718661593dcac0d0b06be36273
git -C /Users/devin/repos/deepseek-harness-gpui diff --name-only 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 94dca89161d346718661593dcac0d0b06be36273 -- rust/crates/client/ui-chat/src/units/u116b rust/apps/dsh-gpui/src/main.rs rust/crates/client/ui-chat/src
git -C /Users/devin/repos/deepseek-harness-gpui show 94dca89161d346718661593dcac0d0b06be36273:rust/crates/client/ui-chat/src/units/u116b/usage.rs
git -C /Users/devin/repos/deepseek-harness-gpui show 94dca89161d346718661593dcac0d0b06be36273:rust/apps/dsh-gpui/src/main.rs
git -C /Users/devin/repos/deepseek-harness-gpui grep -n -E 'u115a::view|units::u115a::view' 94dca89161d346718661593dcac0d0b06be36273 -- rust/apps rust/crates
python3 mechanical_compare.py
python3 driver/runtime_control.py prepare
```

Exact oracle excerpts are in `excerpts/oracle-dismissal-and-panel-numbered.txt`; exact candidate excerpts are in `excerpts/rust-u116b-usage-numbered.txt`, `excerpts/rust-main-relevant-numbered.txt`, `excerpts/rust-u116b-controls-click-keyboard.txt`, and `excerpts/formatting-oracle-rust-numbered.txt`.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Summary:

| Behavior | Verdict at exact candidate |
|---|---|
| Detail row set/order/content, optional facts, compact/exact token formatting, cache-hit rounding, reasoning suffix | PASS |
| Outside pointerdown closes panel | PASS (fleet44 D1 remains fixed) |
| Same-trigger completed click does not reopen after outside close | PASS for net completed-click behavior |
| Plain unmodified Escape outside filtered regions closes panel | PASS (fleet44 D2 basic path remains fixed) |
| Trigger activation occurs on click/release rather than press | **FAIL — D6 residual** |
| Press-drag-release-away leaves an already-open panel open | **FAIL — D6 residual** |
| Keyboard activation of a sibling trigger leaves exactly one panel open | **FAIL — D3 residual** |
| Escape with modifiers/held/composition/terminal-region focus/active modal matches oracle | **FAIL — D7 residual** |
| Panel clamps/flips within viewport and scrolls long content | **FAIL — D4 residual** |
| Session switch/replacement clears stale usage panels | PASS |

## Defects

Full machine-readable detail is in `defects.json`.

1. **D4 moderate residual** — fixed absolute placement (`usage.rs:321-323`) has no viewport clamping, position flip fallback, max-height, or scrolling, unlike `stat-dialog.module.css:24-34` and fallback blocks `106-149`.
2. **D3 minor residual** — mouse sibling exclusion is repaired, but keyboard activation of a sibling trigger emits click without pointerdown in the oracle; the oracle's capture-phase click listener (`stat-dialog.ts:39-47`) still closes the first dialog. Rust keeps `usage_open_turns` as a multi-member `BTreeSet` and never evicts siblings (`usage.rs:147-174`).
3. **D6 minor residual** — trigger press closes at mouse-down because the trigger is outside the deferred panel and therefore hits `on_mouse_down_out` (`usage.rs:325-332`); oracle treats the trigger as inside the root and toggles only on click (`TurnUsagePanel.tsx:41-51`). Press-drag-release-away closes with no click in Rust, but leaves the panel open in the oracle.
4. **D7 minor residual** — plain Escape is wired, but `escape_key_down` returns early for terminal-region focus and filters held/composed/modified Escape or active modal states before the usage-close branch (`main.rs:9351-9379` versus oracle `stat-dialog.ts:36-38`).

Un-counted wiring-trap note: fleet44's D5 legacy u115a usage implementation remains present at `u115a/view.rs:1127-1185`; production wires u116b directly instead. It remains a maintenance trap but is not counted as a separate user-visible defect here, matching fleet44's defect accounting.

## Runtime evidence

Machine-readable runtime detail: `logs/runtime-results.json`; chronological raw actions/screenshot hashes: `logs/runtime-actions.jsonl`.

The probe used only the manifest-verified exact-candidate binary (`dsh-gpui` sha256 `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`, manifest build `2026-11-29T06:01:22.763363+00:00`). The lane acquired `/tmp/dsh45-runtime-lock` at `2026-11-29T06:22:44.299330Z` after waiting for another lane, never stole the lock, and released it after cleanup at about `2026-11-29T06:31:01Z`.


Exact runtime-driving commands (secret values were supplied only through process environment and are not recorded):

```sh
python3 driver/runtime_control.py prepare
python3 driver/runtime_control.py acquire
python3 driver/runtime_control.py launch
python3 driver/runtime_control.py status
python3 driver/runtime_control.py activate
python3 driver/runtime_control.py click 250 535
python3 driver/runtime_control.py shot 05-after-select-correct-runtime.png
python3 driver/runtime_control.py click 1160 672
python3 driver/runtime_control.py shot 09-model-picker.png
printf 'Reply with exactly OK.' | pbcopy
python3 driver/runtime_control.py click 910 638
python3 driver/runtime_control.py key 9 'command down'
python3 driver/runtime_control.py key 36
python3 driver/runtime_control.py shot 12-turn-16s.png
python3 driver/runtime_control.py cleanup
```

Important runtime times:

- first verified launch: pid `52050`, `2026-11-29T06:23:14.719043Z`, backend ready `2026-11-29T06:23:25.769118Z`
- corrected desktop-runtime launch: pid `57023`, `2026-11-29T06:25:31.086558Z`, backend ready `2026-11-29T06:25:58.171163Z`
- final live-turn launch: pid `58853`, `2026-11-29T06:26:22.460696Z`, backend ready `2026-11-29T06:26:43.228195Z`
- final screenshot: `screenshots/12-turn-16s.png`, `2026-11-29T06:28:55.485037Z`

Runtime outcome: **blocked for usage-panel interaction; no runtime product-failure claim is made for the counted lane defects.** The seeded v4 session file was valid zstd and selected in the sidebar, but the transcript remained blank (`05-after-select-correct-runtime.png`). After setting `DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh41-integrated-build` and launching again, the seeded transcript still did not render. A live prompt was then pasted successfully (`10-after-paste.png`) and submitted at `2026-11-29T06:28:09.937759Z`. The backend wrote a real v4 log (`logs/live-session-54466250.v4.jsonl`) containing the user message and a turn ending in `AUTH` because the selected catalog entry resolved to `nvidia-nim` / `nvidia/nemotron-3.5-bolt-e4b` without a credential. The new session row appeared, but its transcript surface still showed no turn content or usage pill (`11-turn-8s.png`, `12-turn-16s.png`).

Because no usage pill became visible, click/timing/Escape/outside dismissal could not be driven without guessing at invisible UI. This runtime blockage is **not counted as an additional lane defect**: the controlled runtime/payload or seed compatibility may be implicated, and the counted defects are already proven by immutable source wiring. Static pass/fail rows remain source-proven; runtime rows that would require a visible panel are marked blocked/indeterminate rather than copied as runtime confirmation.

Cleanup is complete: the final GUI process tree was terminated, `/tmp/dsh45-usage-panel-runtime` was removed at `2026-11-29T06:31:01.349196Z`, this lane's helper lock holder was terminated, and `/tmp/dsh45-runtime-lock` was verified absent before artifact finalization. No product source files were edited, committed, pushed, or branch-switched.

## Final classification

Lane status: **fail** at exact candidate `94dca89161d346718661593dcac0d0b06be36273` because four user-visible oracle divergences remain residual. The central028 visual-parity merge did not alter the relevant usage-dismissal implementation. `result.json` is the machine-readable final verdict.

