# Cold-start AFTER-AFTER measurement — `777763531` embedded-Host state

Measured: 2026-12-07 20:49–21:06 UTC
Repository: `sloemo01/deepseek-harness-gpui`
Branch: `claude/inspiring-dirac-t3bb9n`
Measured code head: `7777635313975915ef3516e2714a44b4ef8e5419` (`Keep native-bound rows out of the legacy payload`)
Host: Apple M4 Pro (Virtual), macOS 26.6.2 (25G83)

This is the independent Lane D re-measurement of the structural startup wave ending at `777763531`. It uses the same fixture, harness shape, and ordering controls as [COLD-START-BEFORE-BASELINE.md](COLD-START-BEFORE-BASELINE.md) and [COLD-START-AFTER-8A9421517.md](COLD-START-AFTER-8A9421517.md). It is a measurement record, not single-commit attribution: the measured span includes the embedded Host plane, native-bound legacy-payload filtering, plugin lifecycle changes, and compaction/workflow-adjacent host work.

Post-measurement integration caveat: subsequent route/control verification in [MARKET-TOP10-MATRIX.md](MARKET-TOP10-MATRIX.md) found that the default embedded Host answers 404 for `/gpui/plugin-runtime.html` because its executable-relative `web-dist` lookup does not find `Contents/Resources/web-dist`. Therefore these startup and memory numbers remain valid for the shipped process/backend startup path, but the plugin-client runtime is a 404 page in this build. Do not use the plugin-count or footprint rows as proof of cost under functioning plugin surfaces until the static-route defect is fixed and the measurement is repeated.

## Fixed artifacts

Raw harness rows are committed beside this document:

| artifact | contents |
|---|---|
| `cold-start-after-after-777763531/count0.jsonl` | first 0-plugin launch-bench block |
| `cold-start-after-after-777763531/count50.jsonl` | 50-plugin launch-bench block |
| `cold-start-after-after-777763531/count0-repeat.jsonl` | repeated 0-plugin ordering control |
| `cold-start-after-after-777763531/warm-gate.log` | warm interaction-gate samples and verdicts |
| `cold-start-after-after-777763531/footprint-unvalidated.jsonl` | invalid first footprint pass retained as methodology evidence |
| `cold-start-after-after-777763531/footprint-prepared.jsonl` | corrected steady-state physical-footprint rows with all required launch marks |

The fixture was exactly the baseline archive `cold-start-before/fixtures.tar.gz`, SHA-256 `db41b76c4fbc587b6762870c5579396bc5d09c153365b77af1525748d51b60d1`, with session `session-b5b28b21-d7e8-4571-94ba-355782af7c57`. No credential file is in the fixture; `CMD_API_KEY` was supplied only as a process environment secret.

Binary identity for the measured release build:

| binary | SHA-256 |
|---|---|
| `cargo-target-lane-d/release/dsh-native` | `8ca2b2eb9a07e3f63c56a7f202189d30a56ea72340b8e4e972b425d4ed67b8e1` |
| `cargo-target-lane-d/release/dsh` | `c37bea430ca9372d5ca53c2e96efdd19e95a9474e3141e8ffa30c756e0feba30` |

Build shape was the canonical release+`agentation` build. Runtime used the default embedded Host plane; no separate `dsh` child process appears in the measured process trees.

## Exact measurement shape and deviations

Launch rows used supervised Host mode, ten runs per mode, RSS sampling, and an 8 second observation window:

```sh
env -u DSH_PLUGIN_TREE /opt/homebrew/bin/python3.12 \
  apps/dsh-gpui-web/tools/launch-bench.py \
  --release --binary /Users/devin/repos/dsh-lane-d-testing/cargo-target-lane-d/release/dsh-native \
  --host supervised --runs 10 --rss --observe-seconds 8 \
  --preflight-seconds 360 \
  --plugin-cohort <orig-count-0-or-orig-count-50> \
  --plugin-count <0-or-50> \
  --fixture-session session-b5b28b21-d7e8-4571-94ba-355782af7c57 \
  --jsonl <output.jsonl>
```

Deviations and environment controls:

1. `--binary` named the controlled lane target rather than the shared repo target, because other lanes mutate the shared target. The binary was copied by the harness exactly as in the baseline.
2. The local footprint probe had a real harness bug: `read_marks` returns all mark keys with `None` values, and the old readiness test checked key presence rather than non-null timestamps. The first footprint pass therefore sampled a not-yet-live 40 MiB shell and is retained only as `footprint-unvalidated.jsonl`. The accepted probe checks non-null values for every required mark and validates them again at sample time.
3. Two earlier launch-bench attempts were discarded before any measured sample. One was blocked by a macOS keychain password modal stealing focus; the next ran while the disk had only about 392 MiB free and never reached live session content. The accepted run started after dismissing the modal, removing the obsolete custom keychain from the user search list, and freeing at least 1.5 GiB. No rows from the failed attempts are included.
4. The VM still had only about 1.1–1.9 GiB free during parts of the accepted run because first-run homes materialize a large plugin payload. No accepted command failed for disk space, but exact magnitudes still carry machine-noise uncertainty.

## Launch-bench results

