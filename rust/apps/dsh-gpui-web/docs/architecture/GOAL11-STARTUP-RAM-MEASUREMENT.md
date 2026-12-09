# Goal 11 startup and RAM measurement — release supervised control

Measured: 2026-12-09T15:32:41Z–2026-12-09T15:59:18Z
Repository: `sloemo01/deepseek-harness-gpui`
Branch: `claude/inspiring-dirac-t3bb9n`
Measured commit: `e68886068ed6c70b873ad63adcd1e6fd145f7a7a`
Host: Apple M4 Pro (Virtual), macOS 26.6.2 (25G83)

This is the Goal 11 measurement record for startup time and memory scaling by installed plugin count and plugin load mode. It reports the measured shipping-default supervised topology: the current native shell embeds the Rust Host in the `dsh-native` process. There is no separate `dsh desktop-host` process in these rows.

## Headline control results

- Across all six cells, cold `input.ready` medians were 999.5–1280.5 ms and cold `content.live` medians were 1146.0–1455.5 ms, versus the recorded opencode-rune bars of 557 ms and 605 ms: cold start remains slower than the recorded oracle bars.
- Warm `input.ready` medians were 171.0–195.0 ms and warm `content.live` medians were 242.0–275.5 ms, versus recorded bars of 477 ms and 502 ms: warm start is faster in this control.
- Median measured-tree RSS ranged 328.6–344.3 MiB and worker RSS ranged 152.7–155.8 MiB. The total is within the recorded opencode-rune roughly 300–430 MiB range, while the worker is below its recorded 242–278 MiB service component.
- Synthetic plugin-count scaling is small in these rows, but the cohort is metadata-only; it is not evidence about real market plugin activation cost.

## Binary and fixture identity

| artifact | identity |
|---|---|
| `rust/target/release/dsh` | SHA-256 `bb037d7b4654a2482a610e6e7ddba23ea9f412aa8886fe013f3225eadeb35891` |
| `rust/target/release/dsh-native` | SHA-256 `b86d9b90560c2aa7d7387ce824ab589354ea7230e22a90ca69149614e80f81aa` |
| fixture archive | `cold-start-before/fixtures.tar.gz`, SHA-256 `db41b76c4fbc587b6762870c5579396bc5d09c153365b77af1525748d51b60d1` |
| fixture session | `session-b5b28b21-d7e8-4571-94ba-355782af7c57` |

Build shape:

```sh
cd /Users/devin/repos/deepseek-harness-gpui/rust
CARGO_BUILD_JOBS=4 cargo build --release --locked \
  -p dsh -p dsh-gpui-web --features dsh-gpui-web/agentation \
  --bin dsh --bin dsh-native
```

## Measurement shape

Each of the six cells used one untimed preflight and ten measured launches per launch mode (cold, warm and first-after-update), with `launch-bench.py --release --host supervised --runs 10 --rss --footprint --observe-seconds 8`. Cold launches used the harness’s `sudo -n /usr/sbin/purge`. The matrix ran one cell at a time. Before the matrix the VM was at 98–99% CPU idle; the two booted iOS simulators that had been consuming CPU were shut down, and no caffeinate process was touched.

`DSH_PLUGIN_LOAD_MODE` was `compat` or `classifier`. `DSH_NODE_EXECUTABLE` pointed at a `runtime/bin/node` symlink to the system Node v24.21.0 so the worker-role classifier could identify the same Node worker path shape used by packaged layouts. `DSH_NPM_EXECUTABLE` pointed at an offline npm wrapper; this affected only untimed first-run payload preparation and prevented network use. No measured row ran the payload materializer.

`--strict-restore` was not used, matching the exact Goal 11 command shape. Each cell still started from a fresh copied fixture home. The untimed preflight completed first-run source-checkout payload preparation once for that cell; measured launches then reused the prepared cell home. This is necessary for a steady-state source-checkout control: restoring the payloadless fixture before every launch would measure the TypeScript payload materializer/installer rather than application startup.

