# double-escape-cancel-residual validation evidence
Lane: `double-escape-cancel-residual`  
Candidate: `c9ff5b7565c004d124b2c523119c712b01256938`  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: `2026-11-29T10:22:13.904657Z`

## Verdict

**Fail.** Exact candidate `c9ff5b7565c004d124b2c523119c712b01256938` still has no production double-Escape cancellation path. This is mechanically decisive independent of runtime flakiness: the shell Escape handler only closes drawer chrome and stops propagation, the composer event enum has no Escape variant, the fleet45 production `stop_sequence.rs` file is deleted, and the surviving `u121c` port is orphaned. Timing, reset, generation, fixed metadata, and failure-toast semantics therefore remain absent or incomplete.

## Freshness and exact-source method

- Manifest `/Users/devin/dsh-fleet52-runtime/build-manifest.json`: candidate `c9ff5b7565c004d124b2c523119c712b01256938`, built at `2026-11-29T09:59:45.796335+00:00`.
- Verified `dsh` and `dsh-gpui` sha256/size against the manifest in `binary-verification.json`; `dsh-gpui` sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`.
- Static inspection used only `git show c9ff5b7565c004d124b2c523119c712b01256938:<path>` / `git grep c9ff5b7565c004d124b2c523119c712b01256938`; no branch switch, product-source edit, cargo build, or stale binary inference.
- Exact numbered excerpts: `candidate-excerpts.txt` and `oracle-excerpts.txt`; mechanical checks: `static-checks.json`, `pass-fail-matrix.json`, `exact-commit-grep.txt`, `fleet45-file-comparison.json`, `fleet45-removal-evidence.txt`.

## Runtime

- Status: `inconclusive-driver-or-provider-evidence`; no attempt produced positive cancellation evidence. One attempt reached a visible streaming transcript, but the provider/backend stalled before a durable final stream row, so the runtime probe is corroborative only and exact-source static evidence remains decisive. See `runtime-summary.json`.
- Launch: `2026-11-29T10:21:16.538473Z`; final screenshot: `2026-11-29T10:21:24.741014Z`; lock actions are in `runtime-actions.jsonl` and `lock-observations.json`.
- Driver/provider attempts (`attempt1-unfocused-*` through `attempt6-type-noop-*`, plus the unprefixed final driver-error files) are retained only as negative-control/debug evidence; they are not used for the verdict. `runtime-summary.json` classifies each attempt.

## Oracle contract

The oracle requires two independent Escape presses in a focused Conversation region to invoke the same scoped cancellation as Stop; volatile `stopSequenceMs` defaults to 500 ms; inclusive deadline and interval+1 expiry; binding/turn/session/region identity invalidation; reset on other input, pointer/focus/blur/composition/modal/pending-interaction/lifecycle changes; local menu/defaultPrevented arbitration before fixed input; fixed `response.stop` metadata; and composer toast publication of cancellation failures. Exact references are in `oracle-excerpts.txt`.

## Defects

### F52-D1 — blocker, residual post-fleet45 regression / fleet44 D1 reopened; still present at c9ff5b75: Production double-Escape cancellation path is absent

Reproduction: Start a live streaming turn, focus the composer or chat region, press Escape twice independently within 500 ms. Oracle consumes the first press and uses the second to invoke the same scoped cancellation as Stop; in this candidate no production Escape sequence or cancellation route exists, so the stream continues.

Rust/candidate evidence:
- rust/apps/dsh-gpui/src/main.rs:5163-5244 handles InputBarEvent::Stop but has no Escape event path
- rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:479-496 InputBarEvent has no Escape variant
- rust/apps/dsh-gpui/src/main.rs:9727-9737 Escape only close_drawer_surface and stop_propagation
- git diff fleet45..candidate deletes rust/apps/dsh-gpui/src/stop_sequence.rs; exact grep finds no cancel_active_session or session/cancel-request host route
Oracle evidence:
- packages/client/ui-conversation/tests/stop-shortcut.client.spec.ts:75-82
- packages/client/ui-conversation/src/client/stop-shortcut.ts:31-64
- packages/client/ui-conversation/README.md:159

### F52-D2 — major, residual/changed post-fleet45 regression; no central-c9ff repair: stopSequenceMs timing, reset invalidation, and generation identity semantics have no production implementation; the remaining port is orphaned and internally incomplete

Reproduction: Configure shortcuts.stopSequenceMs to a non-default value and repeat double-Escape probes inside/outside the interval, or mutate focus/pointer/modal/pending-interaction/turn/binding state between presses. Oracle rereads the volatile interval at each first press, uses inclusive deadline and interval+1 expiry, and invalidates by binding/turn/session/region/input lifecycles; GPUI has no operational sequence at all.

Rust/candidate evidence:
- rust/crates/client/shortcuts/src/units/u144a/mod.rs:25-33 defines stop_sequence_ms default 500 but exact grep finds no production use
- rust/crates/client/ui-conversation/src/units/u121c/mod.rs:1-5 exports only contracts; stop.rs and shortcut.rs are not compiled through the unit
- orphan rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs:81-85 captures one fixed interval and uses an empty release closure
- orphan rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs:116-121 hardcodes generation: 0 instead of binding identity
- rust/apps/dsh-gpui/src/main.rs:20694-20701 has generic shortcut dispatch, shell Escape fallback, and pointer modality tracking but no sequence reset
Oracle evidence:
- packages/client/shortcuts/src/index.ts:9-12
- packages/client/shortcuts/README.md:32
- packages/client/ui-conversation/src/client/stop-sequence.ts:38-52
- packages/client/ui-conversation/src/client/stop-shortcut.ts:58-62
- packages/client/shortcuts/src/client/dom.ts:95-101
- packages/client/ui-conversation/tests/stop-shortcut.client.spec.ts:96-139

### F52-D3 — major, residual from fleet45 R4: Fixed response.stop registration and Esc Esc shortcut reference remain absent

Reproduction: Open keyboard shortcut reference or inspect fixed-command metadata while streaming. Oracle publishes response.stop as an input fixed action with keys Esc Esc and reserves plain Escape; GPUI production fixed registration omits it.

Rust/candidate evidence:
- rust/apps/dsh-gpui/src/shortcuts.rs:238-267 production registry registers only ui::fixed_commands(locale)
- rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs:27-52 contains fixed.move, fixed.select, fixed.dismiss only
- rust/crates/client/ui-conversation/src/units/u121a/apply.rs:394-406 fixed_stop_shortcut/response.stop exists only as dead helper
- exact-commit response.stop grep otherwise finds only row-sort metadata
Oracle evidence:
- packages/client/ui-conversation/src/client/apply.ts:286-296
- packages/client/ui-conversation/README.md:159

### F52-D4 — major, residual from fleet45 R5: Cancellation failure is recorded at the lower layer but not projected into the oracle composer toast slot

Reproduction: Force session cancellation or subagent interruption failure while streaming, then use Stop. Oracle composer toast announces the diagnostic message/code or writer-held copy; GPUI leaves InputBarFacts.toast absent and diverts text to runtime error presentation.

Rust/candidate evidence:
- rust/crates/api/session-controller/src/units/u003/session.rs:625-630 lower layer records prompt_error with PromptOperation::Stop
- rust/apps/dsh-gpui/src/main.rs:13691-13705 stop_composer writes cancellation failure to runtime.error
- rust/apps/dsh-gpui/src/main.rs:19082-19083 projects notice None and toast None into InputBarFacts
- rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs implements oracle copy but exact grep shows no production caller in main.rs
Oracle evidence:
- packages/api/session-controller/src/client/sessions/session.ts:371-388
- packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:123-141

## fleet45 overlap classification

- **changed/regressed, not fixed** — fleet45 R1 non-Escape/pointer/focus/blur/composition/modal/lifecycle invalidation missing: no production armed sequence remains, so the prior wrong-state risk is superseded by total feature loss. The orphaned port still has an empty release closure and no production watchers.
- **changed/regressed, not fixed** — fleet45 R2 Conversation target/region containment missing: no production Escape target resolution remains; `EscapeTargetFacts` occurs only in the orphaned u121c file.
- **fixed narrowly / moot** — fleet45 R3 capture/menu/defaultPrevented ordering: shell Escape fallback is bubble-phase and the composer menu child can stop propagation first. This is not a functional fix because no fixed stop sequence runs after arbitration.
- **residual** — fleet45 R4 `response.stop` fixed registration missing.
- **residual** — fleet45 R5 cancellation failure composer toast missing.
- **changed/regressed, not fixed** — fleet45 R6 pending-interaction source mismatch: the wrong production predicate disappeared with the production path; the orphan trait is not wired.
- **residual post-fleet45 regression** — fleet44 D1/no-production-path is reopened: fleet45 had a defective production path, while c9ff5b75 still deletes it.
- **residual/changed** — fleet44 D2 timing/config/generation semantics absent or dead: a data field and orphaned sequence exist, but no operational consumer exists.

## Pass/fail matrix summary

- `fail` — production double-Escape cancellation path exists
- `fail` — first Escape arms and second Escape cancels through same scoped cancel operation as Stop button
- `fail` — stopSequenceMs is validated/synchronized and reread by production sequence
- `fail` — inclusive endpoint, interval+1 expiry, and volatile reread operate in production
- `fail` — session/turn/generation/region identity invalidation is production-wired
- `fail` — non-Escape input, pointer, focus, blur, composition, modal mutation, and lifecycle reset production sequence
- `fail` — Conversation occurrence/region hit-test ownership equivalent exists
- `pass_static_partial` — composer menu/local child arbitration can run before shell bubble Escape fallback
- `fail` — valid Escape is consumed into a production fixed stop sequence after arbitration
- `fail` — approval/question pending interactions block and invalidate cancellation
- `fail` — production fixed registry publishes response.stop Esc Esc metadata
- `pass_static` — lower-level cancellation failure records promptError op stop
- `fail` — composer toast projects cancellation promptError

## Runtime caveat

The runtime probe is corroboration only where it proves a live stream. The negative static result is exhaustive because no production input route exists; a runtime negative cannot be explained away as timing variance.
