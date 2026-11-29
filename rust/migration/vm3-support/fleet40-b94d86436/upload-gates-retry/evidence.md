# Validation lane `upload-gates-retry`

## Scope and provenance

- Lane: `upload-gates-retry`
- Exact central commit under validation: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (`origin/gpui-rust-rewrite` in `/Users/devin/repos/deepseek-harness-gpui`)
- TypeScript oracle checkout used for line references: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Rust evidence was read with `git show`/`git grep` at the exact target commit. The parent checkout was not switched and no product source was edited.
- Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/upload-gates-retry`
- No cargo build, dependency install, broad test suite, commit, push, PR, branch switch, or product-source edit was performed.

## Runtime freshness status

`/Users/devin/dsh-fleet40-runtime/build-manifest.json` was absent when polling began at `2026-11-29T03:41:42Z`. A once-per-minute poll log is in `manifest-poll.log`. No binary was launched, no screenshot was taken, no UI lock was acquired, and no stale binary was treated as evidence. See the final `result.json` for the terminal poll status.

## Mechanical oracle comparison

### Pass-static surfaces

1. **Raw upload HTTP gate shape.** Oracle `packages/client/file-upload/src/http-route.ts:23-71` requires POST, exact `application/octet-stream`, and nonempty `sessionId`, then serializes business failure as HTTP 200 JSON with `Cache-Control: no-store`. Rust `crates/client/file-upload/src/units/u167a/http.rs:80-95,104-109,162-172` implements the same transport-neutral gate and JSON envelope shape.
2. **Host receipt ownership shape.** Oracle `packages/client/file-upload/src/index.ts:61,194-223,283-305,309-340` keys staged receipts by exact Session object, validates all receipts before prompt binding, rolls back uncommitted binding, refuses subagent uploads, retires only observed user-message string rpcIds, and enforces image byte/type limits. Rust `crates/client/file-upload/src/units/u167a/host.rs:31-46,273-459,491-585,609-650` mirrors those mechanisms with facades. Residual integration risk: `SessionKey` exact-object uniqueness and Agent `Arc` identity are facade obligations, not yet proven by product integration.
3. **Cross-session draft movement shape.** Oracle `apply.ts:367-390` moves draft attachments only after target acceptance, rebinds uploads for the target, and removes source ids afterward; `service.ts:369-378` restages or drops image upload depending on target type. Rust `u121a/apply.rs:464-501` plus `u119a/service.rs:565-584` mirror this shape.

These are static structural passes only. They do not overcome the product-integration failures below.

### Defects

See `defects.json` for machine-readable details and reproduction steps. Summary:

| ID | Severity | Defect |
|---|---:|---|
| UPG-1 | critical | GPUI product composer upload surface is absent/unwired: hard-coded inert facts, no Attachments slot renderer, no ConversationController use, and submission always uses `attachments: Vec::new()` / one text part. |
| UPG-2 | major | Owner/principal access behavior is not wired: access maps omit `session/prompt`, `session/cancel`, `fileUploads/upload`; composer facts are constants. |
| UPG-3 | major | Rust `send_session` treats an uploading/failed ordinary image upload as no upload and silently falls back to inline image bytes instead of rejecting like the oracle. |
| UPG-4 | major | Rust progress publication lacks oracle current-operation identity checking, allowing stale progress from superseded retries. |
| UPG-5 | major | Submission echo acceptance/retirement ownership lifecycle is missing; actual app registers no attachments and no retirement callback. |
| UPG-6 | minor | Rust disposal aborts and clears synchronously without awaiting upload task quiescence. |

## Key evidence excerpts

Exact extracted evidence is under `reference/`:

- `reference/excerpts/rust-main-inputbar-facts-lines-16420-16558.txt`: hard-coded facts and missing Attachments slot arm.
- `reference/excerpts/rust-main-submission-lines-959-1045.txt`: `attachments: Vec::new()`, `on_retire: None`, and text-only prompt content.
- `reference/excerpts/rust-main-access-lines-1424-1495.txt`: access-map construction omits prompt/cancel/upload endpoints.
- `reference/excerpts/oracle-inputbar-lines-55-531.txt`: access reads, upload gate, intake gates, retry wiring, attachments slot, hidden file input.
- `reference/excerpts/oracle-service-upload-lines-152-530.txt`: upload state machine, ownership/acceptance transaction, retry/concurrency/cancellation/disposal.
- `reference/excerpts/oracle-file-upload-round-e2e-lines-223-428.txt`: oracle end-to-end behavior, including upload-on-pick, gate-on-receipt, failure/retry geometry expectations.
- `reference/excerpts/oracle-file-upload-index-lines-1-360.txt`: exact Host receipt/session ownership oracle.
- `integration-grep.txt`: exact-commit negative integration grep results.
- Full exact-commit Rust reference copies are under `reference/rust/`; because they are full-file `git show` copies, their line numbers match the target commit.

## Critical static product evidence

At target commit `rust/apps/dsh-gpui/src/main.rs:16425-16474` the integrated composer facts include:

```text
attachment_count: 0
prompt_denied: false
cancel_denied: false
upload_denied: true
file_intake_available: false
uploads_pending: false
```

At `main.rs:16543-16553`, `render_slot` handles `InputBarSlot::Overlay`, `InputBarSlot::Permission`, and stats; it has no `InputBarSlot::Attachments` arm. Exact-commit grep found no use of `ConversationController`, `create_drafts`, `retry_file_upload`, or `file_uploads` in `rust/apps/dsh-gpui/src` (`integration-grep.txt`). At `main.rs:969-974`, local echo registration uses `attachments: Vec::new()` and `on_retire: None`; at `main.rs:1003-1009`, prompt content is exactly one text part. Therefore the user-visible oracle behavior in `file-upload-round.e2e.ts:223-281` cannot occur in the integrated GPUI product.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

Runtime/screenshot cells are intentionally absent rather than falsified. No old binary was used as evidence for `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`.

## Manifest outcome and runtime decision

The once-per-minute poll first found the manifest at `2026-11-29T03:48:42Z` (`manifest-poll.log`). The copied manifest (`build-manifest.json`) names the exact central commit and reports `binary_built_at` `2026-11-29T03:47:29Z`. `binary-verification.txt` records matching SHA-256 values for both binaries at `2026-11-29T03:50:27Z`.

A runtime driver (`runtime_validate.py`) was prepared with isolated `/tmp` state and automatic deletion, but it was not executed because `/tmp/dsh40-ui-lock` remained owned by other lanes through the final validation window; the lock was never stolen or removed by this lane. Therefore no launch timestamp or screenshot timestamp exists. This is a coverage limitation, not a pass: the exact-commit static integration evidence already proves user-visible upload parity failure independent of runtime.

Disk constraint compliance check at result time: artifact size was about 600 KiB; it contains no copied binary, node_modules tree, target directory, isolated home, payload cache, or large runtime state.
