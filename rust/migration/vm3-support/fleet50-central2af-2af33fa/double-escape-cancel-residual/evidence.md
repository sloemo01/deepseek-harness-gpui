# double-escape-cancel-residual validation evidence
Lane: `double-escape-cancel-residual`  
Candidate: `2af33fae601a4cfcadca2582fa313f4737286564`  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: `2026-11-29T09:07:05.251524Z`
## Verdict

**Fail.** The exact candidate regresses the lane: production double-Escape cancellation is absent, not merely semantically imperfect. Static exact-source evidence is decisive; runtime details are below.
## Freshness and exact-source method
- Manifest `/Users/devin/dsh-fleet50-runtime/build-manifest.json`: candidate `2af33fae601a4cfcadca2582fa313f4737286564`, built at `2026-11-29T08:54:13.563823+00:00`.
- `dsh` sha256 `d2f7da81d0f264f50e8178990d841dba2b2f0a37f4696bedb2e5aa564042a370` and `dsh-gpui` sha256 `80f54590a62bf7b1de56a4bc7c7ec55eb0a0d49597e6c73cc76faaa569e3f08f` exactly matched manifest size/hash at `2026-11-29T09:06:19.356662+00:00`.
- Static inspection used only `git show 2af33fae601a4cfcadca2582fa313f4737286564:<path>`; no branch switch, product-source edit, cargo build, or stale binary inference.
- Exact numbered source excerpts: `candidate-excerpts.txt` and `oracle-excerpts.txt`; mechanical checks: `static-checks.json`, `pass-fail-matrix.json`, `exact-commit-grep.txt`.

## Runtime
- Status: `completed_oracle_mismatch_confirmed`; lock acquired: `True`; process launched: `True`.
- Launch time: `2026-11-29T09:03:44.585351Z`; final screenshot time: `2026-11-29T09:04:25.727655Z`.
- Double-Escape cancellation observed: `False`; Stop-button control cancellation observed: `False`; interpretation: double Escape did not cancel the live stream.
- Caveat: `02-live-stream-before-escape.png` visibly shows streamed integers before the Escape probe, but no later positive cancellation artifact (`assistant_interrupted`, user-aborted `turn/end`, or mock close) appeared. Static source evidence establishes why: no production double-Escape cancellation route exists. The first mock-only attempt did not reach the mock provider and is retained only as `runtime-actions.attempt1-mock-misroute.jsonl`; the completed attempt used real NVIDIA NIM streaming.

## Oracle contract
The oracle requires two independent Escape presses in a focused Conversation region to invoke the same scoped cancellation as Stop; 500 ms default configurable volatile `stopSequenceMs`; inclusive deadline and interval+1 expiry; binding/turn/session/region identity invalidation; reset on other input, pointer/focus/blur/composition/modal/pending-interaction/lifecycle changes; local menu/defaultPrevented arbitration before fixed input; fixed `response.stop` metadata; and composer toast publication of cancellation failures. Exact references are in `oracle-excerpts.txt`.

## Defects
### F50-D1 — blocker, new regression at 2af33fae / fleet44 D1 reopened: Production double-Escape cancellation path is absent

Rust/candidate evidence:
- git diff fleet45..candidate deletes rust/apps/dsh-gpui/src/stop_sequence.rs (202 lines) and removes mod stop_sequence; see fleet45-removal-evidence.txt and fleet45-file-comparison.json
- rust/apps/dsh-gpui/src/main.rs:5045-5079 handles InputBarEvent::Stop but has no Escape event path
- rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:479-496 InputBarEvent has no Escape variant
- rust/apps/dsh-gpui/src/main.rs:9554-9564 Escape only calls close_drawer_surface and stops propagation
- exact-commit grep finds no production cancel_active_session or session/cancel-request route
Oracle evidence:
- packages/client/ui-conversation/tests/stop-shortcut.client.spec.ts:75-82
- packages/client/ui-conversation/src/client/stop-shortcut.ts:31-64
- packages/client/ui-conversation/README.md:159
Reproduction: Start a live streaming turn, focus the composer or chat region, press Escape twice independently within 500 ms. Oracle consumes the first press, then invokes the same scoped cancellation as the Stop button on the second. At this candidate there is no production sequence or cancellation route, so the stream continues.

### F50-D2 — major, new regression/changed latent port: stopSequenceMs timing, reset invalidation, and generation identity semantics have no production implementation; the remaining port is orphaned and incomplete

