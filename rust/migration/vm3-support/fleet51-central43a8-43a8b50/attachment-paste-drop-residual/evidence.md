# fleet51 lane `attachment-paste-drop-residual`

- Exact candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` (`gpui-rust-rewrite` direct central snapshot).
- Rust evidence method: `git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:<path>` and `git grep <needle> 43a8b500...` only. The mutable parent checkout was not used as product evidence and no branch was switched.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Scope: native GPUI shell/binary behavior. `rust/crates/client/ui-attachment/src/browser.rs` now has an independent browser document-drop adapter; it is not evidence of native GPUI wiring and does not call the GPUI `u146a` drag/drop surface.
- Verdict: **FAIL — 8 defects**. The candidate is not a simple fleet45 copy: file canonical storage is substantially fixed, composer-container drop staging is new, noncontinuable-subagent intake refusal is new, but focused image paste regressed and the central paste/drop/chip defects remain.

## Runtime freshness and serialization

Manifest `/Users/devin/dsh-fleet51-runtime/build-manifest.json` is for the exact candidate and records `built_at` `2026-11-29T09:24:01.185045+00:00`.

Verified at `2026-11-29T09:33:30.967394+00:00`:

| binary | sha256 | size | filesystem mtime UTC | manifest match |
|---|---:|---:|---|---|
| `/tmp/dshcentralrel-target/release/dsh` | `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3` | 58,126,752 | `2026-11-29T09:17:15.926227+00:00` | sha256/size exact; manifest mtime string differs (`09:24:01.009701`) |
| `/tmp/dshcentralrel-target/release/dsh-gpui` | `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67` | 59,335,840 | `2026-11-29T09:20:52.350630+00:00` | sha256/size exact; manifest mtime string differs (`09:24:01.073174`) |

No GUI process was launched. `mkdir /tmp/dsh51-runtime-lock` failed while owned by `memory-payload-node-attribution` (`pid=79016`, acquired `2026-11-29T09:29:33Z`); at exact observation `2026-11-29T09:33:47Z` the lock was owned by `memory-base-light` (`pid=59795`, created `2026-11-29T09:33:22.045418Z`), and at `2026-11-29T09:37:33Z` by `file-glob-grep-tools-residual` (`pid=95719`, acquired `2026-11-29T09:36:57Z`). The lock was never stolen. There are no launch or screenshot timestamps. Runtime was not necessary to reverse the findings because they are source-proven absences, dead production wiring, or wrong branches. See `runtime-summary.json` and `runtime-lock.log`.

## Anti-staleness / what changed since fleet45

`revision-facts.json` mechanically compares fleet45 `94dca89161d346718661593dcac0d0b06be36273` with exact candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`:

- Changed: `composer_view.rs`, `file_intake.rs`, `input_bar.rs`, `u146a/view.rs`, `canonical_store.rs`, and `main.rs`.
- Byte-identical: `u121b/keymap.rs`, `u121a/apply.rs`, and `u146a/mod.rs`.
- The canonical store gained oracle-shaped file object/alias publication, rehash-on-EEXIST, read-only mode, and directory syncing.
- The GPUI shell gained composer-container `.on_drop<ExternalPaths>` adapters and explicit noncontinuable-subagent refusal.
- The focused composer editor lost the fleet45 `PasteImages` path: exact `git grep PasteImages` has exit 1 across `rust/apps/**/*.rs` and `rust/crates/**/*.rs`.

Thus each fleet45 conclusion was reclassified rather than copied.

## Pass/partial surfaces re-verified

