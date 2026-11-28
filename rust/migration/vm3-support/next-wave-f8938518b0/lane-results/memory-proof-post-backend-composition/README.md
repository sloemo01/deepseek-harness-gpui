# Memory proof post-backend-composition lane

Base: `f8938518b0aef7fad1ef40e23f1ceb00ab0d680c`  
Branch: `vm3rem5/memory-proof-post-backend-composition`  
Local commit: `1777c65f4e1374daa69f2d4c9407fffb77823b11`

Machine-readable result: [`report.json`](report.json).

## Result

Status: partial, with real boundedness fixes committed. The smallest safe composer/session-controller RSS harness now compiles and passes and is far below the 150 MiB budget:

- turn profile: 8.046875 MiB composed baseline, 16.15625 MiB after 150 turns / 1201 events (+8.109375 MiB)
- lifecycle profile: 8.046875 MiB start, 11.90625 MiB after 40 create/dispose cycles (+3.859375 MiB)

This is not a complete desktop shell + backend launch/idle process-tree proof. The only process-tree sample obtained is shell-only and indicative: one `dsh-gpui` process, 86.406 MiB peak / 86.359 MiB at 10s idle, with no backend or Node process observed. Its binary came from another lane's transient `/tmp` target and later disappeared, so it is not acceptance evidence.

## Confirmed and fixed defects

1. Control stream receiver drop did not unregister the server-side sender until a later broadcast prune. Fixed in `rust/crates/api/session-controller/src/units/u002/control.rs` with `StreamRegistration`/`SessionControlStream`.
2. `ListenerBuffer` had manual disposal but no Rust `Drop` bridge matching the TypeScript `finally`/`Symbol.dispose` lifecycle. Fixed in `rust/crates/api/session-controller/src/units/u002/listeners.rs`.
3. Session projection listener ownership formed a Rust `Arc` reclaimability hazard and removal did not invoke the unsubscribe closure. Fixed in `rust/crates/api/session-controller/src/units/u003/manager.rs`.
4. `HostProcess` moved its child into a detached monitor, defeating `kill_on_drop(true)` when the owner was abandoned. Fixed in `rust/crates/host/src/supervisor.rs` and validated by a Unix regression test.
5. The backend session-controller dependency graph compiled GPUI through `dsh-session-session-projection -> dsh-experimental-timeline -> dsh-ui-prelude -> gpui`. Fixed by splitting timeline's default `ui` feature and using `default-features = false` in session projection, while keeping platform-neutral timeline units available without UI.

Exact line references are in `evidence/final-line-index.json`; oracle excerpts are in `evidence/oracle-memory-invariants.txt`; dependency proof is in `evidence/dependency-paths.json`.

## Validation evidence

- `cargo-check-final.log`: combined focused cargo check passed.
- `cargo-test-session-controller.log`: focused regression tests passed; the broader lib run had 48 passes and 2 unrelated failures in unchanged `projection_publication` tests.
- `composer-memory-final.log`: composer memory harness passed 2/2 with the RSS values above.
- `cargo-test-host-drop.log`: host abandonment regression passed 1/1.
- `cargo-check-timeline-no-ui.log`: no-UI timeline check passed.
- `cargo-test-timeline-no-ui.log`: no-UI timeline tests passed 25/25.
- `rustfmt-final.log`: formatting check passed.

The required temporary target `/tmp/dsh5-memory-proof-post-backend-composition-target` was removed after validation; it had grown to about 1.7 GiB.

## Remaining blockers

- Full launch/idle/backend process-tree proof is still unavailable. `evidence/dsh-dependency-ui-paths.json` shows `apps/dsh` still normal-depends on broad web/GPUI client composition through `dsh-app-web` and `dsh-boot-app-boot`; making a minimal native backend launch artifact is broad composition work outside this lane.
- Static composition still contains the Node compatibility seam: `runtime_boot.rs` constructs `NodeJsBridge` at line 457 and installs a legacy resolver at line 508; `inventory.rs` has 216 `LegacyAdmission` entries. Because the full backend launch is blocked, this lane could not determine whether a minimal boot actually spawns Node.
- Two unchanged `projection_publication` tests fail independently of these memory fixes; they were not expanded into this lane's scope.
