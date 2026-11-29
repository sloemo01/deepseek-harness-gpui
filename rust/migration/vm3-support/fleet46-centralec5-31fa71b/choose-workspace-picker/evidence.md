# fleet46 choose-workspace-picker validation

Generated: `2026-11-29T06:39:40.667566Z`

## Scope and exact inputs

- Lane: `choose-workspace-picker` — Choose workspace control opens picker, picker rows/actions/plus behavior, keyboard/mouse behavior, and geometry.
- Rust/GPUI candidate: `31fa71b4669701467269b310d760e99e69779a77` (`devin/vm3-central6eebbc-ui-validation` / centralec5 integration). Static reads used `git show` at that exact commit, never the mutable checkout.
- TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Fleet45 baseline: `94dca89161d346718661593dcac0d0b06be36273`, treated only as potentially stale input and mechanically rechecked.
- Relevant implementation diff: `git diff 94dca89..31fa71b` is empty for `ui-workspace`, `ui-prelude/navigation.rs`, `u117c`, `u119c`, `ui-core/states.rs`, and `ui-core/workspace/text_search.rs`. `main.rs` changed in unrelated subagent/settings/file-panel/session-panel regions; no picker-related hunk or term appears in the diff. Exact-candidate picker code was nevertheless re-grepped and re-excerpted line-by-line. See `excerpts/fleet45-to-fleet46-picker-diff.txt`.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet46-runtime/build-manifest.json`, candidate `31fa71b4669701467269b310d760e99e69779a77`, built `2026-11-29T06:28:47.371348+00:00`.
- `dsh` `/Users/devin/dsh-fleet46-runtime/dsh` sha256 `f1803e31c156f1609ae8795fe2b253b7c21f2eeb7aa4eff26570159df286fa16` matches manifest: `True`; size `60176688`; manifest mtime `2026-11-29T06:28:47.220819+00:00`.
- `dsh-gpui` `/Users/devin/dsh-fleet46-runtime/dsh-gpui` sha256 `d94054d5f1d3d0ea73369d200ea4ad7a505a5bfdfe6d3a1dab4ad517bba1885b` matches manifest: `True`; size `58968816`; manifest mtime `2026-11-29T06:28:47.279943+00:00`.
- Runtime driver command: `python3 .../choose-workspace-picker/runtime_validate.py`. It verifies hashes before any launch and uses mkdir lock `/tmp/dsh46-runtime-lock` without stealing another lane's lock.
- Runtime outcome: **blocked by serialization lock before launch**. The lane driver waited from `2026-11-29T06:35:33.551218Z` through `2026-11-29T06:39:56.760501Z` while other fleet46 lanes owned `/tmp/dsh46-runtime-lock`; final observed owner was `memory-payload-node-attribution` pid 74244. This lane never acquired the lock, never launched `dsh`/`dsh-gpui`, captured no screenshots, and removed/created no runtime temp tree. This does not affect the exact-source fail verdict.

## Result

**FAIL — 14 residual defects, 7 passing comparisons, 0 fixed, 0 new.** Every fleet45 defect relevant to this lane remains residual at exact candidate `31fa71b`. The central visual-parity integration did not wire the picker helpers into the GPUI shell and did not alter the workspace-picker implementation crates.

## Pass/fail matrix

| id | result | fleet45 classification at 31fa71b | severity/note |
|---|---:|---|---|
| `chip-base-geometry` | pass | unchanged-pass | Base geometry matches; missing hover fill is a separate defect. |
| `hero-row-container-geometry` | pass | unchanged-pass | Row container matches; agent-seat composition fails separately. |
| `inert-composer-basic-open` | pass | unchanged-pass | Basic open gestures exist; repeated-open semantics fail separately. |
| `row-click-and-row-focused-keys` | pass | unchanged-pass | Only row-focused subset matches; search-focused and Tab semantics fail. |
| `six-row-scroll-height` | pass | unchanged-pass | Visible row count/height matches. |
| `search-copy-localized` | pass | unchanged-pass | Copy exists, though loading/search wiring is defective. |
| `path-suffix-disambiguation-present` | pass | unchanged-pass | Suffix projection exists; geometry mismatch counted separately. |
| `outside-click-and-focus-restoration` | fail | residual | high |
| `composer-trigger-toggles-closed-while-open` | fail | residual | medium |
| `empty-list-auto-plus-and-loading-missing` | fail | residual | high |
| `add-flow-busy-and-error-contract-missing` | fail | residual | high |
| `search-placeholder-and-initial-focus-wrong` | fail | residual | high |
| `search-keyboard-contract-missing` | fail | residual | critical |
| `query-not-reset-when-search-hides` | fail | residual | medium |
| `default-workspace-title-not-localized` | fail | residual | medium |
| `fuzzy-search-semantics-diverge` | fail | residual | medium |
| `popover-placement-width-not-anchored-or-clamped` | fail | residual | high |
| `search-footer-no-results-geometry-mismatch` | fail | residual | medium |
| `choice-row-icon-check-suffix-geometry-mismatch` | fail | residual | medium |
| `workspace-chip-hover-fill-missing` | fail | residual | low |
| `agent-preset-outside-hero-workspace-row` | fail | residual | medium |

Machine-readable details: `static-matrix.json`. Exact oracle/Rust excerpts: `excerpts/`. Fuzzy-search probe: `search-oracle-rust-comparison.json`.

## Defect details and reproduction

### D1 — `outside-click-and-focus-restoration` (high; residual)

**Oracle.** Menu.tsx:375-382 closes outside pointerdown; :411-420 Escape closes/refocuses anchor; :266-290 focus-return implementation

**Rust candidate.** main.rs:10906-10910 only drops picker entity; escape_close_surface_open :9507-9514 omits picker; no workspace-picker on_mouse_down_out listener (other listeners at 14981/15851/16545/16803 are unrelated); no focus restoration in close_workspace_picker

**Reproduction.** Open picker, click neutral shell space or press Escape. Oracle closes and returns focus to invoking control; Rust leaves popover open on outside click and strands focus on row Escape.

### D2 — `composer-trigger-toggles-closed-while-open` (medium; residual)

**Oracle.** input-bar.client.spec.tsx:1820-1837 inert capsule is repeated request-open control and cannot race outside close

**Rust candidate.** u119c/input_bar.rs:1026-1030 emits RequestWorkspace for every capsule click, but main.rs:5094 and :5282 route it to toggle_workspace_picker; :10949-10952 closes whenever open

**Reproduction.** Open picker, click inert composer capsule again. Oracle remains open; Rust closes.

### D3 — `empty-list-auto-plus-and-loading-missing` (high; residual)

**Oracle.** WorkspacePicker.tsx:180-194 auto-opens directory flow when add is the only settled entry; :242 loading status while phase pending

**Rust candidate.** main.rs:10954-10956 always constructs WorkspacePicker(add_available=true, add_only=false); workspace_choice_projection :10913-10946 unwraps missing snapshot to empty without phase; u163a/view.rs has no loading render. Exact ui-core helper derive_workspace_picker states.rs:90-106 is unreferenced by main.rs

**Reproduction.** Use zero workspaces or a pending workspace list. Oracle opens directory flow/loading state; Rust shows only Add workspace and no loading.

### D4 — `add-flow-busy-and-error-contract-missing` (high; residual)

**Oracle.** WorkspacePicker.tsx:91-113 disables menu actions while busy; :162-171,:244-259 persistent modal error with Cancel/Choose again

**Rust candidate.** u163a/view.rs:607-610 set_add_busy has no caller; footer :661 emits even when busy; main.rs:10979-11019 keeps busy internal and failure becomes show_workspace_message; :11178-11190 is a four-second notice. workspace_folder_error view.rs:768 is unused

**Reproduction.** Start Add workspace and retry while busy or force failure. Oracle blocks racing actions and exposes retry dialog; Rust allows/stale-ignores gestures and shows transient text.

### D5 — `search-placeholder-and-initial-focus-wrong` (high; residual)

**Oracle.** WorkspacePicker.tsx:227-233 controlled picker.search label; Menu.tsx:353-359 autofocuses search on mouse/keyboard open

**Rust candidate.** u163a/view.rs:566 passes empty placeholder into ComposerInput::new (composer_view.rs:62-67 stores that parameter as placeholder); :603 focuses row via focus_current

**Reproduction.** Mouse-open picker with multiple workspaces. Oracle focuses Search workspaces field; Rust focuses row and placeholder is blank.

### D6 — `search-keyboard-contract-missing` (critical; residual)

**Oracle.** Menu.tsx:405-410 Enter in search activates first row; :411-420 Escape closes; :431-465 Tab/Shift+Tab semantics; :482-497 arrows/Home/End walk from search

**Rust candidate.** u163a/view.rs:568 enter arbitration; subscription :582-587 handles only DraftChanged. navigation.rs key processing is row-focus based; no picker Tab behavior in exact grep

**Reproduction.** Type a filter then press ArrowDown/Enter/Escape/Tab. Oracle navigates/selects/closes appropriately; Rust input consumes or ignores keys.

### D7 — `query-not-reset-when-search-hides` (medium; residual)

**Oracle.** WorkspacePicker.tsx:84-86 clears query when closed or showSearch false

**Rust candidate.** u163a/view.rs:612-618 replace_choices does not clear query; :720 hides field when choices <=1

**Reproduction.** Filter two rows down to one then remove the other workspace. Oracle reveals survivor without search; Rust can retain invisible query.

### D8 — `default-workspace-title-not-localized` (medium; residual)

**Oracle.** WorkspacePicker.tsx:119-125 and ConversationContent.tsx:112-121 pass through workspaceDisplayTitle; default-workspace.ts:16-30 maps reserved title to localized Default workspace

**Rust candidate.** main.rs:10937-10940 copies workspace.title raw; :19706-19715 uses raw choice title as chip. ui-core states.rs:19-24 and u117c/session.rs:421-505 helpers exist but exact grep shows main.rs does not reference workspace_display_title

**Reproduction.** Initialize automatic default workspace in English. Oracle displays Default workspace; Rust displays default-workspace.

### D9 — `fuzzy-search-semantics-diverge` (medium; residual)

**Oracle.** WorkspacePicker.tsx:130-132 fuzzy title + substring path; text-search src/index.ts:92-110 preserves case and :183-205 word-start subsequence scoring

**Rust candidate.** u163a/view.rs:699-702 additionally indexes opaque id as substring; ui-core workspace/text_search.rs:151-181 prepares stripped/folded, but :204-209 discards stripped key and passes folded lowercase to subsequence_score, hiding camel humps

**Reproduction.** Probe fooBar with br or Workspace with wsp; oracle matches, Rust does not. Probe compactRelease/compactBar with cpr; ranking reverses. Opaque id fragments also match only in Rust.

### D10 — `popover-placement-width-not-anchored-or-clamped` (high; residual)

**Oracle.** Menu.module.css:29-37,43-120 anchor positioning with viewport margins, fallback, min 144/216 and max 360

**Rust candidate.** main.rs:19784-19787 absolute top(30) left(20) inside hero row; ui-prelude/panel.rs:62-88 w_full only, no min/max width, viewport clamp, anchor fallback or flipping

**Reproduction.** Open near viewport edge/bottom or with short names. Oracle remains anchored/clamped; Rust fixed local offset/unclamped.

### D11 — `search-footer-no-results-geometry-mismatch` (medium; residual)

**Oracle.** SearchField.module.css:1-35 bottom-hairline row-height+3.5 field, 14px icon/6px gap; Menu.module.css:147-167 scroll/footer spacing/hairline; :189-198 no-match one 34px row

**Rust candidate.** u163a/view.rs:721-739 32px rounded bordered inset box with 16px icon; :741-750 no-results centered 72px block; footer :638-668 height 36, -4px margins, 12px padding, 8px gap; panel.rs:82-88 border footer

**Reproduction.** Compare pixels with several rows and a no-match query; dimensions and structure diverge.

### D12 — `choice-row-icon-check-suffix-geometry-mismatch` (medium; residual)

**Oracle.** Menu.module.css:204-224 row metrics and :284-298 14x14 icons/checks; WorkspacePicker.module.css:23-41 suffix flex-none max 75%, no reserved trailing check when unselected

**Rust candidate.** ui-prelude/navigation.rs:25-26 fixed 16x20 slots; :501-517 leading and always trailing slot, 14px check inside, suffix max 50%; row root :416-441 otherwise close

**Reproduction.** Compare duplicate/long titles; Rust allocates wider columns/truncates earlier.

### D13 — `workspace-chip-hover-fill-missing` (low; residual)

**Oracle.** HeroShell.module.css:148-176 hover/open fill

**Rust candidate.** u117c/hero.rs:53-55 fill only when menu_open; no hover style on chip

**Reproduction.** Hover Choose workspace without pressing; oracle fills, Rust remains transparent.

### D14 — `agent-preset-outside-hero-workspace-row` (medium; residual)

**Oracle.** ConversationContent.tsx:123-147 chip/picker/agent preset/options all inside heroWorkspaceRow

**Rust candidate.** main.rs:19773-19788 closes row after picker and :19790 appends agent_preset_seat as next vertical child. u117c/hero.rs:162-193 composition helper exists but is unreferenced by main.rs

**Reproduction.** Open blank hero with presets. Oracle places preset beside chip in same row; Rust centers it in a separate row.

## Mechanical search probe

The deterministic probe compared oracle `TextSearchIndex` with the exact Rust ASCII algorithm shape over 180 titles and 154 queries. It found 8 membership-mismatching and 8 order-mismatching queries. Minimal confirmed examples remain `br` matching camel-hump `fooBar` in the oracle but not Rust, `wsp` matching `Workspace` in the oracle but not Rust, and `cpr` ranking `compactRelease`/`compactBar` differently.

## Runtime evidence

Runtime interaction evidence is absent because the shared fleet46 lock remained owned by other lanes during the validation window; see `runtime-results.json`, `runtime-actions.jsonl`, and `runtime-lock-log.json`. The driver preflight is complete and hash-clean. Absence of runtime screenshots is a fleet serialization limitation, not a pass signal; the fail verdict is deterministic exact-source evidence.

## Artifact inventory

- `build-manifest.json`
- `check-one-search.ts`
- `commands.log`
- `compare-search.py`
- `evidence.md`
- `macgui.py`
- `result.json`
- `runtime-actions.jsonl`
- `runtime-driver.stderr.log`
- `runtime-driver.stdout.log`
- `runtime-lock-log.json`
- `runtime-preflight.json`
- `runtime-results.json`
- `runtime_validate.py`
- `search-oracle-rust-comparison.json`
- `seed-settings.json`
- `static-grep-evidence.txt`
- `static-matrix.json`
- `excerpts/` compact numbered exact-source excerpts (`oracle-key-excerpts.txt`, `rust-key-excerpts.txt`, and focused Rust diff/implementation excerpts)

## Cleanup and constraints

No product source was edited; no commits/pushes/PRs; no cargo builds, dependency installs, broad test suites, or extra worktrees. Temporary oracle probe files under `/tmp` were removed. No lane runtime temp tree was created because the serialized lock was never acquired.
