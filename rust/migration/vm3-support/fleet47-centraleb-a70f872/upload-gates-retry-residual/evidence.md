# fleet47 upload-gates-retry-residual evidence

Lane: `upload-gates-retry-residual`  
Exact candidate: `a70f8725f89a66a9ba425bb05e98adaf4003fe28` (`devin/vm3-central6eebbc-ui-validation` / centraleb integration)  
Fleet45 baseline: `94dca89161d346718661593dcac0d0b06be36273`  
TypeScript oracle checkout read: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Result: **fail** — all seven fleet45 upload/retry/permission lifecycle defects remain residual at the exact fleet47 candidate. No additional focused upload-gates/retry/prompt-acceptance defect was found.

## Anti-staleness / mechanical revalidation

This is not copied from fleet45 conclusions. The exact candidate blobs were read with `git show a70f8725f89a66a9ba425bb05e98adaf4003fe28:path`; the mutable parent checkout was not used as source evidence and was not switched or edited.

Machine evidence in `static-mechanical-checks.json`:

- `service.rs`, `input_bar.rs`, `apply.rs`, `upload_host.rs`, and `upload_http.rs` are byte-identical between fleet45 and fleet47.
- `main.rs` changed by 376 insertions/159 deletions, primarily subagent panel/workspace-watch/visual parity wiring, but every focused upload/prompt lifecycle function compared byte-identical after extraction: `begin_text_submission`, `composer_prompt_parts`, `refresh_composer_access`, `ensure_composer_file_lifecycle`, `pump_composer_uploads`, `composer_attachments`, `composer_is_continuable_subagent`, `add_composer_draft_files`, `pick_composer_files`, `remove_composer_attachment`, `retry_composer_upload`, `submit_composer`, and `submit_composer_admission`.
- The focused fleet45-to-fleet47 diff (`excerpts/fleet45-to-fleet47-main.diff`) contains no `prompt_denied`, `cancel_denied`, `create_drafts`, `on_retire`, picker, retry, or composer-prompt-part edit.
- Exact shifted fleet47 needles include `prompt_denied:false`/`cancel_denied:false` at `main.rs:19198-19199`, `create_drafts(..., true)` at `main.rs:12324`, and `on_retire: None` at `main.rs:1902`.
- `oracle-mechanical-checks.json` records oracle hashes, line counts, and exact needle lines. Small exact source excerpts are under `excerpts/`; no binaries or runtime payload trees were copied.

## Runtime freshness, serialization, and smoke result

Manifest `/Users/devin/dsh-fleet47-runtime/build-manifest.json` is exact for candidate `a70f8725f89a66a9ba425bb05e98adaf4003fe28` and was verified before launch:

- manifest `built_at`: `2026-11-29T06:54:46.166035+00:00`
- `dsh` sha256 `7424dac1b4d90a583f3e3211997a5ab28d9a507092992d3a46a4037579c0cff0`, size 61,322,320, mtime `2026-11-29T06:54:45.939715Z`
- `dsh-gpui` sha256 `4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d`, size 59,187,744, mtime `2026-11-29T06:54:46.046031Z`
- verification time: `2026-11-29T06:57:58Z` for both binaries in `runtime-verify.txt`; the runtime script also verified `dsh-gpui` at `2026-11-29T06:57:00.139796Z` immediately before launch.

The lane acquired `/tmp/dsh47-runtime-lock` before launching, held it through GUI interaction, killed the process tree, removed `/tmp/dsh47-upload-gates-runtime`, and released the lock. It did not steal the lock. Runtime facts (`runtime-summary.json`, `logs/runtime-actions.jsonl`):

- launch: pid 23789 at `2026-11-29T06:57:00.140065Z`
- backend ready: `2026-11-29T06:57:00.492871Z`
- screenshots: `2026-11-29T06:57:02.374530Z`, `06:57:04.773993Z`, `06:57:06.247639Z`
- final `/file` composer screenshot: `screenshots/02-slash-file-composer.png`
- no panic in stderr; process remained alive through interaction and was then killed by the harness; temp runtime state was removed.