Values are milliseconds, written as `median/p90`; RSS is median MiB at the 8 second observation point.

### First 0-plugin block

| mode | input.ready | shell.live | content.live | content.followed | client RSS | Host-tree RSS |
|---|---:|---:|---:|---:|---:|---:|
| cold | 1564.5/2605 | 2088.0/3523 | 2108.5/3539 | 3228.5/4474 | 156.9 | 137.6 |
| warm | 197.5/238 | 442.0/499 | 430.5/488 | 877.0/933 | 157.7 | 137.8 |
| first-after-update | 236.5/255 | 935.5/994 | 948.5/1016 | 949.5/1013 | 157.4 | 137.9 |

### 50-plugin block

| mode | input.ready | shell.live | content.live | content.followed | client RSS | Host-tree RSS |
|---|---:|---:|---:|---:|---:|---:|
| cold | 898.0/961 | 1244.5/1309 | 1235.5/1300 | 1778.0/1886 | 157.6 | 138.4 |
| warm | 188.0/199 | 417.5/429 | 407.0/415 | 781.5/867 | 157.8 | 138.6 |
| first-after-update | 260.0/285 | 1068.0/1089 | 1092.0/1102 | 1087.0/1110 | 157.8 | 138.5 |

### Repeated 0-plugin ordering control

| mode | input.ready | shell.live | content.live | content.followed | client RSS | Host-tree RSS |
|---|---:|---:|---:|---:|---:|---:|
| cold | 967.5/1185 | 1350.0/1675 | 1359.5/1669 | 1909.5/2250 | 157.0 | 138.3 |
| warm | 183.0/209 | 411.0/444 | 396.0/435 | 765.5/908 | 157.5 | 138.4 |
| first-after-update | 247.5/326 | 961.5/1955 | 977.5/1951 | 972.0/1956 | 157.7 | 138.3 |

`client RSS` is no longer directly comparable to the old client-only column because the embedded Host plane now runs inside `dsh-native`. Compare client+Host-tree totals with that caveat. The repeated-control total is about 295.3 MiB versus about 310.1 MiB in the previous AFTER control.

## BEFORE/AFTER/AFTER-AFTER comparison

Median deltas in milliseconds. Negative means the current `777763531` measurement is faster.

### Versus the original BEFORE baseline

| cohort/control | mode | input.ready | shell.live | content.live | content.followed |
|---|---|---:|---:|---:|---:|
| first 0-plugin | cold | +488.0 | +555.0 | +572.0 | +1076.5 |
| first 0-plugin | warm | −4.5 | −1.5 | −3.0 | +1.5 |
| first 0-plugin | first-after-update | −9.0 | +387.5 | +401.0 | +54.5 |
| 50-plugin | cold | −42.5 | −25.5 | −37.0 | +15.5 |
| 50-plugin | warm | +1.0 | −0.5 | −2.0 | −63.0 |
| 50-plugin | first-after-update | +24.0 | +531.0 | +563.5 | +218.0 |
| repeated 0-plugin | cold | −56.5 | −113.5 | −110.5 | −176.5 |
| repeated 0-plugin | warm | −3.5 | −8.5 | −16.0 | −59.5 |
| repeated 0-plugin | first-after-update | +13.5 | +485.0 | +509.0 | +184.0 |

### Versus the previous `8a9421517` AFTER state

| cohort/control | mode | input.ready | shell.live | content.live | content.followed |
|---|---|---:|---:|---:|---:|
| first 0-plugin | cold | +35.0 | +96.5 | +87.0 | +310.5 |
| first 0-plugin | warm | −22.0 | −39.5 | −51.0 | −133.5 |
| first 0-plugin | first-after-update | −36.0 | +333.5 | +343.0 | −78.5 |
| 50-plugin | cold | −1107.0 | −1185.0 | −1192.5 | −2033.0 |
| 50-plugin | warm | −101.5 | −152.5 | −152.5 | −330.5 |
| 50-plugin | first-after-update | −176.0 | +205.5 | +180.0 | −548.0 |
| repeated 0-plugin | cold | −852.0 | −1003.0 | −1082.0 | −1619.0 |
| repeated 0-plugin | warm | −95.0 | −280.0 | −279.5 | −878.5 |
| repeated 0-plugin | first-after-update | −106.0 | +135.0 | +153.0 | −246.5 |

The ordering-control verdict is clear: the previous AFTER regression is reversed. Repeated 0-plugin cold readiness is now slightly better than the original BEFORE baseline and dramatically better than the previous AFTER state. Warm readiness is also restored to slightly better than the original baseline.

The first 0-plugin cold block remains an ordering artifact, not evidence of a new regression: it ran before the 50-plugin and repeated controls and is much slower than the later identical 0-plugin control. Do not use it alone for either a positive or negative claim.

## 0-vs-50 plugin verdict

Using the repeated 0-plugin control as the ordering-corrected reference, the middle 50-plugin block differs by:

| mode | input.ready | shell.live | content.live | content.followed |
|---|---:|---:|---:|---:|
| cold | −69.5 ms | −105.5 ms | −124.0 ms | −131.5 ms |
| warm | +5.0 ms | +6.5 ms | +11.0 ms | +16.0 ms |
| first-after-update | +12.5 ms | +106.5 ms | +114.5 ms | +115.0 ms |