Rust/candidate evidence:
- rust/crates/client/shortcuts/src/units/u144a/mod.rs:22-35 defines stop_sequence_ms default 500, but exact-commit grep finds no use outside that definition
- rust/crates/client/ui-conversation/src/units/u121c/mod.rs:1-5 exports only contracts; stop.rs and shortcut.rs are not compiled through the unit and have no production references
- orphan rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs:81-85 captures a fixed interval once and uses an empty release closure
- orphan rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs:116-121 hardcodes generation: 0 instead of the oracle binding identity
- no production watcher/reset path exists for non-Escape input, pointer/focus/blur/composition/modal changes, lifecycle, or pending interactions
Oracle evidence:
- packages/client/shortcuts/src/index.ts:9-12
- packages/client/shortcuts/README.md:32
- packages/client/ui-conversation/src/client/stop-sequence.ts:38-52
- packages/client/ui-conversation/src/client/stop-shortcut.ts:58-62
- packages/client/shortcuts/src/client/dom.ts:95-101
Reproduction: Configure shortcuts.stopSequenceMs to a non-default value and repeat the live double-Escape probe with presses inside/outside that interval; oracle timing changes on the next first press. In GPUI no press is armed at all. Likewise, a binding replacement or an ordinary key/pointer interaction cannot invalidate a sequence because none exists.

### F50-D3 — major, residual from fleet45 R4: Fixed response.stop registration and Esc Esc shortcut reference remain absent

Rust/candidate evidence:
- rust/apps/dsh-gpui/src/shortcuts.rs:238-267 production registry registers only ui::fixed_commands(locale)
- rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs:27-52 contains only fixed.move, fixed.select, and fixed.dismiss
- rust/crates/client/ui-conversation/src/units/u121a/apply.rs:394-406 fixed_stop_shortcut/response.stop exists only as a dead helper
- exact-commit grep finds response.stop only in that dead helper and row-sort metadata, never in production registration
Oracle evidence:
- packages/client/ui-conversation/src/client/apply.ts:286-296
- packages/client/ui-conversation/README.md:159
Reproduction: Open the keyboard shortcut reference or inspect fixed-command metadata while streaming. Oracle publishes response.stop as an input fixed action with keys Esc Esc and reserves plain Escape; GPUI fixed registration omits it.

### F50-D4 — major, residual from fleet45 R5: Cancellation failure is recorded but not projected into the oracle composer toast slot

Rust/candidate evidence:
- rust/crates/api/session-controller/src/units/u003/session.rs:625-630 lower layer records prompt_error with PromptOperation::Stop
- rust/apps/dsh-gpui/src/main.rs:13518-13521 writes cancellation failure to runtime.error
- rust/apps/dsh-gpui/src/main.rs:18843-18844 projects notice None and toast None into InputBarFacts
- rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:52-74 implements oracle toast copy but exact-commit grep shows no production caller in main.rs
Oracle evidence:
- packages/api/session-controller/src/client/sessions/session.ts:371-388
- packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:123-141
Reproduction: Force session cancellation or subagent interruption failure while streaming, then use Stop (or double-Escape where implemented). Oracle composer toast shows the diagnostic message and wire code or localized writer-held copy; GPUI leaves the composer toast absent and diverts text to runtime error presentation.

## fleet45 overlap classification

- **changed/regressed** — fleet45 R1 non-Escape/pointer/focus/blur/composition/modal/lifecycle invalidation missing: No production armed sequence remains, so the prior stale-cancel false positive is superseded by total feature loss. The orphaned port still has an empty release closure and no production watchers; not fixed.
- **changed/regressed** — fleet45 R2 Conversation target/region containment missing: No production Escape target resolution remains. EscapeTargetFacts exists only in the orphaned u121c file.
- **fixed narrowly / moot** — fleet45 R3 capture/menu/defaultPrevented ordering: The shell Escape fallback is now bubble-phase and the composer menu child can stop propagation first, so the specific capture preemption is removed. This is not a functional fix because no fixed stop sequence runs after arbitration.
- **changed/regressed** — fleet45 R6 pending-interaction source mismatch: The wrong inbox predicate is gone with the production path. The orphan trait names has_pending_interaction but has no production adapter or watcher.
- **residual** — fleet45 R4 response.stop fixed registration missing: Production fixed registry still omits response.stop.
- **residual** — fleet45 R5 cancellation failure composer toast missing: InputBarFacts.toast remains hardcoded None.
- **new regression/reopened** — fleet44 D1 no production double-Escape cancellation path: Fleet45 had a production path, however defective; 2af33fae deletes it.
- **changed/regressed** — fleet44 D2 timing/config/generation semantics absent or dead: A stop_sequence_ms data field remains, but there is no operational consumer; orphan generation is hardcoded zero.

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
