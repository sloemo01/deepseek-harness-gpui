# streaming-autoscroll-residual evidence — candidate 94dca89

Lane: `streaming-autoscroll-residual`  
Validation commit: `94dca89161d346718661593dcac0d0b06be36273` (`devin/vm3-central6eebbc-ui-validation`, central028 integration)  
Integration central label in the runtime manifest: `028c2cb85`  
fleet44 comparison candidate: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Rust source was inspected only through `git show 94dca89161d346718661593dcac0d0b06be36273:...`; the mutable parent checkout was not switched or edited.

## Machine-readable artifacts

- `pass-fail-matrix.json` — canonical lane matrix and fleet44 fixed/residual/changed classification.
- `result.json` — final machine-readable lane result.
- `static-checks.log` — exact candidate greps, production-integration negative space, dependency selection, and fleet44/fleet45 relevant-file diff checks.
- `extract-static-evidence.sh` plus `oracle-*.txt`, `rust-*.txt`, `gpui-*.txt` — exact source extracts with line numbers.
- `fleet44-relevant-snippet-compare.json` — mechanical old/new snippet hashes; line-boundary differences are annotated below rather than treated as behavior changes.
- `binary-verification.txt` and `build-manifest.snapshot.json` — runtime freshness inputs.
- `commands.txt` — exact extraction commands.
- Runtime artifacts, if present: `runtime-summary.json`; because no launch occurred, there are no `runtime-actions.jsonl`, `gpui-stderr.log`, `mock-server.log`, or `screenshots/` entries.

## Binary/runtime freshness

Manifest `/Users/devin/dsh-fleet45-runtime/build-manifest.json` names exactly candidate `94dca89161d346718661593dcac0d0b06be36273` and was present at first inspection. At `2026-11-29T06:05:01Z` both local binary hashes and sizes matched the manifest:

- `dsh`: sha256 `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e`, size `59,586,688`, manifest mtime `2026-11-29T06:01:22.555485+00:00`.
- `dsh-gpui`: sha256 `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`, size `58,362,464`, manifest mtime `2026-11-29T06:01:22.634499+00:00`.
- Manifest build completion: `2026-11-29T06:01:22.763363+00:00`.

## Oracle contract used for mechanical comparison

1. `packages/client/ui-chat/src/client/chat/use-chat-scroll.ts:87-108`: own input follows the tail; other tip changes follow only while `reading.followingTail` remains true.
2. `packages/client/ui-chat/src/client/chat/use-chat-reading.ts:7,277` and `use-scroll-follow.ts:63-68`: positions within 25 px of the floor remain bottom-following; reader movement beyond that threshold releases.
3. `packages/client/ui-chat/src/client/chat/use-chat-reading.ts:159-190`: native follow animation is not reader movement; exact floor arrival repins, and off-target release publishes `followingTail:false`.
4. `packages/client/ui-chat/src/client/chat/use-chat-scroll.ts:193-197` and `ChatView.tsx:306-315`: Back-to-bottom is visible whenever not following and calls `returnToBottom`, which cancels navigation and invokes `reading.followTail()`.
5. `AssistantMarkdown.tsx:86-90,106-107,149`: streaming reaches `MarkdownText`, the final reasoning block, and the root `data-streaming` marker.
6. `ReasoningRow.tsx:64-72`: running reasoning uses the latest completed paragraph first line as preview and marks summary streaming chrome.
7. `MarkdownText.tsx:189-218`: streaming uses persistent incremental `StreamingRenderer` state rather than a settled parse.
8. `apps/web/tests/chat-scroll-contract.e2e.ts:1702-1726,1958-1989`: after scroll-away, continued streaming/tool rows preserve the reader anchor; clicking Back-to-bottom or manually reaching the floor repins, and subsequent chunks remain bottom-owned.

## fleet44 overlap verdicts at this candidate

| fleet44 defect | verdict at 94dca89 | evidence |
|---|---|---|
| SA-1 reasoning running state dropped | **residual** | `Row::Reasoning` still has only `seq,text,language` (`transcript.rs:92-96`); browser projection still drops `row.status` for reasoning (`transcript.rs:555-560`); production adapter still hard-codes `reasoning_row_model(text, false, ...)` (`transcript.rs:1629`). The file is byte-identical to fleet44. |
| SA-2 assistant streaming state ignored | **residual** | `Row::Assistant.streaming` exists and is set (`transcript.rs:87-91,549-553`), but production rendering destructures only `text` and calls settled `markdown_document` (`transcript.rs:1917-1926`; `markdown_view.rs:435-447`). Exact grep finds `StreamingMarkdownRenderer` only at its own definition/impl, with no production consumer. |
| SA-3 row-count reset re-pins after release | **residual** | every row-count change still calls `transcript_list.reset(row_count)` (`main.rs:19961-19964`); exact gpui 0.2.2 reset clears `logical_scroll_top` to `None`, and `None` is bottom-pin for bottom-aligned lists (`src/elements/list.rs:241-255,539-550`). |
| SA-4 no Back-to-bottom affordance | **fixed in presence only; behavior remains SA-6/SA-7** | production shell still renders a circular chevron control (`main.rs:20238-20269`), but visibility and click semantics are not oracle parity. |
| SA-5 no 25 px tolerance | **residual** | gpui exact-floor test at `list.rs:503-520` is unchanged; no shell policy implements the oracle `FOLLOW_THRESHOLD+1` tolerance. |
| SA-6 affordance visibility underreports release | **residual** | production still uses `event.is_scrolled && event.visible_range.end < event.count` (`main.rs:19987-19996`). |
| SA-7 affordance click does not restore bottom-owned following | **residual** | production still calls `scroll_to_reveal_item(row_count - 1)` then hides the control (`main.rs:20254-20262`); gpui reveal always writes `Some(offset)` (`list.rs:359-389`). |