Memory rows are sampled at the fixed 8 second post-spawn observation point. Because `content.live` occurs earlier, this is after content plus the remaining idle interval, not a separately timestamped heap/GC snapshot.

## Startup results

Milliseconds, written `median/p90`; ten runs per cell/launch mode.

| load mode | plugins | launch | input.ready | shell.live | content.live |
|---|---:|---|---:|---:|---:|
| compatibility | 0 | cold | 1148.5/1235.0 | 1344.5/1403.0 | 1359.5/1445.0 |
| compatibility | 0 | warm | 171.0/214.0 | 256.5/431.0 | 252.5/423.0 |
| compatibility | 50 | cold | 999.5/1172.0 | 1128.5/1451.0 | 1146.0/1330.0 |
| compatibility | 50 | warm | 173.0/179.0 | 247.5/442.0 | 243.0/435.0 |
| compatibility | 500 | cold | 1116.5/1242.0 | 1383.0/1420.0 | 1323.0/1410.0 |
| compatibility | 500 | warm | 188.0/203.0 | 260.5/299.0 | 255.5/294.0 |
| classifier | 0 | cold | 1113.5/1258.0 | 1306.0/1401.0 | 1298.5/1421.0 |
| classifier | 0 | warm | 174.0/188.0 | 246.5/263.0 | 242.0/257.0 |
| classifier | 50 | cold | 1280.5/1325.0 | 1468.5/1590.0 | 1455.5/1566.0 |
| classifier | 50 | warm | 183.5/188.0 | 260.5/459.0 | 255.5/451.0 |
| classifier | 500 | cold | 1126.5/1432.0 | 1380.0/1592.0 | 1284.5/1615.0 |
| classifier | 500 | warm | 195.0/205.0 | 280.0/451.0 | 275.5/442.0 |

First-after-update rows are in the raw artifacts; they are not part of the requested cold/warm comparison.

## Memory results

MiB, written `median/p90`, aggregated across all 30 measured launches in a cell. `client` is `dsh-native`; because the Rust Host is embedded in that process, client memory includes UI plus Host. `worker` is the separate Node compatibility worker. `measured tree` is the sum of the client and worker process-tree rows collected by the harness and can double-count shared pages; it is an RSS total, not a physical footprint total.

| load mode | plugins | host RSS | client RSS | client phys_footprint | worker RSS | worker phys_footprint | measured tree RSS |
|---|---:|---:|---:|---:|---:|---:|---:|
| compatibility | 0 | — | 175.7/176.3 | 101.3/101.6 | 152.7/153.5 | 115.8/116.6 | 328.6/329.5 |
| compatibility | 50 | — | 177.4/177.9 | 102.5/102.9 | 153.0/153.9 | 116.0/117.0 | 330.5/331.6 |
| compatibility | 500 | — | 188.5/189.4 | 113.8/114.5 | 155.8/156.3 | 119.2/119.7 | 344.3/345.5 |
| classifier | 0 | — | 175.8/176.5 | 101.3/101.8 | 152.8/153.5 | 116.0/116.5 | 328.8/329.9 |
| classifier | 50 | — | 177.3/178.0 | 102.6/102.9 | 153.1/153.7 | 116.3/116.9 | 330.4/331.7 |
| classifier | 500 | — | 188.5/189.2 | 113.7/114.2 | 155.8/156.3 | 119.2/119.6 | 344.3/345.3 |

### Worker baseline and per-plugin deltas

Worker baseline is the 0-plugin median worker RSS. Deltas are `(median at N − median at 0) / N`; positive means growth with installed synthetic packages.

| load mode | worker baseline MiB | 50-plugin worker delta KiB/plugin | 500-plugin worker delta KiB/plugin | 50-plugin tree RSS delta KiB/plugin | 500-plugin tree RSS delta KiB/plugin |
|---|---:|---:|---:|---:|---:|
| compatibility | 152.7 | 5.600 | 6.304 | 38.400 | 32.112 |
| classifier | 152.8 | 6.080 | 6.080 | 34.560 | 31.840 |

