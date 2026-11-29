# fleet51 upload-gates-retry-residual evidence

Lane: `upload-gates-retry-residual`  
Exact candidate: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` (direct central `gpui-rust-rewrite` snapshot)  
Oracle checkout read: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Result: **fail** — 7 oracle-visible defects are present: 4 residual/expanded fleet45 defects, 1 library-residual defect whose native-shell path changed, and 2 new native-shell regressions. Runtime GUI interaction was blocked by the mandated serialization lock; no stale binary was used.

## Anti-staleness / mechanical revalidation

This is not copied from fleet45. Exact candidate blobs were extracted with `git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:path` into `/tmp/fleet51-upg-src` and scanned mechanically.

Machine evidence:

- `static-mechanical-checks.json`: candidate blob SHA-256, line counts, and exact needle line numbers.
- `oracle-mechanical-checks.json`: oracle HEAD, hashes, line counts, and exact needle line numbers.
- `logs/fleet45-to-candidate-diffstat.txt`: from fleet45 candidate `94dca891...` to this candidate, `main.rs` changed by 5,413 diff lines and `input_bar.rs` by 239; `service.rs`, `apply.rs`, `upload_host.rs`, and `upload_http.rs` do not appear in the focused diff.
- Focused file hashes at candidate:
  - `main.rs` `4b545e739bc3cf24a5788c5235c5997c3e61c9a3ad9ed107358d6da71fb35b31`, 23,122 lines.
  - `service.rs` `b972f68bdd2677849c5cae9c56fe8e83e5e78826b8c3d2032f7474d634303d6b`, byte-identical to fleet45/fleet44.
  - `apply.rs` `8ea15918866e3a60bfab12f9a15daf57c545ba1e861ce72d6af77285c94e2547`, byte-identical.
  - `upload_host.rs` `fcf5f778be938036776b78afe3729bf8a6f7ef730664f3e6fefa5a3e32ce8107`, byte-identical.
  - `upload_http.rs` `5ef08533c601360079be6ee37eafa75953437d3bbbb168602eba23f225841f0c`, byte-identical.
  - `input_bar.rs` `2ce0802eca02510f8f71609274d54cfd542adc75b0ef41c02c9435e675aa3dbf51`, changed, but its access/drop/send gate branches remain mechanically inspectable at the cited lines.

## Runtime freshness and serialization

Manifest `/Users/devin/dsh-fleet51-runtime/build-manifest.json` is fresh and exact for candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`:

- `built_at`: `2026-11-29T09:24:01.185045+00:00`; `build_exit`: 0.
- `dsh` sha256 verified: `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3`; size 58,126,752.
- `dsh-gpui` sha256 verified: `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`; size 59,335,840; binary mtime `2026-11-29T09:24:01.073174+00:00`.
- Machine verification is in `runtime-verify.txt`.

Runtime GUI measurement was **blocked by lock serialization**, not stale binaries:

- 2026-11-29T09:26:42Z lock owner `lane=workspace-relaunch-autoselect pid=72361`.
- 2026-11-29T09:29:50Z lock owner `lane=memory-payload-node-attribution pid=79016`.
- 2026-11-29T09:33:28Z lock owner `memory-base-light pid=59795`.
- 2026-11-29T09:34:39Z lock owner `lane=file-glob-grep-tools-residual pid=18773`.
- 2026-11-29T09:35:59Z lock owner `lane=right-sidebar-panels-residual pid=85566`.
- 2026-11-29T09:37:21Z and 2026-11-29T09:39:23Z lock owner `lane=file-glob-grep-tools-residual pid=95719`.
- The lock was never stolen; no `dsh`/`dsh-gpui` process was launched; there are no launch or screenshot timestamps. See `runtime-summary.json` and `logs/runtime-actions.jsonl`.

## Fixed or still-passing surfaces re-verified at exact candidate

- **Continuable-subagent inline semantics are fixed in the implemented native drop path.** `main.rs:13292-13297` computes `ordinary_session` from `subagent.is_none()` and `main.rs:13310` sets `inline = media.is_some() && !ordinary_session`, matching oracle `apply.ts:526-528`. Fleet45 D6 is therefore fixed for the currently implemented drop path.
- **Non-continuable-subagent drop intake is fixed.** `main.rs:13235-13249` refuses before intake; `main.rs:13275-13290` applies `intake_rejection`; `input_bar.rs:331-378` mirrors the oracle image-batch rules. This is the implemented drop-path half of fleet45 D7.
- **Send gating exists.** Native shell `main.rs:13437-13443` treats uploading/failed non-inline rows as pending; `main.rs:13563-13569` refuses submission with `file.stillUploading`; `input_bar.rs:433-455` returns `UploadsHeld` before submit.
- **Prompt acceptance race remains present.** `main.rs:13602-13646` races the `on_accept` channel against prompt completion; failure publication is generation-guarded at `main.rs:13665-13670`.
- **Exact-session upload host gates remain intact.** `upload_host.rs:31-46` defines exact `SessionKey` object ownership; `:165` keys staged tables by `SessionKey`; `:190-225` implements prompt binding rollback; `:356-362` bounds image bytes; `:576-584` refuses subagent uploads with `subagent/attachment-invalid`.
- **Raw upload HTTP gates remain intact.** `upload_http.rs:80-85` POST-only 405 plus `allow: POST`; `:87-95` requires octet-stream or 415; `:97-105` requires `sessionId` or 400; `:162-167` sets `cache-control: no-store`.
- **Cross-session draft movement remains intact.** `apply.rs:464-500` moves drafts only after target acceptance and rebinds draft files through `:492`.

