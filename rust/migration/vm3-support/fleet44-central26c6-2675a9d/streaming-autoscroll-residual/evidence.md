# streaming-autoscroll-residual evidence — candidate 2675a9d

Lane: `streaming-autoscroll-residual`  
Candidate commit: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (`devin/vm3-central6eebbc-ui-validation`, central26c6 integration)  
Central commit: `26c6a2164e6d1a6b3c4324738349bd3e89f5338b`  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Rust source was inspected only through `git show 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1:...`; the mutable parent checkout was not switched or edited.

## Machine-readable artifacts

- `pass-fail-matrix.json` — canonical lane matrix and fleet40 fixed/residual/changed classification.
- `result.json` — final machine-readable lane result.
- `static-checks.log` — exact candidate greps, including the empty production-shell integration grep for the ported scroll architecture.
- `extract-static-evidence.sh` plus `oracle-*.txt`, `rust-*.txt`, `gpui-*.txt` — exact source extracts with line numbers.
- `binary-verification.txt` and `build-manifest.snapshot.json` — runtime freshness inputs.
- `commands.txt` — exact static commands.
- Runtime artifacts, if present: `runtime-actions.jsonl`, `runtime-summary.json`, `gpui-stderr.log`, `mock-server.log`, `screenshots/`.

## Binary/runtime freshness

