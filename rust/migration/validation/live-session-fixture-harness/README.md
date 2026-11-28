# Live-session fixture harness

Deterministic, keyless fixture harness sufficient for **transcript**,
**StatsPills**, **elapsed-time**, and **memory** (tokenUsage) acceptance in
the Rust migration, with the screenshot-acceptance path documented below.
Created by lane `vm3rem9/live-session-fixture-harness` at base commit
`35e0732f`.

## Confirmed input defect this harness repairs

Committed oracle snapshot sessions
(`/Users/devin/repos/deepseek-harness/snapshots/session/*/session.v4.jsonl`)
are normalization fixed points per `snapshots/AGENTS.md`: envelope `seq` and
`time` are stripped and volatile identities are typed tokens
(`{{session:1}}`, `{{message:2}}`, `{{cwd}}`, ...). Verified against
`snapshots/session/bash-tool-turn/session.v4.jsonl` and
`both-mode-turn/session.v4.jsonl`: event lines carry only `type` and `data`.

Consequence: the oracle fixtures **cannot** drive elapsed-time, StatsPills,
memory, or screenshot acceptance as committed — the `sessionStats` fold
(`rust/crates/session/session-stats/src/units/u028c/mod.rs`, port of
`packages/session/session-stats/src/projection.ts`) requires envelope times
for every wall-clock figure and stream record times for first-token/decode
figures, and the durable `EventEnvelope` (`rust/crates/core/src/events.rs:88`)
requires `seq`/`time` to even deserialize. `build_fixture.py` re-injects a
documented deterministic timing lattice and resolves normalization tokens
mechanically; the output is byte-for-byte reproducible (verified).

## Layout

- `tools/build_fixture.py` — deterministic oracle→fixture generator (stdlib only).
- `tools/fixture_folds.py` — mechanical Python ports of the folds under
  acceptance, each citing its TS oracle and Rust port sources. Exists so the
  harness runs cargo-independent on disk-constrained shared VMs.
- `tools/verify_fixture.py` — keyless verifier: folds the fixture, derives the
  transcript digest / elapsed readings / StatsPills inputs / tokenUsage wire
  view, diffs against `expected.json`, exit nonzero on any mismatch.
- `src/main.rs`, `Cargo.toml` — the Rust execution plane: same fixture folded
  through the REAL crates `dsh-session-session-stats` (u028c) and
  `dsh-llm-token-meter` (u090b) with `dsh-core` `EventEnvelope` durable decode,
  diffed against the same canonical expected values. A divergence between the
  two planes is a conversion-fidelity defect in exactly one implementation.
- `fixtures/bash-tool-turn.session.v4.fixture.jsonl` — timed fixture derived
  from oracle `snapshots/session/bash-tool-turn/session.v4.jsonl` (23 events,
  1 turn, 2 steps, 1 bash tool call/result, packed-run streams in both steps).
- `fixtures/bash-tool-turn.expected.json` — canonical acceptance values.
- `fixtures/build-report.json` — generator provenance and lattice constants.

## Canonical acceptance values (fixture `bash-tool-turn`)

| figure | value |
| --- | --- |
| turns / steps | 1 / 2 |
| llmMs | 2400 (1200 per step) |
| toolMs | 420 |
| ttftMs / ttftSteps | 700 / 2 (350ms per step) |
| decodeMs / decodeTokens | 1700 / 115 |
| decode tokens/sec | 68 |
| tokenUsage uncached input / output / cacheRead / cacheWrite | 3045 / 115 / 2816 / 0 |
| prompt-side tokens | 5861 |
| cache-hit percent | 48.0 |
| turn wall | 2886ms |

Every value is non-degenerate, so StatsPills rendering paths (cache-hit
percent, tokens/sec, ttft, per-step elapsed) all exercise real formatting
branches rather than zero/empty fallbacks.

## Exact commands

### Python plane (validated on the shared VM, keyless, cargo-independent)

```sh
cd rust/migration/validation/live-session-fixture-harness

# regenerate the fixture from the oracle (byte-identical reproducibility verified)
python3 tools/build_fixture.py \
  /Users/devin/repos/deepseek-harness/snapshots/session/bash-tool-turn/session.v4.jsonl \
  fixtures/bash-tool-turn.session.v4.fixture.jsonl --report fixtures/build-report.json

# verify: exit 0 = pass, nonzero = mismatch (machine-readable verdict with --out)
python3 tools/verify_fixture.py \
  fixtures/bash-tool-turn.session.v4.fixture.jsonl \
  fixtures/bash-tool-turn.expected.json --out verdict.json
```

Validated evidence (lane run, base `35e0732f`):
`{"status": "pass", "mismatches": 0}` with the table above; tampering one
envelope time by +999ms produces exit 1 with 3 mismatches (toolMs, elapsed,
transcript rows) — the harness is non-vacuous; rebuilding the fixture is
byte-identical.

