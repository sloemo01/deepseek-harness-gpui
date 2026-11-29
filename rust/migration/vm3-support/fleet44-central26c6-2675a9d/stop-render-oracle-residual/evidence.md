# Lane stop-render-oracle-residual — evidence (fleet44, candidate 2675a9da)

- Candidate commit: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (verified `git cat-file -t` = commit)
- TypeScript oracle: /Users/devin/repos/deepseek-harness @ `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (origin/master, clean)
- Static comparison performed exclusively against `git show 2675a9da...:<path>` output; parent checkout never switched, no files edited.
- Validation timestamp: 2026-11-29T05:22-05:25Z

## Runtime freshness

- `/Users/devin/dsh-fleet44-runtime/build-manifest.json` present, `candidate_commit` = exact candidate. `built_at` = 2026-11-29T05:19:43Z.
- sha256 verified at 05:22:38Z: `dsh-gpui` = da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8 (MATCHES manifest), `dsh` = a37345d3…ce53 (MATCHES).
- No GUI launch performed: every check in this lane is decidable from source artwork/branch logic, and a running-state composer requires a live model stream, which fleet40 proved was infrastructure-blocked (no working mock route, commands/list 404). The runtime lock was therefore never acquired and no other lane was disturbed. Verdicts are static-mechanical; icon artwork and tooltip content cannot differ at runtime from the embedded source assets.

## Pass/fail matrix (candidate 2675a9da vs oracle)

| # | Check | Oracle reference | Candidate reference | Result |
|---|---|---|---|---|
| 1 | Exact square stop SVG rect is `<rect x="3" y="3" width="10" height="10" rx="3" fill="currentColor">` in a 16×16 viewBox | InputBar.tsx:558-560, 577-579 | input_bar.rs:1203, 1217 use `icon("stop-fill")`; icons.rs:336-340 stop-fill artwork is an 11×11 rounded-square **path** spanning 2.5→13.5 with corner radius ≈1 (`M12.5 2.5H3.5C2.94772…`) | **FAIL — DEFECT 1** |
| 2 | Exact-artwork glyph availability | — | icons.rs:785-789 `composer-stop-exact` IS the exact oracle rect (`<rect x="3" y="3" width="10" height="10" rx="3">`) but is registered nowhere in input_bar.rs/main.rs (git grep over rust/** at candidate: only manifest.json, icons.rs, gen_assets.py) | corroborates DEFECT 1: exact artwork exists yet the stop buttons do not use it |
| 3 | primaryStops derivation `running && subagent === null && !sending && (empty || blocked !== undefined)` | InputBar.tsx:376 | input_bar.rs:179 `facts.running && !facts.subagent && !sending && (empty || facts.blocked)` | PASS (mechanical match) |
| 4 | interruptible independent stop rule `running && (continuable || (sending && subagent === null))` | InputBar.tsx:384 | input_bar.rs:197-198 identical | PASS |
| 5 | Stop hidden when access-denied (`(primaryStops ? cancelDenied : promptDenied) ? null`) | InputBar.tsx:563 | input_bar.rs:241-245 `show_primary` identical; independent stop gated on `!facts.cancel_denied` (input_bar.rs:1194) | PASS |
| 6 | primaryDisabled when stopping = `stopAction === undefined` (cancel action availability) | InputBar.tsx:381-382 | input_bar.rs:191-195 uses `facts.cancel_denied` — the render-gating fact — and InputBarFacts has **no** stop-action-availability fact; independent stop hardcodes `disabled = false` (input_bar.rs:1196-1201) | **FAIL — DEFECT 2** |
| 7 | Stop tooltip carries `shortcutKeys={stopKeys}` (double-Escape keycaps) | InputBar.tsx:549, 565; Tooltip.tsx:44,217-220 (keycaps + aria-label join) | input_bar.rs:575-596 `ComposerTooltip` renders label text only — no shortcut-keys concept anywhere in the composer; circular_button tooltip input is a bare label string (input_bar.rs:753, 791) | **FAIL — DEFECT 3** |
| 8 | Button aria/keyboard semantics: native `<button type="button" aria-label aria-busy>` — focusable, Enter/Space activates | InputBar.tsx:551-556, 567-572 | circular_button is a Stateful `div` with `on_click`/`on_mouse_down` only (input_bar.rs:745-805, 1204-1212, 1258-1263); no focus handle, no key listener, no activation key handling; the `div().hidden().child(label)` at input_bar.rs:801 is invisible and exposed to no accessibility tree; no `aria-busy`/`data-sending` analogue | **FAIL — DEFECT 4** |
| 9 | keepFocus mouse-down propagation stop | InputBar.tsx:328,555,572 | input_bar.rs:1206-1210, 1255-1258 `cx.stop_propagation()` on mouse down | PASS |
| 10 | stop click routes to cancel | InputBar.tsx:396-398, apply.ts:262-266 | input_bar.rs:727-732 emit_primary → InputBarEvent::Stop; independent stop input_bar.rs:1211 | PASS (static wiring; end-to-end cancel path owned by stop-click-cancel lane) |

## fleet40 overlap classification

| fleet40 item | fleet40 verdict | fleet44 verdict at 2675a9da | Classification |
|---|---|---|---|
| composer-icons-geometry `pass-stop-shape` ("Stop glyph geometry is equivalent") | PASS | FAIL (DEFECT 1) — the equivalence claim was hand-waved: 11×11 rx≈1 path ≠ exact 10×10 rx3 rect; the exact glyph exists but is unused | **stale/incorrect-pass → now defect** |
| stop-click-cancel DEFECT 1 (promptError never rendered; `toast: None` hardcoded; transcript error rows) | FAIL | still `toast: None` hardcoded at main.rs:18888; zero `prompt_error` consumers in main.rs | **residual** (owned by that lane; noted here for overlap) |
| stop-click-cancel "double-Escape shell binding ABSENT" | gap | stop_sequence now wired in shell: main.rs:11 mod stop_sequence; 4422, 5950-5954 construction; 7209-7211 sync of `shortcuts.stopSequenceMs`; 9184 reset | **fixed** (binding exists; behavior verification owned by double-escape lanes) |
| composer-icons D1 primary-fill-token | FAIL | input_bar.rs:758-766 now uses `alias_button_info_fill`/`alias_button_info_hover` | fixed (out of lane scope, noted) |
| composer-icons D2 disabled/sending opacity | FAIL | input_bar.rs:772-778 now 0.5/0.4 with sending 1.0 exception | fixed (out of lane scope, noted) |

## Defect details

### DEFECT 1 — stop buttons render the wrong glyph geometry (exactness failure)
Reproduction: open any running session in dsh-gpui; inspect the square stop icon in the composer (primary or independent circular stop). Rust renders the `stop-fill` artwork: an 11×11 rounded square (2.5→13.5 in a 16 viewBox, corner radius ≈1). Oracle renders a 10×10 rect (3→13) with rx=3 — visibly smaller with much rounder corners. The exact-artwork glyph `composer-stop-exact` was added to the icon registry (icons.rs:785-789, assets/icons/manifest.json:2012-2022) but no composer consumer references it. Fix direction: render `composer-stop-exact` (or the inline rect) at input_bar.rs:1203 and 1217.

### DEFECT 2 — primary-state logic diverges for stop-action availability
Oracle disables (but renders) the stopping primary button when `stopAction === undefined` and independently disables the circular stop on the same condition. Candidate: primary branch substitutes `facts.cancel_denied` — a fact the oracle uses only to hide the control entirely — so when cancel is denied the logic is dead (button already hidden), and when the stop action is genuinely unavailable there is no representation at all: the button renders enabled and clicking emits a Stop event the owner cannot honor. The independent circular stop hardcodes `disabled=false` (input_bar.rs:1198). Reproduction: a session whose actions object lacks the cancel/stop capability while running — oracle shows a disabled stop button; rust shows an enabled no-op. Fix direction: add a stop/cancel-availability fact mirroring `stopAction === undefined` and use it in both `primary_disabled` and the independent stop's disabled argument.

### DEFECT 3 — stop tooltip omits the stopKeys shortcut keycaps
Oracle: both stop buttons' tooltips receive `shortcutKeys={stopKeys}` (InputBar.tsx:549,565), rendering platform-formatted keycaps for the double-Escape sequence and joining them into the tooltip aria-label (Tooltip.tsx:217-220). Candidate: `ComposerTooltip` (input_bar.rs:575-596) is a single label string; the tooltip builder in circular_button (input_bar.rs:790-792) has no shortcut parameter; no keycap rendering exists anywhere in the composer. Note the shell now owns a live stop-sequence (main.rs:5950-5954) whose keys exist but are never disclosed in the UI. Reproduction: hover the square stop button while running — oracle shows "Stop" plus Esc Esc keycaps; rust shows bare "Stop".

### DEFECT 4 — no aria/keyboard semantics on composer buttons
Oracle controls are native `<button type="button">` elements with `aria-label` (and `aria-busy`/`data-sending` on the sending primary): focusable by keyboard, activated by Enter/Space, announced by assistive tech. Candidate circular buttons are click-only Stateful divs: no focus handle, no keyboard activation path, and the hidden label child (input_bar.rs:801) is `div().hidden()` — invisible to paint and exposed to nothing. Reproduction: Tab-navigate the composer in dsh-gpui — the stop/send buttons cannot be reached or activated by keyboard; oracle reaches and activates them. Severity caveat: GPUI has no DOM accessibility tree, so full parity may require a platform decision, but keyboard focus/activation is implementable and absent.

## Reproduction summary
1. Build/launch dsh-gpui at candidate (binary sha256 da3cb785… verified).
2. Start any running turn (needs live model); observe composer.
3. Compare stop glyph geometry, hover tooltip content, keyboard reachability, and disabled-state behavior against the React oracle — divergences exactly as in DEFECT 1-4. Steps 2's infrastructure was fleet-blocked at validation time, but each defect is mechanically decidable from the extracted candidate source included in this directory.
