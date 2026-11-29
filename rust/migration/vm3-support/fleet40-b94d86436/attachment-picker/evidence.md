# attachment-picker validation evidence

Lane: `attachment-picker`  
Central commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (`origin/gpui-rust-rewrite`)  
Result: **FAIL — static parity proof; runtime not launched**

## Freshness and scope

- Static Rust evidence was read with `git show b94d86436aaa20a324f00ddacd43788c1bc2ffb0:...`; the parent checkout itself is stale (`57a22bc1c9747bb065bf72aa8a7435697f503641`) and was not switched or modified.
- TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Central commit metadata: committer date `2026-11-28T19:33:28-08:00`, subject `docs: update README progress — tool execution, plugin registry matrix, right-sidebar contents, validation results`.
- `/Users/devin/dsh-fleet40-runtime/build-manifest.json` did not exist at `2026-11-29T03:36:35Z`, `03:42:42Z`, or `03:45:28Z`; `/Users/devin/dsh-fleet40-runtime` itself was absent at the first check. No binary was launched and no screenshot was taken. `binary_built_at` is therefore empty.
- No product source was edited, committed, pushed, or deleted. No UI lock was acquired because no GUI was driven.

## Exact commands

The commands and captured outputs are in `logs/`:

```sh
git -C /Users/devin/repos/deepseek-harness-gpui cat-file -t b94d86436aaa20a324f00ddacd43788c1bc2ffb0
git -C /Users/devin/repos/deepseek-harness-gpui show -s --format='commit=%H%ncommitter_date=%cI%nsubject=%s' b94d86436aaa20a324f00ddacd43788c1bc2ffb0
git -C /Users/devin/repos/deepseek-harness-gpui show b94d86436aaa20a324f00ddacd43788c1bc2ffb0:rust/apps/dsh-gpui/src/main.rs
git -C /Users/devin/repos/deepseek-harness-gpui grep -n -E "AttachmentView|AttachmentEvent" b94d86436aaa20a324f00ddacd43788c1bc2ffb0 -- rust/crates rust/apps
git -C /Users/devin/repos/deepseek-harness-gpui grep -n -E "bind_file_picker|create_drafts|retry_file_upload\\(|release_draft_attachment\\(" b94d86436aaa20a324f00ddacd43788c1bc2ffb0 -- rust/apps/dsh-gpui/src rust/crates/client
git -C /Users/devin/repos/deepseek-harness-gpui grep -n "dsh-client-ui-attachment" b94d86436aaa20a324f00ddacd43788c1bc2ffb0 -- rust/apps/dsh-gpui/Cargo.toml rust/crates/client/ui-conversation/Cargo.toml
ls /Users/devin/dsh-fleet40-runtime/build-manifest.json
```

## Mechanical oracle comparison

| Surface | TypeScript/React oracle | Rust/GPUI central commit | Verdict |
|---|---|---|---|
| File command opens a picker | `packages/client/ui-conversation/src/client/apply.ts:302-310` registers client command `file` whose action runs `inputHub.pickFiles`; `InputBar.tsx:279-285` reads picked files and `298-301` binds the hidden input; `522-529` is the hidden `<input type="file" multiple>` | `rust/apps/dsh-gpui/src/main.rs:10069-10073` only fetches remote `commands/list`; `10150-10170` executes command text through `session.command`; `10243-10263` sends every no-input command, including a `file` row if one appears, to the backend instead of opening a picker. Mechanical grep finds no `bind_file_picker` in `rust/apps/dsh-gpui/src`. | **FAIL** |
| Picked-file intake creates draft attachments | `apply.ts:498-533` validates intake, calls `conversation.createDrafts`, and inserts the draft ids; `service.ts:335-351` creates image/file drafts and immediately uploads generic files | `main.rs:16431` hard-codes `attachment_count: 0`, `16461` `upload_denied: true`, `16462` `file_intake_available: false`, `16463` `uploads_pending: false`. No `create_drafts` call exists in the GPUI app. | **FAIL** |
| Attachment chip/rail presentation | `InputBar.tsx:471-483` renders `conversation.input.attachments` with attachments, upload states, remove and retry callbacks. `ComposerAttachments.tsx:69-85` renders generic files through `FileCard`; `FileCard.tsx:33-80` renders type glyph, name, extension+size/uploading/failure metadata, remove, retry, and progress. | `u119c/input_bar.rs:767-843` can render an attachment slot if the owner supplies one, but `main.rs:16543-16553` handles only Overlay, Permission, and stats; there is no `InputBarSlot::Attachments` branch. `dsh-client-ui-attachment` is absent from `rust/apps/dsh-gpui/Cargo.toml`, and grep finds `AttachmentView` only inside its own crate/README, never mounted by an application. | **FAIL** |
| Removal | `InputBar.tsx:475` routes removal; `apply.ts:539-541` removes the shell attachment and releases the draft; `service.ts:508-515` deletes the draft and aborts/drops upload state | The GPUI crate emits `AttachmentEvent::Remove` (`ui-attachment/u146a/view.rs:716`) but nothing outside the crate consumes/mounts it, and no GPUI-app call to `release_draft_attachment` exists. | **FAIL** |
| Image preview | `ComposerAttachments.tsx:125-134` opens a preview for a non-failed image and `159-166` renders `ImageLightbox`; removal closes/reconciles preview at `41-43` | `ui-attachment/u146a/view.rs:734-793` has a preview implementation, but the view is not linked/mounted in the GPUI app. | **FAIL** |
| Upload outcome | `service.ts:382-446` starts queued uploads, publishes progress, then ready receipt or error/refusal at `415-428`; `ComposerAttachments.tsx:75-84` maps file upload state to uploading/ready/error and retry; `90-153` does the equivalent for images | A partial upload controller exists at `ui-conversation/u119a/service.rs:511-565`, `629-645`, and `706-925`, but the GPUI app never calls it. Composer facts hard-code no pending uploads and no intake. No ready/error/refusal state can reach UI. | **FAIL** |

