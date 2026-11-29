# fleet56 upload-gates-retry-residual evidence

- lane: `upload-gates-retry-residual`
- exact Rust/GPUI candidate: `71192adb8480ad4c6102f808a241edc620829e61` (`git show` objects, never mutable parent checkout)
- immediate complete baseline used only as prior evidence: fleet55 exact candidate `973e20525b92dc7cd03d9f693c4dac30531dc9eb`
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at clean HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`git status --short` line count 0)
- verdict: **fail** — 10 oracle-visible upload/retry/prompt-acceptance defects remain residual at exact candidate `71192adb`
- runtime: **blocked-lock-contention**; no product process launched, no screenshots, no lock stolen

## Independent exact-candidate revalidation, not copied fleet55 conclusions

`collect_static.py` records exact embedded commands and generates `static-mechanical-checks.json` from `git show 71192adb8480ad4c6102f808a241edc620829e61:<path>` blobs. Mechanical facts:

1. All thirteen decisive upload/composer function bodies in `rust/apps/dsh-gpui/src/main.rs` are byte-identical to fleet55 after brace-delimited extraction: intake, upload start, removal, retry, ready-row clearing, upload-held gate, prompt attachment capture, submit admission, echo registration, prompt serialization, upload transport, command execution, and session reconciliation.
2. Both outer `ExternalPaths` drop segments and both composer progress/settled event arms are byte-identical to fleet55.
3. The fleet55→candidate `main.rs` diff (`main-diff-fleet55-to-candidate.patch`) contains **zero** changed lines matching upload/intake/retry/attachment-progress/picker/cancellation/echo-abandonment/concurrency tokens. The diff is 101 insertions/5 deletions but affects unrelated settings/actions/presentation/test surfaces.
4. Supporting `service.rs`, `apply.rs`, file-upload `host.rs`/`http.rs`, `launch.rs`, remote-access, reusable hub, attachment view, and session-controller `u003` files are byte-identical to fleet55.
5. `input_bar.rs` differs by exactly one render-only `.debug_selector(|| "composer-card".into())` line (`inputbar-fleet55-to-candidate.diff`), which does not alter derived drop gates.
6. `desktop_remote.rs` differs by exactly one `profile_llm: llm_runtime.clone()` line (`desktop-remote-fleet55-to-candidate.diff`); the exact owner `PeerScope` invocation segment at 114-122 remains byte-identical and still constructs `PrincipalKind::Owner` at line 117.
7. The post-fleet55 live Models/profile-settings/provider/Think/Plugins/transcript/shortcut/system-prompt surfaces visible in `diffstat-fleet55-to-candidate.txt` do not touch any decisive upload/composer function or segment.
8. The scoped `@` file-reference menu remains a mention/reference surface. `logs/file-picker-search.txt` shows reusable Rust picker seams only in `u119b`/`u121b`; there are no `apps/dsh-gpui/src` hits for `prompt_for_paths`, `pick_files`, `bind_file_picker`, `bindFilePicker`, or `FilePickerFace`.
9. `rust/crates/api/session-controller/src/units/u002/composer.rs` changed only for model request-context recording, model catalog/context-window resolution, and cache token accounting (`u002-composer-fleet55-to-candidate.diff`); it does not alter prompt acceptance, echo retirement, upload ownership, or attachment serialization control flow.

## Binary freshness and runtime serialization

`binary-verification.json` records verification before any launch attempt:

- manifest: `/Users/devin/dsh-fleet56-runtime/build-manifest.json` (copied to `build-manifest-copy.json`)
- manifest candidate: exact `71192adb8480ad4c6102f808a241edc620829e61`
- manifest built at: `2026-11-29T13:05:31.842708+00:00`
- `dsh` sha256 `961d514e8566d7b3ce23bbfd620fd6f387cc508b1f831e2dbfd3e5719191c649`, size 60550000, mtime `2026-11-29T13:05:31.650681Z`: matched
- `dsh-gpui` sha256 `965e85259f389591618204ccfee23d5094fd0c920e309c7a8c6d54995f8f1461`, size 60595824, mtime `2026-11-29T13:05:31.715468Z`: matched
- verification time: `2026-11-29T13:06:28.049223Z`

Runtime outcome is `blocked-lock-contention`. Atomic `mkdir /tmp/dsh56-runtime-lock` was probed once per minute at `2026-11-29T13:07:33.027530Z`, `2026-11-29T13:11:09.081569Z`, and `2026-11-29T13:12:17.655319Z`; all three failed because the lock was externally owned. Observed owners were `memory-base-light` pid 77480, `right-sidebar-panels-residual` pid 80112, and `memory-payload-node-attribution` pid 72718. Because no acquisition occurred:

- no `dsh`/`dsh-gpui`/app process was launched;
- launch time: null;
- screenshot time: none;
- no lock owner was removed or overwritten by this lane.

This runtime absence does not create uncertainty for defect determinations: each is a direct exact-candidate control-flow/oracle mismatch, and the decisive code is byte-identical to the immediate fleet55 candidate except for line shifts or irrelevant additions.

## Defect summary at exact candidate 71192adb