## Defects

Full machine details and reproduction steps are in `defects.json`; matrix in `pass-fail-matrix.json`.

### UPG51-01 — owner/principal access facts are absent or hardcoded (major; residual-expanded)

Candidate `main.rs:19076-19079` still sets:

```rust
prompt_denied: false,
cancel_denied: false,
upload_denied: !session_present || (subagent.is_some() && !continuable_subagent),
```

There are zero `fileUploads/upload` and zero `remote_access_state` occurrences in candidate `main.rs` (`static-mechanical-checks.json`). Oracle `InputBar.tsx:63-65` reads live `useAccess('session/prompt')`, `useAccess('session/cancel')`, and `useAccess('fileUploads/upload')`. The Rust input unit correctly consumes facts (`input_bar.rs:237-245`), but the shell feed is wrong. Fleet45 D1 is residual for prompt/cancel and broadened because the fleet45-fixed upload access half has regressed.

### UPG51-02 — non-ready image uploads still inline at reusable service level (major; residual, native-shell-mitigated)

`service.rs:483-494` uses a ready receipt if present but otherwise calls `encode_image`; oracle `service.ts:252-264` throws `conversation.sendSession: one or more files have not finished uploading` when an existing image upload row is not ready, and only an absent row may inline. The native shell now filters `attachment.ready()` at `main.rs:13446-13466`, so the click path is mitigated, but the reusable Rust conversation controller remains oracle-divergent.

### UPG51-03 — native upload path bypasses `maxConcurrentFileUploads` (major; new)

`main.rs:13324-13333` starts each non-inline attachment immediately and `main.rs:13339-13378` spawns one task per upload. There are no `maxConcurrentFileUploads`/`max_concurrent_file_uploads` needles in `main.rs`. Oracle `service.ts:448-460` pumps a queue up to the live Host-projected limit; the reusable Rust controller still has equivalent machinery at `service.rs:704-798`, but the native shell no longer uses it.

### UPG51-04 — retry/stale progress/supersession isolation remains and is worse (major; residual-expanded)

Native progress and settlement events match only attachment id (`main.rs:7327-7369`). Retry resets the same row and starts another upload (`main.rs:13409-13423`) while the transport is called with cancellation `None` (`main.rs:1547` and `:1558`). Thus an old in-flight request can overwrite retry progress or settle the row as failed/ready. Oracle drops stale callbacks unless the current controller identity matches (`service.ts:394-396`, also `:414`, `:430`, `:439-440`). The reusable Rust service retains the older id-only progress hole at `service.rs:827-839` even though final settlement is token-guarded.

### UPG51-05 — echo-retirement attachment ownership is still missing (minor-major; residual)

`main.rs:1762` still passes `on_retire: None`; after admission `main.rs:13676-13677` calls `clear_ready_composer_attachments`. Oracle `service.ts:285-319` keeps ownership until echo retirement and distinguishes observed/unobserved retirement through `onRetire`. The acceptance race itself is fixed; ownership retirement is not.

### UPG51-06 — disposal/cancellation quiescence remains absent and native uploads are uncancelable (minor-major; residual-expanded)

Reusable `service.rs:687-701` aborts/drains/clears synchronously without awaiting spawned upload tasks; oracle `service.ts:194-205` aborts and then awaits `Promise.allSettled(pendingFileUploads)`. In the new native shell, uploads are spawned without cancellation tokens (`main.rs:1547`, `:1558`); remove/retry do not cancel old work, and application quit handling has no upload quiescence path.

### UPG51-07 — `/file` picker action regressed to a Host command path / is absent (major; new)

Oracle registers `/file` as a client action at `apply.ts:302-310`; it runs `inputHub.pickFiles`, whose availability is bound to the mounted composer's live `canAcceptDrop` gate (`facade.ts:738-760`, `InputBar.tsx:298-300`, hidden file input at `:522-529`). Candidate GPUI populates slash commands only through Host `commands/list` (`main.rs:12215-12218`) and executes inputless commands through `session.command(line)` (`main.rs:12307-12314`). There are zero `prompt_for_paths` and zero `bindFilePicker` needles. The fleet45 picker existed but bypassed gates; at candidate the picker path itself is absent, while drop intake is the only implemented local file intake surface.

## Bottom line

Fleet45 overlap classification:

- Fixed: D6 continuable-subagent inline semantics in the implemented drop path; non-continuable drop half of D7.
- Residual: D1 prompt/cancel access; D2 service-level non-ready image inline; D3 stale progress; D4 echo-retirement ownership; D5 disposal quiescence.
- Expanded: D1 now includes upload access regression; D3/D5 are worse because the new native upload path is uncancelable and unversioned.
- New: UPG51-03 concurrency bypass; UPG51-07 `/file` picker regression.

No product source was edited, no commit/push/PR was made, no branch was switched, and no large runtime state or binaries were copied into artifacts.