Runtime limitation: this smoke proves the exact fresh binary boots and the `/file` composer path is reachable in an ordinary new session. It does **not** by itself exercise a denied-principal projection, a continuable/non-continuable subagent picker, or a retry stale-progress race; those require controlled Host/session state. The exact static control-flow comparison below is the decisive evidence for those defects.

## Fixed surfaces re-verified at exact candidate

- Composer upload rail/retry wiring remains present: `main.rs:5244-5255` retry/remove events; `main.rs:12380-12399` remove/retry through the controller.
- Oracle-mirroring upload send gate remains present: `input_bar.rs:425-437` treats every non-ready upload row (including error) as pending for images and every missing/non-ready row as pending for files; `input_bar.rs:484-505` returns `UploadsHeld` before submit.
- `fileUploads/upload` access remains live: `main.rs:12191-12193` reads `remote_access_state.global("fileUploads/upload")`; `main.rs:19200` feeds the resulting fact.
- Prompt content carries attachments: `main.rs:1967-2040` resolves drafts and emits file receipt parts or image parts plus text.
- Acceptance race remains present: `main.rs:13678-13720` races an `on_accept` channel against prompt completion.
- Low-level upload host gates remain intact: exact `SessionKey` ownership (`upload_host.rs:31-46`), exact-session staged tables and rollback (`upload_host.rs:192-225`), image byte cap via `read_at_most` in the upload host, and subagent refusal `subagent/attachment-invalid` (`upload_host.rs:574-586`). Oracle counterparts are `packages/client/file-upload/src/index.ts:254-290`.
- Raw HTTP gates remain intact: POST-only 405 + `allow: POST` (`upload_http.rs:80-85`), octet-stream or 415 (`:87-95`), required `sessionId` or 400 (`:104-106`), and `cache-control:no-store` (`:167`). Oracle counterpart `packages/client/file-upload/src/http-route.ts:23-35,65-70`.
- Cross-session draft movement/rebind remains intact; `apply.rs` is byte-identical to fleet45.

## Residual defects

### D1 — prompt/cancel owner access is still hardcoded (major; residual)

Exact candidate `main.rs:19198-19199` still sets `prompt_denied: false` and `cancel_denied: false`. Oracle `InputBar.tsx:63-64` reads live access:

```ts
const promptDenied = useAccess('session/prompt') === false
const cancelDenied = useAccess('session/cancel') === false
```

The Rust input unit consumes those facts correctly (`input_bar.rs:241-245` hides the primary button when the relevant denial is true); the shell feed is wrong. Reproduction: project a denied `session/prompt` or `session/cancel` answer for the active principal. Oracle withholds Send/Stop. GPUI still renders them. The `fileUploads/upload` half remains fixed.

### D2 — non-ready image uploads still inline at service level (major; residual, UI-mitigated)

`service.rs:483-494` and shell duplicate `main.rs:2016-2040` use `ready_receipt` if present but otherwise call `encode_image` and inline bytes. Oracle `service.ts:252-264` throws `conversation.sendSession: one or more files have not finished uploading` when an existing image row is not ready; only an absent image row, such as a subagent continuation's, may inline.

Reproduction: reach `send_session`/`composer_prompt_parts` with an ordinary-session image draft whose upload row is `Uploading` or `Error`. Oracle rejects; Rust sends inline. The composer gate normally blocks click/Enter, so this is a service-contract/defense-in-depth divergence.

### D3 — stale retry progress is not identity/supersession guarded (major; residual)

`service.rs:827-839` progress closure checks only `uploads.contains_key(&progress_id)` before writing `DraftFileUpload::Uploading { loaded,total }`. Oracle `service.ts:394-396` first checks `this.fileUploadOperations.get(attachment.id)?.controller !== controller` and returns for stale callbacks.

Reproduction: start upload A, retry it, then deliver a late progress callback from aborted A after retry B resets the row. Oracle drops stale progress; Rust overwrites B's row with A's stale bytes. Final settlement is correctly token guarded (`service.rs:803-811`, `877-883`), but progress is not.

### D4 — echo-retirement attachment ownership transaction is absent (minor-major; residual-mitigated)

