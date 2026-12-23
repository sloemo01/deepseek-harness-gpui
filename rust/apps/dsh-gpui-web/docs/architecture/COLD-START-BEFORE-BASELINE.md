# Cold-start BEFORE baseline — independent Lane D measurement

Measured: 2026-12-07 10:45–11:03 UTC
Repository: `sloemo01/deepseek-harness-gpui`
Branch: `claude/inspiring-dirac-t3bb9n`
Commit: `065f255c0efb5226ebc8aa36454e15169bf2af7f`
Host: Apple M4 Pro (Virtual), macOS 26.6.2 (25G83)

This is the fixed BEFORE reference for the cold-start implementation lanes. It is a measurement record, not a product document. The numbers are valid for before/after comparisons on this VM with the committed fixture archive below; they are not a claim about other hardware.

## Fixed artifacts

Raw harness rows and the exact private fixture cohorts are committed beside this document:

| artifact | contents |
|---|---|
| `cold-start-before/count0.jsonl` | first 0-plugin launch-bench block |
| `cold-start-before/count50.jsonl` | 50-plugin launch-bench block |
| `cold-start-before/count0-repeat.jsonl` | repeated 0-plugin ordering control |
| `cold-start-before/footprint.jsonl` | point-in-time physical-footprint rows |
| `cold-start-before/warm-gate.log` | warm interaction-gate samples and verdicts |
| `cold-start-before/fixtures.tar.gz` | `store-original`, `orig-count-0`, and `orig-count-50`; SHA-256 `db41b76c4fbc587b6762870c5579396bc5d09c153365b77af1525748d51b60d1` |

Binary identity for the measured release build:

| binary | SHA-256 |
|---|---|
| `rust/target/release/dsh-native` | `bccb0a179d751ac4c8297904ff1748ecfd15159887d8c6cb1d49fdf5333e6f56` |
| `rust/target/release/dsh` | `2786bb69e90adea8dd63e25d86f3698bbd26003cd7408a635e4e8c9ac8f1cb81` |

## Fixture provenance and limits

The handover-document canonical frozen-store tarball was not present on this VM. I therefore built a controlled substitute from a real post-turn desktop/web state produced by the market-plugin harness, then removed credentials through the harness copy path. The fixture contains one completed session, `session-b5b28b21-d7e8-4571-94ba-355782af7c57`, in `/Users/devin/Documents/deepseek-harness/default-workspace`, plus the Command Code provider patch. No credential file or key value is present in the archive; `CMD_API_KEY` was supplied only as a process environment secret during measurement.

`orig-count-0` and `orig-count-50` were produced by `tools/setup-plugin-count.py`. The fifty synthetic packages are intentionally invisible: they have metadata and empty Cordis patches. This measures install discovery/composition cost only. It does **not** measure real Tier-1 UI activation, heavy plugin JavaScript, or surface-open cost.

Because the canonical archive was absent, cross-check absolute values against other lanes only when they use this committed fixture archive on this VM or restore the original canonical archive and republish a matching baseline.

## Exact measurement shape

All launch rows used the release binaries above, supervised Host mode, ten runs per mode, RSS sampling, and an 8 second observation window:

```sh
cd /Users/devin/repos/deepseek-harness-gpui/rust
env -u DSH_PLUGIN_TREE /opt/homebrew/bin/python3.12 \
  apps/dsh-gpui-web/tools/launch-bench.py \
  --release --host supervised --runs 10 --rss --observe-seconds 8 \
  --plugin-cohort <orig-count-0-or-orig-count-50> \
  --plugin-count <0-or-50> \
  --fixture-session session-b5b28b21-d7e8-4571-94ba-355782af7c57 \
  --jsonl <output.jsonl>
```

`CMD_API_KEY` was bound in the parent environment. Cold runs used the harness's `sudo -n /usr/sbin/purge` path. The VM was otherwise a Devin session VM, not a physically idle dedicated benchmarking host.

The upstream warm-gate script hard-codes a canonical session id that was absent with the missing archive. I used an exact copy with only that fixture row changed to `session-b5b28b21-d7e8-4571-94ba-355782af7c57`; no timing logic changed.

## Launch-bench results

Values are milliseconds, written as `median/p90`; RSS is median MiB at the 8 second observation point.

### First 0-plugin block

| mode | input.ready | shell.live | content.live | content.followed | client RSS | Host-tree RSS |
|---|---:|---:|---:|---:|---:|---:|
| cold | 1076.5/1692 | 1533.0/2303 | 1536.5/2319 | 2152.0/3195 | 89.4 | 220.2 |
| warm | 202.0/210 | 443.5/465 | 433.5/446 | 875.5/935 | 89.5 | 220.8 |
| first-after-update | 245.5/301 | 548.0/614 | 547.5/642 | 895.0/994 | 89.4 | 220.2 |

### 50-plugin block

| mode | input.ready | shell.live | content.live | content.followed | client RSS | Host-tree RSS |
|---|---:|---:|---:|---:|---:|---:|
| cold | 940.5/1159 | 1270.0/1615 | 1272.5/1609 | 1762.5/2255 | 89.4 | 220.7 |
| warm | 187.0/211 | 418.0/460 | 409.0/451 | 844.5/953 | 89.5 | 221.2 |
| first-after-update | 236.0/304 | 537.0/583 | 528.5/606 | 869.0/933 | 89.5 | 220.8 |