## Defects for follow-up lanes

### D1 — File picker action is absent/misrouted in the GPUI composer

**Evidence:** oracle `apply.ts:302-310`; Rust `main.rs:10069-10073`, `10150-10170`, `10243-10264`; negative grep in `logs/mechanical-integration-scan.txt` and `logs/consumer-scan-and-manifest-recheck.txt`.

**Reproduction:**

1. Launch the GPUI app and open/create a session.
2. Click the composer `+` button or type `/` and choose/activate the File row if the remote catalog exposes it.
3. Expected oracle behavior: the client action opens a file picker without submitting command text.
4. Actual central-commit behavior encoded in source: no picker is bound; a no-input command row is passed to `execute_command_line`, which calls `session.command("/file")`. Even if the row is absent, there is no other picker path.

### D2 — Composer attachment intake and state are hard-disabled

**Evidence:** `main.rs:16431` (`attachment_count: 0`), `16461-16463` (`upload_denied: true`, `file_intake_available: false`, `uploads_pending: false`). Oracle intake/upload creation is `apply.ts:498-533` and `service.ts:335-351`.

**Reproduction:** use any theoretically available picker/drop path to add `notes.pdf`. Expected: a draft attachment appears and generic file upload starts. Actual: the GPUI composer projects zero attachments and declares file intake unavailable regardless of session state.

### D3 — Attachment chip/rail/preview/removal UI is orphaned and never mounted

**Evidence:** `main.rs:16543-16553` omits an `InputBarSlot::Attachments` branch. `dsh-client-ui-attachment` is absent from `rust/apps/dsh-gpui/Cargo.toml` (`logs/rust-dsh-gpui-cargo.txt`). Repo-wide grep finds `AttachmentView` only in `ui-attachment` itself/README (`logs/consumer-scan-and-manifest-recheck.txt`). The crate README at `u146a/README.md:5` explicitly says the window owner must mount it and route retry/removal events back to the conversation owner; no such owner integration exists.

**Reproduction:** after any successful intake, expected oracle chip/rail is a 240×64 file card with type glyph/name/meta/remove control (`FileCard.tsx:41-80`) or image thumbnail with remove and preview (`ComposerAttachments.tsx:90-166`). Actual GPUI central commit renders no attachment slot content.

### D4 — Upload outcome state is implemented only as unreachable library code

**Evidence:** Rust upload lifecycle code exists at `ui-conversation/u119a/service.rs:511-565`, `629-645`, `706-925`, but mechanical grep shows only definitions/internal calls, no GPUI-app consumer. `main.rs:16463` hard-codes `uploads_pending: false`. Oracle outcome projection is `service.ts:382-446` and rendering is `ComposerAttachments.tsx:69-153`.

**Reproduction:** pick a non-image file and observe upload progress, ready extension+size metadata, or an error/retry/refusal state. Expected: live status transitions exactly as oracle. Actual: no upload can start from the GPUI composer, no upload store is projected, and retry/removal events have no consumer.

## Residual notes

- The orphan `ui-attachment` crate has substantial static parity work: file-card metadata (`u146a/mod.rs:552-568`), file chip layout/state (`u146a/view.rs:523-715`), and lightbox-like image preview (`u146a/view.rs:734-793`). This does **not** count as product parity because it is not linked or mounted.
- No visual screenshot comparison was possible: the fleet binary manifest did not exist, and using a stale/non-manifest binary would violate the freshness constraint. The failure is nevertheless unconditional from central-commit source, so the lane is **fail**, not blocked.

## Evidence files

- `logs/commit-and-freshness.txt`
- `logs/mechanical-integration-scan.txt`
- `logs/consumer-scan-and-manifest-recheck.txt`
- `logs/oracle-apply-excerpt.txt`
- `logs/oracle-inputbar-excerpt.txt`
- `logs/oracle-service-excerpt.txt`
- `logs/oracle-composer-attachments-excerpt.txt`
- `logs/oracle-filecard-excerpt.txt`
- `logs/rust-main-excerpt.txt`
- `logs/rust-inputbar-excerpt.txt`
- `logs/rust-service-excerpt.txt`
- `logs/rust-u146a-view-excerpt.txt`
- `logs/rust-u146a-readme.txt`
- `logs/rust-dsh-gpui-cargo.txt`