| id | surface | exact-candidate status | fleet45 overlap |
|---|---|---|---|
| `UPG56-01` | outer drop intake gates for locked composer and machine-busy composer | residual | D7 residual/changed; non-continuable-subagent half remains fixed. The upload-access half of older reports remains stale for owner-local GPUI; locked/machineBusy remains residual. |
| `UPG56-02` | /file picker action and picker intake lifecycle | residual-new-native-shell-regression | D7 changed/new native regression; fleet45 picker existed but was under-gated |
| `UPG56-03` | FIFO upload queue and Host-projected maxConcurrentFileUploads | residual-native-shell-bypass | fixed surface regression introduced by native shell |
| `UPG56-04` | retry supersession and stale upload progress/settlement identity | residual-expanded | D3 residual and expanded in native shell |
| `UPG56-05` | upload cancellation/removal/session-switch/disposal quiescence | residual-expanded | D5 residual in reusable service and expanded by native shell |
| `UPG56-06` | echo-retirement attachment ownership after prompt acceptance | residual | D4 residual |
| `UPG56-07` | prompt acceptance lifecycle when inline-image serialization fails | residual-new-native-shell | not observed in fleet45 |
| `UPG56-08` | prompt acceptance attachment capture/supersession | residual-new-native-shell | not observed in fleet45 |
| `UPG56-09` | cross-session draft attachment movement/rebind | residual-new-native-shell-regression | fixed surface regression introduced by native shell |
| `UPG56-10` | image draft failure/uploading state must reject service submission, not inline | residual-in-library-mitigated-in-native-shell | D2 residual |

Full reproduction steps, exact current references, evidence-file lists, and revalidation bases are in `defects.json`. The row-by-row surface matrix is `pass-fail-matrix.json`.

## Owner/permission behavior reclassification at 71192adb

Fleet45 treated hardcoded `prompt_denied:false`, `cancel_denied:false`, and absent live `fileUploads/upload` access reads as defects by direct comparison with browser oracle `InputBar.tsx:63-65`. Exact-candidate revalidation keeps the fleet52-fleet55 correction:

- `rust/apps/dsh-gpui/src/launch.rs` is byte-identical to fleet55 and still launches a sibling local `dsh desktop-host` process (`desktop-host` argument at line 201).
- `rust/apps/dsh/src/desktop_remote.rs:114-122` constructs the gateway invocation peer with `PrincipalKind::Owner` at line 117. This segment is byte-identical to fleet55 even though the file gained one unrelated `profile_llm` install argument.
- `rust/crates/api/remote-access/src/units/u009a/mod.rs:269` allows owner principals in `decide`; line 309 allows owner direct filtering. The TypeScript oracle has the same owner rule at `packages/api/remote-access/src/index.ts:202`.
- Therefore fleet45 D1 remains **stale/invalid for owner-local GPUI**. Browser `useAccess` remains required for potentially non-owner browser/shared peers, but constant allowed prompt/cancel composer facts are semantically correct on this owner-local product path. `upload_denied` still carries product session/subagent state (`main.rs:18919-18921`) and is not a missing owner permission check.

This does not excuse independent locked/machineBusy drop bypass `UPG56-01` or missing `/file` picker `UPG56-02`.

## Fixed or still-passing surfaces

- Non-continuable-subagent drop refusal remains fixed in the native drop path (`main.rs:13074-13088`).
- Continuable-subagent image inline semantics remain fixed (`main.rs:13131-13172`; oracle `apply.ts:527-528`).
- Upload-held send gating remains present (`main.rs:13276-13283`, `13399-13408`).
- Prompt acceptance racing remains present (`main.rs:13393-13528` with generation-guarded UI update).
- Low-level file-upload Host exact-Session/rollback/subagent/byte-limit gates remain pass (`host.rs` byte-identical).
- Raw upload HTTP method/content-type/sessionId/no-store gates remain pass (`http.rs` byte-identical).
- Reusable `u121a/apply.rs` cross-session move/rebind remains correct but is not the active native GPUI shell behavior; hence `UPG56-09` still fails on the product path.
- Reusable `u119b/u121b` picker seams exist, but no GPUI production wiring binds or invokes them; hence `UPG56-02` still fails on the product path.

## Artifact index

- `result.json` — machine-readable final lane result
- `defects.json` — ten exact defects with reproduction steps, references, overlap classification, revalidation basis
- `pass-fail-matrix.json` — surface-by-surface pass/fail/fixed/residual matrix
- `static-mechanical-checks.json` — exact commit hashes, object hashes, needle lines, function/segment byte comparisons, owner evidence
- `oracle-mechanical-checks.json` — oracle HEAD, file hashes, exact needle lines
- `main-diff-fleet55-to-candidate.patch` — complete focused `main.rs` diff proving no upload-lifecycle edits
- `inputbar-fleet55-to-candidate.diff` / `desktop-remote-fleet55-to-candidate.diff` / `u002-composer-fleet55-to-candidate.diff` — complete deltas for nonidentical support files inspected for this lane
- `diffstat-fleet55-to-candidate.txt` — whole-commit diffstat tail showing post-fleet55 surfaces accounted for
- `binary-verification.json` and `build-manifest-copy.json` — binary freshness facts
- `runtime-summary.json` and `lock-probe.json` — runtime lock outcome
- `excerpts/` — small exact Rust candidate and TypeScript oracle excerpts with line numbers
- `logs/file-picker-search.txt` — exact scoped picker-seam search
- `commands.log` — command/evidence chronology