## Recorded opencode-rune comparison

The opencode-rune reference app was not installed on this VM. This comparison uses only the recorded bars supplied with Goal 11: `input.ready` cold 557 ms and warm 477 ms; `content.live` cold 605 ms and warm 502 ms; memory about 300–430 MiB including 242–278 MiB service. These are comparisons against recorded bars, not a same-machine oracle rerun.

| mark | launch | recorded bar ms | 0-plugin compatibility median ms | delta ms | 0-plugin classifier median ms | delta ms |
|---|---|---:|---:|---:|---:|---:|
| `input.ready` | cold | 557 | 1148.5 | 591.5 | 1113.5 | 556.5 |
| `input.ready` | warm | 477 | 171.0 | -306.0 | 174.0 | -303.0 |
| `content.live` | cold | 605 | 1359.5 | 754.5 | 1298.5 | 693.5 |
| `content.live` | warm | 502 | 252.5 | -249.5 | 242.0 | -260.0 |

At 0 plugins in compatibility mode, median measured-tree RSS was 328.6 MiB: 175.7 MiB `dsh-native` including the embedded Host plus 152.7 MiB Node worker. The total sits inside the recorded opencode-rune 300–430 MiB range; the Node worker is below the recorded 242–278 MiB service range. Because the Host is embedded, there is no separate Host RSS number to compare with any Host portion of the recorded service memory.

## Plugin-count interpretation

The 50- and 500-plugin cohorts are entirely synthetic `dsh-bench-invisible-*` packages. The 50-plugin cohort has 50 synthetic packages and the 500-plugin cohort has 500; neither has a real market package. Each package is an installed empty Cordis patch with no visible UI and no executable plugin JavaScript. Therefore plugin-count rows measure installed-package discovery/composition cost only. They do **not** measure real market plugin activation, worker JavaScript execution, browser-half loading or UI cost, and the per-plugin memory deltas must not be generalized to real plugins.

## Topology and packaging limitations

1. **Host RSS is not separately measurable in the shipping default.** The current `dsh-native` launch embeds the Rust Host in the UI process. The raw process trees contain only `client` (`dsh-native`) and `worker` (`node`) roles. `DSH_NATIVE_HOST_CHILD=1` can force a separate debug Host child, but that is explicitly a non-default diagnostic topology and was not substituted for product measurement.
2. **These are release-binary source-checkout controls, not packaged-app measurements.** No `DSH.app` existed on the VM. Assembling one through `build-dsh-app.sh` requires the official Node tarball and published npm product closure; both are downloads beyond the repository/cargo crates. Approval to download could not be obtained because direct messages to the orchestrator/advisor sessions failed, so no such download was performed. Under the mission’s strict “only packaged-app measurements count” acceptance rule, these rows are therefore a measurement control and limitation record, not final packaged acceptance evidence.
3. **No real market plugins were measured.** The two real market packages used by `setup-plugin-cohort.py` are GitHub downloads and were not fetched for the same reason. The 500-row cohort is 100% synthetic.
4. **Memory methodology is process-level.** RSS can double-count shared pages in process-tree totals. `phys_footprint` is reported per process, but the embedded Host cannot be separated from UI memory.

## Raw artifacts

Committed beside this report under `goal11-startup-ram/`:

| artifact | contents |
|---|---|
| `count0-compat.jsonl` | 0 plugins, compatibility mode, raw samples and harness summaries |
| `count0-classifier.jsonl` | 0 plugins, classifier mode, raw samples and harness summaries |
| `count50-compat.jsonl` | 50 synthetic plugins, compatibility mode |
| `count50-classifier.jsonl` | 50 synthetic plugins, classifier mode |
| `count500-compat.jsonl` | 500 synthetic plugins, compatibility mode |
| `count500-classifier.jsonl` | 500 synthetic plugins, classifier mode |
| `summary.json` | machine-generated percentile aggregation used for the tables |
| `matrix.log` | harness stdout and cell timestamps |