The cold rows are paradoxically faster for 50 plugins because ordering/machine warm-up still dominates cold mode. The warm rows suggest only a small 5–16 ms cost. The first-after-update rows suggest a larger 106–115 ms shell/content cost, but the same mode also has a large 0-plugin regression versus the original BEFORE baseline. The honest verdict is: fifty invisible installed packages no longer show a large warm startup cost in this harness, but the constant-startup invariant is still not proven.

## Cold targets at this AFTER-AFTER state

Using the repeated 0-plugin control:

| mark | target | current median | median miss | current p90 |
|---|---:|---:|---:|---:|
| input.ready | 557 ms | 967.5 ms | +410.5 ms | 1185 ms |
| shell.live | 557 ms | 1350.0 ms | +793.0 ms | 1675 ms |
| content.live | 605 ms | 1359.5 ms | +754.5 ms | 1669 ms |

Cold start is still far beyond target. The correct claim is not “cold start solved”; it is “the structural wave reversed the intervening regression and is now modestly better than the original baseline.”

## Warm interaction gate

Ten warm runs on the 0-plugin fixture **passed** the composer-readiness hard gate:

| mark | median | p90 | target | verdict |
|---|---:|---:|---:|---|
| input.ready | 186.0 ms | 223 ms | 250 ms | **pass** |
| shell.live | 407.5 ms | 472 ms | informational | pass |
| click_to_content.live | 8.0 ms | 18 ms | 300 ms | pass |

The previous AFTER state failed this gate at 305.5 ms median / 384 ms p90. The current state improves the median by 119.5 ms and returns below the hard gate. It is still 14.5 ms slower than the original BEFORE gate median (171.5 ms), so the gate pass is recovery, not a large new warm-start win.

## Memory measurements

### Harness RSS at 8 seconds

Client RSS is stable at about 157–158 MiB across cohorts. Host-tree RSS is stable at about 138–139 MiB. Because the Host plane is embedded in `dsh-native`, the client column now includes work that previously lived in the separate `dsh` process. The combined repeated-control RSS is about 295.3 MiB versus about 310.1 MiB in the previous AFTER control.

### Corrected steady-state physical footprint

Every accepted row has non-null `process.start`, `frame.first.presented`, `input.ready`, `focus.ready`, `shell.live`, `content.live`, and `content.followed` marks. The measured tree has exactly two processes: `node` and embedded `dsh-native`; there is no separate `dsh` child.

| cohort | tree footprint samples MiB | median | Node samples MiB | `dsh-native` samples MiB |
|---|---:|---:|---:|---:|
| 0 plugins | 186.0, 185.4, 184.5 | 185.4 | 99.9, 100.3, 99.8 | 86.2, 85.1, 84.8 |
| 50 plugins | 185.1, 183.6, 182.6 | 183.6 | 99.9, 98.2, 96.9 | 85.3, 85.5, 85.7 |

Against the corrected previous AFTER footprint, the 0-plugin median drops from 192.5 MiB to 185.4 MiB (−7.1 MiB) and the 50-plugin median drops from 192.7 MiB to 183.6 MiB (−9.1 MiB). The current 50-vs-0 median delta is −1.8 MiB, negligible/inverted in this harness. This is a modest steady-state memory improvement, not the multi-hundred-MiB market-plugin WebKit improvement measured separately in `MARKET-TOP10-MATRIX.md`.

## First-after-update regression that remains

One row family is not restored to the original baseline: first-after-update `shell.live`/`content.live`. In the repeated 0-plugin control they are 961.5/977.5 ms, versus 476.5/468.5 ms in the original BEFORE control. That is +485.0/+509.0 ms. Input readiness remains close to baseline, and `content.followed` is only 184.0 ms slower, but the first presented live shell/content path after binary replacement is materially slower. This needs either explanation or a targeted fix before the whole startup wave is called uniformly successful.

## Acceptance verdict for implementation lanes

1. The intervening cold-start regression is reversed. Use the repeated ordering control as the canonical comparison: cold `input.ready` 1819.5→967.5 ms versus previous AFTER, `shell.live` 2353.0→1350.0 ms, `content.live` 2441.5→1359.5 ms.
2. The warm hard gate now passes: `input.ready` 186.0 ms median / 223 ms p90 against the 250 ms target.
3. Cold start is still not at target: repeated-control medians miss by +410.5 ms `input.ready`, +793.0 ms `shell.live`, and +754.5 ms `content.live`.
4. The invisible-50 startup cost is small in warm mode and unresolved in cold/update modes; do not claim a proven constant-startup invariant, especially because the plugin-client runtime is a 404 page in the measured embedded Host.
5. Embedded-Host steady-state memory is modestly better (−7.1 MiB 0-plugin median, −9.1 MiB 50-plugin median) and the separate `dsh` child is gone, but this memory result must be revalidated once plugin runtime assets actually serve.
6. First-after-update live shell/content remains a real regression versus the original baseline and should not be hidden by the cold/warm wins.
