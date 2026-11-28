# UI scroll/overflow/truncation parity contract

Lane: `ui-scroll-overflow-contract`

This directory is a support-lane contract extraction for the Rust/GPUI migration. It does **not** contain production implementation code and it does not modify either source checkout.

## Inputs

- TypeScript oracle checkout (read-only): `/Users/devin/repos/deepseek-harness`
- Rust/GPUI target checkout (read-only): `/Users/devin/repos/deepseek-harness-gpui`
- Migration ownership report read first: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/ownership/dsh-ownership-report.md`

## Artifacts

- `scroll-overflow-validation-matrix.json` — canonical machine-readable validation matrix: 26 entries, 85 exact oracle citations.
- `scroll-overflow-validation-matrix.csv` — flattened review/spreadsheet form of the same matrix.
- `target-scope-baseline.json` — static observation of the relevant target scopes in the read-only target checkout.
- `gpui-static-scan-baseline.json` — output of the heuristic target-scope scanner against the read-only target checkout.
- `validate_matrix.py` — self-contained structural/citation validator for the matrix.
- `scan_gpui_static.py` — read-only static triage scanner for future GPUI implementation work.
- `build_matrix.py` — reproducible generator for the JSON/CSV/baseline artifacts.

## Verification performed in this lane

Commands run, all confined to owned scripts/artifacts:

```sh
python3 build_matrix.py
python3 -m py_compile build_matrix.py validate_matrix.py scan_gpui_static.py
python3 validate_matrix.py
python3 scan_gpui_static.py --output gpui-static-scan-baseline.json
```

`validate_matrix.py` result: `ok: true`, 26 entries, 85 citations, zero errors. No Rust build, cargo check, test suite, or git mutation was run.

## Critical target-checkout limitation

The read-only target checkout is not an implementation source for these behaviors at the time of extraction. All 16 relevant target scopes observed by `target-scope-baseline.json` have exact three-line placeholder `mod.rs` files, for example:

- `rust/crates/client/ui-layout/src/units/u147a/mod.rs:1-3`
- `rust/crates/client/ui-chat/src/units/u115b/mod.rs:1-3`
- `rust/crates/client/ui-conversation/src/units/u119c/mod.rs:1-3`

Each placeholder says only:

```rust
//! Migration unit `<id>`.
//!
//! Replace this placeholder with the Rust implementation owned by this unit.
```

Therefore this lane cannot claim GPUI implementation parity or non-parity in that checkout. The matrix is a contract and validation plan, not a pass/fail implementation audit. This fact does **not** describe implementation worktrees owned by other agents.

## Fact/inference convention

Every matrix entry separates:

- `oracle_facts_verified`: facts directly present in the cited TypeScript/CSS/TSX files and line ranges.
- `parity_expectation_inference`: the inferred GPUI parity requirement derived from those user-visible oracle semantics.
- `suggested_validation_steps`: manual or future automated validation steps.

No entry treats the heuristic GPUI keyword scan as behavioral proof.

## Highest-risk parity findings

1. **Bottom pinning is stateful intent, not a geometric accident.** The chat oracle uses a 24px constant and constructs the follow controller with threshold + 1 (effective 25px), samples reader movement for 500ms or scrollend, follows streaming growth only while still marked as following tail, and force-follows on own input. Evidence: `packages/client/ui-chat/src/client/chat/use-chat-reading.ts:7-8`, `use-chat-reading.ts:83-88`, `use-chat-reading.ts:155-169`, `use-chat-reading.ts:274-278`, `use-chat-scroll.ts:87-108`, `use-scroll-follow.ts:138-157`.
2. **Scroll restoration is semantic.** Non-tail positions store an anchor key plus viewport-relative offset and raw scroll fallback; null means tail-follow. Evidence: `use-chat-reading.ts:120-134`, `use-chat-reading.ts:211-216`, `use-chat-viewport.ts:680-725`, `use-chat-viewport.ts:788-798`.
3. **History prepend is gesture-aware.** Manual load pauses tail-follow; automatic history consumption is blocked or deferred for touch, nested/inner scrolling, motion, pointer use, unavailable measurement, and bottom-following states. Evidence: `use-chat-navigation.ts:116-125`, `use-chat-navigation.ts:145-198`, `use-chat-viewport.ts:800-833`.
4. **The main transcript is not virtualized in the oracle.** `@tanstack/react-virtual` is used for the fixed-pitch turn rail, not the ordinary transcript flow; `flowItem` is explicitly only a future virtualizer-friendly boundary. Evidence: `ChatView.module.css:100-104`, `TurnNavigator.tsx:1-6`, `TurnNavigator.tsx:110-177`. A GPUI virtualized transcript is therefore an implementation choice that needs extra anchoring/focus/search validation, not a direct clone requirement.
5. **Horizontal transcript overflow is deliberately impossible.** Chat clips horizontal overflow because transient selection surfaces otherwise change the scroll range and make pinned output jitter; vertical ownership changes depending on whether Chat is standalone or hosted. Evidence: `ChatView.module.css:22-38`, `ChatView.module.css:50-64`.
6. **Composer behavior is part of scroll parity.** The composer is sticky at the scrollport floor, excluded from browser scroll anchoring, and has a fixed 36px fade; the draft itself auto-grows to a shared 336px cap and only then scrolls internally. Evidence: `ConversationRoot.module.css:596-631`, `ConversationRoot.module.css:431-444`, `InputBar.module.css:142-159`, `InputBar.module.css:182-202`, `InputBar.tsx:231-239`.
7. **Shell width behavior has exact numeric constraints.** Sidebar: default 280px, drag range 264–420px, collapsed rail 56px, drawer below 768px, auto-collapse below 1024px. Center is protected at 400px while the right panel exists. Right panel: minimum 300px, first-open 45% of frame, maximum 70% of frame. Evidence: `packages/client/ui-layout/src/client/columns.ts:10-31`, `columns.ts:55-64`, `stores.ts:69-76`, `stores.ts:103-138`, `AppFrame.tsx:170-196`.
8. **Workspace nested scrolling is two-stage.** The expanded workspace section is capped to one shell viewport; the outer shell scrolls first, then the list becomes the inner vertical scroller with horizontal clipping and a stable gutter. Evidence: `packages/client/ui-workspace/src/client/rows/WorkspaceBrowser.module.css:12-26`, `WorkspaceBrowser.module.css:336-367`.
9. **Long workspace titles are not merely ellipsized.** Resting rows ellipsize, but hover marquees overflow over 8px at 30px/s; touch does not depend on hover and reduced motion jumps to the far edge. Evidence: `Rows.module.css:181-217`, `Rows.module.css:299-324`, `ui-primitives/src/Marquee.tsx:10-16`, `Marquee.tsx:57-69`, `Marquee.module.css:1-47`.
10. **Settings uses stable geometry and independent scroll areas.** The settings panel is fixed at 824px wide and at most 800px high less viewport air; nav and options scroll independently; narrow browser-like layouts switch to a horizontal nav strip. Evidence: `ui-settings-general/src/client/SettingsRoot.module.css:98-132`, `SettingsRoot.module.css:162-169`, `SettingsRoot.module.css:258-265`, `SettingsRoot.module.css:267-341`.

## How to use the matrix

Start with `scroll-overflow-validation-matrix.json`. Each row has:

- `id` — stable validation case identifier.
- `surface` / `category` / `priority` — triage metadata.
- `target_scopes` — migration implementation scopes where the behavior is expected to land.
- `evidence` — exact oracle source path and inclusive line range.
- `oracle_facts_verified` — facts, not guesses.
- `parity_expectation_inference` — expected GPUI-visible behavior inferred from the oracle.
- `suggested_validation_steps` — concrete validation scenarios.

The CSV is intentionally lossy: use it for sorting/review, but use JSON as the canonical form.

## How to validate future implementation checkouts

Static matrix integrity:

```sh
python3 validate_matrix.py \
  --matrix scroll-overflow-validation-matrix.json \
  --oracle-root /Users/devin/repos/deepseek-harness
