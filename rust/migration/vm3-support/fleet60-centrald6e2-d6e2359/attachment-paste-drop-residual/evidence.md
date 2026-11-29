# attachment-paste-drop-residual — fleet60 central d6e23593

Generated: 2026-11-29T15:31:30.650529Z

Status: **FAIL** — 10 paste/drop/dedup/chip/failure defects remain residual at exact candidate `d6e23593aa48c69ef4e823a842eaddb61d2ad200`.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet60-runtime/build-manifest.json`; candidate commit matches exactly.
- Binary build/copy time in manifest: `2026-11-29T15:20:18.665153+00:00`.
- `dsh` sha256 `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a`, size `62089168`, mtime within one second of manifest: **match**.
- `dsh-gpui` sha256 `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892`, size `60899936`, mtime within one second of manifest: **match**.
- Runtime was blocked by serialization-lock contention. Four atomic `mkdir /tmp/dsh60-runtime-lock` probes failed because another lane owned the lock at every probe (`runtime-lock-polls.json`): workspace-relaunch-autoselect-rpc, bash-foreground-env-cwd, right-sidebar-panels-residual, and file-rwe-tools-residual. This lane never stole the lock, never launched a `dsh`/`dsh-gpui`/app process, and has no launch or screenshot timestamp.

Runtime absence does not make the verdict uncertain: every decisive lane-bearing file or function is mechanically unchanged from the immediately preceding fleet58 candidate, and exact candidate lines still contradict the TypeScript/React oracle control flow.

## Exact-candidate freshness chain

`file-hash-comparison.json` compares fleet58 `725e33f29b3c3e336fa9aade145c7de68d95701b` with exact candidate `d6e23593aa48c69ef4e823a842eaddb61d2ad200` using `git show <commit>:<path>` blobs:

- Byte-identical: `rust/crates/ui-prelude/src/composer_view.rs`, `u125a/file_intake.rs`, `u121a/apply.rs`, `u119c/input_bar.rs`, `u146a/view.rs`, `u146a/mod.rs`, `u009b/canonical_store.rs`, and `u167a/types.rs`.
- Changed: `rust/apps/dsh-gpui/src/main.rs` (+172/-29). The complete patch is `main-diff-725e-to-d6e.patch`; it is Browser workspace/session ownership plus tests. `main-diff-lane-scan.json` records **zero** changed diff lines matching attachment/paste/clipboard/ExternalPaths/intake/upload/receipt/refusal/is_dir/drop.
- `main-function-segment-hashes.json` proves the active attachment functions are byte-identical despite outer line shifts: `intake_composer_paths`, upload startup, retry/upload state, submit-admission attachment prefix, and `upload_composer_path`.

Thus this is exact-candidate mechanical revalidation, not a copied fleet58 conclusion. All line references in `defects.json` were re-derived at d6e23593 (`candidate-line-scan.txt`).

## Oracle

TypeScript oracle `/Users/devin/repos/deepseek-harness` is clean at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`. Small exact oracle excerpts are under `excerpts/`; key references include:

- paste files before text: `packages/client/ui-conversation/src/client/input/editor/keymap.ts:342-358`
- document paste routing: `packages/client/ui-conversation/src/client/input/file-intake.ts:41-99`
- desktop path classification and busy rejection: `packages/client/ui-conversation/src/client/apply.ts:498-538`
- document drop listeners: `packages/client/ui-attachment/src/client/drop-events.ts:32-94`
- refusal click pinning: `packages/client/ui-attachment/src/client/ComposerAttachments.tsx:99`
- horizontal wheel behavior: `packages/client/ui-attachment/src/AttachmentRail.tsx:110`
- typed upload refusal preservation: `packages/client/ui-conversation/src/client/service.ts:423-427`
- durable echo references: `packages/client/ui-conversation/src/client/service.ts:259-283`
- immutable digest-verified object publication: `packages/attachment/attachment-local/src/store.ts:203-227`

## Defects at exact candidate

| id | status | defect |
|---|---|---|
| AP-1 | residual | Composer paste reads only clipboard text (`composer_view.rs:204`), ignoring image/file payloads. |
| AP-2 | residual | Document-level paste routing exists in a reusable crate but has no GPUI production wiring. |
| AP-3 | residual | Only two local composer-wrapper `ExternalPaths` handlers exist (`main.rs:19983-19991`, `20542-20550`); document overlay/drop state machine is not driven. |
| AP-4 | residual | `classify_file_intake` has no production caller; directories hit `if path.is_dir() { continue; }` at `main.rs:13212-13214`; host-path files are uploaded rather than mention/reference chips. |
| AP-5 | residual | Refusal explanations are hover-only tooltips (`u146a/view.rs:1235-1242`), not click/tap pinned. |
| AP-6 | residual | Image object dedup trusts metadata existence without digest verification and lacks immutable/fsynced publication (`canonical_store.rs:111-148`, used at `649`/`674`); root/home durability remains incomplete (`184-198`). Generic file objects use the stronger staged path and narrow this defect. |
| AP-7 | residual | Pure-horizontal wheel pans are consumed by the rail (`u146a/view.rs:1299-1309`) despite the crate helper and oracle returning/passing through. |
| AP-8 | residual | Native shell has zero `can_accept_drop` uses; drops bypass locked/machine-busy gates. |
| AP-9 | residual | Typed upload failures/refusals collapse to strings, `projection.refusal` is always `None`, and held-send copy remains `file.stillUploading`. |
| AP-10 | residual | File echo uses transient `receipt_id` as `attachmentId` (`main.rs:13505-13510`) instead of the durable returned file reference. |

Full evidence and reproduction steps are in `defects.json`; row matrix is `pass-fail-matrix.json` (all 11 rows fail).

## Fixed/still-passing surfaces checked

These are not counted as defects:

- Non-continuable-subagent drop blocking remains present at `main.rs:13148-13162` (`attachment.dropBlocked`).
- Continuable-child mixed/non-image batch rejection and image count/byte/total prechecks remain present through `intake_rejection` at `main.rs:13188-13204` and `u119c/input_bar.rs:331-377`.
- Generic file object publication is substantially fixed/narrowed: `canonical_store.rs:739-778` stages, fsyncs, digest-verifies hard-link races, makes objects read-only, and publishes aliases. AP-6 remains only for weak image-object publication plus the shared root/home durability boundary.
- Upload-in-progress send gating exists at `main.rs:13474-13483`, although its failure copy is wrong (AP-9).
- No new attachment-surface regression was introduced by the fleet58→d6e23593 `main.rs` delta: the delta is Browser workspace/session ownership and tests, with zero lane-term changed lines.

## Commands/evidence chronology

See `commands.txt`. No product source was edited; no commits/pushes/PRs; no cargo builds/test suites/dependency installs/worktrees; no runtime process tree was launched.
