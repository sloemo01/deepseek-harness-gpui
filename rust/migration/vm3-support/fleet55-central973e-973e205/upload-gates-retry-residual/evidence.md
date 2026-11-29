# fleet55 upload-gates-retry-residual evidence

- lane: `upload-gates-retry-residual`
- exact Rust/GPUI candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb` (`git show` object, never the mutable parent checkout)
- immediate complete baseline used only as prior evidence: fleet54 exact candidate `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at clean HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- verdict: **fail** — 10 oracle-visible upload/retry/prompt-acceptance defects remain residual at exact candidate `973e2052`
- runtime: **blocked-lock-contention**; no product process was launched, no screenshots exist for this lane, and no lock was stolen

## Independent exact-candidate revalidation, not copied fleet54 conclusions

Static inspection used `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:<path>` in `/Users/devin/repos/deepseek-harness-gpui`. `collect_static.py` records the exact embedded commands and generates `static-mechanical-checks.json` with file/object hashes, exact needle lines, function-body comparisons, segment comparisons, oracle needle lines, and small line-numbered excerpts.

Decisive facts at candidate `973e2052`:

1. All thirteen decisive upload/composer function bodies in `rust/apps/dsh-gpui/src/main.rs` are byte-identical to fleet54 after brace-delimited extraction: intake, upload start, removal, retry, ready-row clearing, upload-held gate, prompt attachment capture, submit admission, echo registration, prompt serialization, upload transport, command execution, and session reconciliation. Current exact ranges are in `static-mechanical-checks.json`.
2. Both outer `ExternalPaths` drop segments and both composer progress/settled event arms are byte-identical to fleet54.
3. The fleet54→candidate `main.rs` diff (`main-diff-fleet54-to-candidate.patch`, 15,911 bytes) contains **zero** changed lines matching upload/intake/retry/attachment-progress/picker/cancellation/echo-abandonment tokens. Its visible edits are host-event/question plumbing and unrelated post-fleet54 surfaces.
4. `service.rs`, `input_bar.rs`, `apply.rs`, file-upload `host.rs`/`http.rs`, `launch.rs`, remote-access, reusable hub, attachment view, and session-controller `u003` files are byte-identical to fleet54.
5. `desktop_remote.rs` did change for live desktop permission presets/provider plumbing, but the exact gateway invocation `PeerScope` segment remains byte-identical and still constructs `PrincipalKind::Owner` at `desktop_remote.rs:114-122` (`PrincipalKind::Owner` line 117).
6. The post-fleet54 live desktop permission presets, configured browser models, native-manager browser plugin controls, browser shortcut dialog, live-profile event-broker questions, oracle Plugins bundle eligibility, browser landing/settings theme surfaces, desktop model-provider settings, and answered-Ask native reply bubbles were accounted for. They do not alter any decisive upload/composer function or segment listed above.
7. The scoped `@` file-reference menu remains a mention/reference surface. `logs/file-picker-search.txt` shows reusable Rust picker seams only in `u119b`/`u121b`; there are no `apps/dsh-gpui/src` hits for `prompt_for_paths`, `pick_files`, `bind_file_picker`, `bindFilePicker`, or `FilePickerFace`. It does not implement the oracle `/file` upload picker.

## Binary freshness and runtime serialization

`binary-verification.json` records verification before any launch attempt:

- manifest: `/Users/devin/dsh-fleet55-runtime/build-manifest.json` (copied to `build-manifest-copy.json`)
- manifest candidate: exact `973e20525b92dc7cd03d9f693c4dac30531dc9eb`
- manifest built at: `2026-11-29T12:16:25.255056+00:00`
- `dsh` sha256 `df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b`, size 60,532,864, mtime `2026-11-29T12:16:25.071842Z`: matched
- `dsh-gpui` sha256 `4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a`, size 60,422,256, mtime `2026-11-29T12:16:25.150272Z`: matched
- verification time: `2026-11-29T12:20:35.611558Z`

Runtime outcome is `blocked-lock-contention`. The first atomic probe at about `12:17Z` failed because another lane owned `/tmp/dsh55-runtime-lock`. The lane then ran an atomic-`mkdir` waiter from `12:21:23Z` through `12:26:02Z`; it never acquired the lock. `lock-contention-summary.json` records 138 observations and 9 distinct observed owner lanes. The waiter was terminated only after verifying it had never acquired the lock. Because no acquisition occurred:

- no `dsh`/`dsh-gpui`/app process was launched;
- launch time: null;
- screenshot time: none;
- runtime state `/tmp/dsh55-upload-gates-runtime` was never created and is absent;
- no lock owner was removed or overwritten by this lane.

This runtime absence does not create uncertainty for the defect determinations: each is a direct exact-candidate control-flow/oracle mismatch, and the decisive code is byte-identical to the immediately preceding candidate except for line shifts.

## Defect summary at exact candidate 973e2052

