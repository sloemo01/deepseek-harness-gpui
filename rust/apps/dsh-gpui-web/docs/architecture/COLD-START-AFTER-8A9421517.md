# Cold-start AFTER measurement — `8a9421517` branch state

Measured: 2026-12-07 15:16–15:55 UTC
Repository: `sloemo01/deepseek-harness-gpui`
Branch: `claude/inspiring-dirac-t3bb9n`
Measured commit: `e300d0c734658ba0108e2d1546cba011a60555a6`
Startup-relevant code head: `8a9421517` (`Flush native storage off the UI thread`); later commits up to `e300d0c73` are documentation-only
Host: Apple M4 Pro (Virtual), macOS 26.6.2 (25G83)

This is the independent Lane D AFTER record for the fixed BEFORE baseline in [COLD-START-BEFORE-BASELINE.md](COLD-START-BEFORE-BASELINE.md). It is a measurement record, not proof that `8a9421517` alone caused any delta: several native plugin-bridge commits landed between the BEFORE commit and this measurement.

## Fixed artifacts

Raw harness rows are committed beside this document:

| artifact | contents |
|---|---|
| `cold-start-after-8a9421517/count0.jsonl` | first 0-plugin launch-bench block |
| `cold-start-after-8a9421517/count50.jsonl` | 50-plugin launch-bench block |
| `cold-start-after-8a9421517/count0-repeat.jsonl` | repeated 0-plugin ordering control |
| `cold-start-after-8a9421517/warm-gate.log` | warm interaction-gate samples and verdicts |
| `cold-start-after-8a9421517/footprint-unprepared.jsonl` | raw first-launch physical-footprint rows, retained as negative/methodology evidence |
| `cold-start-after-8a9421517/footprint-prepared.jsonl` | steady-state physical-footprint rows after an untimed profile-materialization preflight and one discarded warm-up launch |

The fixture was exactly the baseline archive `cold-start-before/fixtures.tar.gz`, SHA-256 `db41b76c4fbc587b6762870c5579396bc5d09c153365b77af1525748d51b60d1`, with session `session-b5b28b21-d7e8-4571-94ba-355782af7c57`. No credential file is in the fixture; `CMD_API_KEY` was supplied only as a process environment secret.

Binary identity for the measured release build:

| binary | SHA-256 |
|---|---|
| `rust/target/release/dsh-native` | `1358d3b1bfd8a1d8673f07617d74328579a0b57e208218fe13e7b4ec0ecf5925` |
| `rust/target/release/dsh` | `5b8b576ef9c2d18b43a53e8bd0ab268d402f45be188ad91558f2cabdb1efc6a4` |

Build shape:

```sh
cd /Users/devin/repos/deepseek-harness-gpui/rust
CARGO_INCREMENTAL=0 cargo build --release --locked \
  -p dsh -p dsh-gpui-web \
  --features dsh-gpui-web/agentation \
  --bin dsh --bin dsh-native
```

An initial local measurement pass used a binary built without the mandated `agentation` feature; those rows were discarded and are not part of this document.

## Exact measurement shape and deviation

Launch rows used supervised Host mode, ten runs per mode, RSS sampling, and an 8 second observation window:

```sh
cd /Users/devin/repos/deepseek-harness-gpui/rust
env -u DSH_PLUGIN_TREE /opt/homebrew/bin/python3.12 \
  apps/dsh-gpui-web/tools/launch-bench.py \
  --release --host supervised --runs 10 --rss --observe-seconds 8 \
  --preflight-seconds 360 \
  --plugin-cohort <orig-count-0-or-orig-count-50> \
  --plugin-count <0-or-50> \
  --fixture-session session-b5b28b21-d7e8-4571-94ba-355782af7c57 \
  --jsonl <output.jsonl>
```

Deviation from the BEFORE command: `--preflight-seconds` was raised from the default 180 to 360. Preflight is untimed setup; no measured launch row uses the longer deadline. This was needed because first-run profile materialization sometimes approached the shorter timeout on this VM. The measured runs still used `observe-seconds 8`.

The upstream warm-gate copy was the same baseline copy with only the fixture row changed to `session-b5b28b21-d7e8-4571-94ba-355782af7c57`.

The VM had 1.8–4.8 GiB free during parts of the measurement because first-run homes materialize a large plugin payload. No measured command failed for disk space, but this was not a clean 12 GiB-free benchmarking machine. Treat exact magnitudes with caution.

