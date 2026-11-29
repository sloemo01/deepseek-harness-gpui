# fleet57 upload-gates-retry-residual evidence

- lane: `upload-gates-retry-residual`
- exact Rust/GPUI candidate: `4265dcaee0524760e053106a80a1dab890e3831f` (`git show` objects, never the mutable parent checkout)
- immediate complete baseline used only as prior evidence: fleet56 exact candidate `71192adb8480ad4c6102f808a241edc620829e61`
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at clean HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`git status --short` line count 0)
- verdict: **fail** — 10 oracle-visible upload/retry/prompt-acceptance defects remain residual at exact candidate `4265dcae`
- runtime: **blocked-lock-contention**; no product process launched, no screenshots, no lock stolen

## Independent exact-candidate revalidation, not copied fleet56 conclusions

`collect_static.py` records exact embedded commands and generates `static-mechanical-checks.json` from `git show 4265dcaee0524760e053106a80a1dab890e3831f:<path>` blobs. Mechanical facts:

1. `rust/apps/dsh-gpui/src/main.rs` is **byte-identical** to fleet56: 23,199 lines in both commits and identical file sha256 `b257e3dfda079b454972b232f0f27f16f9810d1aea01fafba791b5e468426b50`. Therefore all thirteen decisive upload/composer function bodies (intake, upload start, removal, retry, ready-row clearing, upload-held gate, prompt attachment capture, submit admission, echo registration, prompt serialization, upload transport, command execution, and session reconciliation), both outer `ExternalPaths` drop handlers, and both composer progress/settled event arms are unchanged at exactly the same lines.
2. The fleet56→candidate focused `main.rs` diff (`main-diff-fleet56-to-candidate.patch`) is empty; changed upload/intake/retry/progress/picker/cancellation/echo/reconcile/concurrency token lines: **0**.
3. Supporting `service.rs`, `input_bar.rs`, `apply.rs`, file-upload `host.rs`/`http.rs`, `launch.rs`, remote-access, reusable hub, attachment view, and session-controller `u003` files are byte-identical to fleet56 (`static-mechanical-checks.json`). `u002/composer.rs` and `u002/mod.rs` are also byte-identical; `u002/projection_publication.rs` changes only a test expectation list by adding `title` (`u002-session-controller-fleet56-to-candidate.diff`, `u002-session-controller-checks.json`).
4. `desktop_remote.rs` is the only lane-supporting file that changed. Its complete diff (`desktop-remote-fleet56-to-candidate.diff`) adds `remoteConnection/status` and `remoteConnection/pairingRequests` endpoints. The exact owner `PeerScope` invocation segment remains byte-identical, now lines 115-123, with `PrincipalKind::Owner` at line 118.
5. `inputbar-fleet56-to-candidate.diff` is empty.
6. The post-fleet56 surfaces named for this candidate—Web failed-turn context/error layout, browser time-zone prompts, injected-context disclosures, oracle Bash request schema, live subagent tool descriptions, rooted session file paths, native desktop remote connection status/pairing, standalone file sandbox approvals, and session-title projection—appear in `diffstat-fleet56-to-candidate.txt` outside the active upload/composer product path. None touches `rust/apps/dsh-gpui/src/main.rs` or the reusable upload/service/apply/host/http files compared here.
7. The scoped `@` file-reference menu remains a mention/reference surface. `logs/file-picker-search.txt` shows reusable Rust picker seams only in `u119b`/`u121b`; there are no `apps/dsh-gpui/src` hits for `prompt_for_paths`, `pick_files`, `bind_file_picker`, `bindFilePicker`, or `FilePickerFace`.
8. Oracle comparison is mechanical, not hand-waved: exact oracle line excerpts are under `excerpts/oracle-*`, exact Rust line excerpts under `excerpts/rust-*`, and needle locations are in `oracle-mechanical-checks.json` / `static-mechanical-checks.json`.

## Binary freshness and runtime serialization

`binary-verification.json` records verification before any launch attempt:

- manifest: `/Users/devin/dsh-fleet57-runtime/build-manifest.json` (copied to `build-manifest-copy.json`)
- manifest candidate: exact `4265dcaee0524760e053106a80a1dab890e3831f`
- manifest built at: `2026-11-29T13:44:49.602918+00:00`
- `dsh` sha256 `09e54515931bff0ff1ce0f12511218d4191d5ef0063a95c0cbfc488d37eae6f5`, size 60634464, mtime `2026-11-29T13:44:49.457772Z`: matched
- `dsh-gpui` sha256 `7363318b4b0651c3a75243ad614fdfac1519ca85cbd73e592d3a0ef60690a1a0`, size 60595840, mtime `2026-11-29T13:44:49.500071Z`: matched
- verification time: `2026-11-29T13:46:06.756895Z`

Runtime outcome is `blocked-lock-contention`. Atomic `mkdir /tmp/dsh57-runtime-lock` probes at `2026-11-29T13:46:25.881975Z`, `2026-11-29T13:47:12.695207Z`, and `2026-11-29T13:49:28.184197Z` failed because the lock was externally owned by `file-rwe-tools-residual` pid 91684. Because no acquisition occurred:

- no `dsh`/`dsh-gpui`/app process was launched;
- launch time: null;
- screenshot time: none;
- no lock owner was removed or overwritten by this lane.

This runtime absence does not create uncertainty for defect determinations: each is a direct exact-candidate control-flow/oracle mismatch, and the decisive product-path code is byte-identical to the immediate fleet56 candidate.

## Defect summary at exact candidate 4265dcae

