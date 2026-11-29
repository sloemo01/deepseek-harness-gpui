# fleet53 upload-gates-retry-residual evidence

Lane: `upload-gates-retry-residual`  
Exact candidate: `6839679c8d6163bd9a392e397c242a1b385b661f` (`gpui-rust-rewrite` direct central snapshot)  
Oracle checkout read: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Evidence generated: `2026-11-29T11:01:59.358790Z`  
Result: **fail** — 10 oracle-visible defects remain residual/regressed at the exact candidate.

## Anti-staleness / mechanical revalidation

This is not copied from fleet45 or fleet52 conclusions. Exact candidate blobs were read with `git show 6839679c8d6163bd9a392e397c242a1b385b661f:<path>` into `/tmp/fleet53-upg-src`; hashes, needles, line references, and oracle files were rechecked mechanically. Machine evidence is in:

- `static-mechanical-checks.json`
- `oracle-mechanical-checks.json`
- `defects.json`
- `pass-fail-matrix.json`

Key freshness facts:

- `rust/apps/dsh-gpui/src/main.rs` at exact candidate: sha256 `4b545e739bc3cf24a5788c5235c5997c3e61c9a3ad9ed107358d6da71fb35b31`, 23,122 lines; byte-identical to fleet52 candidate `c9ff5b7565c004d124b2c523119c712b01256938`.
- `u119a/service.rs`, `u119c/input_bar.rs`, `u121a/apply.rs`, and file-upload `u167a/host.rs`/`http.rs` are also byte-identical to fleet52. Service/apply/host/http are byte-identical back to fleet45.
- The c9ff→6839679 focused delta does **not** touch those upload/composer files. It changes backend/profile/tool composition (`desktop_remote.rs`, session-controller prompt composition, profile boot, Cordis worker). `desktop_remote.rs` still constructs every GPUI desktop gateway invocation peer as `PrincipalKind::Owner` at exact candidate lines 112-118.
- Candidate `main.rs` still has zero `fileUploads/upload`, `maxConcurrentFileUploads`, `prompt_for_paths`, `bindFilePicker`, `submission.abandon`, and `.abandon()` occurrences. It still has `on_retire: None` at line 1762, id-only attachment progress/settlement at lines 7327-7369, immediate uncancelable upload tasks at lines 13339-13378, unguarded retry at 13388-13423, `clear_ready_composer_attachments` at 13428 and 13677, and outer drops at 19757/20292.

## Defect summary

| id | surface | exact-candidate status | fleet45 overlap |
|---|---|---|---|
| `UPG53-01` | outer drop intake gates for locked composer and machine-busy composer | residual | D7 residual/changed; non-continuable-subagent half fixed. The upload-access half of older reports is stale for owner-local GPUI; locked/machineBusy remains. |
| `UPG53-02` | /file picker action and picker intake lifecycle | new-native-shell-regression | D7 changed/new native regression; fleet45 picker existed but was under-gated |
| `UPG53-03` | FIFO upload queue and Host-projected maxConcurrentFileUploads | new-native-shell-bypass | fixed surface regression introduced by native shell |
| `UPG53-04` | retry supersession and stale upload progress/settlement identity | residual-expanded | D3 residual and expanded in native shell |
| `UPG53-05` | upload cancellation/removal/session-switch/disposal quiescence | residual-expanded | D5 residual in reusable service and expanded by native shell |
| `UPG53-06` | echo-retirement attachment ownership after prompt acceptance | residual | D4 residual |
| `UPG53-07` | prompt acceptance lifecycle when inline-image serialization fails | residual-new-native-shell | not observed in fleet45; new in native shell and still present |
| `UPG53-08` | prompt acceptance attachment capture/supersession | residual-new-native-shell | not observed in fleet45; new in native shell and still present |
| `UPG53-09` | cross-session draft attachment movement/rebind | new-native-shell-regression | fixed surface regression introduced by native shell |
| `UPG53-10` | image draft failure/uploading state must reject service submission, not inline | residual-in-library-mitigated-in-native-shell | D2 residual; native shell duplicate is mitigated but reusable service remains divergent |

Full reproduction steps and source/oracle references are in `defects.json`; small exact excerpts are in `excerpts/`.

## Owner/permission behavior reclassification

