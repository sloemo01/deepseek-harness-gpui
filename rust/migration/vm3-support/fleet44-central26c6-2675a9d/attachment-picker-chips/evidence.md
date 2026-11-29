# fleet44 lane: attachment-picker-chips

Verdict: **fail** at exact candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`.

The candidate is no longer the fleet40 “no picker/no chips” state: a native file picker, a synthetic leading-slash file row, composer chip projection, retry/remove wiring, upload rows, image preview, and submission admission code are now present. The lane still fails exact oracle parity. Eleven defects are recorded in `defects.json`; the compact surface matrix is in `pass-fail-matrix.json`.

## Exact inputs and freshness

- Rust/GPUI candidate commit: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`
- Candidate committer date: `2026-11-28T21:19:30-08:00`
- Candidate subject: `Fix central26 integration compile validation`
- TypeScript oracle checkout used for comparison: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Static Rust evidence was extracted with `git show 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1:path`; the mutable parent checkout was not used as product evidence.
- Runtime manifest: `/Users/devin/dsh-fleet44-runtime/build-manifest.json`
- Manifest `built_at`: `2026-11-29T05:19:43.209565+00:00`
- `dsh` sha256: `a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53`, size `59587392`
- `dsh-gpui` sha256: `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8`, size `57649424`
- Both hashes and sizes matched the manifest in `logs/static-scan.txt` before any launch attempt.

## Runtime serialization status

Runtime launch was not assumed from stale state. A serialized launch controller (`runtime_control.py`) was prepared to verify the manifest, acquire `/tmp/dsh44-runtime-lock` by `mkdir`, write lane owner/pid, launch only `/Users/devin/dsh-fleet44-runtime/dsh-gpui`, capture timestamped screenshots/logs/session JSON, kill the process group, remove the lock, and delete `/tmp/dsh44-attachment-picker-chips-runtime`.

The runtime lock remained owned by other lanes throughout 582 serialized acquisition attempts from `2026-11-29T05:34:09Z` through `2026-11-29T05:38:38Z`; see `runtime-status.json` and `logs/runtime-lock-attempts.log`. No `dsh`/`dsh-gpui` process was launched by this lane, no screenshots were captured, no other lane's lock was stolen or removed, and `/tmp/dsh44-attachment-picker-chips-runtime` does not exist. Static evidence alone is sufficient for the fail verdict because the defects below are unconditional source-level divergences.

## fleet40 overlap inventory

### Fixed or materially changed since fleet40

1. **Basic picker existence:** fixed. `pick_composer_files` uses `cx.prompt_for_paths` with `files: true`, `directories: false`, `multiple: true` (`rust/apps/dsh-gpui/src/main.rs:11896-11940`), and the leading command special case invokes it (`main.rs:12356-12358`).
2. **Basic chip rail mounting:** fixed for ordinary composer sessions. `AttachmentView` is constructed and subscribed at `main.rs:5066-5085`, projected at `main.rs:18480-18618`, and supplied to `InputBarSlot::Attachments` at `main.rs:18990-18993`.
3. **Basic retry/remove wiring:** fixed. Rail retry/remove events are subscribed at `main.rs:5076-5084` and call `retry_composer_upload`/`remove_composer_attachment` at `main.rs:11943-11962`.
4. **Basic upload outcome projection:** materially fixed. Upload rows are projected into attachment chip states and `draft_uploads_pending` mirrors the oracle send-gate derivation (`rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:425-437`).
5. **fleet40 paste-drop D5 static indeterminate progress:** fixed. Unknown-total progress uses an animated traveling indeterminate bar (`rust/crates/client/ui-attachment/src/units/u146a/view.rs:1183-1197`).
6. **fleet40's broad “no picker/no upload/no chips” conclusion:** stale as a whole. It must not be copied; the current failures are narrower exact-parity failures.

### Residual fleet40 defects still present in changed form

1. Upload progress operation identity is still missing (`APC-005`, fleet40 upload-gates UPG-4 residual).
2. Non-ready image upload admission still falls back inline (`APC-006`, fleet40 upload-gates UPG-3 residual).
3. Echo/admission retirement and ownership remain incomplete (`APC-007`, fleet40 upload-gates UPG-5 residual/changed).
4. Shared/free prompt/cancel access is still not projected, though upload access is now live-refreshed (`APC-008`, partial residual).
5. Refusal explanation click/tap pinning remains absent (`APC-010`, fleet40 paste-drop D6 residual).

### New or re-scoped candidate defects

The desktop-oracle path classification, synthetic file-row availability/presentation, subagent image admission mode, and upload-state UI wake behavior are new or re-scoped findings caused/exposed by the new integration (`APC-001` through `APC-004`, `APC-009`). In particular, fleet40's expectation that every picked file should upload was itself stale for desktop pathful non-image files: the oracle inserts `@/path` references for those files.

## Defect summary

