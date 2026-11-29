# streaming-autoscroll-residual evidence — central2af `2af33fae`

Lane: `streaming-autoscroll-residual`  
Validation commit: `2af33fae601a4cfcadca2582fa313f4737286564`  
Commit subject/date: `Keep browser resize observers safe across session navigation`, `2026-11-29 00:37:51 -0800`  
fleet45 comparison candidate: `94dca89161d346718661593dcac0d0b06be36273`  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`

Rust source was inspected only through `git show 2af33fae601a4cfcadca2582fa313f4737286564:<path>` (plus the exact registry `gpui-0.2.2` source selected by the candidate lockfile). The mutable parent checkout was not switched or edited.

## Verdict

**FAIL — 7 defects.** All six fleet45 streaming/autoscroll defects remain residual at exact central2af. central2af also introduced one new assistant/reasoning Markdown regression (`SA-8`). Runtime is blocked/static-only because the fleet50 manifest and runtime directory did not exist; no stale binary was used. The static evidence is decisive because the production data flow and gpui list semantics make the defects unavoidable without runtime observation.

## Machine-readable artifacts

- `pass-fail-matrix.json` — canonical pass/fail matrix and fleet45 overlap classification.
- `result.json` — final machine-readable lane result.
- `static-checks.json` / `static-checks.log` — mechanical exact-commit checks, file hashes, negative-space grep, gpui lockfile selection, and fleet45 comparisons.
- `generate_static_evidence.py` — reproducible exact extraction script.
- `commands.txt` — lane commands and key exact validation commands.
- `runtime-status.json` — manifest polling, binary/launch/screenshot timestamps (all empty because no valid runtime existed).
- `rust-*.txt`, `fleet45-*.txt`, `oracle-*.txt`, `gpui-list-scroll.txt` — small line-numbered source excerpts only.

## Runtime freshness and serialization

`/Users/devin/dsh-fleet50-runtime/build-manifest.json` and even `/Users/devin/dsh-fleet50-runtime` were absent at all recorded probes:

- `2026-11-29T08:41:28Z`
- `2026-11-29T08:43:01Z`
- `2026-11-29T08:44:37Z`
- `2026-11-29T08:45:05Z`
- `2026-11-29T08:46:44Z`
- `2026-11-29T08:51:45Z`

No binary was hash-verified, no process launched, no lock was acquired, and no screenshots exist. Binary build time, launch time, and screenshot time are therefore empty in `runtime-status.json` and `result.json`. This lane did not use any fleet45 or older binary.

## Oracle contract used for mechanical comparison

1. `packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx:86-107,149`: text blocks pass `streaming` into `MarkdownText`; the last reasoning block receives `running={streaming && i === last}`; the assistant root carries streaming state.
2. `packages/client/ui-chat/src/client/chat/ReasoningRow.tsx:64-72,90-101`: running reasoning uses latest-completed-paragraph preview, streaming data/chrome, and disclosure running state.
3. `packages/client/ui-primitives/src/markdown/MarkdownText.tsx:201-217`: streaming uses one persistent `StreamingRenderer`; settled rendering is a separate path.
4. `packages/client/ui-chat/src/client/chat/use-chat-scroll.ts:87-108`: new tip content follows only while `reading.followingTail` remains true; otherwise navigation/reconciliation preserves the reader position.
5. `packages/client/ui-chat/src/client/chat/use-chat-reading.ts:7,277` plus `use-scroll-follow.ts:67,90-94`: reader positions within `FOLLOW_THRESHOLD + 1 = 25` px of the floor remain bottom-following.
6. `packages/client/ui-chat/src/client/chat/ChatView.tsx:306-317` and `use-chat-scroll.ts:193-197`: Back-to-bottom appears for every `!followingTail` state and calls `returnToBottom`, which invokes `reading.followTail()`.
7. `apps/web/tests/chat-scroll-contract.e2e.ts:1702-1726,1958-1989`: after scroll-away, continued chunks/tool rows preserve the reader anchor; clicking Back-to-bottom or scrolling back to the floor repins and subsequent streaming remains bottom-owned.
8. `packages/client/ui-chat/src/client/chat/ReasoningContent.tsx:14-17`: expanded reasoning uses streaming-aware compact `MarkdownText`.
9. `packages/client/ui-primitives/src/markdown/render.tsx:451-465,689-731,779-835`: the oracle Markdown surface includes language fence seats/math behavior, images, file/image vocabulary, and a trailing footnote section.

## fleet45 overlap verdicts at central2af

| fleet45 item | verdict at `2af33fae` | evidence |
|---|---|---|
| SA-1 reasoning running state dropped | **residual** | `Row::Reasoning` still has only `seq,text,language` (`transcript.rs:91-95`); both projection paths omit running state (`transcript.rs:273-277,554-560`); production still calls `reasoning_row_model(text, false, open, true)` (`transcript.rs:1628`). |
| SA-2 assistant streaming state ignored | **residual; mechanism changed** | `Row::Assistant.streaming` is still populated (`transcript.rs:548-552`) but still discarded by rendering (`transcript.rs:1916-1925`). central2af now calls a local `parse(source)` loop (`markdown_view.rs:393-410`) rather than even the fleet45 shared settled primitive. `StreamingMarkdownRenderer` remains without a production consumer (`static-checks.log`). |
| SA-3 row-count reset re-pins after release | **residual** | the exact reset operation is unchanged (`main.rs:19761-19764`); gpui `ListState::reset` still clears `logical_scroll_top` to `None` (`gpui-list-scroll.txt`, registry `list.rs:241-255`), and `None` means bottom-pin for bottom alignment (`list.rs:539-550`). |
| SA-4 Back-to-bottom presence | **fixed in presence only** | the circular chevron control still exists (`main.rs:20033-20064`), but visibility/behavior fail as SA-6/SA-7. |
| SA-5 no 25 px tolerance | **residual** | gpui still requires exact equality with `scroll_max` to preserve bottom ownership (`list.rs:502-520`); no shell thresholding exists. |
| SA-6 control visibility underreports release | **residual** | production still uses `event.is_scrolled && event.visible_range.end < event.count` (`main.rs:19787-19796`). |
| SA-7 click does not restore bottom-owned following | **residual** | production still calls `scroll_to_reveal_item(row_count - 1)` then hides the control (`main.rs:20049-20056`); gpui reveal always writes `Some(offset)` (`list.rs:359-389`). |
| central2af Markdown adapter/reasoning compact regression | **new** | fleet45 delegated to the shared primitive and used compact reasoning (`fleet45-markdown-adapter.txt`, `fleet45-reasoning-render.txt`); central2af uses the simplified local renderer and ordinary body markdown (`rust-markdown-adapter.txt`, `rust-reasoning-render.txt`). |

## Current defects

### SA-1 — streaming reasoning running state is dropped (residual)

`Row::Reasoning` has no running/status field. `push_blocks` receives `streaming` but applies it only to text rows. `push_browser_row` uses `row.status == "running"` only for `BrowserAssistantBlock::Text`; reasoning blocks ignore it. The production shell uses `browser_rows_tail_within` (`main.rs:19553-19560`) and `render_row_with_interactions` (`main.rs:19978-19985`), so the orphaned richer assistant component cannot rescue this path. The flat adapter still passes `false` as `running` (`transcript.rs:1628`).

central2af changed adjacent rendering: `reasoning.rs` no longer uses the oracle-like `text_shimmer` for the title/summary and instead only recolors the summary when `model.running` is true (`rust-reasoning-render.txt:167-193`). Since production always passes false, this is currently masked by SA-1 rather than counted as a separate user-visible defect, but it makes the eventual running-state fix insufficient for oracle chrome parity.

### SA-2 — assistant streaming state is ignored in rendering (residual; mechanism changed)

`Row::Assistant.streaming` exists and is correctly projected (`transcript.rs:86-90,548-552`), but `render_row_impl` destructures only `text` (`transcript.rs:1916-1925`). The central2af `markdown_document` has no streaming parameter and calls `parse(source)` over the complete source for every render (`markdown_view.rs:393-410`). `ui-prelude::markdown::parse` is explicitly documented as parsing a settled document (`ui-prelude/src/markdown.rs:29-31`). Exact grep finds `StreamingMarkdownRenderer` only at its own primitive definition/impl and no client/app consumer (`static-checks.log`).

This mechanically violates the oracle's persistent streaming renderer and trailing-block behavior. It is independent of model/provider runtime behavior.

### SA-3 — new rows forcibly re-pin after reader release (residual)

The shell still resets the virtual list whenever row count changes (`main.rs:19761-19764`). gpui 0.2.2 `ListState::reset` sets `logical_scroll_top = None` (`list.rs:241-255`), and for `ListAlignment::Bottom` a missing offset resolves to the list end (`list.rs:539-550`). Therefore any row transition after release — reasoning/text, tool/result, running status, workflow — discards the released reader anchor. Oracle e2e requires the anchor to remain still through exactly those transitions.

### SA-5 — pin release has no oracle 25 px tolerance (residual)

The oracle uses a 25 px bottom tolerance (`use-chat-reading.ts:7,277`; `use-scroll-follow.ts:67,90-94`). gpui bottom alignment preserves bottom ownership only when `new_scroll_top == scroll_max` exactly (`list.rs:502-520`). The shell has no compensating threshold policy. Small in-tolerance movement therefore releases ownership in the candidate but not in the oracle.

### SA-6 — Back-to-bottom visibility underreports release (residual)

The control is gated by `event.is_scrolled && event.visible_range.end < event.count` (`main.rs:19787-19796`). A reader can be outside the oracle follow threshold while the final row remains partially visible; then `visible_range.end == count` and the control stays hidden even though bottom ownership is released. The oracle shows the control for every `!followingTail` state (`ChatView.tsx:306-317`).

### SA-7 — Back-to-bottom click does not restore bottom-owned following (residual)

The click handler calls `scroll_to_reveal_item(row_count - 1)` and then sets `transcript_scrolled_up = false` (`main.rs:20049-20056`). gpui `scroll_to_reveal_item` always writes `logical_scroll_top = Some(scroll_top)` (`list.rs:359-389`); it cannot restore the bottom-pin sentinel `None`. Continued growth inside the same final row can move the floor away while the control is hidden. Oracle `returnToBottom` invokes `reading.followTail()` and subsequent chunks remain bottom-owned.

### SA-8 — central2af regressed assistant/reasoning Markdown rendering (new)

fleet45's adapter explicitly delegated “block geometry, raw-HTML policy, footnotes, images, file mentions, code chrome, and link identity” to the shared primitive migrated from `MarkdownText` (`fleet45-markdown-adapter.txt:410-433`) and used the compact variant for reasoning (`fleet45-reasoning-render.txt:219-221`). central2af removes both. The current adapter directly parses and renders through the local block renderer (`markdown_view.rs:222-410`), and expanded reasoning calls the same ordinary `markdown_document` (`reasoning.rs:207-208`).

The local renderer has no production surface for oracle image rendering (`oracle-markdown-images.txt`), trailing footnote sections (`oracle-markdown-footnotes.txt`), primitive code chrome, or the compact Markdown variant requested by reasoning content (`oracle-reasoning-content.txt`). The oracle fence evidence also includes math/delegate behavior (`oracle-markdown-fences.txt`); those broader oracle gaps are context rather than the sole basis for the new-regression classification. The loss of the fleet45 shared image/footnote/code surface is visible even for settled messages and is therefore distinct from SA-2, although it also worsens the streaming-rendering mismatch.

## Negative-space / integration evidence

Exact candidate grep finds no `u115b`, `ChatReading`, `ScrollFollow`, `following_tail`, `follow_tail`, `returnToBottom`, or `SCROLL_FOLLOW_THRESHOLD` integration in `rust/apps/dsh-gpui/src/main.rs` (`static-checks.log`). The production mechanism is the direct `ListState` plus `transcript_scrolled_up` boolean examined above, not an uninspected oracle-ported scroll architecture.

`gpui` is selected as registry crate `0.2.2` with checksum `979b45cfa6ec723b6f42330915a1b3769b930d02b2d505f9697f8ca602bee707` (`static-checks.log`). The exact local registry source excerpted in `gpui-list-scroll.txt` is the dependency implementation used by the candidate lockfile.

## Changed files vs fleet45

The relevant files are not byte-identical to fleet45 (`static-checks.json` records hashes). That is why fleet45 conclusions were not copied blindly. Mechanical snippet checks show the scroll/reset operations and streaming-state propagation defects are unchanged even though surrounding files changed; the Markdown and reasoning render implementations materially changed and are classified as regression/change rather than stale evidence.

## Runtime blocker note

`rust/apps/web/src/backend.rs:2495-2498` still constructs `TurnCompositionServices::nvidia_nim_with_api_key_resolver(...)`, and `composer.rs:2224-2231` binds an NVIDIA OpenAI-completions adapter. This remains relevant to any future live mock-route runtime design, but no runtime claim is made in this lane because the fleet50 runtime did not exist.

## Artifact discipline

No product source was edited; no branch was switched; no commit/PR/push occurred; no cargo build/test suite/dependency install was run. No binaries, node_modules, target directories, payload caches, isolated-home state, or runtime trees were copied into artifacts. This directory contains only small source excerpts, logs, JSON, and validation scripts. No runtime temporary state was created, so none remained to clean.