| id | surface | exact-candidate status | fleet45 overlap |
|---|---|---|---|
| `UPG57-01` | outer drop intake gates for locked composer and machine-busy composer | residual | D7 residual/changed; non-continuable-subagent half remains fixed. The upload-access half of older reports remains stale for owner-local GPUI; locked/machineBusy remains residual. |
| `UPG57-02` | /file picker action and picker intake lifecycle | residual-new-native-shell-regression | D7 changed/new native regression; fleet45 picker existed but was under-gated |
| `UPG57-03` | FIFO upload queue and Host-projected maxConcurrentFileUploads | residual-native-shell-bypass | fixed surface regression introduced by native shell |
| `UPG57-04` | retry supersession and stale upload progress/settlement identity | residual-expanded | D3 residual and expanded in native shell |
| `UPG57-05` | upload cancellation/removal/session-switch/disposal quiescence | residual-expanded | D5 residual in reusable service and expanded by native shell |
| `UPG57-06` | echo-retirement attachment ownership after prompt acceptance | residual | D4 residual |
| `UPG57-07` | prompt acceptance lifecycle when inline-image serialization fails | residual-new-native-shell | not observed in fleet45 |
| `UPG57-08` | prompt acceptance attachment capture/supersession | residual-new-native-shell | not observed in fleet45 |
| `UPG57-09` | cross-session draft attachment movement/rebind | residual-new-native-shell-regression | fixed surface regression introduced by native shell |
| `UPG57-10` | image draft failure/uploading state must reject service submission, not inline | residual-in-library-mitigated-in-native-shell | D2 residual |

Full reproduction steps, exact current references, evidence-file lists, and revalidation bases are in `defects.json`. The row-by-row surface matrix is `pass-fail-matrix.json`.

## Owner/permission behavior reclassification at 4265dcae

Fleet45 treated hardcoded `prompt_denied:false`, `cancel_denied:false`, and absent live `fileUploads/upload` access reads as defects by direct comparison with browser oracle `InputBar.tsx:63-65`. Exact-candidate revalidation keeps the fleet52-fleet56 correction:

- `rust/apps/dsh-gpui/src/launch.rs` is byte-identical to fleet56 and still launches a sibling local `dsh desktop-host` process (`desktop-host` argument at line 201).
- `rust/apps/dsh/src/desktop_remote.rs:115-123` constructs the gateway invocation peer with `PrincipalKind::Owner` at line 118. This segment is byte-identical to fleet56 even though the file gained unrelated remoteConnection status/pairing endpoints.
- `rust/crates/api/remote-access/src/units/u009a/mod.rs:269` allows owner principals in `decide`; line 309 allows owner direct filtering. The TypeScript oracle has the same owner rule at `packages/api/remote-access/src/index.ts:202`.
- Therefore fleet45 D1 remains **stale/invalid for owner-local GPUI**. Browser `useAccess` remains required for potentially non-owner browser/shared peers, but constant allowed prompt/cancel composer facts are semantically correct on this owner-local product path. `upload_denied` still carries product session/subagent state (`main.rs:18919-18921`) and is not a missing owner permission check.

This does not excuse independent locked/machineBusy drop bypass `UPG57-01` or missing `/file` picker `UPG57-02`.

## Fixed or still-passing surfaces

- Non-continuable-subagent drop refusal remains fixed in the native drop path (`main.rs:13074-13088`).
- Continuable-subagent image inline semantics remain fixed (`main.rs:13131-13172`; oracle `apply.ts:527-528`).
- Upload-held send gating remains present (`main.rs:13276-13283`, `13399-13408`).
- Prompt acceptance racing remains present (`main.rs:13393-13528` with generation-guarded UI update).
- Low-level file-upload Host exact-Session/rollback/subagent/byte-limit gates remain pass (`host.rs` byte-identical).
- Raw upload HTTP method/content-type/sessionId/no-store gates remain pass (`http.rs` byte-identical).
- Reusable `u121a/apply.rs` cross-session move/rebind remains correct but is not the active native GPUI shell behavior; hence `UPG57-09` still fails on the product path.
- Reusable `u119b/u121b` picker seams exist, but no GPUI production wiring binds or invokes them; hence `UPG57-02` still fails on the product path.

## Artifact index

- `result.json` — machine-readable final lane result
- `defects.json` — ten exact defects with reproduction steps, references, overlap classification, revalidation basis
- `pass-fail-matrix.json` — surface-by-surface pass/fail/fixed/residual matrix
- `static-mechanical-checks.json` — exact commit hashes, object hashes, needle lines, function/segment byte comparisons, owner evidence
- `oracle-mechanical-checks.json` — oracle HEAD, file hashes, exact needle lines
- `main-diff-fleet56-to-candidate.patch` — empty focused `main.rs` diff proving no upload-lifecycle edits
- `inputbar-fleet56-to-candidate.diff` — empty input_bar diff
- `desktop-remote-fleet56-to-candidate.diff` — complete remoteConnection-only delta for the one changed support file
- `diffstat-fleet56-to-candidate.txt` — whole-commit diffstat showing post-fleet56 surfaces accounted for
- `u002-session-controller-fleet56-to-candidate.diff` / `u002-session-controller-checks.json` — proof that prompt-acceptance-adjacent u002 composer files are unchanged except a title test expectation
- `binary-verification.json` and `build-manifest-copy.json` — binary freshness facts
- `runtime-summary.json` and `lock-probe.json` — runtime lock outcome
- `excerpts/` — small exact Rust candidate and TypeScript oracle excerpts with line numbers
- `logs/file-picker-search.txt` — exact scoped picker-seam search
- `commands.log` — command/evidence chronology
