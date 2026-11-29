# fleet57 lane thinking-rows-residual — evidence

Candidate: `4265dcaee0524760e053106a80a1dab890e3831f` (direct central `gpui-rust-rewrite` snapshot, commit date 2026-11-29 05:34:36 -0800).
Baseline: fleet56 central `71192adb8480ad4c6102f808a241edc620829e61` artifacts (8 residual defects, D2 partially fixed).
Verdict: **FAIL — all 8 defect surfaces remain residual at exact candidate 4265dcae.** No fix and no regression on any thinking/running-row surface; the candidate-to-candidate delta does not touch ui-chat, ui-primitives, or dsh-gpui `main.rs` at all.

## 1. Decisive structural fact: byte-identical defect-surface files

Blob hashes (`git show <commit>:<path> | git hash-object --stdin`):

| file | 71192adb (fleet56) | 4265dcae (fleet57) | identical |
|---|---|---|---|
| rust/crates/client/ui-chat/src/units/u115a/transcript.rs | fcd7ac2e0861 | fcd7ac2e0861 | YES |
| rust/crates/client/ui-chat/src/browser.rs | 06e1959066ab | 06e1959066ab | YES |
| rust/crates/client/ui-chat/src/units/u116b/reasoning.rs | ede3480e2af1 | ede3480e2af1 | YES |
| rust/crates/client/ui-chat/src/units/u126a/state.rs | bea748f25ef6 | bea748f25ef6 | YES |
| rust/crates/client/ui-chat/src/units/u126a/running.rs | e58c8b4bfb25 | e58c8b4bfb25 | YES |
| rust/crates/client/ui-primitives/src/units/u131b/controls.rs | 41e5e1be4153 | 41e5e1be4153 | YES |
| rust/apps/dsh-gpui/src/main.rs | bd5a11265314 | bd5a11265314 | YES |

