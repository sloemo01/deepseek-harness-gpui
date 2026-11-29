# fleet54 upload-gates-retry-residual evidence

- lane: `upload-gates-retry-residual`
- exact Rust/GPUI candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`
- immediate baseline used only as comparison evidence: fleet53 `6839679c8d6163bd9a392e397c242a1b385b661f`
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at clean HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- verdict: **fail** — 10 oracle-visible upload/retry/prompt-acceptance defects remain residual at the exact candidate
- runtime: **blocked-lock-contention**; no product process was launched and no lock was stolen

## Independent exact-candidate revalidation, not copied fleet53 conclusions

Static inspection used `git show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:<path>` in `/Users/devin/repos/deepseek-harness-gpui`, never the mutable parent checkout. `static-mechanical-checks.json` records hashes, exact line needles, function-body comparisons, segment comparisons, and oracle needle lines.

Decisive facts at candidate `4e9cc501`:

1. All thirteen decisive upload/composer function bodies in `rust/apps/dsh-gpui/src/main.rs` are byte-identical to fleet53 after brace-delimited extraction: intake, upload start, removal, retry, ready-row clearing, upload-held gate, prompt attachment capture, submit admission, echo registration, prompt serialization, upload transport, command execution, and session reconciliation.
2. Both outer `ExternalPaths` drop segments and both composer progress/settled event arms are byte-identical to fleet53.
3. The fleet53→candidate `main.rs` diff (`main-diff-fleet53-to-candidate.patch`, 21,061 bytes) contains **zero** changed lines matching upload/intake/retry/attachment-progress/picker/cancellation/echo-abandonment tokens. Its changes are unrelated model-catalog/project-row work.
4. `service.rs`, `input_bar.rs`, `apply.rs`, file-upload `host.rs`/`http.rs`, `desktop_remote.rs`, `launch.rs`, remote-access, reusable hub, attachment view, and session-controller `u003` files are byte-identical to fleet53. The only session-controller delta is unrelated `u002/composer.rs` tool-readiness/preset routing.
5. The new Remote connection card was specifically reviewed: `main.rs:17058-17094` composes it around the same local `host_bridge`. It does not introduce a non-owner GPUI backend peer and does not revalidate fleet45 D1.
6. The new scoped `@` file-reference work was specifically reviewed: it is a mention/reference surface. `logs/file-picker-search.txt` shows the reusable Rust picker seam exists only in `u119b`/`u121b`; there are no `apps/dsh-gpui/src` hits for `prompt_for_paths`, `pick_files`, `bind_file_picker`, or `FilePickerFace`. It does not implement the oracle `/file` upload picker.

## Binary freshness and runtime serialization

`binary-verification.json` records verification before any launch attempt:

- manifest: `/Users/devin/dsh-fleet54-runtime/build-manifest.json`
- manifest candidate: exact `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`
- manifest built at: `2026-11-29T11:33:17.537254+00:00`
- `dsh` sha256 `694fafc98efc8008d6109e12cfacbee27c808d8d3ca8ed21ce19aa149c188c58`, size 59,126,688, mtime `2026-11-29T11:33:17.313430Z`: matched
- `dsh-gpui` sha256 `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0`, size 59,442,784, mtime `2026-11-29T11:33:17.409582Z`: matched

Runtime outcome is `blocked-lock-contention`. `/tmp/dsh54-runtime-lock` remained continuously owned by other fleet54 lanes during the observation window. This lane's waiter used atomic `mkdir`, never acquired the lock, never stole it, and was terminated before any product process launch. `lock-contention-summary.json` records seven distinct observed owners; `runtime-summary.json` records null launch/screenshot times. Consequently there are no runtime screenshots for this lane. The defect determinations are exact static control-flow/oracle comparisons, for which runtime absence does not create uncertainty.

## Defect summary at exact candidate 4e9cc501

| id | surface | exact-candidate status | fleet45 overlap |
|---|---|---|---|
| `UPG54-01` | outer drop intake gates for locked/machine-busy composer | residual | D7 residual/changed; non-continuable-subagent half fixed; owner-upload half stale |
| `UPG54-02` | `/file` picker action and picker intake lifecycle | residual new-native-shell regression | D7 changed/new native regression |
| `UPG54-03` | FIFO upload queue and Host-projected `maxConcurrentFileUploads` | residual native-shell bypass | fixed surface regression introduced by native shell |
| `UPG54-04` | retry supersession and stale upload progress/settlement identity | residual-expanded | D3 residual and expanded in native shell |
| `UPG54-05` | upload cancellation/removal/session-switch/disposal quiescence | residual-expanded | D5 residual in reusable service and expanded by native shell |
| `UPG54-06` | echo-retirement attachment ownership after prompt acceptance | residual | D4 residual |
| `UPG54-07` | prompt acceptance lifecycle when inline-image serialization fails | residual new-native-shell | not observed in fleet45 |
| `UPG54-08` | prompt acceptance attachment capture/supersession | residual new-native-shell | not observed in fleet45 |
| `UPG54-09` | cross-session draft attachment movement/rebind | residual new-native-shell regression | fixed surface regression introduced by native shell |
| `UPG54-10` | non-ready image upload must reject service submission, not inline | residual in reusable library, mitigated in native click path | D2 residual |

Full reproduction steps, exact references, and evidence-file lists are in `defects.json`. Small exact excerpts are under `excerpts/`; the row-by-row surface matrix is `pass-fail-matrix.json`.

## Owner/permission behavior reclassification

Fleet45 treated hardcoded `prompt_denied:false`, `cancel_denied:false`, and absent live `fileUploads/upload` access reads as defects by direct comparison with browser oracle `InputBar.tsx:63-65`. Exact-candidate revalidation keeps the fleet52/fleet53 correction:

- `rust/apps/dsh-gpui/src/launch.rs:159-207` launches a sibling local `dsh desktop-host` process (`desktop-host` argument at line 201).
- `rust/apps/dsh/src/desktop_remote.rs:112-118` constructs the gateway invocation peer as `PrincipalKind::Owner`.
- `rust/crates/api/remote-access/src/units/u009a/mod.rs:269` allows owner principals in `decide`; lines 309-310 allow owner direct filtering. The TypeScript oracle has the same owner rule at `packages/api/remote-access/src/index.ts:202`.
- The new Remote connection settings composition (`main.rs:17058-17094`) uses the same local host bridge; it manages/shares the local Host but does not turn this GPUI process into a non-owner remote peer.

Therefore fleet45 D1 is **stale/invalid for owner-local GPUI**. Browser `useAccess` remains required for potentially non-owner browser/shared peers, but constant allowed prompt/cancel/upload composer facts are semantically correct on this owner-local product path. This does not excuse independent locked/machine-busy drop bypass `UPG54-01` or the missing `/file` picker `UPG54-02`.

## Fixed or still-passing surfaces

- Non-continuable-subagent drop refusal remains fixed in the native drop path (`main.rs:13118-13132`).
- Continuable-subagent image inline semantics remain fixed (`main.rs:13175-13193`; oracle `apply.ts:527-528`).
- Upload-held send gating remains present (`main.rs:13320-13327`, `13443-13453`).
- Prompt acceptance racing remains present (`main.rs:13508-13544` plus generation-guarded UI update).
- Low-level file-upload Host exact-Session/rollback/subagent/byte-limit gates remain pass (`host.rs` byte-identical; see `excerpts/rust-upload-host-*` and oracle mechanical needles).
- Raw upload HTTP method/content-type/sessionId/no-store gates remain pass (`http.rs` byte-identical; see `excerpts/rust-upload-http-*` and oracle mechanical needles).
- Reusable `u121a/apply.rs` cross-session move/rebind remains correct but is not the active native GPUI shell behavior; hence `UPG54-09` still fails on the product path.
- Reusable `u119b/u121b` picker seams exist, but no GPUI production wiring binds or invokes them; hence `UPG54-02` still fails on the product path.

## Artifact index

- `result.json` — machine-readable final lane result
- `defects.json` — ten exact defects with reproduction steps, references, overlap classification, revalidation basis
- `pass-fail-matrix.json` — surface-by-surface pass/fail/fixed/residual matrix
- `static-mechanical-checks.json` — exact commit hashes, needle lines, function/segment byte comparisons, owner evidence, session-controller delta
- `oracle-mechanical-checks.json` — oracle HEAD, file hashes, exact needle lines
- `main-diff-fleet53-to-candidate.patch` — complete focused `main.rs` diff proving no upload-lifecycle edits
- `binary-verification.json` / `.txt` — binary freshness facts
- `runtime-summary.json` and `lock-contention-summary.json` — runtime lock outcome and owner chronology
- `excerpts/` — small exact Rust candidate and TypeScript oracle excerpts
- `logs/file-picker-search.txt` — exact scoped picker-seam search
- `driver/` — runtime-smoke scripts retained for audit; not executed successfully because the lock was never acquired
