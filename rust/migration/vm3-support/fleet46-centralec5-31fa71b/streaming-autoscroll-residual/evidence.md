# fleet46 streaming/autoscroll residual validation

Lane: `streaming-autoscroll-residual`  
Candidate: `31fa71b4669701467269b310d760e99e69779a77` (`devin/vm3-central6eebbc-ui-validation`, central ec5 integration)  
Oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: `2026-11-29T06:40:46.863586Z`

## Verdict

**FAIL by exact-candidate static oracle comparison.** All six behavioral defects carried in fleet45 remain **residual** at the exact fleet46 candidate. This is not a blind copy of fleet45: the streaming transcript/markdown files are byte-identical to fleet45, and the relevant `main.rs` reset, scroll-handler, and Back-to-bottom click blocks compare exact-text identical even though unrelated parts of `main.rs` changed for later integration work. No new streaming/autoscroll defect was found in the inspected surface.

Runtime remains **blocked/not claimed**: `/tmp/dsh46-runtime-lock` was owned by other lanes at every probe during the validation window, so this lane never launched a GUI process and never stole the lock. The conclusion is static, but it is direct production-control-flow evidence rather than visual similarity.

## Freshness and provenance

- Runtime manifest copied to `build-manifest.snapshot.json`; it names candidate `31fa71b4669701467269b310d760e99e69779a77` and `built_at` `2026-11-29T06:28:47.371348+00:00`.
- Binary verification in `binary-verification.txt` at `2026-11-29T06:37:14Z` exactly matched the manifest SHA-256 and sizes for both `/Users/devin/dsh-fleet46-runtime/dsh` and `/Users/devin/dsh-fleet46-runtime/dsh-gpui`.
- No binary was launched; therefore no launch or screenshot timestamps exist.
- Static extraction used `git show 31fa71b4669701467269b310d760e99e69779a77:<path>` only, never the mutable parent checkout. Commands are in `commands.txt` and `static-checks.log`.
- Mechanical fleet45/fleet46 comparison is in `fleet45-relevant-snippet-compare.json`.

## Mechanical freshness evidence

`fleet45-relevant-snippet-compare.json` records:

- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs`: byte-identical fleet45/fleet46, SHA-256 `e12c548b322aca81d72c1b929b6972acaf1081ef78bea46aeb2c77aadb3c4aa0`.
- `rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs`: byte-identical, SHA-256 `71c76814ea946f6973c89ebd2af0411558ec32d031c70584a5a4af7482335136`.
- `rust/crates/client/ui-primitives/src/units/u130c/markdown.rs`: byte-identical, SHA-256 `bff95e6e25f8a7a22c09c30796450f90d2e1dd1de2173dd78ef904cbc56f4447`.
- `rust/crates/ui-prelude/src/components.rs`: byte-identical, SHA-256 `e6930718c256d1bd10e88800c81e992dd2d314991153e2fe45c2e1712260791d`.
- `main.rs` changed overall, but these relevant blocks are exact-text identical:
  - row-count reset block, start line 20036, hash `8da6746c27e0b6259e8ce04f4d6855cbf9d210725661bd59d9bb73c6e9d57100`;
  - scroll handler block, start line 20061, hash `af549e263af2005195f3000da984e2c6e99cb6a1f28346ad12013be3da439bfb`;
  - Back-to-bottom click block, start line 20328, hash `202793a615db175fb6c5b7788573ab3a51c1048f50d31837a5bf70664e697641`.
- Exact candidate grep finds `StreamingMarkdownRenderer` only at its own definition/implementation and no production consumer.
- Exact candidate grep of production shell finds no `ChatReading`, `ScrollFollow`, `following_tail`, `FOLLOW_THRESHOLD`, or `returnToBottom` integration.

## Residual defects

### SA-1 — streaming reasoning running state is still dropped before rendering

Candidate evidence:

- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs:87-96`: `Row::Assistant` has `streaming: bool`; `Row::Reasoning` has only `seq`, `text`, and `language`.
- `transcript.rs:548-553`: browser text rows project `streaming: row.status == "running"`.
- `transcript.rs:555-560`: browser reasoning rows project no status/running fact.
- `transcript.rs:1619-1629`: production calls `reasoning_row_model(text, false, open, true)`, hard-coding `running=false`.
- `rust/crates/client/ui-chat/src/units/u116b/reasoning.rs:108-124`: the ported model implements the correct running behavior when its `running` input is true.

Oracle evidence:

- `packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx:100-107` passes `running={streaming && i === last}`.
- `packages/client/ui-chat/src/client/chat/ReasoningRow.tsx:64-72` uses latest-completed-paragraph preview and `data-streaming` while running.

Classification: **residual** from fleet45.

### SA-2 — assistant streaming state is projected but ignored by production rendering

Candidate evidence:

- `transcript.rs:87-91` retains `Row::Assistant.streaming`.
- `transcript.rs:548-553` populates it from running browser rows.
- `transcript.rs:1917-1926` destructures only `text` and renders `.child(markdown_document(text, None, cx))`.
- `rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs:435-447` is the settled body document adapter.
- `rust/crates/client/ui-primitives/src/units/u130c/markdown.rs:1009-1015` documents settled rendering; `StreamingMarkdownRenderer` starts at line 1058 but exact grep finds no consumer.

