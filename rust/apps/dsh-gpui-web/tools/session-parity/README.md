# Goal 10.6 Session wire-parity harness scaffold

This is the goal-10.6 Session wire-parity harness. It validates capture/scenario contracts, normalizes volatile values, compares normalized oracle/native wire behavior exactly, extracts durable-session proof summaries, redacts secrets, ships deterministic self-test fixtures for all required Session rows, and includes a live capture driver for the oracle web host and native `dsh-web`.

The harness covers list, open, rename, delete, fork, history, follow, search, and projection.

## Boundaries

The comparator and offline fixtures deliberately do **not** launch apps, download dependencies, control host processes, mutate live sessions, or change production application code. `capture-live.mjs` is the explicit live-driver exception: it creates isolated temporary homes, seeds only those homes, starts and stops one host per capture, and downloads nothing.

The Python comparator uses only the standard library. `capture-live.mjs` is the live host driver: it seeds synthetic v4 Session logs, launches the exact alpha.2 oracle web runtime or release `dsh-web`, performs the scenario over the real unary and remote-stream wire, and emits the capture JSONL format defined here. The optional zstd proof hook uses `bin/decompress-zstd-jsonl.mjs` and requires `node` only for compressed durable logs.

## Layout

- `session_parity/` — validation, normalization, exact comparison, redaction, written causes, proof extraction, CLI.
- `scenarios/session-surfaces.jsonl` — 12 goal-10.6 scenario rows across all required surfaces, including durable subagent lineage fields.
- `schemas/` — JSON Schema documentation for capture, scenario, and report records.
- `fixtures/` — deterministic self-test scenarios, paired captures, plaintext/zstd durable logs, proof plans/manifests, and builder.
- `tests/` — Python unit tests.
- `selftest.py` — offline fixture self-test.

## Capture contract

Capture files are newline-delimited JSON using `dsh.session-wire-capture/v1`. Line 1 is a header containing side (`oracle` or `native`), scenario id, run id, capture completeness, identity bindings, and path placeholders. Later lines are unary or stream operation records.

Unary records contain the logical operation, `session/...` endpoint, exact request, and outcome. Stream records contain dense ordered frames and a terminal. Frame indexes are dense per direction. Downlink items are wire-visible output; uplink items are diagnostic inputs. Both natural and driver-initiated bounded stops are represented explicitly; for comparison, `cancelled` and `capture-ended` are canonicalized to `capture-stopped` after the same number of downlink items.

Transport envelopes may be preserved under `transport` or `raw` for diagnosis, but parity decisions use the redacted normalized operation payloads rather than incidental envelope wrappers.

## Scenario and written-cause contract

Scenario files are newline-delimited JSON using `dsh.session-parity.scenario/v1`. Each scenario has a stable id, surface, row, title, comparability, ordered operations, optional proof specs, and normalization policy. Composite scenarios are explicit: `sessions.open.cold` reads events and projections and follows the opened session in one ordered sequence.

Rows outside the shared oracle/native vocabulary must carry a written cause before comparison. `sessions.delete.native-only` uses `native-only-session-delete`: native exposes session deletion, while no corresponding oracle Remote Session method has been identified. The comparator reports it as `not-comparable` rather than inventing parity.

## Normalization and comparison

Normalization is deterministic and capture-local:

- generated UUID-shaped ids become stable generated tokens;
- scenario-minted identity bindings become semantic placeholders;
- absolute paths become registered placeholders, including inside larger strings;
- timestamps become order/presence tokens according to policy;
- scenario-minted ids in `preserveIds` remain exact.

Session event `seq` values are semantic durable ordering values and are never renumbered. Strict mode preserves event order and emits ordering diagnostics. Canonical mode may stable-sort nested event arrays, but still records that input order was anomalous.

After normalization, comparison is exact for unary status/error/result values, stream downlink items, terminals, and event arrays. Exact event-array comparison means same length and same normalized event at every position. Separately, durable ordering requires strictly increasing, nonduplicate seqs; identically misordered arrays on both sides are still invalid.

## Redaction and durable proof

Redaction recursively masks secret-like keys and scans strings for bearer tokens, JWTs, common key/value secrets, and configured private path prefixes. Ordinary event payload keys named `data` are not redacted merely because of their key name.

Proof hooks:

- `file-hash` — raw file metadata and SHA-256;
- `session-jsonl` — plaintext or concatenated-zstd `session.v4.jsonl(.zstd)` summary, including line/event counts, first/last seq, strict-seq status, event-type counts, canonical normalized hash, zstd frame count, and torn-tail metadata. A torn final zstd frame fails closed unless a crash-recovery proof spec explicitly sets `allowTornFinalFrame`.

Proof manifests are evidence for durable parity; they do not replace wire comparison.

## Commands

Run from this directory. Live capture requires the exact oracle runtime at `/Users/devin/repos/dsh-oracle-node` and a release `target/release/dsh-web` in the Rust workspace; pass a web distribution directory with `--dist`.

```bash
# Validate catalogs and captures.

# Capture one live scenario on each side and compare it.
node capture-live.mjs --scenario sessions.rename.title --side oracle --dist /tmp/dsh-web-real-dist
node capture-live.mjs --scenario sessions.rename.title --side native --dist /tmp/dsh-web-real-dist
python3 -m session_parity compare --scenarios scenarios/session-surfaces.jsonl \
  --scenario-id sessions.rename.title \
  --oracle /tmp/dsh-live-captures/sessions.rename.title/oracle.capture.jsonl \
  --native /tmp/dsh-live-captures/sessions.rename.title/native.capture.jsonl
python3 -m session_parity validate-scenarios scenarios/session-surfaces.jsonl
python3 -m session_parity validate-capture fixtures/captures/sessions.open.cold/oracle.capture.jsonl
python3 -m session_parity validate-all --scenarios fixtures/scenarios.selftest.jsonl \
  --capture-root fixtures/captures

# Compare one pair or a capture-root suite.
python3 -m session_parity compare --scenarios fixtures/scenarios.selftest.jsonl \
  --scenario-id sessions.open.cold \
  --oracle fixtures/captures/sessions.open.cold/oracle.capture.jsonl \
  --native fixtures/captures/sessions.open.cold/native.capture.jsonl
python3 -m session_parity compare-run --scenarios fixtures/scenarios.selftest.jsonl \
  --capture-root fixtures/captures

# Normalize/redact a capture or extract proof.
python3 -m session_parity normalize-capture input.capture.jsonl output.capture.jsonl --redact
python3 -m session_parity proof-extract fixtures/proof-plan.oracle.json --output /tmp/proof.json

# Offline validation.
python3 selftest.py
PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -v
```

`compare` and `compare-run` accept `--output` for canonical JSON reports and `--json` for machine-readable stdout. Exit status is nonzero for mismatch, missing required captures, or harness errors.

## Fixtures

The nine self-test rows exercise list, composite open, rename/projection refresh, native-only delete, fork at a sequence boundary, two history pages, bounded live follow, capped search, cold projections, plaintext durable proof equality, and concatenated-zstd extraction. Eight comparable rows must match exactly; delete must be `not-comparable` with its written cause.

Regenerate fixtures only after intentionally changing the builder:

```bash
python3 fixtures/build_selftest_fixtures.py
```

The builder is deterministic and overwrites only files under `fixtures/`.
