# fleet53 double-escape-cancel-residual evidence

Lane: `double-escape-cancel-residual`  
Candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`  
Verdict: **fail** — double-Escape cancellation is absent from the production GPUI shell at the exact candidate. The failure is more basic than the fleet45 residual defects: instead of cancelling too broadly or with stale resets, the candidate does not implement or wire the cancellation gesture at all.

## Freshness and runtime discipline

- Runtime manifest candidate is exactly `6839679c8d6163bd9a392e397c242a1b385b661f`; both binary sha256/size values match (`binary-verification.json`).
- `dsh-gpui` sha256: `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed`.
- Binary built at `2026-11-29T10:56:56.692688+00:00`; verified at `2026-11-29T11:03:31.308577Z`.
- Atomic mkdir lock `/tmp/dsh53-runtime-lock` acquired at `2026-11-29T11:06:55.041288Z` by this lane, before any app launch or GUI driving, and released only after process-tree teardown at `2026-11-29T11:07:26.650028Z` (`runtime-actions.jsonl`). No other lane's lock was stolen or removed.
- Launch: `2026-11-29T11:06:55.042072Z`; backend Ready: `2026-11-29T11:07:13.199815Z`; screenshots: `11:07:17.011114Z` through `11:07:25.398091Z`.
- Lane temp root `/tmp/dsh53-double-escape-cancel-residual` was removed; no temp runtime state remains.

## Runtime reproduction

The driver submitted:

> `ESCAPETEST PRIMARY WRITE EVERY INTEGER FROM 1 THROUGH 5000 ONE PER LINE WITH NO ELLIPSIS NO ABBREVIATION NO SUMMARY CONTINUE UNTIL 5000 DO NOT USE TOOLS`

Session evidence (`session-events-excerpt.txt`, `session-analysis.json`):

- user prompt inserted at seq 0;
- `turn/start` seq 1 and `step/start` seq 3;
- model `request/header` seq 7 for `nvidia-nim` / `nvidia/nemotron-3.5-bolt-e4b`;
- no `turn/end` and no interrupted assistant message through the final collection.

Measured key sequences (`runtime-actions.jsonl`):

1. Quick pair: Escape before-timestamps `11:07:18.063886` and `11:07:18.291591` — inside the default 500 ms oracle interval (142-228 ms apart depending on endpoint measurement). After 1.4 s: `turn_end_reasons=[]`, `assistant_interrupted=false`.
2. Expiry/generation probe: presses at `11:07:20.029169`, `11:07:20.835373`, and `11:07:21.081263`. Under oracle semantics the post-expiry second press becomes a fresh first press and the third should cancel. Result: `turn_end_reasons=[]`.
3. Pointer-reset probe: Escape, click in composer, Escape. Runtime cannot isolate oracle reset semantics because even the direct quick pair never arms/cancels. Result remained `turn_end_reasons=[]`.
4. Final session state at `11:07:25.405/26.649`: still no `turn/end`; process tree was then killed to bound cost.

Screenshots `03-after-quick-double-escape.png`, `04-after-expiry-generation-probe.png`, `05-after-pointer-reset-probe.png`, and `06-final.png` are byte-identical by sha256 (`runtime-summary.json`), corroborating that the probes produced no visible cancellation/reset response.

Runtime caveat: the session definitively had an active live turn/model request (`turn/start`, `step/start`, `request/header`, no end) for a long-output streaming prompt. This session format does not durably write partial text chunks before assistant completion/interruption, so the run cannot independently prove first-token visibility from the log. That caveat does not weaken the cancellation result: a working double-Escape implementation would have produced cancellation/interruption evidence during any of the three probes.

## Oracle contract

Oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`, clean at inspection (`oracle-commit.txt`). Relevant exact oracle behavior:

- `packages/client/ui-conversation/src/client/stop-sequence.ts:38-52`: clears the pending press before either path, accepts the inclusive endpoint (`performance.now() <= first.deadline`), compares session id, turn, generation object identity, and region Element identity, then installs expiry at `intervalMs + 1`.
- `packages/client/ui-conversation/src/client/stop-sequence.ts:20-23,48-50` plus `packages/client/shortcuts/src/index.ts:9-12` and `packages/client/shortcuts/src/client/index.ts:46-60,84-86`: `stopSequenceMs` is validated/volatile and reread for each first press.
- `packages/client/ui-conversation/src/client/stop-shortcut.ts:31-64`: fixed input rejects/resets for non-Escape input, repeat, composition, defaultPrevented, modifiers, modal/terminal/null targets; requires target containment in conversation occurrence/region; rejects approval/iframe/xterm/inert; consumes valid input; installs turn/session/pending-interaction watchers.
- `packages/client/shortcuts/src/client/dom.ts:95-101`: composition start/end, focusin, pointerdown, capture sequencing, and blur reset fixed sequences; fixed input runs after local controls in bubble delivery (`dom.ts:64-101`).
- `packages/client/ui-conversation/src/client/apply.ts:286-296`: production installs `installStopShortcut` and registers `response.stop` metadata with keys `Esc`, `Esc`.
- `packages/api/session-controller/src/client/sessions/session.ts:371-388` and `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:123-141`: stop failure lands in `promptError` and is announced in the composer toast slot.

## Defects

### D1 — new critical regression: production double-Escape cancellation is entirely absent/unwired

**Evidence:**

