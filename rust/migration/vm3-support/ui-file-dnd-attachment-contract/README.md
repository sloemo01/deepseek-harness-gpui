# UI file drag/drop, attachment, directory-picker, and workspace-file parity contract

Lane: `ui-file-dnd-attachment-contract`  
Oracle root: `/Users/devin/repos/deepseek-harness`  
GPUI target checkout observed read-only: `/Users/devin/repos/deepseek-harness-gpui`

This is an extraction contract for implementers, not implementation code. Every behavioral statement in `attachment-file-contract.json` cites oracle source, tests, or package documentation. Statements below are verified oracle facts unless explicitly labelled inference. No behavioral statement is a guess.

## Artifacts

- `attachment-file-contract.json` — 43 normative requirements with exact source citations.
- `file-type-map.csv` — 273 rows generated from the oracle type maps, including exact filename, prefix, suffix, extension, and fallback rules.
- `validate_contract.py` — self-contained consistency checker. It validates JSON shape, citation paths/line ranges against the oracle checkout, CSV uniqueness, and expected minimum coverage.

## Highest-risk parity behavior

### 1. File entry is not one path

Files can enter through:

1. hidden native `<input type="file" multiple>`;
2. editor paste;
3. document-level paste routing;
4. external document drag/drop;
5. internal application image drag/drop using token `application/x-dsh-file`.

All five converge on composer intake but preserve different metadata. Paste/drop use `webkitGetAsEntry` to identify directories. The native picker does not. Document paste chooses at most one accepting composer, preferring the most recently focused composer and then main; editable controls keep their paste. File drag events are document-wide, use nested drag-depth counting, and suppress the default only for participating transfers. Source: `packages/client/ui-conversation/src/client/input/file-intake.ts`; `packages/client/ui-attachment/src/client/drop-events.ts`.

### 2. Desktop path references change generic-file behavior

The desktop-only `__DSH_HOST_PATHS__` bridge is semantic, not just platform plumbing. On Desktop, a non-image file or directory with an absolute host path becomes a file-mention chip and is not uploaded. Browsers have no bridge, so generic files upload. Images always enter image upload flow, even with a path. Directory entries without bridge support are rejected; directory entries with bridge but no path produce `attachment.pathUnavailable`. Source: `packages/client/ui-conversation/src/client/apply.ts:98-111,498-538`.

### 3. Image/generic split is MIME-only

Only exact browser MIME values `image/png`, `image/jpeg`, `image/webp`, and `image/gif` become image drafts. Everything else is generic. Extension does not override intake type. Source: `packages/client/ui-conversation/src/client/service.ts:630-649`; wire union in `packages/attachment/attachment/src/types.ts:7-8`.

### 4. Upload lifecycle is receipt-based

Generic files and ordinary-session images upload immediately. Subagent-continuation images remain inline until send. Upload state is exactly `uploading` / `ready` / `error`; error can carry Host `reason`. Generic files cannot send without a ready receipt. Uploaded images serialize as receipt-backed file parts; non-uploaded images encode inline base64. Removal aborts upload and revokes previews but does not claim to delete already stored Host objects. Source: `packages/client/ui-conversation/src/client/service.ts:335-365,382-446,504-530,239-320`.

Default local host image admission limits are host configuration values, not UI constants: 50 MiB per source image, 20 images per prompt, 200 MiB aggregate, 64,000,000 pixels, and 65,535 max side; media types are the same four MIME values. Source: `packages/attachment/attachment-local/src/index.ts:34-49,161-168,194-201`.

### 5. Uploads and rendering are separate contracts

Attachment visuals must not be simplified to “image or file”. Important states include:

- image upload in progress (`aria-busy`, bottom progress);
- ordinary upload failure (click thumbnail to retry);
- Host refusal with structured `reason` (warning thumbnail, refusal tooltip, no retry, removal only);
- ready image lightbox backed by the local object URL;
- generic ready card metadata (`TXT · 16B`-style uppercase extension plus formatted bytes);
- generic error card whose body is retry while close/remove remains separate.

The draft rail is horizontal, non-wrapping, one pick order, 64px high, with hidden scrollbars and edge paging arrows. Vertical wheel input is consumed as horizontal scrolling; new additions reveal at the end without jumping an existing mounted rail. Source: `packages/client/ui-attachment/src/client/ComposerAttachments.tsx`; `FileCard.tsx`; `AttachmentRail.tsx`; `DropOverlay.tsx`.

### 6. Host refusal copy is structured