Oracle `service.ts:285-319` keeps attachments registered until local echo retirement. `onRetire` at `service.ts:297-301` distinguishes observed retirement from unobserved retirement and only then releases draft attachments.

Exact candidate Rust passes no retirement callback: `main.rs:1902` sets `on_retire: None`. It releases every submitted attachment immediately after admission at `main.rs:12679`. Acceptance racing itself remains correct, but there is no oracle-equivalent observed/unobserved retirement settlement.

### D5 — disposal remains non-quiescent (minor; residual-mitigated)

Oracle `service.ts:194-205` aborts all controllers and awaits `Promise.allSettled([...this.pendingFileUploads])` before clearing state. Rust `service.rs:686-702` aborts tokens, drains operations/queue, clears attachments and snapshots synchronously, and never awaits spawned upload tasks. Late writes are mostly unreachable because operations are drained and completion paths use token/current checks, but the strict oracle lifecycle guarantee is absent.

### D6 — continuable subagent images are staged as uploads instead of inline (major; residual)

Exact candidate `main.rs:12324` still hardcodes `controller.create_drafts(&session_id, &files, true)`. `service.rs:511-540` uses that boolean to start uploads for image drafts. Oracle `apply.ts:526-529` computes `ordinary = subagent === null` and passes it as `uploadImages`; therefore a continuable subagent's images travel inline. The upload host refuses subagent uploads (`upload_host.rs:574-586`, `subagent/attachment-invalid`). Since `input_bar.rs:431-433` treats a non-ready image row as pending, the resulting error row holds Send.

Reproduction: open a continuable subagent session and pick/paste one PNG. Oracle: inline image draft, sendable. GPUI: upload attempted, refused by the Host, error row blocks sending until removal. The wave26/centraleb subagent-panel additions do not alter this exact path.

### D7 — non-continuable subagent/locked/busy intake refusal is bypassed, especially by `/file` picker (major; residual)

Oracle `InputBar.tsx:248-249` refuses intake when `uploadDenied || locked || machineBusy || (subagent !== null && !continuable)`; `InputBar.tsx:277` applies the same logic to drop availability.

The Rust input unit's drop decision is correct (`input_bar.rs:246-250`), but shell picker paths bypass it:

- `main.rs:12278-12281` `add_composer_draft_files` returns only for empty input or `composer_upload_denied`.
- `main.rs:12304-12310` passes `composer_is_continuable_subagent` into `intake_rejection`; for a non-continuable subagent this is false and `input_bar.rs:343-349` merely skips the continuable-child batch restriction rather than refusing intake.
- `/file` executes `main.rs:12793-12795` -> `pick_composer_files`; that picker gate at `main.rs:12333-12337` checks only upload denial/controller presence.

Reproduction: open a one-shot/non-continuable subagent session (or a locked/machine-busy composer), type `/file`, and pick a text file. Oracle offers no intake. GPUI stages/uploads the file.

## Pass/fail matrix summary

| surface | fleet45 | fleet47 |
|---|---|---|
| composer intake/rail/send gate/retry wiring | fixed/pass | pass-static-still-fixed |
| `fileUploads/upload` access | fixed/pass | pass-static-still-fixed |
| prompt/cancel access | residual D1 | fail-residual D1 |
| image non-ready service rejection | residual D2 | fail-residual D2 |
| stale retry progress isolation | residual D3 | fail-residual D3 |
| acceptance race | fixed/pass | pass-static-still-fixed |
| echo retirement ownership | residual D4 | fail-residual D4 |
| disposal quiescence | residual D5 | fail-residual D5 |
| continuable subagent image inline semantics | residual D6 | fail-residual D6 |
| non-continuable/picker intake gates | residual D7 | fail-residual D7 |
| file-upload host gates | pass-static | pass-static |
| raw upload HTTP gates | pass-static | pass-static |
| cross-session draft movement | pass-static | pass-static |
| runtime GUI probe | blocked lock contention | pass-limited-runtime-smoke |

Full machine matrix: `pass-fail-matrix.json`. Defect details: `defects.json`.
