# Thinking/running-turn rows — oracle parity evidence

Lane: `thinking-rows-oracle`  
Central commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (`origin/gpui-rust-rewrite`)  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Rust evidence source: extracted with `git show b94d86436...:<path>`; the parent checkout was not switched or edited.  
Validation mode: evidence-only. No product source edits, no commits, no cargo build, no broad tests, no dependency installation.

## Freshness and runtime status

- Builder manifest: `/Users/devin/dsh-fleet40-runtime/build-manifest.json`
- Manifest first observed by this lane: see `manifest-poll.log`.
- Manifest snapshot: `build-manifest.snapshot.json`
- Binary verification: `binary-verification.json`; both SHA-256 values and sizes match the manifest.
- `dsh-gpui` manifest build time: `2026-11-29T03:47:29Z`; observed mtime `2026-11-29T03:47:29.457166Z`; SHA-256 `c6f6ed43f97e300dc4816310c1804ae33245baafcd71d496192b7663b425509a`.
- Runtime launch/screenshot timestamps: see `runtime/timestamps.log` when the shared UI lock completes this lane's probe.
- Disk constraint: no binaries, dependency trees, target directories, or isolated-home payload caches were copied into this artifact directory. The artifact contains only screenshots/logs/JSON/text extracts. Temporary isolated runtime state is confined to `/tmp/dsh40-thinking-*` and is small/session-fixture-only.

## Exact mechanical comparison already completed

`mechanical_compare.py` transliterates the TypeScript and Rust pure helper implementations and compares them over generated corpora. Result: **0 mismatches**.

- `mechanical-pure-helper-results.json`
  - paragraph/summary corpus cases: **5,911**
  - duration fragment cases and completed-turn footer decision cases: matching
  - `pure_helper_mismatches`: `[]`
- `mechanical_compare.log` records the same conclusion.

This is a genuine pass for the pure text/duration rules, not visual similarity:

| Behavior | Oracle reference | Rust reference | Result |
|---|---|---|---|
| reasoning signature stripping/fenced signature handling | `packages/client/ui-chat/src/client/reasoning-text.ts:8-24` | `rust/crates/client/ui-core/src/chat/format.rs:126-153` | PASS |
| first physical line and streaming latest-completed-paragraph summary | `ReasoningRow.tsx:12-33,64-67` | `rust/crates/client/ui-chat/src/units/u116b/reasoning.rs:13-123` | PASS over corpus |
| elapsed duration fragmentation and minimum one-second clamp | `message-chrome.ts:54-64`; `RunningStatus.tsx:33-35`; `TurnProcessNodeView.tsx:22-30` | `rust/crates/client/ui-core/src/chat/format.rs:194-229`; `running.rs:16-25`; `turn_process_view.rs:119-174` | PASS over corpus |
| stopped/error label choice in the reusable footer helper | `TurnProcessNodeView.tsx:19-30` | `turn_process_view.rs:119-174` | PASS as a helper; production integration fails separately below |

## Oracle visual/state contract

1. `ReasoningRow.tsx:49-67,86-107`: every reasoning row receives `running`; the root carries `data-state=running|ok`; streaming previews use the latest completed paragraph first line; the row uses `DisclosureRow` with `running`, `expandOnRowClick`, and the Think glyph.
2. `DisclosureRow.tsx:74-84,114-117`: collapsed hover swaps the activity glyph for chevron-down, expanded state uses chevron-up, and the complete title/collapsed-content group is wrapped in active `TextShimmer` while running.
3. `TextShimmer.tsx` plus `TextShimmer.module.css:25-77`: active shimmer is a decorative, inert duplicate sweep using opposing transforms, a 105° mask, 1.5s duration, 0.3s delay, 48 steps, infinite repeat.
4. `ReasoningRow.module.css:59-70`: streaming summary clips with a right-fade mask and disables ordinary ellipsis overflow; collapsed sizing follows the content-font delta.
5. `RunningStatus.tsx:10-35,41-45`: paused/holding state gates the clock; visible elapsed text is inside active `TextShimmer`; holding keeps the slot hidden.
6. `ChatView.module.css:218-279`: running color uses the deep-diving shimmer alias, digits use `tabular-nums`, and the divider is opacity 0 unless the preceding visible row qualifies under the exact sibling selector.
7. `RunningWhaleTail.tsx` plus `ChatView.module.css:281-317`: the APNG is used as an animated CSS mask when allowed, with SVG fallback otherwise.
8. `turn-process.ts:48-58`, `ChatNodeSeat.tsx:61-117`: live, interleaved-input, stopped, interrupted, and error Turns are always open; the manual choice is keyed by `(turn, answerStep)` and presentation policy determines completed-turn folding/reply visibility.
9. `ChatNodeSeat.tsx:122-130`: when process content hides/collapses, nested disclosures are reset.
10. `TurnProcessNodeView.tsx:19,45-58` and `TurnProcessNodeView.module.css:15-18,30-40,52-61`: stopped/failed rows disable collapse; color and chevron rotation transition over 100ms; durations use code/tabular numerals.
11. Oracle snapshot `oracle-snapshots/thinking-expanded.expected.md` expects an expanded Think button and secondary Markdown body. `oracle-snapshots/running.expected.md` expects `status: Deep diving` and `Deep diving for {{duration}} ···` during a running turn.