The central028 wave did not change the relevant transcript/rendering/scroll implementation. `git diff --name-status 2675a9d 94dca89` is empty for `transcript.rs`, `browser.rs`, `markdown_view.rs`, primitive markdown, reasoning, the ported scroll modules, and `ui-prelude/components.rs` (`static-checks.log`). `main.rs` has unrelated insertions, but the exact reset/scroll-handler and affordance operation snippets are unchanged; `fleet44-relevant-snippet-compare.json` marks two ranges non-identical only because the extraction boundaries include neighboring comments/composer chrome, not because the operations changed.

## Current defects

### SA-1 — streaming reasoning running state is dropped (residual)

The production transcript flattener cannot represent running reasoning: `Row::Reasoning` has no status field. Even though `BrowserTranscriptRow::Assistant` carries `row.status`, reasoning projection ignores it, and the flat row adapter always passes `false` as the running argument. The Rust `u116b::reasoning` implementation does contain the oracle preview algorithm (`rust-u116b-reasoning.txt`), but production never enables it for flat streaming rows.

### SA-2 — assistant streaming state is ignored in rendering (residual)

`Row::Assistant.streaming` is correctly projected at `transcript.rs:549-553`, but `render_row_impl` discards it at `transcript.rs:1917-1926`. `markdown_document` is explicitly documented and implemented as a settled Markdown document (`rust-primitive-settled-streaming.txt`). Although a `StreamingMarkdownRenderer` type exists in the primitive package, exact candidate grep in `static-checks.log` finds no consumer outside the definition/impl. Oracle streaming changes incremental Markdown parsing/cache behavior, fence highlighting, unresolved links, file/image vocabulary timing, math fence timing, and root chrome.

### SA-3 — new rows forcibly re-pin after reader release (residual)

`main.rs:19961-19964` resets the virtual list for every item-count change. gpui `ListState::reset` sets `logical_scroll_top=None`; for `ListAlignment::Bottom`, absence of an offset means bottom-pinned. Therefore a reasoning→text transition, tool/result row, running status row, or workflow row added after the reader scrolls away destroys the released anchor. Oracle e2e explicitly requires the anchor to remain still across those rows.

### SA-5 — pin release has no oracle 25 px tolerance (residual)

Oracle `FOLLOW_THRESHOLD+1` is 25 px. gpui bottom alignment only preserves bottom ownership when the new scroll top exactly equals `scroll_max`; any smaller upward scroll writes `Some(ListOffset)`. No shell policy re-adds the oracle tolerance. Thus a small in-tolerance scroll that the oracle treats as still following stops bottom ownership in the Rust shell.

### SA-6 — Back-to-bottom visibility underreports release (residual)

`main.rs:19989` computes `scrolled_up` as `event.is_scrolled && event.visible_range.end < event.count`. If the reader scrolls more than the oracle threshold but the final row is still partly visible, `visible_range.end == count`; no control appears even though tail ownership is already released. The oracle shows Back-to-bottom for every `!followingTail` state, not only after the final row wholly leaves view.

### SA-7 — Back-to-bottom click does not restore bottom-owned following (residual)

The click handler calls `scroll_to_reveal_item(row_count - 1)` and then hides the control. gpui `scroll_to_reveal_item` always writes `logical_scroll_top = Some(offset)` (`gpui-list-reveal.txt`); it never restores the bottom-pin sentinel `None`. Continued growth inside the same streaming row can therefore move the floor away while the control remains hidden. Oracle `returnToBottom` instead invokes `followTail` and continued chunks remain bottom-owned.

## Static pass/negative-space evidence

- `rust/crates/client/ui-chat/src/browser.rs` is unchanged from fleet44; the lane's static pass for live chunk ingestion/exact-row separation remains applicable but is not presentation parity evidence.
- The ported richer scroll architecture exists outside the production shell, but the exact production-shell grep in `static-checks.log` found no `ChatChrome`, `following_tail`, `ChatReading`, `ScrollFollow`, `decide_content_scroll`, `render_chat`, `FOLLOW_THRESHOLD`, `returnToBottom`, or `follow_tail` integration in `rust/apps/dsh-gpui/src/main.rs`. The production shell instead uses local boolean `transcript_scrolled_up` at `main.rs:4521,6058,19989-19995,20238-20269`.

## Runtime status

Runtime is **blocked/static-only** and is neither a pass nor runtime confirmation of a defect. The exact fresh binary was hash-verified, but `/tmp/dsh45-runtime-lock` was owned by another fleet45 lane at every sample through the validation window, and no atomic acquisition attempt by this lane succeeded; this lane never launched a `dsh`/`dsh-gpui` process and never stole the lock. The acquisition wrapper was terminated at `2026-11-29T06:14:34Z` before acquisition. Therefore there are no screenshots or screenshot timestamps. See `runtime-attempt-notes.md`.

The public mock-routing blocker is unchanged at exact candidate: `rust/apps/web/src/backend.rs:3130-3133` hard-codes `TurnCompositionServices::nvidia_nim_with_api_key_resolver(...)`, so profile/settings mock routes cannot redirect the adapter. A direct NVIDIA `/v1/models` probe returned HTTP 200 at `2026-11-29T06:14:49Z` (`nvidia-probe.txt`), but no app runtime claim is made. Static mechanical mismatches above are decisive independent of runtime.

## Artifact discipline

No product source was edited; no branch was switched; no commit/PR/push occurred. No binaries, node_modules, target directories, payload caches, or runtime state trees were copied into the artifact directory. Screenshots/logs/JSON/source excerpts only. The NVIDIA credential, if used, was inherited only as a process-environment secret and was never written to artifacts.
