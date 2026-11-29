# fleet60 streaming/autoscroll residual validation

- Lane: `streaming-autoscroll-residual`
- Candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Generated: 2026-11-29T15:35Z
- Verdict: **fail**, 7 defects
- Runtime status: **not launched; static exact-source/oracle evidence is decisive**. No binary, node_modules, target dir, payload cache, or runtime state was copied into this artifact directory.

## Runtime freshness and serialization

`/Users/devin/dsh-fleet60-runtime/build-manifest.json` names candidate `d6e23593aa48c69ef4e823a842eaddb61d2ad200`, `built_at` `2026-11-29T15:20:18.665153+00:00`, build exit 0. Before deciding whether a launch was needed, both executables were verified:

- `/tmp/dshcentralrel-target/release/dsh`: sha256 `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a`, size 62089168; both match manifest.
- `/tmp/dshcentralrel-target/release/dsh-gpui`: sha256 `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892`, size 60899936; both match manifest.

The executable inode mtimes (`15:09:53` and `15:10:09` UTC) do not equal the manifest copy timestamps (`15:20:18`). The manifest itself explains the situation: candidate `d6e23593` is docs-only after `4a8572812`, and cargo finished in 2.39 s because code artifacts were unchanged; cargo did not rewrite the executable files. The exact bytes are nevertheless the manifest-described bytes by sha256 and size. Full data is in `binary-verification.json`.

No app process was launched. `/tmp/dsh60-runtime-lock` was owned by other lanes at each check:

- `lane=double-escape-cancel-residual pid=23434 acquired_at=2026-11-29T15:24:52.207899Z`
- `lane=commands-goal-plan-permission-residual pid=19809 acquired=2026-11-29T15:29:22Z`
- `lane=bash-jobs-lifecycle-residual fleet60 pid=40497 acquired_at=2026-11-29T15:30:40.814294Z` at 2026-11-29T15:33:08Z

There are therefore no screenshots and no launch/screenshot timestamps. This is not a blocked result: the cited defects are structural exact-source and certified-dependency mismatches, so GUI interaction cannot make the missing streaming threading, exact-equality pin release, visibility predicate, or click semantics oracle-compatible.

## Mechanical revalidation at exact candidate

This lane did not copy fleet58 conclusions blindly. Exact candidate objects were read using `git show d6e23593...:path`; the TypeScript oracle was read at oracle commit `4b399c39`. `mechanical-comparison.json` records sha256 identity checks against fleet58:

- `rust/crates/client/ui-chat/src/units/u115a/transcript.rs`: byte-identical
- `rust/crates/client/ui-chat/src/units/u115a/assistant.rs`: byte-identical
- `rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs`: byte-identical
- `rust/crates/client/ui-chat/src/units/u116b/reasoning.rs`: byte-identical
- `rust/crates/ui-prelude/src/components.rs`: byte-identical
- `rust/Cargo.lock`: byte-identical, so `gpui 0.2.2` remains the exact certified dependency

`rust/apps/dsh-gpui/src/main.rs` changed after fleet58 for Browser storage/workspace-key ownership plus unrelated Appearance tests, but exact snippets for row-count reset, scroll visibility, reasoning keys, and Back-to-bottom click behavior are unchanged (`mechanical-comparison.json`). Corrected oracle-composition scroll code exists in `rust/crates/client/ui-chat/src/units/u115b/scroll.rs` and `rust/crates/client/ui-core/src/scroll/mod.rs`, including the 25 px threshold, but `HarnessShell` instead owns raw `gpui::ListState` at `main.rs:4654` and constructs it at `main.rs:6289`.

## Defects

### SA-2 — residual, major: assistant streaming state is discarded before Markdown rendering

Evidence:

- Candidate `transcript.rs:100-104` stores `Row::Assistant.streaming`.
- Candidate `transcript.rs:591-604` projects running browser assistant rows with `streaming: row.status == "running"`.
- Candidate `transcript.rs:2025-2034` destructures only `text` and calls `markdown_document(text, None, cx)`.
- Candidate `assistant.rs:272-309` accepts `streaming` but emits text through `markdown_document` without threading it.
- Candidate `markdown_view.rs:392-410` reparses the complete source on every render and has no streaming cache/frozen-block parameter.
- Oracle `AssistantMarkdown.tsx:86-90` passes `streaming` to `MarkdownText`; oracle `MarkdownText.tsx:63-78,190-218` owns `StreamingRenderer` with incremental parsing and frozen cached blocks.

Reproduction: stream assistant Markdown. The row is marked streaming, but production rendering drops the fact before Markdown. Every frame reparses the full accumulated document rather than using the oracle streaming renderer semantics.

### SA-3 — residual, major: row-count reset destroys a released reader anchor and re-pins bottom

Evidence:

- Candidate `main.rs:20196-20204` calls `self.transcript_list.reset(row_count)` whenever row count changes.
- `gpui-0.2.2/src/elements/list.rs:241-255` sets `state.logical_scroll_top = None` in `reset`.
- `gpui-0.2.2/src/elements/list.rs:539-550` treats `None` as the bottom sentinel for `ListAlignment::Bottom`.
- Oracle `use-chat-scroll.ts:100-108` follows the tail only when already following and otherwise reconciles/preserves position.

Reproduction: scroll up during streaming, then wait for a row-count-changing transition (first reasoning row, reasoning-to-text/tool row, or running-status insertion/removal). The reset converts the released reader anchor into bottom ownership.

