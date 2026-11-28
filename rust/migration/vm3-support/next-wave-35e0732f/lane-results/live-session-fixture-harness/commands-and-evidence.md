# Lane evidence: live-session-fixture-harness

Branch `vm3rem9/live-session-fixture-harness`, commit `aaaccd28`, base `35e0732f`.
Worktree `/Users/devin/dsh9-lane-live-session-fixture-harness` (sparse: rust/migration/validation only,
because the shared VM disk hit 100% during a full checkout — see blockers).

## Validated commands (all run, keyless)

1. `python3 tools/build_fixture.py <oracle>/snapshots/session/bash-tool-turn/session.v4.jsonl fixtures/bash-tool-turn.session.v4.fixture.jsonl --report fixtures/build-report.json`
   - events 23, stepsTimed 2, toolCallsTimed 1; rebuild byte-identical (determinism check).
2. `python3 tools/verify_fixture.py fixtures/bash-tool-turn.session.v4.fixture.jsonl fixtures/bash-tool-turn.expected.json --out verdict.json`
   - exit 0, `{"status":"pass","mismatches":0}` (see verify-verdict.json).
   - non-vacuity: +999ms tamper on one envelope time -> exit 1, 3 mismatches.
3. Oracle cross-check (real TS folds, oracle tsx):
   - `./node_modules/.bin/tsx tools/oracle_session_stats_driver.mts <fixture>` ->
     `{"turns":1,"steps":2,"llmMs":2400,"toolMs":420,"ttftMs":700,"ttftSteps":2,"decodeMs":1700,"decodeTokens":115}`
   - `./node_modules/.bin/tsx tools/oracle_token_usage_driver.mts <fixture>` ->
     `{"uncachedInputTokens":3045,"outputTokens":115,"cacheReadTokens":2816,"cacheWriteTokens":0}`
   - both exactly equal expected.json -> three-way agreement TS-oracle == Python port == canonical values.

## Canonical acceptance values

sessionStats: turns 1, steps 2, llmMs 2400, toolMs 420, ttftMs 700, ttftSteps 2, decodeMs 1700, decodeTokens 115
tokenUsage: uncachedInput 3045, output 115, cacheRead 2816, cacheWrite 0
statsPills derived: cacheHitPercent 48.0, decodeTokensPerSecond 68, ttftAverageMs 350, promptSideTokens 5861
elapsed: step1/step2 llmMs 1200 each, turn 1 wallMs 2886

## Rust cargo plane — not executed here (disk), exact command for other lanes

```
cargo run --manifest-path rust/migration/validation/live-session-fixture-harness/Cargo.toml -- \
  fixtures/bash-tool-turn.session.v4.fixture.jsonl fixtures/bash-tool-turn.expected.json --json
```
with `CARGO_TARGET_DIR=/tmp/<lane>-target` (delete afterwards). Blocker evidence: VM disk 100%/2.8Gi free,
sibling lanes hold 9.3Gi of active cargo targets in /tmp; the dsh-llm-llm closure (reqwest/tokio)
needs ~1.5-2.5Gi. Static API review of src/main.rs done against:
rust/crates/core/src/lib.rs:18 (SessionSeq.get), events.rs:88 (EventEnvelope),
llm/token-meter units/u090b re-exports, session-stats u028c definition methods.
