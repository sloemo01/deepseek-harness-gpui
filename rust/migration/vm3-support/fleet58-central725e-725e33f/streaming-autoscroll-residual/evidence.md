# fleet58 streaming-autoscroll-residual evidence

lane: `streaming-autoscroll-residual`  
candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b` (direct central `gpui-rust-rewrite` snapshot)  
immediate prior baseline: fleet57 candidate `4265dcaee0524760e053106a80a1dab890e3831f`  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` @ `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
generated: `2026-11-29T14:38:54Z` UTC

## Artifact index

- `result.json` — machine-readable lane verdict and defect inventory.
- `pass-fail-matrix.json` — check-by-check matrix.
- `binary-verification.json` — fleet58 manifest/hash/mtime verification.
- `inter-candidate-evidence.txt` — fleet57-to-candidate diff stat/name evidence and negative diff checks for decisive scroll lines.
- `candidate-excerpts.txt` — exact-candidate line-numbered source excerpts obtained with `git show 725e33f2...:path`.
- `oracle-excerpts.txt` — oracle line-numbered source excerpts.
- `gpui-list-excerpts.txt` — exact compiled `gpui-0.2.2` dependency excerpts for `ListState`.
- `commands.txt` — exact command shapes used.

## Runtime freshness and serialization

Manifest `/Users/devin/dsh-fleet58-runtime/build-manifest.json` is present, complete, and names candidate commit `725e33f29b3c3e336fa9aade145c7de68d95701b`, build exit `0`, built at `2026-11-29T14:26:27.184922+00:00`.

Verified at `2026-11-29T14:30:27.332447Z`:

- `/tmp/dshcentralrel-target/release/dsh`: sha256 `2aa1f7631932042c4711bfa7c48a591510971c5f549df3a08cf832cda88dafcd`, exact manifest match, size `62089632`, local mtime `2026-11-29T06:26:05.781944`.
- `/tmp/dshcentralrel-target/release/dsh-gpui`: sha256 `fb7cb4cc59fa7c844358fdfc349efc51b2ca603557947d4196e1d37af945eeda`, exact manifest match, size `60798768`, local mtime `2026-11-29T06:26:10.280045`.

No GUI/app process was launched. `/tmp/dsh58-runtime-lock` was held by another lane whenever checked; final check at `2026-11-29T14:36:28Z` showed `lane=right-sidebar-panels-residual pid=57308 acquired_at=2026-11-29T14:35:10Z` (earlier check showed `lane=memory-base-light`). The lock was never stolen or removed. There is no launch time, screenshot time, or screenshot. This is not a runtime pass/fail claim: the verdict is exact-candidate static oracle evidence. The failures are structural source/dependency semantics that runtime interaction cannot mask.

## What changed since fleet57

`git diff --stat 4265dcae..725e33f2 -- rust/crates/client/ui-chat rust/apps/dsh-gpui/src/main.rs rust/Cargo.lock` reports 8 files, 581 insertions and 131 deletions. Relevant changes include:

- `transcript.rs`: `Row::Reasoning` gained `running: bool`; durable/browser projections compute it for the trailing raw block; the render arm passes it through.
- `reasoning.rs`: running shimmer and a custom pinned/sticky expanded header were added.
- `browser.rs` / `u120d/assistant.rs`: live chunks mutate assistant state incrementally instead of cloning/rebuilding every update.
- `main.rs`: transient tail updates are applied to the assembler without republishing the central event window; trajectory live sync changed.
- `Cargo.lock`: no `gpui` version change; candidate `rust/Cargo.lock:8072-8076` still pins registry `gpui 0.2.2`, checksum `979b45cfa6ec723b6f42330915a1b3769b930d02b2d505f9697f8ca602bee707`.

Negative diff evidence in `inter-candidate-evidence.txt`: no added/removed lines in the fleet57-to-fleet58 `main.rs` diff match `transcript_list.reset`, `transcript_scrolled_up`, `visible_range.end`, or `scroll_to_reveal_item`; the scroll defects are therefore byte-for-byte behavior carryovers apart from line-number movement. The assistant Markdown render arm is likewise unchanged.

## Fixed / changed checks

### SA-1 fixed: reasoning running state propagation

Exact candidate evidence:

- `transcript.rs:105-110` — `Row::Reasoning` now carries `running: bool`.
- `transcript.rs:287-299` — durable projection computes `running: streaming && index + 1 == blocks.len()`.
- `transcript.rs:589-604` — browser projection computes `running: row.status == "running" && index + 1 == row.blocks.len()`.
- `transcript.rs:1707-1724` — adapter passes `running` into `reasoning_row_model`.
- `transcript.rs:2035-2040` — production render arm destructures and forwards `running`.

Oracle refs: `AssistantMarkdown.tsx:106-107` passes `running={streaming && i === last}`; `ReasoningRow.tsx:64-72` uses running to select the latest completed paragraph and streaming chrome. The state propagation defect from fleet45/fleet57 is fixed. Visual chrome is not fully oracle-equivalent; see SA-9.

### THINK-STICKY static pass: expanded Think pinning now exists

Candidate `reasoning.rs:343-350` creates `PinnedReasoning` with a header-height spacer in the body plus a separate header. `reasoning.rs:366-405` clamps the header top between the scroll clip top and the row bottom. This structurally projects oracle `ReasoningRow.module.css:15-22` (`position: sticky; top: 0`) for an expanded uncapped body. No runtime paint claim is made.

### STREAM-DELIVERY changed/partial pass: live chunks reach the transcript incrementally

Candidate `main.rs:1662-1678` handles `SessionEventWindowUpdate::TransientTail` by applying each transient event directly to the assembler and bumping the revision; `main.rs:1949-1971` publishes the update with `cx.notify()`. The unit test at `main.rs:22016-22055` pins matching replay output without republishing the central window. This is real post-fleet57 improvement, but it does not solve Markdown rendering or scroll ownership below.

## Residual defects

### SA-2 residual — assistant streaming state is discarded before Markdown rendering

Candidate:

- `transcript.rs:100-104` — `Row::Assistant` still carries `streaming: bool`.
- `transcript.rs:591-596` — browser projection still computes it from `row.status == "running"`.
- `transcript.rs:2025-2034` — production render arm matches `Row::Assistant { text, .. }`, discards `streaming`, and calls `markdown_document(text, None, cx)`.
- `assistant.rs:274-309` — the canonical assistant renderer accepts `streaming` but still calls `markdown_document(&text, markdown_links, cx)` with no streaming input.
- `markdown_view.rs:392-410` — `markdown_document` has no streaming parameter or per-message cache and calls `parse(source)` over the complete accumulated source on every render.

Oracle: `AssistantMarkdown.tsx:86-90` passes `streaming` into `MarkdownText`; `MarkdownText.tsx:63-78,92-95,201-213` owns a `StreamingRenderer` with an incremental parser and frozen cached blocks. Reproduction: stream any assistant Markdown; the native row reparses complete source and cannot implement oracle streaming/frozen-block behavior even though the data field is present.

### SA-3 residual — row-count reset destroys released reader anchor

Candidate `main.rs:20147-20155` still calls `self.transcript_list.reset(row_count)` whenever row count changes. Exact compiled dependency `gpui-0.2.2/src/elements/list.rs:244-255` shows `reset()` setting `logical_scroll_top = None`; for a bottom-aligned list, `None` is the bottom-pin sentinel. Reproduction: scroll up during streaming, then wait for a row-count-changing transition (first reasoning row, reasoning-to-text/tool row, running-status insertion/removal). The reset discards the released reader offset and bottom-pins again.

Oracle `use-chat-scroll.ts:100-108` follows the tail only if already following; otherwise `navigation.reconcile()` preserves reading position.

### SA-5 residual — pin release lacks oracle 25 px tolerance

Candidate dependency `gpui list.rs:509-521` keeps bottom ownership only when `new_scroll_top == scroll_max` exactly; otherwise it stores `Some(ListOffset)`. There is no tolerance in `main.rs:20178-20187` or the dependency. Reproduction: from exact bottom, scroll upward by 1-25 px. Oracle `use-chat-reading.ts:7,277` uses `FOLLOW_THRESHOLD + 1` = 25 px and `use-scroll-follow.ts:67` treats positions within tolerance as near bottom; native releases immediately for any non-exact position.

### SA-6 residual — Back-to-bottom visibility underreports release

Candidate `main.rs:20178-20187` derives `scrolled_up` as `event.is_scrolled && event.visible_range.end < event.count`; `main.rs:20451-20482` shows the control only under that boolean. Reproduction: release tail ownership while the final row remains partly visible. `visible_range.end` remains `count`, so the button does not appear even though bottom ownership is released.

Oracle `ChatView.tsx:306-317` renders the affordance for every `!scroll.followingTail` state.

### SA-7 residual — Back-to-bottom click does not restore bottom-owned following

Candidate `main.rs:20467-20475` handles click by `scroll_to_reveal_item(row_count - 1)` and then hides the affordance. Exact dependency `gpui list.rs:360-389` always stores `state.logical_scroll_top = Some(scroll_top)` at line 388; it never restores the `None` bottom-pin sentinel even when the computed target is exactly bottom. Continued growth can strand the reader again.

Oracle `use-chat-scroll.ts:193-197` implements `returnToBottom` by canceling navigation and calling `reading.followTail()`; `use-chat-reading.ts:83-88` commits `followingTail=true` and clears saved position.

## Additional exact-comparison reasoning defects

### SA-8 — multiple reasoning blocks in one assistant step share disclosure identity

Candidate `transcript.rs:287-299` and `transcript.rs:589-604` emit every reasoning block in an assistant step with the same `seq`/anchor seq. `main.rs:20222-20265` uses interaction key `reasoning:{seq}` for every such row; `transcript.rs:1720-1724` also uses `flat-{seq}` as the row key. Reproduction: use one assistant step with two nonblank reasoning blocks (a shape explicitly covered by the candidate test `only_the_trailing_reasoning_block_shimmers_while_streaming`). Clicking either disclosure toggles the shared key, so both open/close together. Oracle `AssistantMarkdown.tsx:97-108` keys each `ReasoningRow` by block index `i`, making disclosure identity independent.

Classification: residual-unclassified/newly identified; not one of the six fleet45 overlap IDs.

### SA-9 — running Think shimmer is partial and ignores reduced motion

Candidate `reasoning.rs:202-220` emits the Think icon/title before the preview. Only the summary child enters the `if model.running` branch at `reasoning.rs:249-285`; the title and separator are not in the shimmer overlay. The animation is unconditional (`Animation::new(Duration::from_millis(1500)).repeat()` at `reasoning.rs:251-254`).

Oracle `DisclosureRow.tsx:114-117` wraps the title plus collapsed content in `<TextShimmer active={running}>`, so the Think title, separator, and summary all participate. `TextShimmer.module.css:61-87` defines the shared animation and disables decoration/animation under `prefers-reduced-motion: reduce` (`:79-87`). Candidate has no reduced-motion gate in this row.

Classification: changed/new partial implementation in the post-fleet57 Think work.

## Related observation not scored in this lane

The production flattened transcript path still calls `reasoning_row_model(..., true)` (`transcript.rs:1718`), while oracle compact presentation policy sets `settledReasoningPreview: false` (`presentation-policy.ts:25-32`). This looks like part of the broader transcript-mode implementation gap, not a fleet45 streaming/autoscroll defect, so it is not included in this lane's defect count.

## Bottom line

Fail. Exact candidate `725e33f2` fixes SA-1 state propagation and materially improves live chunk delivery and Think pinning, but all five still-actionable fleet45 overlap defects remain residual (SA-2/SA-3/SA-5/SA-6/SA-7). Two additional reasoning-disclosure nonparities (SA-8/SA-9) are documented above. Total counted defects: **7**.