Fleet45 treated hardcoded `prompt_denied:false`, `cancel_denied:false`, and no live `fileUploads/upload` access read as defects by direct comparison with browser oracle `InputBar.tsx:63-65`. Exact candidate revalidation confirms the fleet52 correction:

- `rust/apps/dsh-gpui/src/launch.rs:159-207` launches a sibling local `dsh desktop-host` process.
- `rust/apps/dsh/src/desktop_remote.rs:112-118` constructs the gateway invocation peer as `PrincipalKind::Owner`.
- `rust/crates/api/remote-access/src/units/u009a/mod.rs:267-270` allows owner principals; `:309-310` also allows owner direct filtering. The TypeScript oracle has the same owner rule at `packages/api/remote-access/src/index.ts:202`.

Therefore fleet45 D1 is **stale/invalid for owner-local GPUI**. Browser `useAccess` remains required for potentially non-owner browser peers, but constant allowed prompt/cancel/upload composer facts are semantically correct on this owner-local product path. This does not excuse the independent locked/machineBusy drop-gate defect `UPG53-01`.

## Fixed or still-passing surfaces

- Non-continuable-subagent drop refusal is fixed in the native drop path (`main.rs:13235-13249`).
- Continuable-subagent image inline semantics are fixed in the native drop path (`main.rs:13292-13310`).
- Upload-held send gating remains present (`main.rs:13563-13570`, `13437-13444`).
- Prompt acceptance racing remains present in the active shell (`main.rs:13602-13646` plus generation guard `13665-13670`).
- Low-level file-upload Host exact-Session/rollback/subagent/byte-limit gates remain unchanged/pass (`host.rs` byte-identical; see `excerpts/rust-upload-host-*`).
- Raw upload HTTP method/content-type/sessionId/no-store gates remain unchanged/pass (`http.rs` byte-identical; see `excerpts/rust-upload-http-*`).
- Reusable `u121a/apply.rs` cross-session move/rebind remains correct but is not the active native GPUI shell behavior; hence `UPG53-09` still fails on the product path.
- The c9ff→6839679 `LiveSession.append_many` change serializes concurrent publishers with an append gate. That is positive backend hardening but orthogonal to the local uncancelable/native upload defects above.

## Binary freshness and runtime serialization

`binary-verification.json` records that `/Users/devin/dsh-fleet53-runtime/build-manifest.json` names exact candidate `6839679c8d6163bd9a392e397c242a1b385b661f`, built at `2026-11-29T10:56:56.692688+00:00`, and both `dsh` and `dsh-gpui` sha256/size matched the manifest at `2026-11-29T10:57:12Z`.

Runtime status is tracked in `runtime-summary.json` if the mandated `/tmp/dsh53-runtime-lock` was acquired. This lane used `driver/lock_waiter.py`, which atomically attempts `mkdir` and never steals an owned lock. `lock-wait.log` records observed owners.

Runtime coverage, even when available, is only a limited smoke. It does not create controlled denied-principal/share state, subagent continuation state, failed uploads, retry races, or prompt acceptance supersession. Those defect determinations come from exact candidate static control flow mechanically compared with the oracle.

## Artifact index

- `defects.json` — ten exact defects with reproduction steps, references, overlap classification.
- `pass-fail-matrix.json` — surface-by-surface pass/fail/fixed/residual matrix.
- `static-mechanical-checks.json` — exact commit hashes, needles, byte comparisons, owner-principal evidence.
- `oracle-mechanical-checks.json` — oracle head, file hashes, exact needle lines.
- `binary-verification.json` and `binary-verification.txt` — binary freshness facts.
- `excerpts/` — small exact Rust candidate and TypeScript oracle source excerpts.
- `driver/` — small runtime-smoke scripts used only if the lock is acquired.
- `commands.log` — command chronology.
- `lock-contention-summary.json` — observed runtime-lock owner chronology and proof this lane never acquired/stole the lock.

## Final runtime outcome

`blocked-lock-contention`. No dsh/dsh-gpui process was launched by this lane because /tmp/dsh53-runtime-lock remained continuously owned by other fleet53 lanes during the validation window; atomic mkdir was never successful and no lock was stolen. Binary sha256/size matched the exact fleet53 manifest before the wait.
