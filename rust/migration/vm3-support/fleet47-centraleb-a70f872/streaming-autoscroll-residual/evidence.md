# streaming-autoscroll-residual evidence — candidate a70f872

Lane: `streaming-autoscroll-residual`  
Validation commit: `a70f8725f89a66a9ba425bb05e98adaf4003fe28` (`devin/vm3-central6eebbc-ui-validation`, centraleb integration)  
Runtime manifest integration label: central `eb495ec39`; manifest validation head/candidate is exactly `a70f8725f89a66a9ba425bb05e98adaf4003fe28`  
fleet45 comparison candidate: `94dca89161d346718661593dcac0d0b06be36273`  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Rust source was inspected only through `git show a70f8725f89a66a9ba425bb05e98adaf4003fe28:...`; the mutable parent checkout was not switched or edited.

## Machine-readable artifacts

- `pass-fail-matrix.json` — canonical lane matrix and fleet45 fixed/residual/changed classification.
- `result.json` — final machine-readable lane result.
- `static-checks.log` — exact candidate negative-space grep, byte-identity comparison, exact preserved scroll operations in changed `main.rs`, and dependency selection.
- `extract-static-evidence.sh` plus `oracle-*.txt`, `rust-*.txt`, `gpui-*.txt` — exact source extracts with line numbers.
- `commands.txt` — exact extraction commands.
- `binary-verification.txt` and `build-manifest.snapshot.json` — runtime freshness inputs.
- `runtime-lock-samples.txt` — serialized-lock owner samples.
- `run-runtime.py`, `macgui.py`, `mock-openai-server.py`, `find-window.swift`, `seed-settings.json`, and `isolated-cordis.patch.yml.copy` — lane-local runtime harness prepared for a serialized launch; it was not executed because the lock was never acquired.

## Binary/runtime freshness

Manifest `/Users/devin/dsh-fleet47-runtime/build-manifest.json` names exactly candidate `a70f8725f89a66a9ba425bb05e98adaf4003fe28` and was present at first inspection. At `2026-11-29T06:58:48Z` both local binary hashes and sizes matched the manifest:

- `dsh`: sha256 `7424dac1b4d90a583f3e3211997a5ab28d9a507092992d3a46a4037579c0cff0`, size `61,322,320`, local mtime `Nov 28 22:54:45 2026`, manifest mtime `2026-11-29T06:54:45.939715+00:00`.
- `dsh-gpui`: sha256 `4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d`, size `59,187,744`, local mtime `Nov 28 22:54:46 2026`, manifest mtime `2026-11-29T06:54:46.046031+00:00`.
- Manifest build completion: `2026-11-29T06:54:46.166035+00:00`.

Because no app launch occurred, there is no launch time and no screenshot time. Structured-output `binary_built_at` is therefore empty as required for a static-only/blocked lane even though the fresh binary was verified.

## Mechanical freshness comparison against fleet45

`static-checks.log` is decisive:

- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs`: byte-identical to fleet45 (`e12c548b...`).
- `rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs`: byte-identical (`71c76814...`).
- `rust/crates/client/ui-chat/src/units/u116b/reasoning.rs`: byte-identical (`f2c3a476...`).
- `rust/crates/client/ui-chat/src/browser.rs`: byte-identical (`2d0751ca...`).
- `rust/crates/client/ui-primitives/src/units/u130c/markdown.rs`: byte-identical (`bff95e6e...`).
- `rust/crates/ui-prelude/src/components.rs`: byte-identical (`e6930718...`).
- Only `rust/apps/dsh-gpui/src/main.rs` changed among the relevant files. Its exact defective operations are still present once each: row-count `reset`, the `event.is_scrolled && event.visible_range.end < event.count` release/visibility expression, `scroll_to_reveal_item(row_count - 1)`, immediate `transcript_scrolled_up = false`, and the `.when(self.transcript_scrolled_up, ...)` gate.

Thus the wave26/centraleb visual parity merge did not fix the streaming/reasoning state or autoscroll ownership defects. No new lane-relevant behavior was found.

## Oracle contract used for mechanical comparison

1. `packages/client/ui-chat/src/client/chat/use-chat-scroll.ts:87-108`: own input follows the tail; other tip changes follow only while `reading.followingTail` remains true.
2. `packages/client/ui-chat/src/client/chat/use-chat-reading.ts:7,277` and `use-scroll-follow.ts:63-68`: positions within 25 px of the floor remain bottom-following; reader movement beyond that threshold releases.
3. `packages/client/ui-chat/src/client/chat/use-chat-reading.ts:159-190`: native follow animation is not reader movement; exact floor arrival repins, and off-target release publishes `followingTail:false`.
4. `packages/client/ui-chat/src/client/chat/use-chat-scroll.ts:193-197` and `ChatView.tsx:306-315`: Back-to-bottom is visible whenever not following and calls `returnToBottom`, which cancels navigation and invokes `reading.followTail()`.
5. `AssistantMarkdown.tsx:86-90,106-107,149`: streaming reaches `MarkdownText`, the final reasoning block, and the root `data-streaming` marker.
6. `ReasoningRow.tsx:64-72`: running reasoning uses the latest completed paragraph first line as preview and marks summary streaming chrome.
7. `MarkdownText.tsx:189-218`: streaming uses persistent incremental `StreamingRenderer` state rather than a settled parse.
8. `apps/web/tests/chat-scroll-contract.e2e.ts:1700-1730,1956-1990`: after scroll-away, continued streaming/tool rows preserve the reader anchor; clicking Back-to-bottom or manually reaching the floor repins, and subsequent chunks remain bottom-owned.

## fleet45 overlap verdicts at this candidate

| fleet45 item | verdict at a70f872 | evidence |
|---|---|---|
| SA-1 reasoning running state dropped | **residual** | `Row::Reasoning` still has only `seq,text,language` (`transcript.rs:92-96`); browser projection still drops `row.status` for reasoning (`transcript.rs:555-560`); production adapter still hard-codes `reasoning_row_model(text, false, ...)` (`transcript.rs:1629`). File byte-identical to fleet45. |
| SA-2 assistant streaming state ignored | **residual** | `Row::Assistant.streaming` exists and is set (`transcript.rs:87-91,549-553`), but production rendering destructures only `text` and calls settled `markdown_document` (`transcript.rs:1917-1926`; `markdown_view.rs:435-447`). Exact grep finds `StreamingMarkdownRenderer` only at its own definition/impl. Files byte-identical to fleet45. |
| SA-3 row-count reset re-pins after release | **residual** | every row-count change still calls `transcript_list.reset(row_count)` (`main.rs:20118-20120`); exact gpui 0.2.2 reset clears `logical_scroll_top` to `None`, and `None` is bottom-pin for bottom-aligned lists (`src/elements/list.rs:241-255,539-550`). Exact operation preserved in changed `main.rs`. |
| SA-4 no Back-to-bottom affordance | **unchanged: fixed in presence only; behavior remains SA-6/SA-7** | production shell renders a circular chevron control (`main.rs:20394-20425`), but visibility and click semantics are not oracle parity. |
| SA-5 no 25 px tolerance | **residual** | gpui exact-floor test at `list.rs:503-520` is unchanged; no shell policy implements the oracle `FOLLOW_THRESHOLD+1` tolerance. |
| SA-6 affordance visibility underreports release | **residual** | production still uses `event.is_scrolled && event.visible_range.end < event.count` (`main.rs:20145`). |
| SA-7 affordance click does not restore bottom-owned following | **residual** | production still calls `scroll_to_reveal_item(row_count - 1)` then hides the control (`main.rs:20410-20417`); gpui reveal always writes `Some(offset)` (`list.rs:359-389`). |

## Current defects and reproduction steps

### SA-1 — streaming reasoning running state is dropped (residual)

The production transcript flattener cannot represent running reasoning: `Row::Reasoning` has no status field. Even though `BrowserTranscriptRow::Assistant` carries `row.status`, reasoning projection ignores it, and the flat row adapter always passes `false` as the running argument. The Rust `u116b::reasoning` implementation contains the oracle preview algorithm (`rust-u116b-reasoning.txt`), but production never enables it for flat streaming rows.

Reproduction: submit a streaming reasoning response; while it is running, inspect the collapsed row preview/chrome. Oracle uses latest-completed-paragraph streaming preview and `data-streaming` shimmer; candidate always uses settled first-line rendering.

### SA-2 — assistant streaming state is ignored in rendering (residual)

`Row::Assistant.streaming` is correctly projected at `transcript.rs:549-553`, but `render_row_impl` discards it at `transcript.rs:1917-1926`. `markdown_document` is explicitly documented and implemented as a settled Markdown document (`rust-primitive-settled-streaming.txt`). Although a `StreamingMarkdownRenderer` type exists in the primitive package, exact candidate grep in `static-checks.log` finds no consumer outside the definition/impl. Oracle streaming changes incremental Markdown parsing/cache behavior, fence highlighting, unresolved links, file/image vocabulary timing, math fence timing, and root chrome.

Reproduction: stream assistant markdown containing a growing fence, unresolved reference link, image/file link, or math fence. Oracle `MarkdownText` receives `streaming=true` and uses persistent incremental `StreamingRenderer` state; candidate reparses every chunk through the settled document path.

### SA-3 — new rows forcibly re-pin after reader release (residual)

`main.rs:20118-20120` resets the virtual list for every item-count change. gpui `ListState::reset` sets `logical_scroll_top=None`; for `ListAlignment::Bottom`, absence of an offset means bottom-pinned. Therefore a reasoning→text transition, tool/result row, running status row, or workflow row added after the reader scrolls away destroys the released anchor. Oracle e2e explicitly requires the anchor to remain still across those rows.

Reproduction: start a long streaming response, scroll upward and release bottom ownership, then continue streaming through reasoning/text or a tool/result row transition. Oracle preserves the visible anchor; candidate reset clears the released offset and bottom-pins the virtual list.

### SA-5 — pin release has no oracle 25 px tolerance (residual)

Oracle `FOLLOW_THRESHOLD+1` is 25 px. gpui bottom alignment only preserves bottom ownership when the new scroll top exactly equals `scroll_max`; any smaller upward scroll writes `Some(ListOffset)`. No shell policy re-adds the oracle tolerance. Thus a small in-tolerance scroll that the oracle treats as still following stops bottom ownership in the Rust shell.

Reproduction: while following a stream, scroll upward by less than 25 px. Oracle remains bottom-following because the position is within tolerance; candidate writes `Some(ListOffset)`, permanently releasing bottom ownership.

### SA-6 — Back-to-bottom visibility underreports release (residual)

`main.rs:20145` computes `scrolled_up` as `event.is_scrolled && event.visible_range.end < event.count`. If the reader scrolls more than the oracle threshold but the final row is still partly visible, `visible_range.end == count`; no control appears even though tail ownership is already released. The oracle shows Back-to-bottom for every `!followingTail` state, not only after the final row wholly leaves view.

Reproduction: during a long stream, scroll upward far enough to release tail ownership while the final row remains partly visible. Oracle shows Back-to-bottom; candidate keeps it hidden until the final row wholly leaves the visible range.

### SA-7 — Back-to-bottom click does not restore bottom-owned following (residual)

The click handler calls `scroll_to_reveal_item(row_count - 1)` and then hides the control. gpui `scroll_to_reveal_item` always writes `logical_scroll_top = Some(offset)` (`gpui-list-reveal.txt`); it never restores the bottom-pin sentinel `None`. Continued growth inside the same streaming row can therefore move the floor away while the control remains hidden. Oracle `returnToBottom` instead invokes `followTail` and continued chunks remain bottom-owned.

Reproduction: release tail ownership during a stream, click Back-to-bottom before the current final row finishes growing, then continue streaming. Candidate reveals the row once but leaves an explicit offset; subsequent growth can strand the reader.

## Static pass/negative-space evidence

- The exact production-shell grep in `static-checks.log` found no `ChatChrome`, `following_tail`, `ChatReading`, `ScrollFollow`, `decide_content_scroll`, `render_chat`, `FOLLOW_THRESHOLD`, `returnToBottom`, or `follow_tail` integration in `rust/apps/dsh-gpui/src/main.rs`. The production shell still uses local boolean `transcript_scrolled_up` at `main.rs:4676,6216,20145-20149,20394-20425`.
- `StreamingMarkdownRenderer` is not consumed by production source; exact grep finds only `rust/crates/client/ui-primitives/src/units/u130c/markdown.rs:1058` and `:1067`.

## Runtime status

Runtime is **blocked/static-only** and is neither a pass nor runtime confirmation of a defect. The exact fresh binary was hash-verified, but `/tmp/dsh47-runtime-lock` was owned by other fleet47 lanes at every sample during this lane's validation window. A lane-local atomic `mkdir` acquisition loop was started; it never removed or stole another owner's lock and had not acquired the lock when static validation completed. Therefore no `dsh`, `dsh-gpui`, or app process was launched and there are no screenshots. See `runtime-lock-samples.txt`.

The deterministic mock-routing blocker is still present at exact candidate: `rust/apps/web/src/backend.rs:3245-3248` composes `TurnCompositionServices::nvidia_nim_with_api_key_resolver(...)`, so profile/settings mock routes cannot redirect the adapter (`rust-backend-hardcoded-model-adapter.txt`). This does not affect the decisive static mismatches above.

## Artifact discipline

No product source was edited; no branch was switched; no commit/PR/push occurred. No binaries, node_modules, target directories, payload caches, or runtime state trees were copied into the artifact directory. Screenshots/logs/JSON/small source excerpts/scripts only. No secret value was written to artifacts.