| id | severity | classification | short finding |
|---|---:|---|---|
| APC-001 | major | new/changed | Picked pathful non-image files are uploaded as chips instead of inserted as `@/path` file references. |
| APC-002 | major | residual/changed | Synthetic File row is always offered and its action bypasses oracle picker availability. |
| APC-003 | major | new | Continuable-subagent images are forced through upload because `create_drafts(..., true)` is hard-coded. |
| APC-004 | major | new | Upload-store changes do not wake GPUI rendering; picked-file uploads use known-total Blob progress, so determinate/ready/error chip states can remain stale. |
| APC-005 | major | residual | Stale progress events from superseded uploads can overwrite retry state. |
| APC-006 | medium | residual | Non-ready image upload rows silently fall back to inline image prompt content. |
| APC-007 | major | residual/changed | Echo/admission lacks oracle paint ordering, `onRetire` settlement, and transcript attachment ownership handoff. |
| APC-008 | major | residual/partial | Prompt/cancel access denial is hard-coded false even though upload access is refreshed. |
| APC-009 | minor | new exact-UI | File row lacks oracle localized label, paperclip icon, and Add-section metadata. |
| APC-010 | minor | residual | Refusal explanations are hover-only, not click/tap-pinnable. |
| APC-011 | minor | new exact-UI | Preview lightbox focuses the container and lacks the oracle close-control focus/Tab trap. |

Full machine-readable reproduction steps and references are in `defects.json`.

## Mechanical oracle comparison highlights

### Picker and file classification

Oracle: desktop `hostPathBridge` exposes picked-file paths (`apps/desktop/tests/preload-app.spec.ts:127-134`). In intake, a non-image file with a nonempty path becomes a reference insertion using `formatFileMention`; only pathless files and images enter the upload draft array (`packages/client/ui-conversation/src/client/apply.ts:506-528`).

Candidate: `pick_composer_files` reads every picked path with `std::fs::read`, creates `DraftFile` values, and `add_composer_draft_files` creates upload drafts. There is no path-mention branch (`main.rs:11896-11940`, `main.rs:11841-11893`). This is APC-001.

### File row availability and presentation

Oracle: the file command contribution has localized label `input.file`, `IconPaperclipOutlineRegular`, and `available: session => inputHub.canPickFiles(session.sessionId)` (`apply.ts:304-310`). The command service filters unavailable contributions (`ui-commands/service.ts:238-240`). Picker availability is bound to `canAcceptDrop` (`view-binding.ts:114-117`; `InputBar.tsx:247-250,277`).

Candidate: a synthetic `file` row is inserted unconditionally at leading position when the host command list lacks one (`main.rs:12887-12898`). The special action only replaces the span and calls the picker (`main.rs:12356-12358`); the picker itself checks only upload denial/controller presence (`main.rs:11896-11900`). Label and glyph lookup tables omit `file` (`main.rs:12907-12925`, `main.rs:13018-13025`). These are APC-002 and APC-009.

### Chip rail, preview, removal, retry

The candidate now implements the basic surfaces:

- attachment view construction and event subscription: `main.rs:5066-5085`;
- projection into `InputBarSlot::Attachments`: `main.rs:18990-18993`;
- remove: `main.rs:11943-11951`;
- retry: `main.rs:11953-11962`;
- basic preview opener-focus restoration: `ui-attachment/view.rs:313-336` (but not oracle close-control focus/Tab trapping; APC-011);
- preview rendering with backdrop click, Escape, and close control: `ui-attachment/view.rs:1366-1445`;
- scroll-edge paging and reveal-end behavior: `ui-attachment/view.rs:1231-1347`.

These basic surfaces are static passes, but live upload-state invalidation is defective (APC-004), retry state can be contaminated by stale operations (APC-005), refusal pinning is absent (APC-010), and modal keyboard focus is not exact (APC-011).

### Upload admission and lifecycle

Oracle upload admission requires any existing image/file upload row to be ready (`service.ts:251-264`); only an image with no row is intentionally inline. Oracle `sendSession` registers local echo before serialization, waits one paint, then serializes, and uses `onRetire` settlement to seed admitted image previews/release ownership (`service.ts:285-319`, `service.ts:590-617`).

Candidate `composer_prompt_parts` falls back to inline image encoding whenever `ready_receipt` is absent, even if an upload row exists but is uploading/error (`main.rs:2004-2035`). Submission prepares content before echo registration, passes `on_retire: None` (`main.rs:1884-1890`), and merely removes admitted draft ids (`main.rs:13324-13329`). These are APC-006 and APC-007.

### Shared/free exact states

Oracle `InputBar` reads `session/prompt`, `session/cancel`, and `fileUploads/upload` access answers (`InputBar.tsx:60-66`). Candidate upload access is refreshed (`main.rs:11750-11760`) but prompt/cancel are hard-coded `false` in `InputBarFacts` (`main.rs:18881-18885`). This is APC-008.

## Pass/fail matrix

See `pass-fail-matrix.json`. Important passes are narrow and mostly static; they do not overcome the major behavioral failures above.

## Artifact inventory

- `defects.json` — machine-readable defect list with reproduction steps, oracle/candidate refs, fleet40 overlap classification.
- `pass-fail-matrix.json` — machine-readable surface matrix.
- `result.json` — lane verdict and counts.
- `commands.txt` — principal exact commands.
- `logs/static-scan.txt` — commit, oracle, binary hash/mtime, integration scan.
- `logs/rust-*.txt` — exact candidate excerpts extracted with `git show`.
- `logs/oracle-*.txt` — TypeScript oracle excerpts with line numbers.
- `runtime_control.py`, `macgui.py`, `seed-settings.json` — small validation helpers.
- `runtime-preflight.json`, `runtime-state.json`, `runtime-actions.jsonl`, `logs/runtime-lock-attempts.log`, screenshots — present only if/where runtime launch was actually acquired; no runtime binaries or large runtime state are copied here.
