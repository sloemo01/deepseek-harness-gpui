# fleet60 upload-gates-retry-residual evidence

- lane: `upload-gates-retry-residual`
- exact Rust/GPUI candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200` (`git show` objects only; mutable parent checkout was not used as source evidence)
- immediate complete baseline: fleet58 exact candidate `725e33f29b3c3e336fa9aade145c7de68d95701b` (fleet59 not treated as complete)
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at clean HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`git status --short` line count 0)
- verdict: **fail** — 10 oracle-visible upload/retry/prompt-acceptance defects remain residual at exact candidate `d6e23593`
- runtime: **blocked-lock-contention**; no product process launched, no screenshots, no lock stolen
- generated: `2026-11-29T15:31:31.981109Z`

## Independent exact-candidate revalidation, not copied fleet58 conclusions

`collect_static.py` records exact embedded commands and generates `static-mechanical-checks.json` from exact `git show` blobs at candidate `d6e23593` and fleet58 `725e33f2`. Mechanical facts:

1. `rust/apps/dsh-gpui/src/main.rs` is **not** byte-identical to fleet58. The complete focused diff is `main-diff-fleet58-to-candidate.patch`: Browser workspace/session storage ownership, macOS WebKit workspace-key plumbing, Appearance-card tests, Browser occurrence tests, and imports.
2. Despite that outer file delta, all thirteen decisive upload/composer function bodies extract **byte-identically** at exact candidate and fleet58: intake, upload start, removal, retry, ready-row clearing, upload-held gate, prompt attachment capture, submit admission, echo registration, prompt serialization, upload transport, command execution, and session reconciliation. Both outer `ExternalPaths` drop handlers and both composer progress/settled event arms are byte-identical. See `static-mechanical-checks.json` (`main_functions`, `main_segments`).
3. The focused `main.rs` diff contains **zero** changed lines matching `upload|intake|retry|attachment.progress|composer-attachment|picker|pick_files|prompt_for_paths|bindFilePicker|abandon|on_retire|ExternalPaths|clear_ready|reconcile_composer|composer_prompt_attachment|maxConcurrent|locked|machine_busy` (`upload_lifecycle_token_lines_changed_in_main_diff` length 0). A scan of the whole product patch (`logs/full-diff-upload-token-scan.txt`) finds no product-code upload lifecycle edit; only two README prose lines match because they mention picker/upload claims.
4. Supporting `service.rs`, `input_bar.rs`, `apply.rs`, file-upload `host.rs`/`http.rs`, `launch.rs`, remote-access `u009a`, reusable hub, attachment view, and session-controller `u003/session.rs`/`u003/mod.rs`/`u003/wire.rs` are byte-identical to fleet58 (`files` in `static-mechanical-checks.json`).
5. `desktop_remote.rs` changed tests/model-catalog assertions only (`desktop-remote-fleet58-to-candidate.diff`); the exact owner `PeerScope` invocation segment remains byte-identical at lines 115-123, with `PrincipalKind::Owner` at line 118.
6. The post-fleet58 permission runtime-context bridge (`e5a7c9015`), Browser storage, provider models, terminal ownership/settings tests, time-context system reminder, Account indicator, Appearance cards, workspace review controls/preview sizing, login-shell ordering, and docs claims are represented in `full-fleet58-to-candidate.patch`, `permission-runtime-context-fleet58-to-candidate.diff`, `web-permission-backend-fleet58-to-candidate.diff`, `u002-composer-fleet58-to-candidate.diff`, `diffstat-fleet58-to-candidate.txt`, and `logs/commit-range.log`. None edits the decisive native upload/composer control flow or u003 echo-retirement/session-submission code.
7. The scoped `@`/file-reference picker seams remain reusable-controller-only. `logs/file-picker-search.txt` shows `u119b`/`u121b` hits but zero `apps/dsh-gpui/src` hits for `prompt_for_paths`, `pick_files`, `bind_file_picker`, `bindFilePicker`, or `FilePickerFace`.
8. Oracle comparison is mechanical: exact oracle line excerpts are under `excerpts/oracle-*`, exact Rust line excerpts under `excerpts/rust-*`, and needle locations/hashes are in `oracle-mechanical-checks.json` / `static-mechanical-checks.json`.

## Binary freshness and runtime serialization

`binary-verification.json` records verification facts:

- manifest: `/Users/devin/dsh-fleet60-runtime/build-manifest.json` (copied to `build-manifest-copy.json`)
- manifest candidate: exact `d6e23593aa48c69ef4e823a842eaddb61d2ad200`
- manifest built at: `2026-11-29T15:20:18.665153+00:00`
- `dsh` sha256 `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a`, size 62089168, mtime `2026-11-29T15:20:18.515532+00:00`: matched
- `dsh-gpui` sha256 `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892`, size 60899936, mtime `2026-11-29T15:20:18.576134+00:00`: matched
- verification time: `2026-11-29T15:23:22.839294Z`

Runtime outcome is `blocked-lock-contention`. Atomic `mkdir /tmp/dsh60-runtime-lock` probes failed while externally owned:

- `2026-11-29T15:24:12Z`: `bash-foreground-env-cwd` pid 23261
- `2026-11-29T15:26:02Z`: `runtime-smoke-version-preview` pid 27539
- `2026-11-29T15:28:12Z`: `right-sidebar-panels-residual` pid 26304
- `2026-11-29T15:31:39Z`: `bash-jobs-lifecycle-residual fleet60` pid 40497
- `2026-11-29T15:35:34Z`: `memory-base-light` pid 58754

Because no acquisition occurred: no `dsh`/`dsh-gpui`/app process was launched; launch time is null; screenshot time is none; no lock owner was removed or overwritten. This runtime absence does not create uncertainty for defect determinations: each is a direct exact-candidate control-flow/oracle mismatch, and every decisive product-path upload/composer body is byte-identical to the immediate fleet58 candidate after line shifts.

## Defect summary at exact candidate d6e23593

| id | surface | exact-candidate status | fleet45 overlap |
|---|---|---|---|
| `UPG60-01` | outer drop intake gates for locked composer and machine-busy composer | residual | D7 residual/changed; non-continuable-subagent half remains fixed. The upload-access half of older reports remains stale for owner-local GPUI; locked/machineBusy remains residual. |
| `UPG60-02` | /file picker action and picker intake lifecycle | residual-new-native-shell-regression | D7 changed/new native regression; fleet45 picker existed but was under-gated |
| `UPG60-03` | FIFO upload queue and Host-projected maxConcurrentFileUploads | residual-native-shell-bypass | fixed surface regression introduced by native shell |
| `UPG60-04` | upload replacement/retry supersession and stale progress identity | residual-expanded | D3 residual and expanded in native shell |
| `UPG60-05` | upload cancellation/removal/session-switch/disposal quiescence | residual-expanded | D5 residual in reusable service and expanded by native shell |
| `UPG60-06` | echo-retirement attachment ownership after prompt acceptance | residual | D4 residual |
| `UPG60-07` | prompt acceptance lifecycle when inline-image serialization fails | residual-new-native-shell | not observed in fleet45 |
| `UPG60-08` | prompt acceptance attachment capture/supersession | residual-new-native-shell | not observed in fleet45 |
| `UPG60-09` | cross-session draft attachment movement/rebind | residual-new-native-shell-regression | fixed surface regression introduced by native shell |
| `UPG60-10` | image draft failure/uploading state must reject service submission, not inline | residual-in-library-mitigated-in-native-shell | D2 residual |

Full reproduction steps, exact current references, evidence-file lists, and revalidation bases are in `defects.json`. The row-by-row surface matrix is `pass-fail-matrix.json`.

`UPG60-04` is stated precisely rather than copied: the ordinary native retry control appears only after terminal failure, so a simple double-click is not treated as proof. The reproducible overlap is the public reusable controller replacement path, whose progress callback lacks controller/token identity; native GPUI still has no cancellation or supersession identity if same-id replacement/retry work overlaps.

## Owner/permission behavior reclassification at d6e23593

Fleet45 treated hardcoded `prompt_denied:false`, `cancel_denied:false`, and absent live `fileUploads/upload` access reads as defects by direct comparison with browser oracle `InputBar.tsx:63-65`. Exact-candidate revalidation keeps the fleet52-fleet58 correction:

- `rust/apps/dsh-gpui/src/launch.rs` is byte-identical to fleet58 and still launches a sibling local `dsh desktop-host` process (`desktop-host` argument at line 201).
- `rust/apps/dsh/src/desktop_remote.rs:115-123` constructs the gateway invocation peer with `PrincipalKind::Owner` at line 118. This segment is byte-identical even though the file changed tests/model-catalog assertions.
- `rust/crates/api/remote-access/src/units/u009a/mod.rs:269` allows owner principals in `decide`; line 309 allows owner direct filtering. The TypeScript oracle has the same owner rule at `packages/api/remote-access/src/index.ts:202`.
- Therefore fleet45 D1 remains **stale/invalid for owner-local GPUI**. Browser `useAccess` remains required for potentially non-owner browser/shared peers, but constant allowed prompt/cancel composer facts are semantically correct on this owner-local product path. `upload_denied` still carries product session/subagent state (`main.rs:19168`) and is not a missing owner permission check.
- The new permission runtime-context bridge projects sandbox/approval facts into worker system prompts. It does not replace the invocation principal and does not alter owner authorization. It also does not edit upload/composer control flow.

This does not excuse independent locked/machineBusy drop bypass `UPG60-01` or missing `/file` picker `UPG60-02`.

## Fixed or still-passing surfaces

- Non-continuable-subagent drop refusal remains fixed in the native drop path (`main.rs:13148-13162`).
- Continuable-subagent image inline semantics remain fixed (`main.rs:13205-13224`; oracle `apply.ts:527-528`).
- Upload-held send gating remains present (`main.rs:13350-13357`, `13467-13602`).
- Prompt acceptance racing remains present (`main.rs:13467-13602` with generation-guarded UI update).
- Low-level file-upload Host exact-Session/rollback/subagent/byte-limit gates remain pass (`host.rs` byte-identical).
- Raw upload HTTP method/content-type/sessionId/no-store gates remain pass (`http.rs` byte-identical).
- Reusable `u121a/apply.rs` cross-session move/rebind remains correct but is not the active native GPUI shell behavior; hence `UPG60-09` still fails on the product path.
- Reusable `u119b/u121b` picker seams exist, but no GPUI production wiring binds or invokes them; hence `UPG60-02` still fails on the product path.

## Exact commands represented in artifacts

See `commands.log`. Key commands: `python3 collect_static.py`; exact `git diff` invocations for focused and full fleet58→candidate patches; exact `git grep` picker scan; atomic `mkdir /tmp/dsh60-runtime-lock` probes. No cargo build/test/install command was run.

## Artifact index

- `result.json`
- `defects.json`
- `pass-fail-matrix.json`
- `static-mechanical-checks.json`
- `oracle-mechanical-checks.json`
- `binary-verification.json`
- `build-manifest-copy.json`
- `runtime-summary.json`
- `main-diff-fleet58-to-candidate.patch`
- `full-fleet58-to-candidate.patch`
- `permission-runtime-context-fleet58-to-candidate.diff`
- `desktop-remote-fleet58-to-candidate.diff`
- `web-permission-backend-fleet58-to-candidate.diff`
- `u002-composer-fleet58-to-candidate.diff`
- `diffstat-fleet58-to-candidate.txt`
- `logs/full-diff-upload-token-scan.txt`
- `logs/file-picker-search.txt`
- `logs/commit-range.log`
- `commands.log`
- `excerpts/`
