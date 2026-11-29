# fleet44 lane upload-gates-retry-residual — evidence

Candidate: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (central26c6 integration).
Oracle: `/Users/devin/repos/deepseek-harness` @ `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
Prior baseline: fleet40-b94d86436/upload-gates-retry (6 defects UPG-1..UPG-6). All line numbers below are exact at the candidate commit via `git show`.

## Runtime freshness / serialization

- build-manifest.json present, candidate_commit matches exactly, built_at 2026-11-29T05:19:43Z.
- sha256 verified at 05:21:35Z: dsh-gpui da3cb785…88f8, dsh a37345d3…ce53 — both match the manifest.
- `/tmp/dsh44-runtime-lock` held continuously by lane `commands-goal-plan-permission-residual` (pid 9394, acquired 05:20:15Z) during this lane's window; `mkdir` probe at 05:23:01Z failed. Lock never stolen; no GUI process launched; no other lane's evidence used. Static evidence below is exact-commit and self-sufficient for every classification.

## FIXED since fleet40 (wave26/central26c6 rewired the composer)

**UPG-1 (critical, composer upload intake/rail/send gate/retry) — FIXED (static).**
The fleet40 hard-coded facts are gone. At candidate:
- main.rs:18846 `attachment_count: attachments.len()` (real), 18883 `upload_denied: self.composer_upload_denied` (real), 18884 `file_intake_available: session_present && controller.is_some()`, 18885 `uploads_pending` computed by `input_bar::draft_uploads_pending` (main.rs:18636-18639), 18886 `uploads_held_text` via the oracle-mirroring helper (input_bar.rs:451-468).
- Attachment rail exists: main.rs:18544-18603 projects image/file cards into `AttachmentView`; render slot arm `InputBarSlot::Attachments` at main.rs:18990; picker (main.rs:11896-11939), paste/drop (`InputBarEvent::ExternalFiles`/`PasteFiles`, main.rs:4847-4857), `/file` command intake (main.rs:12356-12359).
- Retry/remove wired: main.rs:5076-5084 `RailAttachmentEvent::Retry/Remove` -> `retry_composer_upload` (11953-11964) / `remove_composer_attachment` (11943-11951); service retry is error-state-only (service.rs:546-563), matching oracle service.ts:360-365.
- Send gate: input_bar.rs:484-506 `enter_submission_effect` returns `UploadsHeld` when `facts.uploads_pending`; `draft_uploads_pending` (input_bar.rs:425-437) mirrors oracle InputBar.tsx:99-104 exactly (files need ready; images with any upload row need ready; uploadless images inline). `UploadsHeld` surfaces the oracle copy (main.rs:4891-4897).
- Prompt wire content now carries attachments: `composer_prompt_parts` (main.rs:1955-2046) emits File receipt parts / inline image parts + text, and `begin_text_submission` registers the local echo with `PendingSubmissionAttachment`s (main.rs:1872-1897).
- Bounded concurrency, queue, cancellation-token supersession on replace: service.rs:704-798 (`begin_file_upload` aborts the previous operation for the same attachment id, main pump spawns within `max_concurrent_file_uploads`).

**UPG-2 partially FIXED**: `fileUploads/upload` access is now live — main.rs:11753-11756 `refresh_composer_access` reads `remote_access_state.global("fileUploads/upload")` and composer upload denial follows it (11842, 11898, 18573, 18883). The prompt/cancel half remains residual (see D1).

## RESIDUAL defects (fleet40 overlap)

### D1 = fleet40 UPG-2 residual half — session/prompt + session/cancel access hardcoded (major)
main.rs:18881-18882 `prompt_denied: false, cancel_denied: false` are still constants. Oracle InputBar.tsx:62-64 reads `useAccess('session/prompt')`/`useAccess('session/cancel')` and withholds Send/Stop (`show_primary` input_bar.rs:240-244 consumes the facts, so the unit is correct — only the shell feed is constant). A viewer/denied principal still sees Send and Stop. Repro: project a denied `session/prompt` answer for the active principal; oracle hides Send; GPUI still renders it.

### D2 = fleet40 UPG-3 residual — non-ready image upload states silently inline at service level (major, mitigated)
service.rs:483-495: image drafts use `ready_receipt` and otherwise fall through to `encode_image` inline. Same pattern copied into the product shell at main.rs:2004-2030. Oracle service.ts:252-264 `uploadFor` throws `one or more files have not finished uploading` for ANY present non-ready upload row. The UI gate (uploads_pending) normally prevents reaching this, but the service-level enforcement the oracle relies on is absent: any path that reaches `send_session`/`composer_prompt_parts` while an image upload is uploading/failed sends bytes inline instead of rejecting. (The oracle treats this as a defense-in-depth service contract, not only a UI gate.)

### D3 = fleet40 UPG-3/UPG-4 residual — stale progress token gap (major)
service.rs:827-839: the progress closure checks only `uploads.contains_key(&progress_id)` — no identity check against the current operation token. Scenario: upload A in flight -> user retries -> new operation inserts fresh `Uploading{loaded:0}` -> a late progress callback from the aborted A overwrites the new row with stale byte counts. Final settlement is correctly token-guarded (service.rs:803-811 `same_token`, 877-883 `still_current`), but progress is not — exactly the oracle-divergent gap fleet40 flagged (oracle service.ts:394-396 drops progress unless the callback belongs to the current AbortController).

### D4 = fleet40 UPG-5 residual-but-mitigated — no echo-retirement ownership transaction (minor-major)
Oracle service.ts:285-319 keeps attachment ownership until the echo retires: `onRetire` settles observed echoes and releases on unobserved retirement after acceptance. Rust `begin_text_submission` passes `on_retire: None` (main.rs:1889) and the shell releases draft attachments immediately upon admission (main.rs:13322-13326 `remove_composer_attachment` per id). Acceptance racing itself is now implemented well (main.rs:13242-13320: on_accept channel vs prompt completion `tokio::select!`, generation guard). The residual gap: attachment/upload rows do not survive until echo retirement, so the oracle's observed/unobserved settlement distinction (including the retired-unobserved release ordering) has no counterpart. User-visible impact is narrow because admission implies host receipt consumption, but it is not oracle parity.

### D5 = fleet40 UPG-6 residual-but-mitigated — disposal not quiescent (minor)
service.rs:687-702 `dispose()` aborts tokens, drains operations/queue, and clears state synchronously without awaiting spawned upload tasks. Mitigation present at candidate: drained operations make `still_current` false for late completions and cleared `file_uploads` makes late progress a no-op, so post-dispose writes are practically unreachable. Oracle service.ts:194-205 awaits pending operations before clearing; Rust has no equivalent quiescence guarantee (a strict parity gap, low user-visible risk).

## NEW defects at candidate (introduced by the wiring itself)

### D6 NEW — images in continuable subagent sessions are staged as uploads instead of inline (major)
main.rs:11890 `controller.create_drafts(&session_id, &files, true)` hard-codes `upload_images=true`. Oracle apply.ts:527-528: `ordinary = subagent === null`; image drafts upload only for ordinary sessions — a continuable subagent's images travel inline (service.ts:332 comment: "a subagent continuation does not"). Consequence: in a continuable subagent session, picking an image starts an upload the Host will refuse (`subagent/attachment-invalid`); the error row then holds the send gate (input_bar.rs:432-434 counts error as non-ready), so the user cannot send the image at all without removing it. Repro: open a continuable subagent session, paste/pick one PNG. Oracle: inline image draft, sendable. GPUI: upload card that fails and blocks Send.

### D7 NEW — non-continuable subagent intake not refused; `/file` picker bypasses intake gates (major)
Oracle InputBar.tsx:248-249 refuses intake entirely when `subagent !== null && !continuable` (and when locked/machineBusy). Rust `add_composer_draft_files` (main.rs:11841-11844) gates only on `composer_upload_denied`; `intake_rejection` receives `continuable_child=false` for non-continuable subagents, which *disables* the child-batch check instead of refusing intake. Drop gestures are correctly gated inside the unit (`can_accept_drop` input_bar.rs:246-250 includes `(!facts.subagent || facts.continuable_subagent)`), but the `/file` command path (main.rs:12356-12359 -> `pick_composer_files` 11896-11901, gated only on upload_denied/controller presence) bypasses subagent/locked/busy gating entirely. Repro: open a one-shot subagent session, type `/file`, pick a text file. Oracle: no intake affordance at all. GPUI: file attachment staged and uploaded.

## Verified still-passing surfaces (fleet40 pass-static, re-verified at candidate)

- file-upload host crate: exact-Session receipt ownership (`SessionKey` u167a/host.rs:31-46), binding rollback type (:190-193), subagent refusal facade (:39), staged-file tables keyed by exact Session (:165).
- file-upload http crate: POST/405+allow (u167a/http.rs:80-84), octet-stream/415 (:93-94), sessionId/400 (:104-105), no-store (:167).
- cross-session draft movement: u121a/apply.rs:464-501 move-after-accept with rebind; service rebind drops image uploads for non-ordinary targets.
- command execution path serializes draft attachments for `submittedAttachments` (main.rs:12180-12240), releases composer ids only on success (12242).

## Pass/fail matrix summary

| surface | fleet40 | fleet44 |
|---|---|---|
| composer intake/rail/send gate/retry wiring (UPG-1) | fail | FIXED (static pass) |
| upload access behavior | fail | FIXED (global fileUploads/upload live) |
| prompt/cancel access behavior | fail | residual D1 |
| image non-ready service rejection | fail | residual D2 |
| stale retry progress token | fail | residual D3 |
| acceptance/retirement ownership | fail | partial: acceptance fixed, retirement residual D4 |
| disposal quiescence | fail | residual-mitigated D5 |
| subagent image inline semantics | n/a | NEW D6 |
| non-continuable subagent/picker intake gates | n/a | NEW D7 |
| low-level host/http upload gates | pass-static | pass-static |
| cross-session draft movement | pass-static | pass-static |