To extend coverage to another oracle scenario, run the same two commands
against a different `snapshots/session/<scenario>/session.v4.jsonl`, then
regenerate `expected.json` by running the derivation block documented in the
lane artifacts (`lane-results/live-session-fixture-harness/`).

### TypeScript oracle cross-check (validated, keyless — strongest evidence)

The canonical expected values were cross-validated by executing the REAL
TypeScript oracle folds (not ports) against the fixture through the oracle
checkout's own tsx:

```sh
cd /Users/devin/repos/deepseek-harness   # oracle checkout, read-only
./node_modules/.bin/tsx <harness>/tools/oracle_session_stats_driver.mts <harness>/fixtures/bash-tool-turn.session.v4.fixture.jsonl
# -> {"turns":1,"steps":2,"llmMs":2400,"toolMs":420,"ttftMs":700,"ttftSteps":2,"decodeMs":1700,"decodeTokens":115}
./node_modules/.bin/tsx <harness>/tools/oracle_token_usage_driver.mts <harness>/fixtures/bash-tool-turn.session.v4.fixture.jsonl
# -> {"uncachedInputTokens":3045,"outputTokens":115,"cacheReadTokens":2816,"cacheWriteTokens":0}
```

Both outputs equal `fixtures/bash-tool-turn.expected.json` exactly — so the
TypeScript oracle fold, the Python reference port, and the canonical values
agree three ways on the same timed input. Any Rust-plane deviation from these
numbers on this fixture is a conversion defect by construction.

### Rust plane (real crates — exact conversion-fidelity check)

```sh
cargo run --manifest-path rust/migration/validation/live-session-fixture-harness/Cargo.toml -- \
  fixtures/bash-tool-turn.session.v4.fixture.jsonl fixtures/bash-tool-turn.expected.json --json
```

On the shared wave-9 VM this command is **launch-blocked by disk, not by
code**: the dependency closure of `dsh-llm-llm` (reqwest/tokio) needs on the
order of 1.5–2.5 GiB of target artifacts and the VM had 0.1–4.6 GiB free with
two sibling lanes actively cargo-building in `/tmp` (9.3 GiB of their target
dirs). The lane contract prefers cargo-independent validation for exactly
this reason. Run with `CARGO_TARGET_DIR` outside the repo and delete it
afterwards, per wave instructions. The Python plane is the validated
authority until a lane with disk budget executes this; any disagreement is a
defect in one implementation, cite both in the finding.

### What each acceptance lane consumes

- **transcript**: `expected.json.transcript` — ordered rows (user/system
  digests with sha256+chars, assistant block-type sequences, tool call names
  and callIds, tool-result error flags, step/turn boundaries with envelope
  times). Compare rendered transcript rows against this order and content.
- **StatsPills**: `expected.json.statsPills` — the exact wire views the pills
  read (`sessionStats`, `tokenUsage`) plus derived display figures
  (cacheHitPercent, decodeTokensPerSecond, ttftAverageMs, promptSideTokens).
  Rust consumption site: `rust/crates/client/ui-chat/src/units/u115a/stats_pills.rs`.
- **elapsed-time**: `expected.json.elapsed` — per-step llmMs/firstTokenTime/
  startTime/messageTime and per-turn wallMs.
- **memory**: `expected.json.tokenUsage` + `statsPills.promptSideTokens` /
  `cacheHitPercent` — the tokenUsage wire view is the memory/context pill input.
- **screenshot**: see below.

## Screenshot acceptance — status and launch-blocking evidence

Data-plane acceptance above is fully keyless. Pixel acceptance additionally
requires the GPUI shell (`rust/apps/dsh-gpui`) to render a session without a
model round trip. Static inspection at base `35e0732f`:

- `rust/apps/dsh-gpui/src/main.rs` is a host-connected client: sessions come
  from `ClientSessions` over the wire connection (line 514+), with onboarding
  API-key flows (lines 2213–2315) and remote-connection composition. There is
  **no** keyless/offline fixture-replay entrypoint in the shell (no matches
  for fixture/replay/keyless in `rust/apps/dsh-gpui/src/`), matching the
  oracle rule that recorded-session replay must not add hidden app entrypoints
  — in TypeScript, replay goes through the `dsh` CLI with shipped profiles.
- Therefore screenshot acceptance needs one of: (a) seed the host's durable
  session store with `fixtures/bash-tool-turn.session.v4.fixture.jsonl`
  (format-v4 JSONL with valid header) so the ordinary open-session path
  renders it, or (b) a Rust-side replay profile paralleling the oracle
  `pnpm run test:snapshot` adapter. Neither exists in the Rust tree at base;
  both are integration work outside this lane. This is the exact launch
  blocker for pixel lanes; the fixture and canonical values above are the
  input whichever path lands.
- Viewport/commit evidence conventions for screenshot lanes: record oracle
  (web client at TS oracle commit) vs Rust (`dsh-gpui` at the integration
  commit) at the same viewport, and compare against the canonical values
  table — any StatsPills digit that differs from this table with the same
  fixture is a conversion defect, not a rendering choice.