- Exact candidate `rust/apps/dsh-gpui/src/main.rs` has no `StopSequence`, `EscapeShortcut`, `mod stop_sequence`, `cancel_active_session`, or `stop_sequence_ms` references (`static-checks.json` production refs are all empty).
- The only shell Escape handler is `main.rs:9727-9737`: if the key is Escape, call `close_drawer_surface` and `cx.stop_propagation()`. `close_drawer_surface` (`main.rs:10828-10850`) closes terminal menu/settings/more/drawer surfaces and otherwise does nothing related to cancellation.
- Root registrations at `main.rs:20694-20695` install configurable shortcut capture and this drawer Escape handler, not fixed stop input.
- No production `observeFixedInput`/`observe_fixed_input` or conversation hit-test attribute equivalent exists under `rust/apps`/`rust/crates/client` (`static-checks.json`).
- `rust/crates/client/ui-conversation/src/units/u121c/stop.rs` and `shortcut.rs` exist as files, but `u121c/mod.rs:1-5` declares only `pub mod contracts` and re-exports contracts. There is no `mod stop` or `mod shortcut`, so these files are not compiled into the crate, much less wired into the app.
- Binary corroboration: the fresh `dsh-gpui` binary contains neither `response.stop` nor the double-Escape implementation doc/string (`binary-string-checks.json`).

**Runtime reproduction:** submit the long-output prompt while the model turn is active, then press Escape twice within 500 ms. Expected oracle result: cancellation/user abort. Actual candidate result: no cancellation, no interruption, no turn end (`runtime-summary.json`).

**Fleet45 overlap:** new/changed regression. It subsumes the active failure modes of fleet45 R1/R2/R3/R6 rather than copying them.

### D2 — new major: even the orphan Rust sequence/orchestration fragment does not implement timing/reset/generation semantics

The uncompiled `u121c` fragment is not a drop-in correct implementation:

- `shortcut.rs:81-84` converts a fixed `Duration` once with `interval.as_millis()` and closes over that constant; it does not reread volatile `stopSequenceMs` per first press.
- `shortcut.rs:84` constructs `StopSequence` with an empty release closure (`Arc::new(|| {})`), so watcher release/install ownership is absent.
- `shortcut.rs:116-121` hardcodes `generation: 0`; it cannot implement oracle binding-generation object identity invalidation.
- No adapter exists to populate `EscapeTargetFacts` from real focused conversation regions, and no production subscriber invokes `EscapeShortcut.invalidate()` for focus/pointer/composition/modal/session/pending-interaction changes.

Positive but dead-code-only parity: `stop.rs:101` uses inclusive `now <= first.deadline`, and `stop.rs:124` sleeps `interval_ms.saturating_add(1)`. Because `u121c/mod.rs` does not compile these modules, this parity has no product effect.

**Reproduction:** static reproduction is exact-source inspection. Dynamically, changing or relying on sequence timing/reset/generation cannot produce any behavior because D1 means no presses reach a sequence. The expiry/generation runtime probe also produced no cancellation.

### D3 — residual fleet45 R4: `response.stop`/`Esc Esc` shortcut metadata is still unregistered

**Evidence:**

- `rust/crates/client/ui-conversation/src/units/u121a/apply.rs:395-406` defines `fixed_stop_shortcut()` with id `response.stop` and keys `Esc`, `Esc`.
- Exact grep finds only that definition; there is no production caller (`static-checks.json`).
- `rust/apps/dsh-gpui/src/shortcuts.rs:240-267` production registration loops only over `ui::fixed_commands(locale)`.
- `rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs:27-69` defines/tests only `fixed.move`, `fixed.select`, and `fixed.dismiss`.
- Fresh binary does not contain `response.stop`.

**Reproduction:** open shortcut reference/conflict metadata or inspect stop-control shortcut metadata while streaming. Oracle exposes `response.stop`/`Esc Esc`; GPUI does not.

### D4 — residual fleet45 R5: stop cancellation failure still does not reach the composer toast slot

**Evidence:**

- Lower layer parity exists: `rust/crates/api/session-controller/src/units/u003/session.rs:625-630` records `prompt_error` with `PromptOperation::Stop`.
- The shell drops it: `main.rs:19083` hardcodes `InputBarFacts.toast` to `None`, and exact grep finds no `prompt_error` reference in `main.rs`.
- `stop_composer` instead writes cancellation failure text to `runtime.error` at `main.rs:13691-13705`.

**Reproduction:** force session cancellation/subagent interruption failure while streaming, then use Stop or double-Escape. Oracle surfaces the diagnostic in the composer toast; GPUI leaves the composer toast absent and routes text to runtime/transcript error presentation.

## Fleet45 overlap classification

Machine-readable details are in `fleet45-overlap-classification.json`:

- R1 reset-miss over-cancellation: **stale/subsumed** — the armed sequence implementation was removed; no first press exists.
- R2 overbroad non-Conversation focus acceptance: **stale/subsumed** — no Escape target resolution/cancellation exists.
- R3 capture preemption of cancellation arbitration: **stale/subsumed** — the Escape-specific cancellation branch no longer exists; no fixed stop input can be preempted.
- R6 wrong pending-interaction cancellation eligibility: **stale/subsumed** — no Escape eligibility check exists; pending-interaction invalidation is absent as part of D1/D2.
- R4 missing `response.stop` metadata: **residual** (D3).
- R5 missing composer promptError toast: **residual** (D4).

## Pass/fail summary

See `pass-fail-matrix.json`. Runtime passed freshness/lock/live-turn setup and failed quick-pair cancellation, expiry/generation cancellation, and reset-semantics validation. Static validation additionally fails volatile timing reread, generation identity, watcher release, production wiring, shortcut metadata, and toast projection. The lower-level `prompt_error` stop recording and the orphan core's inclusive endpoint/interval+1 expiry are passing partial parity only.
