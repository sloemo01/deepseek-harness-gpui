# fleet45 upload-gates-retry-residual evidence

Lane: `upload-gates-retry-residual`  
Exact candidate: `94dca89161d346718661593dcac0d0b06be36273` (`devin/vm3-central6eebbc-ui-validation`, central028 integration)  
Oracle checkout read: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Result: **fail** — 7 oracle-visible defects remain residual. No fleet45-specific new upload/retry/permission defect was found in this lane.

## Anti-staleness / mechanical revalidation

This was not copied from fleet44 conclusions. Exact candidate blobs were read with `git show 94dca89161d346718661593dcac0d0b06be36273:path` into temporary files and compared mechanically with both the fleet44 candidate and the TypeScript oracle.

Machine evidence:

- `static-mechanical-checks.json`
  - `service.rs`, `input_bar.rs`, `apply.rs`, `upload_host.rs`, and `upload_http.rs` are byte-identical to the fleet44 candidate.
  - `main.rs` differs only by 166 inserted lines. The focused diff (`excerpts/fleet44-to-fleet45-focused.diff`) is ModelPicker imports/state/RPC/projection/slot wiring; the upload-relevant functions `refresh_composer_access`, `add_composer_draft_files`, `pick_composer_files`, `composer_prompt_parts`, `begin_text_submission`, and `submit_composer_prompt` compare text-identical between fleet44 and fleet45.
  - Exact shifted needles: `prompt_denied:false` fleet44 line 18881 -> candidate line 19042; `cancel_denied:false` 18882 -> 19043; `create_drafts(..., true)` 11887 -> 12048; `on_retire:None` 1889 -> 1895.
- `oracle-mechanical-checks.json` records oracle HEAD, hashes, line counts, and exact needle lines.

## Runtime freshness and serialization

Manifest `/Users/devin/dsh-fleet45-runtime/build-manifest.json` is fresh and exact for candidate `94dca89161d346718661593dcac0d0b06be36273`:

- `built_at`: `2026-11-29T06:01:22.763363+00:00`
- `dsh` sha256 verified at 2026-11-29T06:01:48Z: `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e`; mtime `2026-11-29T06:01:22.555485Z`; size 59,586,688.
- `dsh-gpui` sha256 verified at 2026-11-29T06:01:48Z: `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`; mtime `2026-11-29T06:01:22.634499Z`; size 58,362,464.

Runtime GUI measurement was **blocked by lock serialization**, not by stale binaries:

- 2026-11-29T06:04:51Z `mkdir /tmp/dsh45-runtime-lock` failed; owner file said `lane=memory-payload-node-attribution pid=8597 acquired=2026-11-29T06:04:26Z`.
- 2026-11-29T06:06:44Z the lock was owned by `lane=memory-base-light pid=13468 acquired=2026-11-29T06:06:38Z`.
- The lock was never stolen; no `dsh`/`dsh-gpui` process was launched; there are therefore no launch or screenshot timestamps. See `runtime-summary.json` and `logs/runtime-actions.jsonl`.

## Fixed surfaces re-verified at exact candidate

- Composer upload rail/retry wiring remains present: `main.rs:5089-5095` retry/remove events, `main.rs:12114-12123` retries through the controller, `main.rs:19153-19156` projects the attachment slot.
- Oracle-mirroring upload send gate remains present: `input_bar.rs:425-437` treats every non-ready upload row (including error) as pending for images and every missing/non-ready row as pending for files; `input_bar.rs:484-505` returns `UploadsHeld` before submit; `main.rs:18797-18808` feeds real attachments/uploads and held copy.
- `fileUploads/upload` access remains live: `main.rs:11915-11918` reads `remote_access_state.global("fileUploads/upload")`; `main.rs:19044` feeds the resulting fact.
- Prompt content carries attachments: `main.rs:1961-2050` resolves drafts and emits file receipt parts or image parts plus text.
- Acceptance race remains present: `main.rs:13403-13447` races an `on_accept` channel against prompt completion, with a generation guard for errors at `main.rs:13467-13470`.
- Low-level upload host gates remain intact: exact `SessionKey` ownership (`upload_host.rs:31-46`), exact-session staged tables (`:165`), rollback binding (`:190-225`), byte cap (`:356-359`), and subagent refusal `subagent/attachment-invalid` (`:576-584`). Oracle counterparts are `packages/client/file-upload/src/index.ts:61,189-225,263-290` and `http-route.ts:23-35`.
- Raw HTTP gates remain intact: POST-only 405 + `allow: POST` (`upload_http.rs:80-85`), octet-stream or 415 (`:87-95`), required `sessionId` or 400 (`:97-105`), `cache-control:no-store` (`:167`). Oracle counterpart `packages/client/file-upload/src/http-route.ts:23-35`.
- Cross-session draft movement/rebind remains intact (`apply.rs:464-510`), and that file is byte-identical to fleet44.

## Residual defects

### D1 — prompt/cancel owner access is still hardcoded (major; residual)

Exact candidate `main.rs:19042-19043` still sets:

```rust
prompt_denied: false,
cancel_denied: false,
```

The oracle reads live access in `InputBar.tsx:63-64`:

```ts
const promptDenied = useAccess('session/prompt') === false
const cancelDenied = useAccess('session/cancel') === false
```

The Rust input unit itself consumes the facts correctly (`input_bar.rs:241-245` hides the primary button if the relevant denial fact is true); the shell feed is wrong. Reproduction: project a denied `session/prompt` or `session/cancel` answer for the active principal. Oracle withholds Send/Stop. GPUI still renders them. This is the remaining half of fleet44/fleet40 UPG-2; the `fileUploads/upload` half remains fixed.