### SA-5 — residual, major: pin release lacks the oracle 25 px bottom tolerance

Evidence:

- `gpui-0.2.2/src/elements/list.rs:495-534` preserves bottom ownership only when `new_scroll_top == scroll_max` exactly; otherwise it writes `Some(ListOffset)`.
- Oracle `use-chat-reading.ts:7,277` uses `FOLLOW_THRESHOLD + 1` = 25 px.
- Oracle `use-scroll-follow.ts:62-67,90-95` classifies positions within that tolerance as near bottom.
- Candidate Rust scroll policy also documents/implements this in `u115b/scroll.rs:19-20` and `ui-core/src/scroll/mod.rs:66-69`, but HarnessShell does not use it for the transcript list.

Reproduction: from exact bottom, reader-scroll upward by 1–25 px. The oracle can retain follow ownership; the native list releases it permanently.

### SA-6 — residual, major: Back-to-bottom visibility underreports released tail ownership

Evidence:

- Candidate `main.rs:20227-20236` computes `scrolled_up` as `event.is_scrolled && event.visible_range.end < event.count`.
- Candidate `main.rs:20500-20531` renders the affordance only when that boolean is true.
- Oracle `ChatView.tsx:306-317` renders it for every `!scroll.followingTail` state.

Reproduction: release tail ownership while the final row remains partly visible. Because any part of the final row keeps `visible_range.end == count`, the native shell hides the affordance even though bottom-follow ownership is released.

### SA-7 — residual, major: Back-to-bottom click does not restore bottom-owned following

Evidence:

- Candidate `main.rs:20516-20524` handles the click with `scroll_to_reveal_item(row_count - 1)` and hides the button.
- `gpui-0.2.2/src/elements/list.rs:359-389` always writes `Some(scroll_top)` in `scroll_to_reveal_item`; it never writes the `None` bottom sentinel.
- Oracle `use-chat-scroll.ts:193-197` calls `reading.followTail()`.
- Oracle `use-chat-reading.ts:83-88` commits the landing as following tail.

Reproduction: click the circular affordance during streaming and let the last row grow. Native remains an explicit `Some` position rather than bottom-owned following.

### SA-8 — residual/newly identified, minor: multiple reasoning blocks share one disclosure identity

Evidence:

- Candidate `transcript.rs:287-299` and `transcript.rs:589-604` flatten every reasoning block with the same assistant anchor `seq`.
- Candidate test `transcript.rs:2279-2303` explicitly constructs two reasoning blocks in one assistant step.
- Candidate `main.rs:20271-20317` keys interaction state as `reasoning:{seq}`.
- Candidate `transcript.rs:1707-1728` renders with key `flat-{seq}`.
- Oracle `AssistantMarkdown.tsx:97-108` uses the block index `key={i}` for independent reasoning rows.

Reproduction: create/stream an assistant step containing two nonblank reasoning blocks, then click one disclosure. Both rows share process-open state and row identity, so one toggle affects the other.

### SA-9 — changed/new partial implementation, minor: Think shimmer is partial and lacks reduced-motion behavior

Evidence:

- Candidate `reasoning.rs:202-251` emits the leading control and static `Think` title before the summary shimmer.
- Candidate `reasoning.rs:249-307` applies `Animation::new(...).repeat()` only inside the summary overlay.
- Oracle `DisclosureRow.tsx:114-117` wraps title and collapsed content in `TextShimmer active=running`.
- Oracle `ReasoningRow.tsx:64-77` includes the separator/summary in that presentation.
- Oracle `TextShimmer.module.css:79-88` disables decoration/animation for `prefers-reduced-motion: reduce`.

Reproduction: stream a reasoning tail and inspect collapsed Think. The title/separator do not participate in the oracle shimmer, and the native repeated animation has no reduced-motion gate in this renderer.

## Passes / improved areas

- **SA-1 fixed:** running reasoning state exists and is propagated (`transcript.rs:105-110`, `287-299`, `589-604`, `1707-1728`, `2035-2040`).
- **SA-4 fixed in presence only:** a circular chevron-down affordance exists (`main.rs:20500-20531`), but SA-6/SA-7 make its semantics non-oracle.
- **Think sticky header static pass:** `reasoning.rs:343-350` and `366-416` implement a native pinned header projection.
- **Transient stream delivery partial pass:** `main.rs:1662-1682` applies transient tail entries incrementally, `main.rs:1949-1971` notifies the shell, and exact candidate test `main.rs:22064-22105` asserts replay equivalence without republishing the central window. This does not remedy SA-2/SA-3/SA-5/SA-6/SA-7.

## Artifact index

- `result.json` — machine-readable verdict and defect details
- `pass-fail-matrix.json` — requirement matrix
- `mechanical-comparison.json` — exact commit/file/snippet identity evidence
- `candidate-excerpts.txt` — exact `git show` excerpts with line numbers
- `oracle-excerpts.txt` — TypeScript oracle excerpts with line numbers
- `gpui-list-excerpts.txt` — certified gpui 0.2.2 dependency excerpts
- `binary-verification.json` — manifest and sha256/size/mtime facts
- `scroll-integration-grep.json` — exact-symbol search showing oracle scroll composition is not integrated into HarnessShell
- `commands.txt` — validation commands and lock checks
- `artifact-hashes.json` — artifact hashes generated after report completion