Copy depends on `details.reason`, including `FILE_NOT_STAGED`, pixel/dimension/type/count/byte/aggregate reasons. Unknown actionable failures fall back to a message carrying the reason code. Do not flatten all failures into one upload-failed label. Source: `packages/client/ui-conversation/src/client/image-labels.ts:17-59`; localized strings at `packages/client/ui-conversation/src/client/locales.ts:444-477`.

### 7. Outgoing image drag is different from incoming file drop

History images prepare export resources speculatively. Preparation failure is quiet until an actual dragstart. Browser exports write `DownloadURL` plus `application/x-dsh-file`; Desktop can borrow authorized original resources or copy bytes into native drag. The click following a drag is swallowed so it does not open the lightbox. Filename normalization is shared with save/download and is byte-aware (255-byte filename, 32-byte extension tail, platform-reserved names/chars). Source: `packages/client/ui-primitives/src/image-drag.ts:9-84`; `packages/client/ui-file-drag/src/client/transfers.ts:19-155`; `packages/util/file-drag/src/index.ts:43-76`.

### 8. Directory picker has two occupants behind one owner seam

The owner seam is `DirectoryFlowOwnerProps` with `open`, `busy`, `onPicked`, `onCancel`, `onError`; exactly three holes use it: conversation hero, sidebar workspaces, workspace picker factory. Native flow is renderless, one launch per rising `open` edge, and cannot cancel an already-open native chooser. Browse flow is a real modal application browser with substantial interaction behavior (Miller columns, drafts, scans, aborts, hidden files, new folder, truncation). Browse errors remain inside dialog alert surfaces and never become owner `onError`. Sources: `packages/client/ui-workspace/src/client/contract/slots.ts:75-91,145-158,251-269`; `packages/client/ui-directory-picker-native/src/client/flow.ts:17-65`; `packages/client/ui-directory-picker-browse/src/client/DirectoryBrowser.tsx`.

Important browse timing constants: slow-scan indicator after 300ms, parent-leg wait 200ms, draft-directory scan debounce 250ms. Do not hard-code faster GPUI transitions.

### 9. Workspace files are not just a tree

The tree list contract includes per-pane expansion/scroll/query state, lazy listing, directory-before-file natural case-insensitive sorting, explicit loading/failure/empty/hidden-only/truncated rows, host-wide abortable search, hidden/exclusion settings, and context-menu targets. A file row opens a resource URL shaped `dsh-resource://file/session/<sessionId>/<encoded absolute path>`. Unopenable file rows are dimmed inactive rather than silently unclickable. Sources: `packages/client/ui-sidebar-files/README.md:50-85`; `FileNavigator.tsx`; `FileTree.tsx`.

### 10. Type icons are a closed taxonomy with precedence

`file-type-map.csv` is the extracted machine-readable map. Precedence is detailed code filename/prefix/suffix/context/extension rules, then markdown special filenames, then traditional extensions, then `other`. Matching is case-insensitive. Decorative glyphs do not own accessible names. Colors are part of presentation mapping; the README for primitives describes the icon system. Source: `packages/client/ui-primitives/src/FileTypeIcon.tsx`; `code-file-types.ts`; generated CSV in this directory.

## GPUI implementation touchpoints (read-only observation, not parity proof)

The target checkout already contains migration crate shells/units with the same broad ownership names, including:

- `rust/crates/client/ui-attachment` unit `u146a`
- `rust/crates/client/ui-conversation` units `u117a` through `u125b`
- `rust/crates/client/ui-file-drag` unit `u168a`
- `rust/crates/client/ui-file-actions` unit `u166a`
- `rust/crates/client/ui-sidebar-files` units `u162a-u162c`
- `rust/crates/client/ui-directory-picker-native` unit `u134c`
- `rust/crates/client/ui-directory-picker-browse` unit `u145b`
- `rust/crates/client/ui-open-in-app` unit `u169a`
- multiple `rust/crates/client/ui-primitives` units

Their `lib.rs` files describe the migration compatibility layout. This observation is evidence of where implementers may map behavior, not evidence that any requirement is implemented.

## Known extraction gaps

1. This lane captures behavior and critical geometry, not every CSS declaration. Pixel-perfect visual parity still needs the visual/token lanes or screenshot comparison.
2. Browser-specific primitives (`File`, object URLs, XHR upload progress, DOM drag data transfer) have no oracle-defined GPUI equivalent. Implementers must design platform equivalents while preserving externally visible behavior and state transitions.
3. The CSV is generated from the TypeScript object literals. It preserves rows and precedence categories, but GPUI implementers must encode the precedence algorithm itself.

## Validation

From this directory, run:

```sh
python3 validate_contract.py
```

No builds or repository mutations are needed.