## Launch-bench results

Values are milliseconds, written as `median/p90`; RSS is median MiB at the 8 second observation point.

### First 0-plugin block

| mode | input.ready | shell.live | content.live | content.followed | client RSS | Host-tree RSS |
|---|---:|---:|---:|---:|---:|---:|
| cold | 1529.5/1660 | 1991.5/2350 | 2021.5/2648 | 2918.0/3790 | 89.4 | 222.0 |
| warm | 219.5/236 | 481.5/546 | 481.5/537 | 1010.5/1166 | 89.4 | 222.5 |
| first-after-update | 272.5/330 | 602.0/726 | 605.5/738 | 1028.0/1170 | 89.4 | 222.0 |

### 50-plugin block

| mode | input.ready | shell.live | content.live | content.followed | client RSS | Host-tree RSS |
|---|---:|---:|---:|---:|---:|---:|
| cold | 2005.0/2359 | 2429.5/3002 | 2428.0/3131 | 3811.0/4407 | 89.4 | 220.7 |
| warm | 289.5/380 | 570.0/678 | 559.5/667 | 1112.0/2016 | 89.4 | 223.1 |
| first-after-update | 436.0/799 | 862.5/1427 | 912.0/1662 | 1635.0/2853 | 89.3 | 222.5 |

### Repeated 0-plugin ordering control

| mode | input.ready | shell.live | content.live | content.followed | client RSS | Host-tree RSS |
|---|---:|---:|---:|---:|---:|---:|
| cold | 1819.5/2267 | 2353.0/2971 | 2441.5/3241 | 3528.5/5179 | 89.3 | 220.8 |
| warm | 278.0/500 | 691.0/1058 | 675.5/1104 | 1644.0/2152 | 89.4 | 222.2 |
| first-after-update | 353.5/1095 | 826.5/1559 | 824.5/1588 | 1218.5/2044 | 89.3 | 222.3 |

## BEFORE-to-AFTER comparison

Median deltas in milliseconds, AFTER minus BEFORE. Positive means slower.

| cohort/control | mode | input.ready | shell.live | content.live | content.followed |
|---|---|---:|---:|---:|---:|
| first 0-plugin | cold | +453.0 | +458.5 | +485.0 | +766.0 |
| first 0-plugin | warm | +17.5 | +38.0 | +48.0 | +135.0 |
| first 0-plugin | first-after-update | +27.0 | +54.0 | +58.0 | +133.0 |
| 50-plugin | cold | +1064.5 | +1159.5 | +1155.5 | +2048.5 |
| 50-plugin | warm | +102.5 | +152.0 | +150.5 | +267.5 |
| 50-plugin | first-after-update | +200.0 | +325.5 | +383.5 | +766.0 |
| repeated 0-plugin | cold | +795.5 | +889.5 | +971.5 | +1442.5 |
| repeated 0-plugin | warm | +91.5 | +271.5 | +263.5 | +819.0 |
| repeated 0-plugin | first-after-update | +119.5 | +350.0 | +356.0 | +430.5 |

No row supports a cold-start improvement claim. Even the most favorable AFTER control is slower than its corresponding BEFORE control on every primary mark.

However, this is not clean attribution to `8a9421517`. The intervening branch also contains native plugin-bridge work including `aa8157260`, `9a9419910`, `3b09a22e9`, `8b3e1e7c0`, `0d9640128`, `4cd1cb9b8`, `086160569`, `99a84e3ca`, and `cd12018a3`. The AFTER measurement also shows substantial ordering drift: the repeated 0-plugin control is slower than the first 0-plugin control by 290.0 ms `input.ready`, 361.5 ms `shell.live`, and 420.0 ms `content.live` in cold mode. Exact regression magnitudes therefore cannot be assigned either to one commit or to plugin count without a dedicated same-fixture A/B at adjacent code commits.

## 0-vs-50 plugin verdict

Using the adjacent first 0-plugin block as reference, the 50-plugin block is slower by:

| mode | input.ready | shell.live | content.live | content.followed |
|---|---:|---:|---:|---:|
| cold | +475.5 ms | +438.0 ms | +406.5 ms | +893.0 ms |
| warm | +70.0 ms | +88.5 ms | +78.0 ms | +101.5 ms |
| first-after-update | +163.5 ms | +260.5 ms | +306.5 ms | +607.0 ms |

