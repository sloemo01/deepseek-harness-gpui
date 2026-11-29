# fleet51 lane attachment-picker-chips — central 43a8b500 revalidation

Candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` (direct central `gpui-rust-rewrite`).
Oracle: `/Users/devin/repos/deepseek-harness` (TS/React) at HEAD 4b399c39.
Method: exact-candidate static extraction (`git show 43a8b500:path` into /tmp/dsh51-apc-src) + mechanical oracle comparison. Runtime blocked (shared lock continuously owned; see runtime-verification.json). Binaries verified fresh by sha256 but never launched.

## Headline

The composer attachment subsystem was **fully rewritten** since fleet45/central028: `pick_composer_files`/`add_composer_draft_files`/`create_drafts` are gone; `intake_composer_paths` (drag-drop only), reqwest-based `upload_composer_path`, host-event progress/settled plumbing, and a real echo-admission path now exist. Of the 13 fleet45 defects: **4 fixed (APC-003, 004, 006, 013), 9 open** (several changed shape). Open defect count including changed-shape ones: 9 of the original set plus no brand-new independent defects beyond what is folded into APC-005/APC-010 notes. Total tracked open items: 9 (APC-001, 002, 005, 007, 008, 009, 010, 011, 012).

## Fixed since fleet45

- **APC-003 fixed** — subagent images inline: `inline = media.is_some() && !ordinary_session` at main.rs:13310 exactly mirrors oracle `ordinary = subagent === null` (apply.ts:527).
- **APC-004 fixed** — upload-state wake: `start_host_listener` (main.rs:6633-6656) drains the event channel every 50ms on the UI executor and calls `cx.notify()` after applying `composer-attachment/progress`/`settled` (main.rs:7327-7372). Chips repaint without unrelated invalidation.
- **APC-006 fixed** — no silent inline fallback: prompt parts filter `attachment.ready()` (main.rs:13447-13449); owner admission independently refuses while `composer_uploads_pending()` (main.rs:13562-13570).
- **APC-013 fixed** — non-continuable subagent refusal: early return with localized `attachment.dropBlocked` before any admission (main.rs:13235-13249).

## Residual / changed defects (open)

- **APC-001 (major, residual)** — non-image files upload as chips instead of `@/path` reference mentions; no reference branch exists; directories are silently swallowed by `if path.is_dir() { continue; }` (main.rs:13299-13301) with zero feedback — oracle makes them folder mentions (apply.ts:508-524).
- **APC-002 (major, changed shape)** — the File slash row and native picker **no longer exist at all**. Menu rows come only from host `commands/list` + skills merge (main.rs:12215, 19130); the oracle file row is a client-side commandUi contribution (apply.ts:302-311) that never reaches the host catalog. No `prompt_for_path`/rfd/dialog API appears anywhere in main.rs. Dead ordering/section code for a `file` row remains (main.rs:12945, 12970). Intake is drag-drop-only.
- **APC-005 (major, residual+)** — no operation-token guard on progress/settled events (id-only correlation, main.rs:7330-7372) **and no cancellation at all**: `upload_composer_path` passes `None` as the cancellation token (main.rs:~1542-1556); removal/retry leaves the old reqwest upload running to completion, so stale events are guaranteed possible and clobber retry state.
- **APC-007 (medium, partially fixed)** — echo registration now precedes serialization and `on_accept` exists (main.rs:13598-13620), but `on_retire: None` (main.rs:1762), no `nextPaint` ordering, no settlement lifecycle; admission just clears ready chips.
- **APC-008 (major, unchanged)** — `prompt_denied: false, cancel_denied: false` still hardcoded (main.rs:19076-19077).
- **APC-009 (minor, latent)** — localized-label list (main.rs:12927-12931) and glyph match still omit `file`; moot while the row cannot appear.
- **APC-010 (minor→major-ish, residual+)** — refusal UI still hover-only (u146a/view.rs:705-712), and refusals are **never populated**: `projection.refusal = None` hardcoded for every chip (main.rs:13496); failure strings never reach the chip; every failure is `retryable: true` (main.rs:1468) even permanent host refusals.
- **APC-011 (minor, unchanged)** — lightbox focuses the container, no close-control focus/Tab trap (u146a/view.rs:319-323); Escape/backdrop/restore do work.
- **APC-012 (major, changed shape)** — remote-access gating removed entirely: `upload_denied`/`file_intake_available` now derive only from session presence and subagent continuability (main.rs:19078-19079). Neither global nor Session-scope `fileUploads/upload` is consulted — over-permissive now instead of over-restrictive.

## Additional observations

- Errored (failed, not uploading) rows count as `composer_uploads_pending` (main.rs:13437-13445), so submission is blocked with `file.stillUploading` copy even though nothing is uploading — misleading copy; oracle behavior blocks at sendSession with an accurate error instead.
- Clipboard-image paste intake does not exist anywhere in the candidate (no paste path in main.rs; u119c editor has no image paste emission). Cross-lane overlap with composer-submit-draft-paste.
- Image media type detection is by file extension only (`composer_image_media_type`, main.rs:1497-1507); oracle uses the browser MIME type.
- `AttachmentEvent::Remove`/`Retry` chip affordances do exist and wire to owner methods (main.rs:5157-5158); removal mid-upload does not cancel (folded into APC-005).

## Runtime status

Binaries match the fleet51 manifest exactly (sha256 verified 2026-11-29T09:29:49Z, build 09:24:01Z, exit 0). GUI interaction not performed: `/tmp/dsh51-runtime-lock` was owned by lane workspace-ownership-race (pid 80534) at check time; never stolen, no process launched. All findings are exact-candidate static evidence with oracle file/line references.