`git diff --stat 71192adb 4265dcae -- rust/crates/client rust/apps/dsh-gpui` touches only:
remote-connection (u134a pairing/status — a different lane's surface), ui-approval browser.rs,
ui-core `browser_transcript.rs` (+5 lines: turn-error row ordering tiebreak — the post-fleet56
"Web failed-turn context/error layout" change, irrelevant to thinking rows), and the Web shell
`browser_app.rs`/`browser_shell.css`. **Zero lines changed in any thinking/running-row surface.**

Because fleet56 already verified these exact blobs defective line-by-line against the oracle,
byte identity plus direct re-verification of each defect signature at 4265dcae (below) is exact
current proof, not a copied conclusion.

## 2. Direct defect re-verification at 4265dcae

### D1 — streaming Think row running-state propagation — RESIDUAL
- `u115a/transcript.rs:1714`: `let model = reasoning_row_model(text, false, open, true);` — the
  `running` argument is hard-coded `false` in the production flat transcript.
- `browser.rs:206-208`: `BrowserAssistantBlock::Reasoning { text }` — text-only payload, no running flag.
- `git grep render_assistant_markdown` at candidate: only the definition
  (`u115a/assistant.rs:272`); zero production callers (the one other hit is a migration
  documentation copy under `rust/migration/vm5-remediation-overlaps/`, not product code).
- Oracle: `packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx:106` + `ReasoningRow.tsx:49-67`
  pass a live `running` prop. Reproduction unchanged: stream a reasoning-capable turn; the Think row
  can never enter the oracle running state.

### D2 — Think row shimmer, streaming clipping, body chrome — RESIDUAL (partially fixed since fleet55)
`u116b/reasoning.rs:149-298` at candidate:
- line 230 `.truncate()` on the summary div — CSS ellipsis, whereas oracle
  `ReasoningRow.module.css:60` uses `mask-image: linear-gradient(to right, black calc(100% - 48px), transparent)` fade.
- line 234 `.when(model.running, |element| element.text_color(palette.alias_label_shimmer))` —
  static color swap, no animated shimmer sweep. `text_shimmer` exists nowhere in reasoning.rs.
- body container `pl(px(22.0 + delta))` with no 4px vertical padding (oracle body padding missing).
- kept since fleet56: hover chevron affordance, separator dot, delta-aware geometry, compact-markdown body.
- Oracle refs: `ReasoningRow.tsx:68-102`, `ReasoningRow.module.css:41-77`.

### D3 — nested Think disclosure reset across parent Turn folding — RESIDUAL
- `main.rs:4609,6236`: `process_open_rows: RefCell<VecDeque<String>>` manual key list;
  `main.rs:20032-20047` toggles keys manually with a 128-entry eviction — no fold-generation
  or reset generation anywhere in production. Reset-capable logic remains test-only in
  `u126a/state.rs` (`#[cfg(test)]` region).
- Oracle: `ChatNodeSeat.tsx` disclosure seat keyed with enclosing-Turn reset (fleet56 ref lines 122-129).
- Reproduction unchanged: expand a Think row, fold and reopen the parent Turn → oracle resets nested
  disclosure; GPUI keeps stale open state.

### D5 — running status shimmer, numerals, divider visibility — RESIDUAL
`u126a/running.rs:41-97` at candidate, verified line-by-line:
- lines 64-72: unconditional static 0.5px divider (`.absolute().top(px(-4.0))…bg(p.alias_border_l1)`)
  always rendered — oracle shows divider conditionally.
- no `text_shimmer` use, no tabular numerals anywhere in the file; label is plain text.
- Oracle: `RunningStatus.tsx:25-45` (verified: `useConnectionState` disconnected at line 34),
  `ChatView.module.css:218-279`.

### D6 — elapsed freeze while disconnected/paused — RESIDUAL
- `main.rs` render path (verified at ~19799): `now_ms: chrono::Utc::now().timestamp_millis()` —
  wall clock fresh each render; no paused/frozen elapsed. `holding` is only the invisible
  pre-actions-row slot holder (`running.rs:50-53`).
- Oracle `ChatFlow.tsx:96` (verified): `paused={disconnected}` passed into `RunningStatus` — elapsed
  stops while transport is down. Reproduction unchanged.

### D7 — animated running whale — RESIDUAL
- `running.rs:30-40` (byte-identical to fleet56/fleet55): `img(RUNNING_WHALE_ASSET)` renders the
  60-frame APNG as a static one-frame GPUI image; `RUNNING_WHALE_REST_PATH` (line 11) declaration-only.
- Oracle `RunningWhaleTail.tsx` (verified lines 1-18): animated APNG mask span plus static SVG
  fallback selected by capability/accessibility. Reproduction unchanged: oracle whale animates; GPUI static.

### D8 — presentation policy consumption — RESIDUAL
- `main.rs:1268-1275` (verified): `completed_process_rows(rows, turns, session, open, locale)` —
  no mode/timing/folded-replies/policy input; folding logic (lines 1288-1330) is purely
  `open.contains(...)` + bash grouping.
- `main.rs:7553-7568, 7659-7685` (verified): `collapseTiming`/`foldedReplies` settings are parsed
  and written only into the `transcript_settings` settings-row entity; they never reach transcript
  folding. Oracle-like `u115a/view.rs` remains callerless.
- Oracle: `presentation-policy.ts`, `ChatNodeSeat.tsx` (fleet56 refs). Reproduction unchanged: changing
  Work details/collapse timing/folded replies settings does nothing to transcript folding.

### D9 — Turn footer micro-transitions and shimmer primitive — RESIDUAL
- `u131b/controls.rs` byte-identical. Verified lines 524-557: `text_shimmer` is an
  opacity-animated duplicate-text overlay (`with_animation … element.opacity(delta)` over a second
  copy of the text) — not the oracle masked 105° sweep; the file's own comment admits GPUI lacks CSS
  masks. `git grep -l text_shimmer` at candidate: only this primitives file — zero production rows use it.
- Footer chevron/color swap remains instantaneous (no 100ms transition).
- Oracle: `TurnProcessNodeView.module.css:15-18,30-40,57-61`; `TextShimmer.module.css:34-77`.

## 3. Passes carried forward (unchanged surfaces, re-verified byte-identical)

- P1 pure reasoning text/summary preparation — `latest_completed_paragraph_first_line` tests intact (reasoning.rs test module).
- P2 elapsed duration fragments and closed-turn label decision.
- P3 running whale source asset bytes (`RUNNING_WHALE_REST_PATH` matches oracle REST_PATH exactly — verified string equality this lane).
- P4 closed Turn footer numeric fragment shaping.
- P5 fresh binary manifest and hashes — both binaries sha256-match the fleet57 manifest exactly (see below).
- P6 terminal stopped/failed Turn always-open invariant — `main.rs` `always_open` match on Error|Aborted|Interrupted verified at completed_process_rows.

## 4. Binary/manifest verification

- Manifest `/Users/devin/dsh-fleet57-runtime/build-manifest.json`: candidate_commit matches exactly,
  built_at **2026-11-29T13:44:49.602918+00:00**, build_exit 0.
- sha256 re-verified at 13:46Z:
  - dsh-gpui `7363318b4b0651c3a75243ad614fdfac1519ca85cbd73e592d3a0ef60690a1a0` == manifest ✓
  - dsh `09e54515931bff0ff1ce0f12511218d4191d5ef0063a95c0cbfc488d37eae6f5` == manifest ✓
- Binary mtime Nov 29 05:44 local (= 13:44Z) consistent with manifest.

## 5. Runtime status

Runtime GUI probe **not performed — lock busy, never stolen**: `/tmp/dsh57-runtime-lock` owned by
`lane=file-rwe-tools-residual pid=91684 acquired_at=2026-11-29T13:45:42Z` at probe time (13:46Z).
This is non-blocking for the verdict: every defect is a structural absence in byte-identical source
(no shimmer animation code exists anywhere in the running/reasoning rows; no running flag exists in
the reasoning payload), so no screenshot could demonstrate their presence, and no pass verdict could
come from runtime. Static evidence is decisive for all 8 surfaces.

## 6. fleet45/fleet55/fleet56 overlap classification

All 8 defects: **residual** (stale across fleet55 → fleet56 → fleet57; D2 partially fixed since
fleet55 but still failing). New defects: **none observed** on these surfaces — the only
candidate-to-candidate delta in client code is the turn-error row ordering tiebreak in
`ui-core/browser_transcript.rs` (+5 lines), which does not intersect thinking/running rows.
Fixed since fleet56: **none**.

## 7. Constraints observed

No product-source edits, no commits/pushes/PRs, no branch switches, no cargo builds, no broad test
suites, no dependency installs, no extra worktrees, runtime lock never stolen, artifacts limited to
small text/JSON.
