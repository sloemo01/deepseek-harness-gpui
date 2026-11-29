# streaming-autoscroll-residual evidence — central 43a8b500

Lane: `streaming-autoscroll-residual`  
Exact candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` (`gpui-rust-rewrite` snapshot; commit subject `Group native General settings and enable scrollbar dragging`)  
fleet45 comparison candidate: `94dca89161d346718661593dcac0d0b06be36273`  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Rust evidence was extracted only with `git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:...` (or exact old-commit `git show` for mechanical comparison). The parent checkout was not switched or edited.

## Artifact index

- `pass-fail-matrix.json` — canonical machine-readable defect matrix, oracle/candidate references, classifications, and reproduction steps.
- `result.json` — lane result.
- `static-checks.log` — exact negative-space grep counts, production hard-coded operation counts, streaming-renderer grep, and relevant fleet45→fleet51 file-change list.
- `fleet45-to-fleet51-snippet-compare.json` — exact substring counts in both candidate blobs; all six decisive operations occur exactly once in both candidates.
- `rust-*.txt`, `gpui-list-scroll-exact.txt`, `oracle-*.txt` — exact line-numbered source extracts.
- `binary-verification.json`, `build-manifest.snapshot.json` — freshness/hash evidence for the manifest-described binaries.
- `runtime-lock-observations.txt` — serialized runtime-lock observations. No runtime process was launched by this lane.
- `commands.txt` — exact command families used.

## Binary/runtime freshness

`/Users/devin/dsh-fleet51-runtime/build-manifest.json` was present and names exactly `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`. At verification time `2026-11-29T09:28:47Z` the hashes/sizes matched:

- `dsh`: sha256 `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3`, size `58,126,752`; manifest/build mtime `2026-11-29T09:24:01.009701+00:00`.
- `dsh-gpui`: sha256 `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`, size `59,335,840`; manifest/build mtime `2026-11-29T09:24:01.073174+00:00`.
- Manifest build completion: `2026-11-29T09:24:01.185045+00:00`.

No launch time or screenshot time exists because this lane never acquired `/tmp/dsh51-runtime-lock`. Foreign owners observed included `hero-session-list-visual` (09:25:55Z), `composer-submit-draft-paste` (09:27:56Z), `composer-icons-geometry-residual` (09:29:12Z), and `memory-payload-node-attribution` (09:31:05Z). This does **not** weaken the fail verdict: the production source mechanisms below are exact and deterministic.

## Oracle contract used

1. `use-chat-scroll.ts:87-108` follows new tip growth only when `reading.followingTail` remains true; `use-chat-scroll.ts:193-197` implements Back-to-bottom as cancel-navigation plus `reading.followTail()`.
2. `use-chat-reading.ts:7` sets `FOLLOW_THRESHOLD = 24`; `use-scroll-follow.ts:62-68` accepts positions whose floor distance is `<= threshold`; `use-scroll-follow.ts:90-107` releases only according to that tolerance.
3. `use-chat-reading.ts:155-190` treats exact-floor reader arrival as tail-following and publishes `followingTail:false` for off-target release.
4. `ChatView.tsx:306-317` renders Back-to-bottom for every `!scroll.followingTail` state.
5. `AssistantMarkdown.tsx:83-110,148-155` passes `streaming` into text and final reasoning rows and marks the root with `data-streaming`.
6. `ReasoningRow.tsx:59-72` uses the running flag to choose latest-completed-paragraph preview behavior.
7. `ui-primitives/markdown/MarkdownText.tsx:189-218` uses persistent `StreamingRenderer` state while streaming and a settled render only when not streaming.

Note: fleet45 called the tolerance “25 px”. The exact oracle constant is 24 with `<=`; integer pixel distances `0..24` are accepted. This corrects the label, not the defect verdict.

## fleet45 overlap verdicts at 43a8b500

| fleet45 item | verdict at 43a8b500 | decisive evidence |
|---|---|---|
| SA-1 reasoning running state dropped | **residual** | `Row::Reasoning` still lacks a running/status field (`transcript.rs:92-96`); browser projection still omits status for reasoning (`transcript.rs:555-560`); production still calls `reasoning_row_model(text, false, open, true)` (`transcript.rs:1629`). The renderer now has running shimmer chrome (`reasoning.rs:190-192`), but production never enables it. |
| SA-2 assistant streaming state ignored | **residual** | `Row::Assistant.streaming` exists and is projected (`transcript.rs:87-91,549-553`), but render destructures only `text` and always calls `markdown_document(text, None, cx)` (`transcript.rs:1918-1927`). `parse` is explicitly “Parse a settled document” (`ui-prelude/src/markdown.rs:29-32`). `StreamingMarkdownRenderer` has no production consumer in exact `git grep` output. |
| SA-3 row-count reset re-pins after release | **residual** | every row-count change still invokes `self.transcript_list.reset(row_count)` (`main.rs:19973-19975`); gpui 0.2.2 reset sets `logical_scroll_top=None` (`list.rs:241-255`), and `None` means bottom-pin for bottom alignment (`list.rs:539-550`). |
| SA-4 missing Back-to-bottom affordance | **fixed in presence only** | the circular chevron control exists (`main.rs:20247-20278`), but SA-6/SA-7 mean it is not behavioral oracle parity. |
| SA-5 no bottom tolerance | **residual** | dependency remains `gpui = "0.2.2"` (`rust/Cargo.toml:454`); gpui restores bottom ownership only at exact `new_scroll_top == scroll_max` (`list.rs:495-521`); exact negative-space grep finds no `FOLLOW_THRESHOLD` or follow-tail policy in production `main.rs`. |
| SA-6 visibility underreports release | **residual** | visibility still uses `event.is_scrolled && event.visible_range.end < event.count` (`main.rs:19999-20007`) rather than `!followingTail`. |
| SA-7 click does not restore bottom-owned following | **residual** | click still invokes `scroll_to_reveal_item(row_count - 1)` and hides the control (`main.rs:20263-20270`); gpui reveal always writes `Some(offset)` (`list.rs:359-389`) rather than restoring bottom sentinel `None`. |

The relevant files did change between fleet45 and 43a8b500, so fleet45 conclusions were not copied by age. `static-checks.log` records `M` for `main.rs`, `browser.rs`, `transcript.rs`, and `reasoning.rs`. However `fleet45-to-fleet51-snippet-compare.json` mechanically shows each decisive operation appears exactly once in both candidates. The reasoning renderer changed cosmetically/structurally, but the production input remains hard-coded `false`; the scroll reset/handler/reveal operations are unchanged.

## Defect consequences and reproduction

### SA-1 — streaming reasoning running state is dropped

During active reasoning, the oracle passes `running={streaming && i === last}` into `ReasoningRow`; running rows use the latest completed paragraph first line and streaming chrome. The Rust flat row cannot carry that state, and the adapter passes `false`. Reproduce by opening a turn while reasoning is still arriving and comparing the disclosure preview/chrome with the oracle.

### SA-2 — assistant streaming state is ignored in Markdown rendering

The oracle uses persistent incremental streaming Markdown state. Rust projects the streaming bit but discards it at render time, reparsing the entire text as a settled document each frame. Incomplete links/fences/math/file vocabulary can therefore flash, settle early, or change tokenization differently from the oracle. Reproduce by streaming a long answer containing an incomplete fenced code block/link/math construct and comparing intermediate frames.

### SA-3 — row insertion destroys a released reading anchor

After the user scrolls away, any row-count change invokes `reset`. In gpui that clears the explicit offset and restores bottom ownership. Reproduce with a long streaming answer, scroll upward, then allow a reasoning→text transition, tool/result row, running-status row, or workflow row to appear.

### SA-5 — small bottom movements release following too aggressively

Oracle positions within 24 px of the floor remain following. gpui requires exact equality with `scroll_max` to restore the bottom sentinel. Reproduce by scrolling only a few pixels upward from the floor during streaming.

### SA-6 — Back-to-bottom can remain hidden after release

`visible_range.end < event.count` is stronger than “not following”: if the final row is partly visible, the control is hidden even after release. Reproduce by scrolling upward enough to release but not enough to move the last row wholly out of the visible range.

### SA-7 — Back-to-bottom click is only a one-shot reveal

Oracle click restores follow-tail ownership. Rust click reveals the current last row as an explicit offset and hides the button. Since gpui stores `Some(offset)` rather than bottom sentinel `None`, further growth inside the same row can leave the viewport behind while no button is visible.

## Static pass / negative-space evidence

- SA-4 presence passes: a circular chevron-down control exists in production.
- No hidden parity implementation exists in production `main.rs`: exact counts are zero for `ChatChrome`, `following_tail`, `ChatReading`, `ScrollFollow`, `decide_content_scroll`, `render_chat`, `FOLLOW_THRESHOLD`, `returnToBottom`, and `follow_tail` (`static-checks.log`). The production mechanism remains the local `transcript_scrolled_up` boolean.

## Runtime status and artifact discipline

Runtime is not used as evidence either way. This lane respected the shared serialization lock, never stole it, never launched `dsh`/`dsh-gpui`, and therefore captured no screenshots. Static source/oracle mismatch is decisive for all six defects. No product source was edited; no branch switched; no commit/push/PR occurred; no cargo builds, dependency installs, broad tests, or extra worktrees were run. No binaries, node_modules, target directories, payload caches, or runtime state trees were copied into artifacts.