## Rust integration findings at exact commit `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`

The detailed machine-readable matrix is `pass-fail-matrix.json`. The actionable defects are:

### D1 — streaming Think state is dropped before rendering (major)

- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:87-91`: `Row::Reasoning` contains only `seq`, `text`, and `language`; unlike `Row::Assistant`, it has no `streaming`/`running` field.
- `transcript.rs:517-532`: browser assistant text blocks propagate `row.status == "running"`, but reasoning blocks discard the same status.
- `transcript.rs:1489-1509`: `reasoning_row()` calls `reasoning_row_model(text, false, open, true)` and passes `false` again as the render state.
- Consequence: streaming reasoning can never use the oracle streaming summary rule, never gets `running` chrome, and never exposes the running→settled state transition.

Reproduction: run a reasoning-capable turn. While reasoning chunks are still the streaming tail, inspect the Think row before the first prose answer. The production flat GPUI transcript renders it as settled regardless of `BrowserAssistantRow.status`.

### D2 — Think row visual/interaction chrome is not oracle-equivalent (major)

- `rust/crates/client/ui-chat/src/units/u116b/reasoning.rs:151-194` uses static colors, always draws `think-outline` at line 166, applies ordinary `text_ellipsis` even while running at lines 185-191, and never invokes a shimmer implementation.
- `reasoning.rs:161-164,203-215` hard-codes 24/13/20px metrics instead of the oracle font-delta contract.
- The oracle requires chevron-up when open, hover chevron-down replacement when collapsed, active shimmer around title/separator/summary, and streaming right-fade clipping (`DisclosureRow.tsx:74-84,114-117`; `ReasoningRow.module.css:59-70`).

Reproduction: expand or stream any reasoning row. Compare the leading glyph, title/separator/summary motion, summary clipping, expanded glyph, and font-size responsiveness against the web oracle.

### D3 — nested Think disclosures are not reset when a Turn folds (major)

- `rust/apps/dsh-gpui/src/main.rs:17197-17237` persists `reasoning:<seq>` in `process_open_rows`.
- No code removes or generation-resets that key when the parent process rows are hidden by `main.rs:16940-16970`.
- Oracle `ChatNodeSeat.tsx:122-130` increments `disclosureReset` when process content hides/collapses.

Reproduction: expand a Think row, collapse its completed Turn process, reopen the process. Oracle: the nested Think row is collapsed again. GPUI: the retained key reopens it expanded.

### D4 — stopped/failed/interrupted Turns can still be folded in production integration (major)

- The pure footer helper correctly exposes `can_collapse` (`turn_process_view.rs:119-174`), but the flat production row type `Row::TurnStatus` at `transcript.rs:147-155` has no end reason/foldability fields.
- `main.rs:16940-16970` hides/shows process rows for every completed turn range with no stopped/error exception.
- `main.rs:17197-17237` gives every `Row::TurnStatus` toggle interaction.
- Oracle `turn-process.ts:48-58` forces live/aborted/interrupted/error Turns open, and `TurnProcessNodeView.tsx:19,45` disables collapse.

Reproduction: stop a running turn after reasoning/tool rows appear. Oracle process rows remain visible and the footer is disabled/non-foldable. GPUI treats it like a normal completed foldable turn.

### D5 — running status misses shimmer, tabular numerals, and conditional divider behavior (major)

- `rust/crates/client/ui-chat/src/units/u126a/running.rs:55-85` renders plain text directly after the whale; there is no `TextShimmer` or font feature.
- `running.rs:66-73` draws the divider unconditionally.
- Oracle `RunningStatus.tsx:41-45` wraps the label in active shimmer; `ChatView.module.css:249-257` defaults divider opacity to 0 and reveals it only under the exact preceding-row selector at lines 237-245; `ChatView.module.css:276-279` requires tabular numerals.

Reproduction: start any turn. Compare the visible Deep diving row. GPUI lacks the sweep, may show elapsed-digit jitter, and can show a divider where the oracle hides it.

### D6 — disconnected/paused elapsed freeze is absent (major)

- Oracle `RunningStatus.tsx:10-32` accepts `paused` and skips clock updates while the client cannot observe the session.
- Rust `render_running_status` (`running.rs:42-48`) has no paused input; `main.rs:16984-16989` always uses the current wall-clock time.

Reproduction: start a turn and interrupt the backend/network connection. Oracle freezes the displayed duration; GPUI continues advancing it on subsequent renders.

### D7 — whale APNG cannot animate through the current GPUI image path (major)

- Rust `running.rs:27-38` passes `assets/ui-chat/running-whale@2x.png` directly to `gpui::img`.
- The asset bytes are identical to the oracle APNG (verified during static comparison; it contains `acTL`, `fcTL`, and `fdAT` chunks).
- GPUI 0.2.2 `src/elements/img.rs:634-689` extracts multiple frames only for GIF and animated WebP; PNG/APNG falls through to one decoded frame.

Reproduction: start any turn and observe the whale for one animation cycle. It remains a static first PNG frame rather than performing the oracle tail animation.

### D8 — completed-Turn presentation policy and generation-aware open state are not wired into the flat production transcript (major)

- `main.rs:5752-5773` and `5865-5887` read transcript mode/collapse timing/folded replies only into settings rows.
- The flat transcript filter `main.rs:16940-16970` applies one hard-coded latest-completed/manual inversion rule with no verbose/no-fold policy, no folded-replies rule, no interleaved-input exception, and no `answerStep` generation.
- Oracle `presentation-policy.ts:13-22,47-53`, `stores.ts:28-44`, and `ChatNodeSeat.tsx:61-117` make these state transitions policy- and generation-dependent.

Reproduction: set Work details to Verbose or alter folded-replies/collapse timing and reload a multi-step completed turn. Oracle presentation changes; the flat GPUI transcript applies the same hard-coded fold filter.

### D9 — footer micro-transitions and primitive shimmer implementation are not oracle-equivalent (minor)

- `transcript.rs:1893-1940` swaps chevron rotation/hover color immediately; oracle CSS animates both over 100ms (`TurnProcessNodeView.module.css:15-18,30-40`).
- `ui-primitives/controls.rs:524-555` defines `text_shimmer` as an opacity-animated overlay. Even if production chat rows called it (they do not), this is not the oracle's opposed-transform moving 105° mask sweep.

Reproduction: toggle a completed turn footer and compare frame-by-frame chevron/color movement; inspect running shimmer surfaces for the absence of the oracle sweep.

## Negative integration evidence

- `git grep text_shimmer b94d86436 -- rust/crates/client/ui-chat rust/apps/dsh-gpui` found no production chat-row call sites; the only implementation is in `ui-primitives`.
- The transcript settings symbols are confined to settings-row synchronization in `main.rs`; no rendering pipeline consumes verbose/no-fold/folded-reply policy.

## Runtime probe result

Runtime validation was attempted only after manifest verification and under the shared `mkdir /tmp/dsh40-ui-lock` serialization point.

- Lock acquired: `2026-11-29T04:00:06Z` as `thinking-rows-oracle`; removed after cleanup.
- Launch: `2026-11-29T04:00:06Z`, pid `13828`, manifest binary `/Users/devin/dsh-fleet40-runtime/bin/dsh-gpui`.
- Backend log: `dsh-gpui: backend Starting`, then `dsh-gpui: backend Ready` (`runtime/gpui-stderr.log`).
- Window: CGWindow id `1165`, geometry `160,190,1280,820` (`runtime/window-info.txt`).
- Screenshots and exact timestamps: `runtime/00-launch.png`, `runtime/periodic-1.png`, `runtime/periodic-5.png`, `runtime/10-after-preview-dismiss.png`; see `runtime/timestamps.log` and `runtime/runtime-summary.json`.

The runtime probe **did not reach the lane surface**. The start screen initially showed no sessions; after backend startup it initialized a default workspace and displayed the first-run Preview Notice modal. The seeded text fixture did not appear in the session list before the probe timeout, and Escape did not dismiss the modal in the captured frame. Therefore these screenshots are freshness/launch evidence only; they are **not** evidence either for or against Think/running-row parity.

Disk-critical cleanup was completed: the isolated backend materializer cache grew to about 721 MB under `/tmp/dsh40-thinking-dshhome/legacy-plugin-payload`, was never copied into the artifact directory, and all `/tmp/dsh40-thinking-*` runtime state was deleted at `2026-11-29T04:01:36Z`. Only small screenshots/logs/JSON/text extracts remain in the artifact directory (about 948 KiB).

Because the lane surface was not reached, the `fail` verdict below rests on exact central-commit source integration and mechanical oracle comparison, not on hand-waved visual similarity.