Manifest `/Users/devin/dsh-fleet44-runtime/build-manifest.json` was present at first inspection and names exactly candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`. At `2026-11-29T05:25:23Z` both local binary hashes and sizes matched the manifest:

- `dsh`: sha256 `a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53`, size `59,587,392`, manifest mtime `2026-11-29T05:19:42.987199+00:00`.
- `dsh-gpui`: sha256 `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8`, size `57,649,424`, manifest mtime `2026-11-29T05:19:43.028807+00:00`.
- Manifest build completion: `2026-11-29T05:19:43.209565+00:00`.

## Oracle contract used for mechanical comparison

1. `packages/client/ui-chat/src/client/chat/use-chat-scroll.ts:87-108`: own input follows the tail; other tip changes follow only while `reading.followingTail` remains true.
2. `packages/client/ui-chat/src/client/chat/use-chat-reading.ts:7,277` and `use-scroll-follow.ts:65-82`: positions within 25 px of the floor remain bottom-following; reader movement beyond that threshold releases.
3. `packages/client/ui-chat/src/client/chat/use-chat-reading.ts:159-190`: native follow animation is not reader movement; reader movement is sampled, exact floor arrival repins, and off-target release publishes `followingTail:false`.
4. `packages/client/ui-chat/src/client/chat/use-chat-scroll.ts:188-198` and `ChatView.tsx:307-313`: Back-to-bottom is visible whenever not following and calls `returnToBottom`, which cancels navigation and invokes `reading.followTail()`.
5. `AssistantMarkdown.tsx:86-90,106-107,149`: streaming reaches `MarkdownText`, the final reasoning block, and the root `data-streaming` marker.
6. `ReasoningRow.tsx:64-72`: running reasoning uses the latest completed paragraph first line as preview and marks summary streaming chrome.
7. `apps/web/tests/chat-scroll-contract.e2e.ts:1702-1726,1958-1989`: after scroll-away, continued streaming/tool rows preserve the reader anchor; clicking Back-to-bottom or manually reaching the floor repins, and subsequent chunks remain bottom-owned.

## fleet40 overlap verdicts at this candidate

| fleet40 defect | verdict at 2675a9d | evidence |
|---|---|---|
| SA-1 reasoning running state dropped | **residual** | `Row::Reasoning` still has only `seq,text,language` (`transcript.rs:92-96`); browser projection still drops `row.status` for reasoning (`transcript.rs:555-560`); production adapter still hard-codes `reasoning_row_model(text, false, ...)` (`transcript.rs:1629`). |
| SA-2 assistant streaming state ignored | **residual** | `Row::Assistant.streaming` exists and is set (`transcript.rs:87-91,549-553`), but production rendering destructures only `text` and calls `markdown_document` without streaming (`transcript.rs:1917-1926`). |
| SA-3 row-count reset re-pins after release | **residual** | every row-count change still calls `transcript_list.reset(row_count)` (`main.rs:19796-19798`); gpui reset clears `logical_scroll_top` to `None`, and `None` is bottom-pin for bottom-aligned lists (`gpui list.rs:241-255,539-550`). |
| SA-4 no Back-to-bottom affordance | **fixed in presence only; behavior changed into SA-6/SA-7** | production shell now renders a circular chevron control (`main.rs:20072-20101`), but its visibility and click semantics are not oracle parity. |

## Current defects

### SA-1 — streaming reasoning running state is dropped (residual)

The production transcript flattener cannot represent running reasoning: `Row::Reasoning` has no status field. Even though `BrowserTranscriptRow::Assistant` carries `row.status`, reasoning projection ignores it, and the flat row adapter always passes `false` as the running argument. The Rust `u116b::reasoning` implementation does contain the oracle preview algorithm, but production never enables it for flat streaming rows. The higher-fidelity `u115a/assistant.rs` streaming implementation is not consumed by production (`static-checks.log`).

### SA-2 — assistant streaming state is ignored in rendering (residual)

`Row::Assistant.streaming` is correctly projected at `transcript.rs:549-553`, but `render_row_impl` discards it at `transcript.rs:1917-1926`. Oracle streaming changes incremental Markdown parsing, fence rendering/highlighting, unresolved links, image/file behavior, math fence timing, and root chrome (`oracle-markdown-text-155-218.txt`, `oracle-markdown-render-451-705.txt`). The Rust production row treats every chunk as settled Markdown.

### SA-3 — new rows forcibly re-pin after reader release (residual)

`main.rs:19796-19798` resets the virtual list for every item-count change. gpui `ListState::reset` sets `logical_scroll_top=None`; for `ListAlignment::Bottom`, absence of an offset means bottom-pinned. Therefore a reasoning→text transition, tool/result row, running status row, or workflow row added after the reader scrolls away destroys the released anchor. Oracle e2e explicitly requires the anchor to remain still across those rows.

### SA-5 — pin release has no oracle 25 px tolerance (residual mechanism, newly classified)

Oracle `FOLLOW_THRESHOLD+1` is 25 px. gpui bottom alignment only preserves bottom ownership when the new scroll top exactly equals `scroll_max`; any smaller upward scroll writes `Some(ListOffset)`. No shell policy re-adds the oracle tolerance. Thus a small in-tolerance scroll that the oracle treats as still following stops bottom ownership in the Rust shell.

### SA-6 — Back-to-bottom visibility underreports release (changed/new in affordance integration)

`main.rs:19823` computes `scrolled_up` as `event.is_scrolled && event.visible_range.end < event.count`. If the reader scrolls more than the oracle threshold but the final row is still partly visible, `visible_range.end == count`; no control appears even though tail ownership is already released. The oracle shows Back-to-bottom for every `!followingTail` state, not only after the final row wholly leaves view.

### SA-7 — Back-to-bottom click does not restore bottom-owned following (changed/new in affordance integration)

The click handler calls `scroll_to_reveal_item(row_count - 1)` and then hides the control. gpui `scroll_to_reveal_item` always writes `logical_scroll_top = Some(offset)` (`gpui-list-reveal-359-389.txt`); it never restores the bottom-pin sentinel `None`. Continued growth inside the same streaming row can therefore move the floor away while the control remains hidden. Oracle `returnToBottom` instead invokes `followTail` and continued chunks remain bottom-owned.

## Static pass/negative-space evidence

- `rust/crates/client/ui-chat/src/browser.rs` is byte-identical to fleet40 for the extracted live-fold/exact-row/fallback mechanisms; the lane's prior static pass for chunk ingestion and second-response context separation remains applicable. This is not a presentation pass.
- The ported richer scroll architecture exists in `rust/crates/client/ui-core/src/scroll/mod.rs`, `u115b/scroll.rs`, and `u115a/view.rs`, but the exact production shell grep in `static-checks.log` found no `ChatChrome`, `following_tail`, `ChatReading`, `ScrollFollow`, `decide_content_scroll`, or `render_chat` integration in `rust/apps/dsh-gpui/src/main.rs`. The production shell instead uses the local boolean `transcript_scrolled_up` at `main.rs:4508,6032,19821-19829`.

## Runtime status

Runtime was serialized and launched with the fresh hash-verified binary, but it is **inconclusive and not evidence of parity**. The final launch began at `2026-11-29T05:46:12.307303Z`, reached backend Ready at `2026-11-29T05:46:13.451921Z`, and screenshots were captured from `2026-11-29T05:46:13.938371Z` through `2026-11-29T05:46:48.243991Z`; temporary state was removed and the lock released at `2026-11-29T05:46:51Z`.

Important limitation: exact candidate `rust/apps/web/src/backend.rs:3091-3136` hard-codes `TurnCompositionServices::nvidia_nim_with_api_key_resolver(...)`; profile/settings mock routes cannot redirect the adapter. Mock attempts therefore received zero requests and failed with NVIDIA `AUTH`. A live-credential probe started a running turn, but before valid scroll input the process stopped exposing a window to System Events (`window_metrics` became zero), causing invalid wheel/click coordinates and identical post-submit screenshots. Consequently no streaming/autoscroll runtime pass or defect confirmation is claimed. The complete timeline is in `runtime-attempt-notes.md`, `runtime-session-auth-summary.json`, `runtime-actions.jsonl`, `runtime-summary.json`, and `screenshots/`; screenshot identity itself is evidence only of the failed interaction, not of correct streaming.

## Artifact discipline

No product source was edited; no branch was switched; no commit/PR/push occurred. No binaries, node_modules, target directories, payload caches, or runtime state trees were copied into the artifact directory. Temporary state is confined to `/tmp/dsh44-streaming-autoscroll-residual` and is removed by the runtime driver. Screenshots/logs/JSON/source excerpts only.
