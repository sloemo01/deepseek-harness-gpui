# Goal 10.6 session-surface parity

Status as of 2026-12-09.

The live wire comparison covers the oracle TypeScript web host from `/Users/devin/repos/dsh-oracle-node` and the native `dsh-web` host built from this branch. Capture artifacts are under `/tmp/dsh-live-captures`; the comparison report is `/tmp/dsh-live-session-report.json`.

Executed checks (the oracle side of `capture-live.mjs` always applies the opt-in sqlite search patch):

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 cargo build --release --locked -p dsh-app-web --bin dsh-web
node capture-live.mjs --scenario <scenario> --side oracle
node capture-live.mjs --scenario <scenario> --side native --dist /tmp/dsh-web-real-dist
python3 -m session_parity compare-run --scenarios scenarios/session-surfaces.jsonl --capture-root /tmp/dsh-live-captures --output /tmp/dsh-live-session-report.json --json
```

The final comparison returned `total=12`, `match=11`, `mismatch=0`, `missingCapture=0`, `harnessError=0`, and `notComparable=1`. A match means every captured operation in the row was identical after the harness's documented id, timestamp, path, and ordering normalization.

| Scenario | Captured operations | Verdict | Cause or note |
|---|---|---|---|
| `sessions.list.empty` | `list` | match | Empty native and oracle list wires match. |
| `sessions.list.one` | `list` | match | One seeded session has the same row, including projection hints. |
| `sessions.list.many` | `list` | match | 1,000 seeded sessions have the same ordered list wire. |
| `sessions.open.cold` | `read-events`, `read-projections`, `follow-open` | match | Cold opening emits the same durable events, projections, and follow snapshot. |
| `sessions.rename.title` | `rename`, `projections-after-rename` | match | Rename activates the Session, commits the title event, and updates projection state identically. |
| `sessions.delete.native-only` | `delete`, `list-after-delete` | not comparable | `session/delete` is a native product extension. The oracle session controller has no delete or deleteMany endpoint. The written cause is embedded in `tools/session-parity/scenarios/session-surfaces.jsonl`. |
| `sessions.fork.at-seq` | `fork`, `list-after-fork` | match | Fork uses the oracle's inclusive `atSeq` semantics. Ordinary fork children have no `parentSessionId` or `origin` in either implementation. |
| `sessions.history.pages` | `page-newest`, `page-older` | match | History paging emits one `SessionWireEvent` per durable event with the same newest and older windows. |
| `sessions.follow.live-append` | `follow` | match | The opening snapshot and live post-snapshot events match after normalization. |
| `sessions.search.content` | `search` | match | Oracle capture uses the documented opt-in `session-query-sqlite` overlay with `openAt: first-search`; native matches the result wire. |
| `sessions.projections.cold` | `projections` | match | Cold projection reads expose the same keys, state versions, summaries, and values. |
| `sessions.list.subagent-lineage` | `list` | match | A seeded subagent carries the same `parentSessionId` and `origin` list fields. |

## Implementation evidence covered by the comparison

- Host projection registration includes `actionCards` state version 4, `userQuestions` state version 2, and `inbox` state version 1. Their focused projection fold tests pass: `cargo test --release --locked -p dsh-session-session-projection projection_folds` returned 3 passed and 0 failed.
- `timeline` is not part of the oracle web product's default projection composition; native default registration therefore omits it while retaining the explicit timeline registration adapter.
- Live Session registration attaches native web forwarding before constructor-boundary events are committed, matching the oracle's listener-before-open ordering.
- Constructor and resume end-seed repair follows the oracle distinction between inherited and ordinary markers.
- Cold list rows use header-derived defaults on projection-cache misses instead of decoding cold Session bodies.
- Permission initialization is pinned through live Agent creation rather than pre-seeded create events.

## Remaining known gap

Native `session/delete` is proven only as a native extension because no oracle counterpart exists. The row remains `notComparable` rather than silently treating oracle absence as a mismatch.
