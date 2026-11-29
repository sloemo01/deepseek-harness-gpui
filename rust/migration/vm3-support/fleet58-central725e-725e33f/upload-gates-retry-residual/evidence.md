# fleet58 upload-gates-retry-residual evidence

- lane: `upload-gates-retry-residual`
- exact Rust/GPUI candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b` (`git show` objects, never the mutable parent checkout)
- immediate complete baseline used only as prior evidence: fleet57 exact candidate `4265dcaee0524760e053106a80a1dab890e3831f`
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at clean HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`git status --short` line count 0)
- verdict: **fail** — 10 oracle-visible upload/retry/prompt-acceptance defects remain residual at exact candidate `725e33f2`
- runtime: **blocked-lock-contention**; no product process launched, no screenshots, no lock stolen
- generated: `2026-11-29T14:36:16.372783Z`

## Independent exact-candidate revalidation, not copied fleet57 conclusions

`collect_static.py` records exact embedded commands and generates `static-mechanical-checks.json` from `git show 725e33f29b3c3e336fa9aade145c7de68d95701b:<path>` and `git show 4265dcaee0524760e053106a80a1dab890e3831f:<path>` blobs. Mechanical facts:

1. `rust/apps/dsh-gpui/src/main.rs` is **not** byte-identical to fleet57. The complete focused diff is `main-diff-fleet57-to-candidate.patch` (274 diff lines, 261 insertions/13 deletions in the file). It adds incremental streaming-window/transient-tail handling, trajectory synchronization, macOS WebKit Browser-sidebar hosting/visibility/title behavior, a Browser guide entry, and tests.
2. Despite that outer file delta, all thirteen decisive upload/composer function bodies extract **byte-identically** at exact candidate and fleet57: intake, upload start, removal, retry, ready-row clearing, upload-held gate, prompt attachment capture, submit admission, echo registration, prompt serialization, upload transport, command execution, and session reconciliation. Both outer `ExternalPaths` drop handlers and both composer progress/settled event arms are also byte-identical. See `static-mechanical-checks.json` (`main_functions`, `main_segments`).
3. The focused `main.rs` diff contains **zero** changed lines matching `upload|intake|retry|attachment.progress|composer-attachment|picker|pick_files|prompt_for_paths|bindFilePicker|abandon|on_retire|ExternalPaths|clear_ready|reconcile_composer|composer_prompt_attachment|maxConcurrent|locked|machine_busy` (`upload_lifecycle_token_lines_changed_in_main_diff` length 0).
4. Supporting `service.rs`, `input_bar.rs`, `apply.rs`, file-upload `host.rs`/`http.rs`, `launch.rs`, remote-access `u009a`, reusable hub, attachment view, and session-controller `u003/session.rs`/`u003/wire.rs` are byte-identical to fleet57 (`files` in `static-mechanical-checks.json`).
5. `desktop_remote.rs` changed only LLM dispatcher composition (`desktop-remote-fleet57-to-candidate.diff`); the exact owner `PeerScope` invocation segment remains byte-identical at lines 115-123, with `PrincipalKind::Owner` at line 118.
6. `u003/mod.rs` only re-exports `SessionEventWindowUpdate` (`u003-mod-fleet57-to-candidate.diff`). `u002/composer.rs` did change for profile-model sessions, workspace-change turn hooks, and model-facing tool ordering (`u002-composer-fleet57-to-candidate.diff`), but `u003/session.rs`—the prompt submission/echo-retirement implementation implicated here—is byte-identical. The native GPUI shell's prompt acceptance functions are byte-identical as extracted.
7. Standalone Web permission/backend/workspace-change changes were inspected in `web-permission-backend-fleet57-to-candidate.diff` and `diffstat-fleet57-to-candidate.txt`. They add/profile-wire permission presets, workspace-change summaries/diffs, live-model plumbing, and related Web surfaces; they do not edit the active native GPUI upload/composer control flow or the owner-local desktop invocation peer.
8. The scoped `@` file-reference menu remains a mention/reference surface. `logs/file-picker-search.txt` shows reusable Rust picker seams only in `u119b`/`u121b`; there are no `apps/dsh-gpui/src` hits for `prompt_for_paths`, `pick_files`, `bind_file_picker`, `bindFilePicker`, or `FilePickerFace`.
9. Oracle comparison is mechanical, not hand-waved: exact oracle line excerpts are under `excerpts/oracle-*`, exact Rust line excerpts under `excerpts/rust-*`, and needle locations/hashes are in `oracle-mechanical-checks.json` / `static-mechanical-checks.json`.

## Binary freshness and runtime serialization

`binary-verification.json` records verification facts:

- manifest: `/Users/devin/dsh-fleet58-runtime/build-manifest.json` (copied to `build-manifest-copy.json`)
- manifest candidate: exact `725e33f29b3c3e336fa9aade145c7de68d95701b`
- manifest built at: `2026-11-29T14:26:27.184922+00:00`
- `dsh` sha256 `2aa1f7631932042c4711bfa7c48a591510971c5f549df3a08cf832cda88dafcd`, size 62089632, mtime `2026-11-29T14:26:26.971022+00:00`: matched
- `dsh-gpui` sha256 `fb7cb4cc59fa7c844358fdfc349efc51b2ca603557947d4196e1d37af945eeda`, size 60798768, mtime `2026-11-29T14:26:27.045220+00:00`: matched
- latest verification time recorded in JSON: `2026-11-29T14:33:53.502234Z` (an initial equivalent verification also occurred before the first lock probe at 14:30:55)

Runtime outcome is `blocked-lock-contention`. Atomic `mkdir /tmp/dsh58-runtime-lock` probes failed three times while externally owned:

- `2026-11-29T14:30:55Z`: `runtime-smoke-version-preview` pid 54053
- `2026-11-29T14:33:28.328443Z`: `workspace-relaunch-autoselect-rpc` pid 50708
- `2026-11-29T14:34:38.434865Z`: `stop-click-cancel-residual` pid 62307

Because no acquisition occurred:

- no `dsh`/`dsh-gpui`/app process was launched;
- launch time: null;
- screenshot time: none;
- no lock owner was removed or overwritten by this lane.

This runtime absence does not create uncertainty for defect determinations: each is a direct exact-candidate control-flow/oracle mismatch, and every decisive product-path upload/composer body is byte-identical to the immediate fleet57 candidate after line shifts.

## Defect summary at exact candidate 725e33f2

| id | surface | exact-candidate status | fleet45 overlap |
|---|---|---|---|
| `UPG58-01` | outer drop intake gates for locked composer and machine-busy composer | residual | D7 residual/changed; non-continuable-subagent half remains fixed. The upload-access half of older reports remains stale for owner-local GPUI; locked/machineBusy remains residual. |
| `UPG58-02` | /file picker action and picker intake lifecycle | residual-new-native-shell-regression | D7 changed/new native regression; fleet45 picker existed but was under-gated |
| `UPG58-03` | FIFO upload queue and Host-projected maxConcurrentFileUploads | residual-native-shell-bypass | fixed surface regression introduced by native shell |
| `UPG58-04` | retry supersession and stale upload progress/settlement identity | residual-expanded | D3 residual and expanded in native shell |
| `UPG58-05` | upload cancellation/removal/session-switch/disposal quiescence | residual-expanded | D5 residual in reusable service and expanded by native shell |
| `UPG58-06` | echo-retirement attachment ownership after prompt acceptance | residual | D4 residual |
| `UPG58-07` | prompt acceptance lifecycle when inline-image serialization fails | residual-new-native-shell | not observed in fleet45 |
| `UPG58-08` | prompt acceptance attachment capture/supersession | residual-new-native-shell | not observed in fleet45 |
| `UPG58-09` | cross-session draft attachment movement/rebind | residual-new-native-shell-regression | fixed surface regression introduced by native shell |
| `UPG58-10` | image draft failure/uploading state must reject service submission, not inline | residual-in-library-mitigated-in-native-shell | D2 residual |

Full reproduction steps, exact current references, evidence-file lists, and revalidation bases are in `defects.json`. The row-by-row surface matrix is `pass-fail-matrix.json`.

## Owner/permission behavior reclassification at 725e33f2

Fleet45 treated hardcoded `prompt_denied:false`, `cancel_denied:false`, and absent live `fileUploads/upload` access reads as defects by direct comparison with browser oracle `InputBar.tsx:63-65`. Exact-candidate revalidation keeps the fleet52-fleet57 correction:

- `rust/apps/dsh-gpui/src/launch.rs` is byte-identical to fleet57 and still launches a sibling local `dsh desktop-host` process (`desktop-host` argument at line 201).
- `rust/apps/dsh/src/desktop_remote.rs:115-123` constructs the gateway invocation peer with `PrincipalKind::Owner` at line 118. This segment is byte-identical even though the file changed LLM dispatcher composition.
- `rust/crates/api/remote-access/src/units/u009a/mod.rs:269` allows owner principals in `decide`; line 309 allows owner direct filtering. The TypeScript oracle has the same owner rule at `packages/api/remote-access/src/index.ts:202`.
- Therefore fleet45 D1 remains **stale/invalid for owner-local GPUI**. Browser `useAccess` remains required for potentially non-owner browser/shared peers, but constant allowed prompt/cancel composer facts are semantically correct on this owner-local product path. `upload_denied` still carries product session/subagent state (`main.rs:19117-19119`) and is not a missing owner permission check.
- The new standalone-Web permission plane does not invalidate that classification: it is additional Web backend wiring and does not replace the owner principal used by the native GPUI local desktop-host invocation.

This does not excuse independent locked/machineBusy drop bypass `UPG58-01` or missing `/file` picker `UPG58-02`.

## Fixed or still-passing surfaces

- Non-continuable-subagent drop refusal remains fixed in the native drop path (`main.rs:13128-13142`).
- Continuable-subagent image inline semantics remain fixed (`main.rs:13185-13217`; oracle `apply.ts:527-528`).
- Upload-held send gating remains present (`main.rs:13330-13337`, `13447-13582`).
- Prompt acceptance racing remains present (`main.rs:13447-13582` with generation-guarded UI update).
- Low-level file-upload Host exact-Session/rollback/subagent/byte-limit gates remain pass (`host.rs` byte-identical).
- Raw upload HTTP method/content-type/sessionId/no-store gates remain pass (`http.rs` byte-identical).
- Reusable `u121a/apply.rs` cross-session move/rebind remains correct but is not the active native GPUI shell behavior; hence `UPG58-09` still fails on the product path.
- Reusable `u119b/u121b` picker seams exist, but no GPUI production wiring binds or invokes them; hence `UPG58-02` still fails on the product path.

## Exact commands represented in artifacts

- `python3 collect_static.py` — internally runs `git show <exact-commit>:<path>`, `git diff 4265dcae..725e33f2 -- rust/apps/dsh-gpui/src/main.rs`, `git rev-parse HEAD` in the oracle, sha256 verification of manifest binaries, and scoped `git grep` for picker seams.
- `git diff --stat 4265dcaee0524760e053106a80a1dab890e3831f 725e33f29b3c3e336fa9aade145c7de68d95701b > diffstat-fleet57-to-candidate.txt`
- `git diff 4265dcae..725e33f2 -- rust/apps/dsh/src/desktop_remote.rs > desktop-remote-fleet57-to-candidate.diff`
- `git diff 4265dcae..725e33f2 -- rust/crates/api/session-controller/src/units/u003/mod.rs > u003-mod-fleet57-to-candidate.diff`
- `git diff 4265dcae..725e33f2 -- rust/crates/api/session-controller/src/units/u002/composer.rs rust/crates/api/session-controller/src/units/u002/composer/profile_model.rs > u002-composer-fleet57-to-candidate.diff`
- `git diff 4265dcae..725e33f2 -- rust/apps/web/src/permission_plane.rs rust/apps/web/src/backend.rs > web-permission-backend-fleet57-to-candidate.diff`
- atomic `mkdir /tmp/dsh58-runtime-lock` probes at the three times above; all failed, so no runtime command was launched.

## Artifact index

- `result.json` — machine-readable final lane result
- `defects.json` — ten exact defects with reproduction steps, references, overlap classification, revalidation basis
- `pass-fail-matrix.json` — surface-by-surface pass/fail/fixed/residual matrix
- `static-mechanical-checks.json` — exact commit hashes, object hashes, needle lines, function/segment byte comparisons, owner evidence
- `oracle-mechanical-checks.json` — oracle HEAD, file hashes, exact needle lines
- `main-diff-fleet57-to-candidate.patch` — complete focused `main.rs` diff proving the delta is streaming/browser/test-only and contains zero upload-lifecycle token lines
- `desktop-remote-fleet57-to-candidate.diff` — LLM dispatcher-composition-only delta for the changed support file
- `u003-mod-fleet57-to-candidate.diff` — single re-export delta
- `u002-composer-fleet57-to-candidate.diff` and `web-permission-backend-fleet57-to-candidate.diff` — post-fleet57 feature deltas inspected for interaction with this lane
- `diffstat-fleet57-to-candidate.txt` — whole-commit diffstat showing post-fleet57 surfaces accounted for
- `binary-verification.json` and `build-manifest-copy.json` — binary freshness facts
- `runtime-summary.json` and `lock-probe*.json` — runtime lock outcome
- `excerpts/` — small exact Rust candidate and TypeScript oracle excerpts with line numbers
- `logs/file-picker-search.txt` — exact scoped picker-seam search
- `commands.log` — command/evidence chronology