```

Static target triage:

```sh
python3 scan_gpui_static.py \
  --matrix scroll-overflow-validation-matrix.json \
  --target-root /path/to/deepseek-harness-gpui \
  --output gpui-static-scan.json
```

The scanner only searches Rust source text for broad keywords such as `scroll`, `anchor`, `virtual`, `ellipsis`, `wrap`, `resize`, and `sidebar`. Its output state meanings are:

- `placeholder_only` — every Rust file in the scope is still the migration placeholder.
- `missing_or_no_rust_files` — no Rust files found in the scope.
- `keyword_evidence_unvalidated` — implementation text contains relevant leads; manual behavioral validation is still required.
- `no_keyword_evidence` — no broad keyword lead found; this is not proof of absence because GPUI APIs and implementation vocabulary may differ.

Behavioral validation still requires running the GPUI app and executing the matrix steps, especially streaming, history-prepend, resize, nested-scroll, reduced-motion, touch, and localization/long-content cases.

## Coverage summary

The 26 matrix entries cover:

- conversation scrollport ownership and composer overlay behavior;
- chat tail pinning, scroll memory, older-history prepend, resize reconciliation, horizontal clipping, markdown overflow, user bubble bounds, and turn-rail virtualization;
- composer auto-grow, wrapping, cap, selection/wheel interaction;
- transcript width resizing and persistence;
- workspace sidebar list scrolling, row ellipsis/marquee, and search reveal;
- settings fixed panel geometry, independent nav/options scrolling, narrow horizontal nav, and label truncation;
- shell sidebar/rightbar width constraints, column competition, drag behavior, and right-panel clipping;
- quote-preview truncation measurement and popover exposure.

## Non-goals and boundaries

- No production implementation or placeholder module was created.
- No TypeScript oracle file, Rust target file, crate manifest, migration manifest, ownership file, test, or workspace file was edited.
- No git mutations were run.
- No compilation or broad workspace check was run.
- This lane does not duplicate the broad `ui-conversation-matrix`, `ui-workspace-matrix`, or settings-matrix lanes: it focuses specifically on scroll/overflow/truncation/resizing contracts and validation evidence.
