# fleet54 double-escape-cancel-residual evidence

Lane: `double-escape-cancel-residual`  
Candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`  
Verdict: **fail** — production GPUI still has no wired double-Escape cancellation path. This is unchanged in every relevant respect from the fleet53 baseline even though the candidate contains many unrelated post-fleet53 product changes. Quick double-Escape and the expiry/generation probe left the active model turn without `turn/end` or interruption; the orphan Rust stop files remain uncompiled and still violate volatile timing, watcher release, and generation identity semantics.

## Freshness, serialization, and runtime times

- Runtime manifest candidate is exactly `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` (`build-manifest-copy.json`).
- Binary built at `2026-11-29T11:33:17.537254+00:00`; verified at `2026-11-29T11:35:03.986851Z`.
- `dsh-gpui` sha256 `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0`, size `59442784`, matching the manifest exactly; `dsh` sha256 `694fafc98efc8008d6109e12cfacbee27c808d8d3ca8ed21ce19aa149c188c58`, size `59126688`, also matching (`binary-verification.json`).
- Atomic mkdir lock `/tmp/dsh54-runtime-lock` was acquired by this lane at `2026-11-29T11:37:29.587955Z`, before app launch/GUI driving, and released only after process-tree teardown at `2026-11-29T11:38:01.786816Z`. Earlier lock owners were observed and never stolen (`lock-observations.log`).
- Launch: `2026-11-29T11:37:29.588802Z`; backend Ready: `2026-11-29T11:37:48.735373Z`; screenshots: `11:37:52.060863Z` through `11:38:00.550841Z`; driver exit code `0` (`runtime-summary.json`).
- Isolated temp root `/tmp/dsh54-double-escape-cancel-residual` was removed; no runtime payload/cache/target state was copied to artifacts.

## Runtime reproduction

The driver submitted:

> `ESCAPETEST PRIMARY WRITE EVERY INTEGER FROM 1 THROUGH 5000 ONE PER LINE WITH NO ELLIPSIS NO ABBREVIATION NO SUMMARY CONTINUE UNTIL 5000 DO NOT USE TOOLS`

Session evidence (`session-events-excerpt.txt`, `session-analysis.json`):

- user prompt inserted at seq 0 and surfaced at seq 5;
- `turn/start` seq 1 and `step/start` seq 3;
- model `request/header` seq 7 for `nvidia-nim` / `nvidia/nemotron-3.5-bolt-e4b` with the full tool inventory;
- no `turn/end` and no interrupted assistant message through final collection at `2026-11-29T11:38:01.786477Z`.

Measured probes (`runtime-actions.jsonl`, `runtime-summary.json`):

1. Quick pair: Escape before-timestamps `11:37:53.123049` and `11:37:53.367052` — 244.003 ms apart before-to-before, 233.258 ms after-to-after, and 332.027 ms from first-before to second-after, all inside the oracle default 500 ms interval. After 1.4 s: `turn_end_reasons=[]`, `assistant_interrupted=false`.
2. Expiry/generation probe: presses at `11:37:55.136285`, `11:37:55.950960`, and `11:37:56.202628`. Under oracle semantics the post-expiry second press becomes a fresh first press and the third should cancel. Result: `turn_end_reasons=[]`.
3. Pointer-reset probe: Escape, click in composer, Escape. This outcome cannot distinguish correct reset behavior because the quick pair proves no sequence ever arms/cancels; statically there is also no production reset machinery. Result remained `turn_end_reasons=[]`.
4. Final session state: still no `turn/end`; the process tree was killed to bound cost.

Screenshots `04-after-expiry-generation-probe.png`, `05-after-pointer-reset-probe.png`, and `06-final.png` are byte-identical; `03-after-quick-double-escape.png` differs as an intermediate frame, so no all-screenshot identity claim is made. No screenshot shows a cancellation/interruption response.

Runtime caveat: the session definitively had an active live turn/model request (`turn/start`, `step/start`, `request/header`, no end) for a long-output streaming prompt. This session format does not durably write partial assistant chunks before completion/interruption, and the first-token frame was not independently visible before the probes. That caveat does not weaken the cancellation result: oracle double-Escape cancellation is armed from turn/run state, not first-token visibility, and a working implementation would have produced cancellation/interruption evidence during the quick or expiry probe.

## Exact-source and oracle comparison

Oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`oracle-commit.txt`). Exact oracle behavior:

- `packages/client/ui-conversation/src/client/stop-sequence.ts:38-52`: clears the pending press before either path, accepts the inclusive endpoint (`performance.now() <= first.deadline`), compares session id, turn, generation object identity, and region Element identity, then installs expiry at `intervalMs + 1`.
- `packages/client/ui-conversation/src/client/stop-sequence.ts:20-23,48-50` plus `packages/client/shortcuts/src/index.ts:9-12` and `packages/client/shortcuts/src/client/index.ts:46-60,84-86`: `stopSequenceMs` is validated/volatile and reread for each first press.
- `packages/client/ui-conversation/src/client/stop-shortcut.ts:31-64`: fixed input rejects/resets for non-Escape input, repeat, composition, defaultPrevented, modifiers, modal/terminal/null targets; requires target containment in conversation occurrence/region; rejects approval/iframe/xterm/inert; consumes valid input; installs turn/session/pending-interaction watchers.
- `packages/client/shortcuts/src/client/dom.ts:95-101`: composition start/end, focusin, pointerdown, capture sequencing, and blur reset fixed sequences; fixed input runs before configurable dispatch in bubble delivery (`dom.ts:64-101`).
- `packages/client/ui-conversation/src/client/apply.ts:286-296`: production installs `installStopShortcut` and registers `response.stop` metadata with keys `Esc`, `Esc`.
- `packages/api/session-controller/src/client/sessions/session.ts:371-388` and `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:123-141`: stop failure lands in `promptError` and is announced in the composer toast slot.

Candidate exact-source facts (`candidate-excerpts.txt`, `static-checks.json`):

- `rust/apps/dsh-gpui/src/main.rs:9610-9619` handles Escape only by calling `close_drawer_surface` and stopping propagation.
- `rust/apps/dsh-gpui/src/main.rs:10711-10735` closes terminal menu/settings/more/drawer surfaces only.
- `rust/apps/dsh-gpui/src/main.rs:20692-20693` installs configurable shortcut capture and that Escape handler; no fixed stop input registration exists.
- `rust/crates/client/ui-conversation/src/units/u121c/mod.rs:1-5` declares only `pub mod contracts`; `stop.rs` and `shortcut.rs` are orphan uncompiled files.
- `rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs:81-84` fixes interval milliseconds once and passes an empty release closure; `:116-121` hardcodes `generation: 0`.
- `rust/crates/client/ui-conversation/src/units/u121c/stop.rs:101` and `:124` do match inclusive endpoint and interval+1 expiry, but only as dead code.
- `rust/crates/client/ui-conversation/src/units/u121a/apply.rs:395-406` defines `fixed_stop_shortcut()`/`response.stop`, but exact grep finds no production caller.
- `rust/apps/dsh-gpui/src/shortcuts.rs:249-267` registers only rows returned by `ui::fixed_commands`; `rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs:27-51` returns only move/select/dismiss. `u142c/mod.rs` merely reserves a sort position for `response.stop` if present.
- `rust/crates/api/session-controller/src/units/u003/session.rs:625-630` does record stop failure in `prompt_error`, but `rust/apps/dsh-gpui/src/main.rs:18966` hardcodes `toast: None`, `main.rs` has no `prompt_error` reference, and `main.rs:13574-13588` writes stop failure to `runtime.error`.
- Fresh binary corroboration: `response.stop` and the double-Escape implementation string are absent (`binary-string-checks.json`).

Fleet53 comparison: `fleet53-to-fleet54-relevant-diff.txt` shows only `main.rs` changed among the relevant inspected paths, and the keyword-filtered diff contains no Escape/stop/prompt_error/response.stop changes. The supporting stop/shortcut files are byte-for-byte behaviorally unchanged. Thus the fleet53 defect shape remains current at `4e9cc501`, independently confirmed by fresh static and runtime evidence rather than copied.

## Defects

See `defects.json` for complete machine-readable reproduction steps and evidence.

1. **D1 critical — production double-Escape cancellation is entirely absent/unwired** (`residual-critical-regression-still-present-at-fleet54`). Runtime quick double-Escape and expiry/generation probes did not cancel a live turn.
2. **D2 major — orphan Rust sequence/orchestration remains uncompiled and incomplete** (`residual-incomplete-dead-implementation-still-present-at-fleet54`). It fixes timing once, uses empty watcher release, and hardcodes generation zero.
3. **D3 major — `response.stop`/`Esc Esc` shortcut metadata remains unregistered** (`residual-fleet45-R4`).
4. **D4 major — stop cancellation failure does not reach the composer `promptError` toast slot** (`residual-fleet45-R5`).

## Fleet45 overlap classification

Machine-readable details are in `fleet45-overlap-classification.json`:

- R1 reset-miss over-cancellation: **stale/subsumed** — no armed first Escape exists.
- R2 overbroad non-Conversation focus acceptance: **stale/subsumed** — no Escape target resolution/cancellation exists.
- R3 capture preemption of cancellation arbitration: **stale/subsumed** — no fixed stop input exists to be preempted.
- R6 wrong pending-interaction cancellation eligibility: **stale/subsumed** — no production eligibility check exists.
- R4 missing `response.stop` metadata: **residual** (D3).
- R5 missing composer `promptError` toast: **residual** (D4).

## Pass/fail summary

See `pass-fail-matrix.json`. Runtime passed freshness/lock/live-turn setup and failed quick-pair cancellation and expiry/generation cancellation. Pointer-reset runtime outcome is inherently non-distinguishing once quick-pair cancellation is absent, but exact source independently fails reset machinery. Static validation additionally fails volatile timing reread, generation identity, watcher release, production wiring, shortcut metadata, and toast projection. The lower-level `prompt_error` stop recording and the orphan core's inclusive endpoint/interval+1 expiry are passing partial parity only.