1. **Attachment-bearing submission is still not text-only.** `main.rs:13571-13614` collects ready attachment parts and echo attachments into `begin_text_submission`.
2. **Upload progress/chip presentation exists.** `main.rs:7327-7369` consumes progress/settled events; `u146a/view.rs:640-686` renders finite or indeterminate progress. This does not excuse AP-5 failure semantics.
3. **Composer-container file drops now reach native intake.** `main.rs:19750-19764` and `20285-20299` call `intake_composer_paths`; `main.rs:13298-13335` creates upload/inline attachment state. This is only partial because AP-3/AP-4/AP-8 remain.
4. **Noncontinuable-subagent drop refusal is now present.** `main.rs:13235-13249` rejects that case with localized `attachment.dropBlocked`.
5. **Verbatim file canonical storage is fixed in static inspection.** `canonical_store.rs:438-496` implements oracle leaf/path layout; `725-779` publishes `file-objects` plus filename aliases; `240-372` stages, fsyncs, hard-links, rehashes EEXIST, chmods read-only, and syncs ancestors. The remaining storage defect is image publication (AP-6).

## Defects and reproduction

### AP-1 — Clipboard file/image paste does not produce composer attachments (major; residual-expanded, image regression)

Oracle `file-intake.ts:21-34` accepts every clipboard `File` and directory entry; `keymap.ts:342-358` offers clipboard files to intake before inserting text.

At candidate, focused composer Cmd+V is only:

- `rust/crates/ui-prelude/src/composer_view.rs:203-207`: read clipboard, take `item.text()`, insert text.
- Exact gpui 0.2.2 exposes only `ClipboardEntry::String` or `Image` (`src/platform.rs:1502-1515`); macOS reads plain text or supported images and otherwise returns `None` (`src/platform/mac/platform.rs:1102-1136`). There is no generic file/directory clipboard representation.
- The oracle-shaped Rust paste keymap exists at `u121b/keymap.rs:327-356`, but `usage-grep.txt` proves `handle_paste` has only its definition and `PasteImages` has no matches at all.

Reproduction: copy a PNG, PDF, or folder in Finder and press Cmd+V in the focused composer. Oracle creates image/file/folder intake. Candidate inserts at most text; no attachment chip. Image paste worked at fleet45, so this portion is a regression; generic file/directory paste remains residual.

### AP-2 — No document-level paste routing to main/most-recent composer (major; residual)

Oracle `file-intake.ts:41-99` installs document `focusin`/`paste` listeners, ignores editable origins, and routes clipboard files to the most recently focused accepting composer or main composer.

Candidate has a platform-neutral policy port (`u125a/file_intake.rs:1-5,120-156`) and slot types (`u119a/slots.rs:913-928`), but `usage-grep.txt` shows `ComposerFileIntake` only in definitions/types/tests/exports. No native GPUI adapter/listener/registration exists.

Reproduction: copy an image/file, focus the transcript or another non-editable region, press Cmd+V. Oracle routes it to the main/most-recent composer; candidate does nothing.

### AP-3 — Document-wide drop recognition, full overlay, and blocked feedback are still unwired in GPUI (major; residual-narrowed/changed)

Oracle `drop-events.ts:24-94` installs document-wide dragenter/dragover/dragleave/drop listeners and sets copy/none drop effect; `ComposerAttachments.tsx:45-61` renders the enabled or disabled `DropOverlay`.

Candidate has two `.on_drop::<gpui::ExternalPaths>` adapters (`main.rs:19757-19763`, `20292-20298`), but both wrap only the hero/bottom composer container. They use a simple blue `.drag_over` background. The transcript/window has no document-level listeners. The oracle-shaped `Surface`/`drag_enter`/`drop_items` (`u146a/mod.rs:184-245`, `u146a/view.rs:230-264`) and full overlay render path (`u146a/view.rs:1367-1384`) still have no GPUI production callers; standalone `render_file_drag_overlay` is likewise only a definition (`usage-grep.txt`).

Reproduction: drag a file over the transcript/window outside the composer container. Oracle immediately shows a full-window accept/blocked overlay and accepts document-level drops. Candidate shows no overlay/state and ignores the drop. While uploads/submission make intake unavailable, no blocked overlay is shown.

### AP-4 — Desktop path-reference classification is bypassed; directories silently vanish (major; residual)