### Repeated 0-plugin ordering control

| mode | input.ready | shell.live | content.live | content.followed | client RSS | Host-tree RSS |
|---|---:|---:|---:|---:|---:|---:|
| cold | 1024.0/1115 | 1463.5/1536 | 1470.0/1529 | 2086.0/2240 | 89.3 | 220.0 |
| warm | 186.5/242 | 419.5/492 | 412.0/480 | 825.0/941 | 89.4 | 220.0 |
| first-after-update | 234.0/256 | 476.5/513 | 468.5/536 | 788.0/872 | 89.6 | 220.2 |

## 0-vs-50 plugin verdict

Do not interpret the first count-0 block as an improvement for 50 plugins. The repeated control shows material ordering noise, especially in cold and first-after-update modes.

Against the nearest repeated 0-plugin control:

- Warm `input.ready` differs by +0.5 ms for 50 plugins; warm `shell.live` differs by -1.5 ms; warm `content.live` differs by -3.0 ms.
- Cold 50-plugin rows are faster by 83.5 ms `input.ready`, 193.5 ms `shell.live`, and 197.5 ms `content.live`. That direction is not a plausible plugin benefit and is ordering/cache noise, not evidence of a cold-start improvement.
- First-after-update 50-plugin rows are slower by 60.5 ms `shell.live` and 60.0 ms `content.live` against the repeated control, but the two 0-plugin controls themselves differ by 71.5 ms `shell.live` and 78.5 ms `content.live`. This is also inside ordering noise.

The honest BEFORE conclusion is: fifty invisible installed packages cause no demonstrated large warm startup cost in this harness, and the data is insufficient to claim either a cold regression or a cold improvement. The constant-startup invariant still needs a realistic heavy-surface cohort; invisible metadata-only packages do not prove it.

## Cold targets at the BEFORE commit

`launch-bench.py` names cold targets of 557 ms for `shell.live` and `input.ready`, and 605 ms for `content.live`. Using the cleaner repeated 0-plugin control:

| mark | target | BEFORE median | median miss | BEFORE p90 |
|---|---:|---:|---:|---:|
| input.ready | 557 ms | 1024.0 ms | +467.0 ms | 1115 ms |
| shell.live | 557 ms | 1463.5 ms | +906.5 ms | 1536 ms |
| content.live | 605 ms | 1470.0 ms | +865.0 ms | 1529 ms |

Cold start is therefore the urgent BEFORE problem. Warm input is already below the interaction target, but cold shell/content are roughly 2.4–2.6 times their targets by median.

## Warm interaction gate

Ten warm runs on the 0-plugin fixture passed both hard gates:

| mark | median | p90 | target | verdict |
|---|---:|---:|---:|---|
| input.ready | 171.5 ms | 198 ms | 250 ms | pass |
| shell.live | 394.5 ms | 429 ms | informational | pass |
| click_to_content.live | 18.0 ms | 22 ms | 300 ms | pass |

This measures opening the fixture's existing session row after warm launch. It does not include model/network latency.

## Memory footprints

Two memory measurements are intentionally separate.

### Harness RSS at 8 seconds

The launch harness's RSS numbers are stable across cohorts: client median 89.3–89.6 MiB and supervised Host-tree median 220.0–221.2 MiB. The 50-plugin warm Host-tree delta against the repeated control is +1.2 MiB, within noise. These are RSS samples of the client plus descendants, not macOS physical footprint and not controlled-GC live heap.

### Physical footprint at 8 seconds

The point-in-time physical-footprint probe sampled the same supervised tree 8 seconds after process launch using `footprint -j`. Raw rows, not cherry-picked medians:

| cohort | tree footprint samples MiB | median | Node worker samples MiB | `dsh-native` samples MiB |
|---|---:|---:|---:|---:|
| 0 plugins | 508.5, 257.1, 501.4 | 501.4 | 464.5, 213.2, 457.6 | 35.8, 35.7, 35.5 |
| 50 plugins | 451.3, 469.5, 446.8 | 451.3 | 407.4, 425.6, 402.6 | 35.6, 35.6, 35.7 |

The Node worker dominates and is highly state-sensitive. The low 213.2 MiB count-0 row demonstrates that an 8 second footprint can land on different V8 retention/allocator states even with identical input. Treat these rows as raw ground truth for this harness state, not as clean per-plugin live-memory attribution. The earlier `HOST-MEMORY-DISSECTION.md` explains the structural cause: a 128 MiB nearly empty V8 `new_space` plus allocator retention can dominate footprint after startup.

A corroborating process scan for the invisible cohort showed no `com.apple.WebKit` rows. Do not use this baseline as WebContent or plugin-surface memory evidence; those costs belong to the market-plugin matrix and surface-open measurements.

## Comparison guardrails for AFTER claims

An AFTER claim is independently acceptable only if it reports, at minimum:

1. the exact commit and binary hashes;
2. this same fixture archive or an explicitly re-baselined canonical archive;
3. 10 cold + 10 warm runs per cohort with `observe-seconds 8` on this VM class;
4. raw JSONL artifacts, not only medians;
5. a repeated 0-plugin control when 50 appears faster than 0;
6. warm-gate samples for the existing-session click path;
7. memory methodology that separates RSS, physical footprint, and controlled-GC/V8 heap.

Self-reported AFTER numbers without a repeated control should not be accepted when the direction is implausible or the delta is within the control spread documented here.