Oracle evidence:

- `AssistantMarkdown.tsx:86-90` passes `streaming={streaming}` to `MarkdownText`.
- `packages/client/ui-primitives/src/markdown/MarkdownText.tsx:155-218` and `render.tsx:451-705` own streaming Markdown behavior.

Classification: **residual** from fleet45.

### SA-3 — new transcript rows still forcibly re-pin after reader release

Candidate evidence:

- `rust/apps/dsh-gpui/src/main.rs:20030-20038`: every item-count change calls `self.transcript_list.reset(row_count)`.
- `main.rs:6213-6214`: the list is bottom-aligned.
- gpui 0.2.2 `src/elements/list.rs:241-255`: `reset` writes `logical_scroll_top = None`.
- gpui `list.rs:539-550`: for `ListAlignment::Bottom`, `None` means bottom-pinned.

Oracle evidence:

- `packages/client/ui-chat/src/client/chat/use-chat-scroll.ts:87-108` follows the tail only when `reading.followingTail`; otherwise it reconciles/preserves the reader position.
- Oracle contract tests at `apps/web/tests/chat-scroll-contract.e2e.ts:1702-1717,1958-1972` cover streaming scroll cycles and fling/stream behavior.

Classification: **residual** from fleet45.

### SA-5 — pin release has no oracle 25 px bottom tolerance

Candidate evidence:

- gpui `list.rs:503-520`: bottom ownership is restored only when `new_scroll_top == scroll_max`; otherwise `logical_scroll_top` becomes `Some`.
- `main.rs:20061-20070` adds no thresholding policy around the gpui event.

Oracle evidence:

- `packages/client/ui-chat/src/client/chat/use-chat-reading.ts:7` sets `FOLLOW_THRESHOLD = 24`.
- `use-chat-reading.ts:277` constructs the follow controller with `FOLLOW_THRESHOLD + 1` (25), and `use-scroll-follow.ts:63-68` uses `<= threshold`.

Classification: **residual** from fleet45.

### SA-6 — Back-to-bottom visibility underreports pin release

Candidate evidence:

- `main.rs:20061-20070`: `scrolled_up = event.is_scrolled && event.visible_range.end < event.count`.
- `main.rs:20312-20343`: the control is rendered only when that boolean is true.
- With a tall final row, a reader can be pin-released (`is_scrolled=true`) while part of the final row remains visible (`visible_range.end == count`), hiding the control.

Oracle evidence:

- `packages/client/ui-chat/src/client/chat/ChatView.tsx:306-315` renders the control whenever `!scroll.followingTail`.

Classification: **residual** from fleet45.

### SA-7 — Back-to-bottom click does not restore bottom-owned following

Candidate evidence:

- `main.rs:20328-20335`: click calls `scroll_to_reveal_item(row_count - 1)` and then sets `transcript_scrolled_up=false`.
- gpui `list.rs:359-389`: `scroll_to_reveal_item` always writes `logical_scroll_top = Some(scroll_top)`.
- gpui `list.rs:539-550`: `None` is the only bottom-owned state for bottom alignment.

Oracle evidence:

- `packages/client/ui-chat/src/client/chat/use-chat-scroll.ts:193-197`: `returnToBottom` cancels navigation/pending motion and calls `reading.followTail()`, restoring follow intent rather than a fixed offset.

Classification: **residual** from fleet45.

## Fixed/partial surface

SA-4 remains **fixed-in-presence-only**: the circular chevron Back-to-bottom control does exist at `main.rs:20312-20343`. Its visibility and click semantics remain incorrect as SA-6/SA-7.

## Runtime serialization/blocker notes

Observed serialized runtime lock owners, without stealing or removing the lock:

- `2026-11-29T06:36:02Z`: `lane=bash-foreground-env-cwd pid=72089 acquired=2026-11-29T06:34:51Z`
- `2026-11-29T06:38:46Z`: `lane=memory-payload-node-attribution pid=74244 acquired=2026-11-29T06:38:03Z`
- `2026-11-29T06:40:49Z`: `lane=right-sidebar-start-cards-residual pid=51054 acquired=2026-11-29T06:40:32Z`

The deterministic mock-stream runtime path also remains impaired by production backend composition: `rust/apps/web/src/backend.rs:3146-3149` still constructs `TurnCompositionServices::nvidia_nim_with_api_key_resolver(...)` unconditionally, despite mock provider settings. This is recorded as a runtime-blocker residual, not counted among the six UI behavior defects.

## Artifact index

- `pass-fail-matrix.json` — machine-readable defect matrix and classifications.
- `fleet45-relevant-snippet-compare.json` — byte/exact-text freshness comparison.
- `static-checks.log` — grep/diff/dependency-selection output.
- `static-provenance.txt` — commit, oracle, hashes, generation time.
- `binary-verification.txt` and `build-manifest.snapshot.json` — exact binary freshness evidence.
- `rust-*.txt`, `oracle-*.txt`, `gpui-*.txt` — exact line-numbered source excerpts.
- `runtime-attempt-notes.md`, `runtime-summary.json` — serialized runtime status.