### D2 — non-ready image uploads still inline at service level (major; residual, UI-mitigated)

`service.rs:483-494` and the product-shell duplicate at `main.rs:2009-2033` use `ready_receipt` if present but otherwise call `encode_image` and inline the bytes. Oracle `service.ts:252-264` makes `uploadFor` throw `conversation.sendSession: one or more files have not finished uploading` when an upload row exists but is not ready; only an absent image row, such as a subagent continuation's, may inline (`service.ts:261-262`).

Reproduction: reach `send_session`/`composer_prompt_parts` with an ordinary-session image draft whose upload row is `Uploading` or `Error`. Oracle rejects; Rust silently sends inline. The composer gate normally blocks the click/Enter route, so this is a service-contract/defense-in-depth divergence rather than the most common click path.

### D3 — stale retry progress is not identity/supersession guarded (major; residual)

`service.rs:827-839` progress closure checks only `uploads.contains_key(&progress_id)` before writing `DraftFileUpload::Uploading { loaded,total }`. Oracle `service.ts:394-396` first checks:

```ts
if (this.fileUploadOperations.get(attachment.id)?.controller !== controller) return
```

Reproduction: start upload A, retry it, then deliver a late progress callback from aborted A after retry B has reset the row. Oracle drops the stale progress; Rust overwrites B's row with A's stale bytes. Final settlement is correctly token guarded (`service.rs:803-811`, `877-883`), but progress is not.

### D4 — echo-retirement attachment ownership transaction is absent (minor-major; residual-mitigated)

Oracle `service.ts:285-319` keeps attachments registered until the local echo retires. `onRetire` at `service.ts:297-303` distinguishes observed retirement from unobserved retirement and only then releases draft attachments.

Exact candidate Rust passes no retirement callback: `main.rs:1890-1896` sets `on_retire: None`. It removes/releases every submitted attachment immediately after admission at `main.rs:13485-13488`. The acceptance race itself is now correct, but there is no oracle-equivalent observed/unobserved retirement settlement. User-visible impact is narrow because Host acceptance consumes the attachments, but it is not oracle parity.

### D5 — disposal remains non-quiescent (minor; residual-mitigated)

Oracle `service.ts:194-205` aborts all controllers and awaits `Promise.allSettled([...this.pendingFileUploads])` before clearing state. Rust `service.rs:687-701` aborts tokens, drains operations/queue, clears attachments and snapshots synchronously, and never awaits spawned upload tasks.

The practical risk is mitigated because drained operations make late completion fail the current-token checks and cleared upload state makes late progress a no-op, but the strict oracle lifecycle guarantee is absent.

### D6 — continuable subagent images are staged as uploads instead of inline (major; residual)

Exact candidate `main.rs:12048` still hardcodes:

```rust
controller.create_drafts(&session_id, &files, true)
```

`service.rs:511-540` uses that boolean to start uploads for image drafts. Oracle `apply.ts:526-528` computes `ordinary = subagent === null` and passes it as `uploadImages`; therefore a continuable subagent's images travel inline. The upload Host refuses subagent uploads (`upload_host.rs:576-584`, `subagent/attachment-invalid`). Since `input_bar.rs:431-433` treats a non-ready image row as pending, the resulting error row holds Send.

Reproduction: open a continuable subagent session and pick/paste one PNG. Oracle: inline image draft, sendable. GPUI: upload attempted, refused by the Host, error row blocks sending until removal. This was first observed as new in fleet44 and is now a residual defect at fleet45.

### D7 — non-continuable subagent/locked/busy intake refusal is bypassed, especially by `/file` picker (major; residual)

Oracle `InputBar.tsx:248-249` refuses intake when `uploadDenied || locked || machineBusy || (subagent !== null && !continuable)`; `InputBar.tsx:277` applies the same logic to drop availability.

The Rust input unit's drop decision is correct (`input_bar.rs:246-250`), but shell paths bypass it:

- `main.rs:12002-12005` `add_composer_draft_files` returns only for empty input or `composer_upload_denied`.
- `main.rs:12028-12035` passes `composer_is_continuable_subagent` into `intake_rejection`; for a non-continuable subagent this is false and `input_bar.rs:343-349` merely skips the continuable-child batch restriction rather than refusing intake.
- `/file` executes `main.rs:12517-12519` -> `pick_composer_files`; that picker gate at `main.rs:12057-12060` checks only upload denial/controller presence.

Reproduction: open a one-shot/non-continuable subagent session (or a locked/machine-busy composer), type `/file`, and pick a text file. Oracle offers no intake. GPUI stages/uploads the file.

## Pass/fail matrix summary

| surface | fleet44 | fleet45 |
|---|---|---|
| composer intake/rail/send gate/retry wiring | fixed | pass-static-still-fixed |
| `fileUploads/upload` access | fixed | pass-static-still-fixed |
| prompt/cancel access | residual D1 | fail-residual D1 |
| image non-ready service rejection | residual D2 | fail-residual D2 |
| stale retry progress isolation | residual D3 | fail-residual D3 |
| acceptance race | fixed | pass-static-still-fixed |
| echo retirement ownership | residual D4 | fail-residual D4 |
| disposal quiescence | residual D5 | fail-residual D5 |
| continuable subagent image inline semantics | new D6 | fail-residual D6 |
| non-continuable/picker intake gates | new D7 | fail-residual D7 |
| file-upload host gates | pass-static | pass-static |
| raw upload HTTP gates | pass-static | pass-static |
| cross-session draft movement | pass-static | pass-static |
| runtime GUI probe | not run, lock contention | blocked, lock contention |

Full machine matrix: `pass-fail-matrix.json`. Defect details: `defects.json`.