That looks like a real installed-package cost, but the ordering control prevents accepting it as proven. The repeated 0-plugin control itself moved in the same direction by comparable magnitudes, especially in cold and first-after-update modes. Against that later control, some 50-plugin warm rows are paradoxically faster. The honest verdict is unchanged in kind from BEFORE but stronger in suspicion: fifty invisible installed packages may now impose a startup cost, yet this run cannot separate that cost from machine/ordering drift. The constant-startup invariant remains unproven and should not be claimed.

## Cold targets at this AFTER state

Using the repeated 0-plugin control:

| mark | target | AFTER median | median miss | AFTER p90 |
|---|---:|---:|---:|---:|
| input.ready | 557 ms | 1819.5 ms | +1262.5 ms | 2267 ms |
| shell.live | 557 ms | 2353.0 ms | +1796.0 ms | 2971 ms |
| content.live | 605 ms | 2441.5 ms | +1836.5 ms | 3241 ms |

Cold start remains far beyond target. The branch-state AFTER is worse than BEFORE, not closer.

## Warm interaction gate

Ten warm runs on the 0-plugin fixture **failed** the composer-readiness hard gate:

| mark | median | p90 | target | verdict |
|---|---:|---:|---:|---|
| input.ready | 305.5 ms | 384 ms | 250 ms | **fail** |
| shell.live | 593.5 ms | 733 ms | informational | pass |
| click_to_content.live | 18.0 ms | 28 ms | 300 ms | pass |

The BEFORE gate passed `input.ready` at median 171.5 ms / p90 198 ms. The regression is +134.0 ms median and crosses the hard gate. The existing-session click path remains fast and unchanged at median 18.0 ms.

## Memory measurements

### Harness RSS at 8 seconds

Client RSS is stable at median 89.3–89.4 MiB across all AFTER cohorts. Supervised Host-tree RSS is 220.7–223.1 MiB. This is only +0–3.1 MiB against BEFORE depending on mode/cohort, inside ordering noise. RSS did not expose a meaningful invisible-plugin cost.

### Corrected steady-state physical footprint

The baseline physical-footprint method sampled a fresh first-launch home 8 seconds after spawn. This AFTER measurement proved that method can capture first-run profile materialization rather than steady-state host memory: high-footprint rows contained `legacy-payload-materializer.mjs` and an `npm install` child consuming roughly 1.1 GiB. Those rows are retained in `footprint-unprepared.jsonl` as methodology evidence, not accepted as steady-state memory.

The corrected probe first completes an untimed preflight, discards one warm-up launch, then samples the same prepared home at 8 seconds. Every accepted row has all required launch marks and exactly three measured processes:

| cohort | tree footprint samples MiB | median | Node worker samples MiB | `dsh` samples MiB | `dsh-native` samples MiB |
|---|---:|---:|---:|---:|---:|
| 0 plugins | 192.5, 192.9, 191.3 | 192.5 | 100.7, 101.6, 99.8 | 50.6, 49.8, 50.0 | 41.4, 41.7, 41.6 |
| 50 plugins | 192.7, 193.1, 192.6 | 192.7 | 99.8, 99.9, 100.2 | 51.6, 51.6, 50.6 | 41.4, 41.7, 41.9 |

The measured invisible-50 steady-state footprint delta is approximately +0.2 MiB by median, negligible in this harness. Because the BEFORE footprint rows were collected with the flawed unprepared method, do not use them for a numeric BEFORE/AFTER memory comparison. Future memory claims should use the prepared-probe method or a controlled GC/heap snapshot.

## Acceptance verdict for implementation lanes

1. Do not accept any claim that the current branch improved cold start. This independent measurement shows slower cold and warm-start readiness at the measured branch state.
2. Do not attribute the regression to `8a9421517` without a dedicated adjacent-commit A/B. The measurement spans both the storage/UI-thread change and substantial plugin-bridge work.
3. Treat the warm `input.ready` regression as a release-blocking signal for startup work: the hard 250 ms gate now fails.
4. Treat the 50-plugin startup-cost question as unresolved, not closed. The adjacent block suggests a cost, but the repeated control moves too much to prove it.
5. Use the corrected prepared-footprint method for future memory comparisons; unprepared first-launch footprint rows can measure the payload materializer rather than the host.