Oracle `apply.ts:496-538` classifies desktop drops by host path: non-image path-bearing files become absolute-path reference chips, directories become folder reference chips, pathless/image files upload, and blocked phases produce localized failures.

Candidate retains the oracle-shaped classifier (`u121a/apply.rs:563-615`) but `usage-grep.txt` proves it occurs only at its definition/test. Production `intake_composer_paths` at `main.rs:13250-13335` instead treats every non-directory as bytes/upload state and explicitly does `continue` for `path.is_dir()` at `13298-13301`.

Reproduction: drop `/tmp/report.pdf` and `/tmp/folder` onto the composer. Oracle inserts absolute-path file/folder reference chips. Candidate byte-uploads the PDF and silently drops the folder.

### AP-5 — Host-refusal failure states are misclassified as retryable and cannot be pinned (major; residual-expanded)

Oracle `ComposerAttachments.tsx:87-118` distinguishes a Host-refused image from a retryable upload failure. The refusal is nonretryable and uses `Tooltip ... openOnClick` because it is the only explanation.

Candidate now erases the distinction before presentation:

- upload errors carry structured `details.reason` (`file-upload/error.rs:13-36`);
- `upload_composer_path` reduces failure to `error.message` only (`main.rs:1509-1568`);
- `NativeComposerAttachment::upload_state` maps every failure to `Failed { retryable: true }` (`main.rs:1465-1473`);
- image projection explicitly sets `projection.refusal = None` (`main.rs:13157-13168`).

Even if a refusal were projected, `u146a/view.rs:688-713` uses the shared `interactive` helper (`1235-1243`), which only calls GPUI `.tooltip(...)`. Exact gpui 0.2.2 describes that API as mouse-hover construction (`div.rs:536-553`) and hides non-hoverable tooltips on mouse-out (`div.rs:2817-2828`); there is no click pinning state.

Reproduction: cause a Host image refusal. Oracle shows a nonretryable warning whose explanation can be click/tap pinned. Candidate shows a retryable failure without structured refusal; clicking cannot pin an explanation.

### AP-6 — Normalized image object publication still lacks immutable-publication guarantees (major; residual-narrowed)

The fleet45 verbatim-file findings are substantially fixed: file objects now use `file-objects/<shard>/<digest>`, aliases use `files/<shard>/<digest>/<name>`, EEXIST is rehashed, objects/aliases become read-only, and directory ancestors sync (`canonical_store.rs:240-372,438-496,725-779`; oracle `file-store.ts:47-85,93-140`, `store.ts:349-381`).

Images still call legacy `publish_object` (`canonical_store.rs:630-678`). That function (`104-148`):

- returns success immediately when target metadata exists, without rehashing;
- writes/rename-publishes without the shared staged hard-link path;
- does not chmod the object read-only;
- does not fsync the file or parent directory chain.

Oracle `store.ts:190-227` sends normalized images through `publishImmutableObject`, whose contract includes staged write/fsync, hard-link publication, digest-verified EEXIST dedup, read-only mode, and durable directory entries.

Reproduction: corrupt an existing normalized image object and save the same normalized bytes again. Oracle raises `ATTACHMENT_CORRUPT`; candidate returns success because the path exists. The store remains production-reachable through `apps/web/src/command_plane.rs:842-850`.

### AP-7 — Pure-horizontal wheel pans over the chip rail are consumed (minor; residual)

Oracle `AttachmentRail.tsx:100-122` returns immediately when `deltaY === 0`, leaving pure horizontal pans native.

The platform-neutral Rust helper is correct (`u146a/mod.rs:477-501` returns `None` when `delta_y == 0`), but GPUI bypasses it at `u146a/view.rs:1284-1310`: `delta_y == 0 && delta_x != 0` becomes `Some(delta_x)`, scrolls the rail, and calls `cx.stop_propagation()`.