| id | surface | exact-candidate status | fleet45 overlap |
|---|---|---|---|
| `UPG55-01` | outer drop intake gates for locked/machine-busy composer | residual | D7 residual/changed; non-continuable-subagent half fixed; owner-upload half stale |
| `UPG55-02` | `/file` picker action and picker intake lifecycle | residual new-native-shell regression | D7 changed/new native regression |
| `UPG55-03` | FIFO upload queue and Host-projected `maxConcurrentFileUploads` | residual native-shell bypass | fixed surface regression introduced by native shell |
| `UPG55-04` | retry supersession and stale upload progress/settlement identity | residual-expanded | D3 residual and expanded in native shell |
| `UPG55-05` | upload cancellation/removal/session-switch/disposal quiescence | residual-expanded | D5 residual in reusable service and expanded by native shell |
| `UPG55-06` | echo-retirement attachment ownership after prompt acceptance | residual | D4 residual |
| `UPG55-07` | prompt acceptance lifecycle when inline-image serialization fails | residual new-native-shell | not observed in fleet45 |
| `UPG55-08` | prompt acceptance attachment capture/supersession | residual new-native-shell | not observed in fleet45 |
| `UPG55-09` | cross-session draft attachment movement/rebind | residual new-native-shell regression | fixed surface regression introduced by native shell |
| `UPG55-10` | non-ready image upload must reject service submission, not inline | residual in reusable library, mitigated in native click path | D2 residual |

Full reproduction steps, exact current references, evidence-file lists, and revalidation bases are in `defects.json`. The row-by-row surface matrix is `pass-fail-matrix.json`.

## Owner/permission behavior reclassification at 973e2052

Fleet45 treated hardcoded `prompt_denied:false`, `cancel_denied:false`, and absent live `fileUploads/upload` access reads as defects by direct comparison with browser oracle `InputBar.tsx:63-65`. Exact-candidate revalidation keeps the fleet52/fleet53/fleet54 correction:

- `rust/apps/dsh-gpui/src/launch.rs` is byte-identical to fleet54 and still launches a sibling local `dsh desktop-host` process (`desktop-host` argument at line 201).
- `rust/apps/dsh/src/desktop_remote.rs:114-122` constructs the gateway invocation peer with `PrincipalKind::Owner` at line 117. This segment is byte-identical to fleet54 even though the surrounding file changed for live permission presets/provider plumbing.
- `rust/crates/api/remote-access/src/units/u009a/mod.rs:269` allows owner principals in `decide`; line 309 allows owner direct filtering. The TypeScript oracle has the same owner rule at `packages/api/remote-access/src/index.ts:202`.
- Therefore fleet45 D1 remains **stale/invalid for owner-local GPUI**. Browser `useAccess` remains required for potentially non-owner browser/shared peers, but constant allowed prompt/cancel composer facts are semantically correct on this owner-local product path. `upload_denied` still carries product session/subagent state (`main.rs:18916-18917`) and is not a missing owner permission check.
- The new live permission presets do not revalidate D1 because they do not change the owner principal used by the local GPUI host invocation path. The Remote connection settings composition at `main.rs:17010-17049` is still constructed around the same local `host_bridge` and does not create a non-owner GPUI backend peer.

This does not excuse independent locked/machine-busy drop bypass `UPG55-01` or missing `/file` picker `UPG55-02`.

## Fixed or still-passing surfaces

- Non-continuable-subagent drop refusal remains fixed in the native drop path (`main.rs:13069-13083`).
- Continuable-subagent image inline semantics remain fixed (`main.rs:13126-13167`; oracle `apply.ts:527-528`).
- Upload-held send gating remains present (`main.rs:13271-13278`, `13397-13404`).
- Prompt acceptance racing remains present (`main.rs:13388-13523` with generation-guarded UI update).
- Low-level file-upload Host exact-Session/rollback/subagent/byte-limit gates remain pass (`host.rs` byte-identical; see `excerpts/rust-upload-host-*` and oracle mechanical needles).
- Raw upload HTTP method/content-type/sessionId/no-store gates remain pass (`http.rs` byte-identical; see `excerpts/rust-upload-http-*` and oracle mechanical needles).
- Reusable `u121a/apply.rs` cross-session move/rebind remains correct but is not the active native GPUI shell behavior; hence `UPG55-09` still fails on the product path.
- Reusable `u119b/u121b` picker seams exist, but no GPUI production wiring binds or invokes them; hence `UPG55-02` still fails on the product path.

## Artifact index

- `result.json` — machine-readable final lane result
- `defects.json` — ten exact defects with reproduction steps, references, overlap classification, revalidation basis
- `pass-fail-matrix.json` — surface-by-surface pass/fail/fixed/residual matrix
- `static-mechanical-checks.json` — exact commit hashes, object hashes, needle lines, function/segment byte comparisons, owner evidence
- `oracle-mechanical-checks.json` — oracle HEAD, file hashes, exact needle lines
- `main-diff-fleet54-to-candidate.patch` — complete focused `main.rs` diff proving no upload-lifecycle edits
- `diffstat-fleet54-to-candidate.txt` — whole-commit diffstat tail showing the post-fleet54 surfaces accounted for
- `binary-verification.json` and `build-manifest-copy.json` — binary freshness facts
- `runtime-summary.json` and `lock-contention-summary.json` — runtime lock outcome and owner chronology
- `excerpts/` — small exact Rust candidate and TypeScript oracle excerpts with line numbers
- `logs/file-picker-search.txt` — exact scoped picker-seam search
- `driver/` — runtime-smoke scripts retained for audit; never executed because the lock was never acquired
- `commands.log` — command/evidence chronology
