# fleet48 slash Enter execution residual validation

Lane: `slash-enter-execution-residual`  
Candidate: `95f4830e7a686e3877023d3e25579d64674e42f2`  
Oracle: TypeScript/React commit `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (current `/Users/devin/repos/deepseek-harness` HEAD)  
Verdict: **fail — 4 residual defect classes**

This is an exact-commit reread, not a copy of fleet45. Static extraction used `git show 95f4830e7a686e3877023d3e25579d64674e42f2:<path>` for Rust and `git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:<path>` for the oracle. Mechanical results are in `static-analysis.json`; behavior matrix is `pass-fail-matrix.json`.

## Runtime freshness and serialization

- Manifest: `logs/build-manifest.json`
- Manifest candidate commit: `95f4830e7a686e3877023d3e25579d64674e42f2` — exact match.
- Binary build time: `2026-11-29T07:45:08.856644+00:00`.
- Hash verification: `logs/binary-verification.json`.
  - `dsh`: sha256 `8294dee292fa0578279caace3dfc3ca32d2c30cd87c34f406c63872b3214260d`, exact match.
  - `dsh-gpui`: sha256 `3badb930e7f08847752624f4c18cf145c6b66ebcb6b93257a557f3762c90c8f7`, exact match.
- GUI launch time: none.
- Screenshot time: none.
- Reason: `/tmp/dsh48-runtime-lock` was already owned by live lane `memory-base-light`, pid `53200`, acquired `2026-11-29T07:48:45Z` (`runtime-lock-observation.json`). This lane did not steal the lock and did not launch `dsh`/`dsh-gpui`. Consequently there are no screenshots and no runtime inferences. The failures below are direct control-flow evidence at the exact candidate.

## Continuity from fleet45

`logs/function-continuity.json` compares function bodies at fleet45 candidate `94dca89161d346718661593dcac0d0b06be36273` and this candidate. These slash/Enter functions are byte-identical after extraction:

- `ensure_command_catalog`
- `sync_composer_claim`
- `execute_claimed_command`
- `execute_command_line`
- `handle_command_menu_key`
- `pick_command_candidate`
- `command_menu_overlay`
- `submit_composer_admission`

The broader relevant-path diff (`logs/fleet45-to-candidate-relevant-paths.diff`) contains wave26/visual-parity and trigger maintenance changes, but no change that alters the defect control flow below. Each oracle mismatch was nevertheless reread at the exact candidate.

## Defects

### D1 — residual: typed slash Enter does not strong-wait the catalog; cold/failed catalogs can leak command text as a prompt

Oracle requirement:

- `packages/client/ui-commands/src/client/service.ts:321-345` — Enter adjudication calls `await this.directory.ensureReady(session.sessionId, signal)` before resolving a typed slash command.
- `packages/client/ui-conversation/src/client/input/machine.ts:149-153` — slash drafts enter an adjudicating transaction rather than immediate prompt send.
- `packages/client/ui-conversation/src/client/input/machine.ts:178-183` — adjudication failure produces an error notice.

Candidate control flow:

- `rust/apps/dsh-gpui/src/main.rs:5027-5060` — submit synchronously calls `execute_claimed_command`, then synchronously looks in `command_catalog`; if neither resolves, line 5059 calls ordinary `submit_composer_admission(draft.clone(), *mode, cx)`.
- `rust/apps/dsh-gpui/src/main.rs:12570-12583` — typed command resolution uses only `self.command_catalog.get(session_id.as_str())`; there is no wait for in-flight or unloaded catalog state.
- `rust/apps/dsh-gpui/src/main.rs:12410-12439` — catalog loading is asynchronous. On `commands/list` error, line 12429 stores `Vec::new()` as the catalog. Because line 12411 treats `contains_key` as loaded, that failure is cached permanently for the session.
- `rust/apps/dsh-gpui/src/main.rs:13633-13696` — ordinary prompt admission then accepts the text as prompt content.

Reproduction shape:

1. Open a session whose command catalog has not finished loading, or make `commands/list` fail once.
2. Type a known input command such as `/goal investigate regression` or a known bare command such as `/compact`.
3. Press Enter before catalog readiness.
4. Expected oracle behavior: wait for catalog resolution and either execute/claim or surface an adjudication error. Candidate behavior: cache miss falls through to ordinary prompt admission, so the literal slash text can be sent as a user prompt; after a failed list, this persists because empty is cached.

Fleet45 overlap: **residual** (same defect; relevant function bodies unchanged).

### D2 — residual: claimed command mode is not the slash trigger guard; slash-like arguments can reopen completion and interfere with Enter

Oracle requirement:

- `packages/client/ui-conversation/src/client/input/facade.ts:96-103` — machine phase `claimed` maps to trigger guard tier `claimed`.
- `packages/client/ui-conversation/src/client/input/facade.ts:245-260` — that phase-derived tier is passed into trigger tracking.
- `packages/client/ui-input-trigger/src/client/controller.ts` and facade tracking therefore suppress slash completion while in claimed arguments.

Candidate control flow:

- `rust/apps/dsh-gpui/src/main.rs:12527-12557` — `sync_composer_claim` does track a cached input claim.
- `rust/apps/dsh-gpui/src/main.rs:19165-19172` — the visual/input facts can project `InputPhase::Claimed`.
- But `rust/apps/dsh-gpui/src/main.rs:18966-18971` passes `TriggerGuard { tier: GuardTier::Plain }` to `detect_trigger` for the composer; the toggle path does the same at `13831-13836`.
- `rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs:472-515` — `detect_trigger` suppresses slash triggers only when `guard.tier == GuardTier::Claimed` (line 499). Since the caller never supplies Claimed, slash-like text in command arguments remains trigger-active.

Reproduction shape:

1. Warm the catalog and enter an input-command claim, for example `/goal `.
2. Type an argument containing a token that can scan back to a slash at a valid trigger boundary, such as a slash path or slash-like token.
3. Expected oracle behavior: claimed mode suppresses slash completion while editing arguments. Candidate behavior: detection runs as Plain, so completion state can reopen and capture Enter/navigation meant for the argument/submission flow.

Fleet45 overlap: **residual**. The presence of `composer_claim` does not fix the defect because the trigger guard remains hardcoded Plain.

### D3 — residual, mechanically narrowed but not fixed: menu keyboard arbitration is stale-render dependent; filtered-empty menus still swallow keys and can stale-pick

Oracle requirement:

- `packages/client/ui-input-trigger/src/core/menu.ts:1-15` — empty ready groups auto-close; pending refinement is stale-while-revalidate.
- `packages/client/ui-input-trigger/src/core/menu.ts:77-120` — empty ready groups close.
- `packages/client/ui-input-trigger/src/client/controller.ts:287-295` — Enter with no highlight passes; with a pending refinement it is consumed as an explicit no-op; only a ready highlighted row is picked.
- `packages/client/ui-conversation/src/client/input/editor/keymap.ts:330-340` — Enter is submitted only when trigger arbitration passes.

Candidate control flow:

- `rust/apps/dsh-gpui/src/main.rs:19157-19194` — `InputBarFacts` are constructed before the menu overlay. `enter_claimed` at lines 19187-19189 reads the previous contents of `command_menu_candidates`.
- `rust/apps/dsh-gpui/src/main.rs:19236-19293` — only after facts are fixed does render construct the command menu overlay.
- `rust/apps/dsh-gpui/src/main.rs:13314-13404` — `command_menu_overlay` filters rows for the current query and writes the new row cache at line 13401.
- Therefore the Enter claim is always based on the prior render's candidate cache, not the rows being rendered now.
- `rust/apps/dsh-gpui/src/main.rs:12755-12758` — once the cache is empty, every menu key handler returns without closing or passing semantics.
- `rust/crates/ui-prelude/src/composer_view.rs:145-159` captures up/down/escape whenever `menu_open` is true; `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:843-852` also stops propagation for menu keys while `command_menu_open` is true.

Important narrowing relative to a naive reading: stable empty catalogs are now less likely to render a menu because `slash_trigger_open` checks nonempty catalog/skills at `main.rs:18992-19013`, and the overlay constructor returns `None` when the unfiltered catalog itself is empty (`main.rs:19247-19280`). That does **not** resolve query-filtered empty menus: a nonempty catalog can produce zero rows for the current query at `main.rs:13374-13382`, while the menu remains open.

Reproduction shapes:

1. Fresh ready menu: type `/` when catalog rows exist. On the first render that has rows, `enter_claimed` may still reflect the prior empty cache. Press Enter. Oracle picks the highlighted row; candidate can treat Enter as ordinary submit because `overlay_claimed_enter` is false.
2. Filter transition: type a query that narrows from rows to zero rows. One render can retain stale `enter_claimed=true` from the previous nonempty cache even though the visible overlay has no rows; Enter can pick `candidates[index]` from the previous cache or otherwise behave one generation behind. On the following render the empty cache causes `handle_command_menu_key` to return without action.
3. Empty result navigation: with a nonempty catalog but a query matching nothing, press up/down/escape/tab. Oracle auto-closes the empty ready menu or applies explicit arbitration; candidate captures the keys and then drops them in the empty handler.

Fleet45 overlap: **residual**. The stable-empty-catalog case is narrowed/changed by the nonempty catalog gate, but the stale cache ordering and query-filtered empty menu keyboard failures remain.

### D4 — residual: command admission/transaction handling remains incomplete; detached admission misses are silent and input claims lack the frozen in-flight slot

Oracle requirement:

- `packages/client/ui-conversation/src/client/input/machine.ts:120-145` — each submission gets a frozen attempt/in-flight slot; claimed Enter enters `submitting`.
- `packages/client/ui-conversation/src/client/input/machine.ts:138-140` — repeated Enter during adjudicating/submitting/sending is ignored.
- `packages/client/ui-conversation/src/client/input/machine.ts:185-203` — settlement retains/restores claim and draft correctly on failure.
- `packages/client/ui-commands/src/client/service.ts:420-435` — `commands.execute` admission maps undefined to an error outcome.
- `packages/client/ui-commands/src/client/service.ts:460-478` — detached execution surfaces admission failure as a composer error because no durable command lifecycle exists.

Candidate control flow:

- `rust/apps/dsh-gpui/src/main.rs:12608-12694` — `execute_claimed_command` snapshots draft/attachments and spawns `commands/execute`, but never sets `composer_submitting`, never touches `composer_submit_gate`, and has no per-command in-flight token. It returns `true` immediately at line 12693.
- By contrast, ordinary prompt admission explicitly freezes at `main.rs:13639-13641` and `13696-13698`. This asymmetry is direct evidence that the claimed command path lacks the oracle transaction freeze.
- Repeated Enter during `commands/execute` can therefore spawn overlapping executions. The composer also remains editable; success clears only if the current draft still equals the submitted draft (`12671-12678`), but attachments and claim state are still released on success (`12679-12680`).
- Settled-failure retention is improved/pass-shaped in isolation: `None` becomes `unknown or malformed command` at `12646-12649`, transport/handler failure becomes `runtime.error` at `12682-12687`, and the draft is cleared only on success. This does not close the transaction defect.
- Bare detached commands use `execute_command_line` at `main.rs:12696-12717`. `session.command` returns `RemoteResult<bool>` and maps `None` to `false` (`rust/crates/api/session-controller/src/units/u003/session.rs:650-657`), but `execute_command_line` handles only `Err(error)` at `12709-12714` and discards `Ok(false)`. An admission miss is silent.

Reproduction shapes:

1. Warm catalog; type a valid input command with args and press Enter twice quickly. Expected oracle behavior: second Enter ignored while the first frozen submit transaction is in flight. Candidate behavior: each Enter can spawn `commands/execute` because no busy state is set before detach.
2. Warm catalog; type a valid input command, press Enter, then edit the draft before settlement. Expected oracle behavior: editor/attachments are frozen/read-only until settlement. Candidate behavior: editing remains possible and success/error handling then reconciles against mutable state.
3. Pick or type a bare no-input command whose backend admission returns `None`/false (for example because the catalog snapshot is stale). Expected oracle behavior: composer error notice. Candidate behavior: `Ok(false)` ignored, no lifecycle and no notice.

Fleet45 overlap: **residual**. The settled-error retention half remains improved, but the frozen in-flight transaction and detached admission-miss notice are still missing.

## Pass/fail summary

See `pass-fail-matrix.json` for the machine-readable matrix. Static-pass-shaped rows do not override failing rows:

- Warm typed command dispatch: pass-shaped statically.
- Host command lifecycle channel choice: pass-shaped statically.
- Settled input-claim failure retention: narrow pass-shaped statically.
- Cold/failed catalog behavior: **fail**.
- Claimed-argument slash guard: **fail**.
- Menu Enter/keyboard arbitration: **fail**.
- Command in-flight/admission transaction behavior: **fail**.

## Artifact index

- `static-analysis.json` — mechanical exact-commit needle/check output.
- `pass-fail-matrix.json` — machine-readable behavior matrix.
- `candidate-main-excerpts.txt` — exact candidate `main.rs` evidence excerpts.
- `candidate-crates-excerpts.txt` — exact candidate trigger/composer/input/session excerpts.
- `oracle-typescript-excerpts.txt` — exact TypeScript oracle excerpts.
- `logs/fleet45-to-candidate-relevant-paths.diff` — relevant-path diff from fleet45 candidate to this candidate.
- `logs/function-continuity.json` — byte-identity checks for key slash/Enter functions.
- `logs/binary-verification.json` and `logs/build-manifest.json` — runtime freshness evidence.
- `runtime-lock-observation.json` — serialized runtime lock evidence.
- `logs/exact-commands.log` — command audit trail.