Reproduction: use a pure horizontal trackpad pan at either end of an overflowing rail. Oracle allows native scrolling/chaining; candidate consumes the gesture.

### AP-8 — Drop intake bypasses locked/machine-busy/admission state (major; residual-expanded/regressed)

The pure input derivation correctly includes lock and machine busy in `can_accept_drop` (`u119c/input_bar.rs:242-246`), and oracle `apply.ts:498-532` refuses intake during adjudicating/submitting/sending phases. Candidate production wiring never consults that derivation: both `.on_drop` adapters call `intake_composer_paths` directly, and `main.rs:13213-13335` checks session/backend, noncontinuable child, and image limits but no locked/machine-busy/admission phase. This is worse than fleet45's card-local path, which was at least mounted only `.when(decision.can_accept_drop)` (`fleet45-comparison-excerpts.txt`, fleet45 `input_bar.rs:1032-1037`).

Reproduction: while the composer is locked, machine-busy, or submitting/sending, drop a file on the composer container. Oracle refuses/blocks intake. Candidate mutates draft attachment state and starts uploads.

## fleet45 overlap classification

| fleet45 item | candidate classification |
|---|---|
| D1 composer integration absent | changed/regressed: drop staging exists, but focused image paste regressed |
| D2 paste discards clipboard files | residual-expanded (AP-1/AP-2) |
| D3 no composer drop adapter | residual-narrowed (AP-3) |
| D4 text-only submission | fixed / still fixed |
| D5 static indeterminate progress | fixed / still fixed |
| D6 refusal pinning | residual-expanded (AP-5) |
| D7 file dedup storage | partially fixed / residual-narrowed (AP-6) |
| fleet44 AP-7 rail horizontal wheel risk | residual (AP-7) |
| cross-lane locked/busy intake gate | residual-expanded/regressed (AP-8) |

## Pass/fail matrix summary

The complete machine matrix is `pass-fail-matrix.json`. Headline rows:

| surface | result |
|---|---|
| focused image paste | fail — regression |
| generic clipboard file/directory paste | fail — residual |
| document paste routing | fail — residual |
| composer-container drop staging | partial pass — exists but wrong classification/gates |
| document-wide overlay/blocked drop | fail — residual-narrowed |
| file/folder reference chips | fail — residual |
| progress chip rendering | pass static |
| failure/refusal chip semantics | fail — residual-expanded |
| verbatim file canonical dedup/layout/durability | pass static — fixed |
| normalized image canonical publication | fail — residual-narrowed |
| pure-horizontal rail wheel | fail — residual |
| noncontinuable-subagent refusal | partial pass static — new explicit refusal |
| locked/machine-busy drop gate | fail — residual |
| attachment submission not text-only | pass static — still fixed |
| runtime GUI probe | blocked by lock; static proof conclusive |

## Evidence map

- `result.json` — machine-readable verdict, defects, matrix, runtime state, binary facts, fleet overlap.
- `defects.json` — defect-only machine records.
- `pass-fail-matrix.json` — pass/fail surface matrix.
- `rust-excerpts.txt` — exact candidate source excerpts with candidate-relative line numbers.
- `oracle-excerpts.txt` — oracle excerpts with oracle file line numbers.
- `gpui-dependency-excerpts.txt` — exact gpui 0.2.2 clipboard/tooltip behavior.
- `usage-grep.txt` — exact candidate grep proof for dead/missing production wiring.
- `revision-facts.json` / `.txt` — anti-staleness hashes, line counts, byte comparisons, diff stat.
- `binary-verification.json` — manifest, sha256/size/mtime verification.
- `runtime-summary.json` and `runtime-lock.log` — lock serialization evidence.
- `commands.txt` — command shapes used.
- `fleet45-comparison-excerpts.txt` — fleet45 snippets used only for regression comparison.
- `generate-evidence.py` — initial extraction/generation helper; final post-processed verdicts are in `result.json`/`defects.json`.
