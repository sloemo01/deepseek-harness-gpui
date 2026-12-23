# Goal 11 shell.live decomposition

Measured on 2026-12-09 PST / 2026-12-10 UTC with the same packaged pre-loader `DSH.app` as [GOAL-11-MEASUREMENTS.md](GOAL-11-MEASUREMENTS.md). This report decomposes the cold `input.ready` → `shell.live` gap; it is not a measurement of the on-demand loader.

## Result summary

- In the zero-market-plugin default composition, the median per-run `input.ready` → `shell.live` gap was **3485 ms**. The aggregate activation batch (`profile boot: activation started` → `profile boot: activation settled`) was **2512 ms**, a median per-run share of **76.9%** of the gap.
- The Node worker first appeared a median **30 ms after activation started**. Therefore the measured pre-activation interval is host-side preparation, not Node worker boot. The packaged binary exposes no worker-ready or per-row activation timestamp, so Node boot cannot be separated exactly from legacy plugin module loading and `apply` execution.
- CPU evidence bounds the split: during default-composition activation the Node worker accumulated a median **1826 ms CPU** versus **235 ms** in the GPUI/Rust-Host client process. Worker-side JavaScript dominates the activation interval; host-side wiring after settlement is small (`activation settled` → `shell.live` median **44 ms**).
- With 20 market plugins installed, activation grew to **3233 ms** (+721 ms median, +28.7%) and its median per-run share grew to **84.4%**. Node CPU during activation grew by **934 ms** median while client CPU grew by only **63 ms**. The marginal cost therefore concentrates in worker/plugin activation, not in host-side wiring.
- Composition discovery is not the gap: `profile boot: composition settled` and `activation waiting for demand` both occurred before `input.ready` in the median timeline. The gap begins after the UI exists, when the first `session/list` unary request demands profile activation.
- The measured count-20 composition is a real installed-market composition, not 20 clean successful activations: it settles with `active=213 warnings=18` versus `active=186 warnings=3` at zero market plugins. `dsh-better-sidebar` is skipped as incompatible with `dsh 0.2.3-alpha.2`, and several other market rows emit missing-module or apply warnings. Do not divide the delta by 20 and call it a clean per-plugin cost.
- The canonical preflight race is asymmetric: count-20 partially spawned and warmed the Node worker before its first measured run because `focus.ready` was late, while the zero-market preflight did not spawn the worker. The count comparison is therefore the goal-11 harness's cold-process/steady-state measurement, not a perfectly uniform first-ever-activation experiment.

## Instrumented cold timeline

These are stage-local medians over the same five runs. They are a timeline of medians, not one selected run, so adjacent differences do not exactly reproduce the interval medians below.

| stage, elapsed from external launch | zero market plugins ms | 20 market plugins ms | meaning |
|---|---:|---:|---|
| `process.start` | 485 | 342 | first in-process launch trace mark |
| `backend.spawned` | 493 | 350 | Rust host backend startup; not the Node worker |
| profile composing | 538 | 379 | host begins composing profile entries |
| composition settled | 573 | 443 | composition inventory complete |
| activation waiting | 576 | 448 | backend waits for activation demand |
| `input.ready` | 1244 | 965 | composer constructed |
| activation demanded | 1665 | 1359 | first `session/list` unary demand |
| legacy payload start/settled | 1667/1667 | 1361/1361 | no measurable materialization cost (`packages=0`) |
| activation started | 2034 | 1530 | aggregate row activation batch starts |
| first Node worker process observed | 2060 | 1651 | external `ps` observation, about ±50 ms quantization |
| activation settled | 4656 | 4763 | aggregate activation batch complete |
| composition diff | 4659 | 4767 | host reports active/native/legacy diff |
| `shell.live` | 4688 | 4794 | first backend-reconciled sidebar scene presented |


## Where the input.ready → shell.live gap goes

Interval medians are computed per run. Median shares are the medians of each run's shares; interval medians need not sum exactly to the median total.

| interval | zero market plugins median ms | share | 20 market plugins median ms | share |
|---|---:|---:|---:|---:|
| `input.ready` → activation demanded | 462 | 13.3% | 389 | 8.9% |
| activation demanded → activation started | 316 | 8.9% | 171 | 4.5% |
| activation started → activation settled | **2512** | **76.9%** | **3233** | **84.4%** |
| activation settled → `shell.live` | 44 | 1.2% | 44 | 1.2% |
| total `input.ready` → `shell.live` | **3485** | 100% | **3829** | 100% |

The demanded → started interval is host-side preparation. In every measured run, `materializing legacy payload` and `legacy payload settled packages=0` land in the same millisecond; the copied fixture already contains `legacy-runtime-resolution-loader.mjs`, and the first Node process appears only after `activation started`. This interval therefore covers host profile resolution/resolution-loader/permission-composition preparation, not worker process boot.

## Worker boot versus plugin apply versus host wiring

The packaged binary does not expose a worker-ready mark, a first bridge-response timestamp, or per-row activation timestamps. The external process observation proves only when the worker process exists:

| activation-window measurement | zero market plugins | 20 market plugins | delta |
|---|---:|---:|---:|
| activation wall median ms | 2512 | 3233 | +721 |
| first-worker-appearance → settled median ms | 2486 | 3112 | +626 |
| Node worker CPU during activation median ms | 1826 | 2760 | **+934** |
| GPUI/Rust-Host client CPU during activation median ms | 235 | 298 | +63 |

Interpretation, with the measurement boundary explicit:

- Node worker boot is inside the activation interval, not in demanded → started. The worker appears a median 30 ms after activation starts at zero market plugins and 115 ms after activation starts at 20 market plugins; process polling quantizes these values by roughly one 50 ms sample interval.
- Plugin resolution/apply and worker boot cannot be separated with timestamps in this packaged binary. The Node CPU numbers include worker script evaluation, module resolution, plugin `apply`, and worker-side bridge work in one bucket.
- Host-side wiring is not the dominant cost. The client process's activation-window CPU is an order of magnitude smaller than worker CPU, and activation-settled → `shell.live` is only 44 ms median in both compositions.
- Per-row cost is not extractable from the packaged app. The untimestamped `dsh: plugin … running legacy module` diagnostics are emitted after `activation settled`, so their file order is not an activation timeline. The only trustworthy packaged batch boundary is `activation started` → `activation settled`.

## Composition scaling facts

| fact | zero market plugins | 20 market plugins | delta |
|---|---:|---:|---:|
| composed entries | 215 | 257 | +42 |
| active rows at activation settled | 186 | 213 | +27 |
| activation warnings | 3 | 18 | +15 |
| untimestamped legacy-module diagnostics | 60 | 85 | +25 |
| activation wall median ms | 2512 | 3233 | +721 |
| activation share of per-run input→shell gap | 76.9% | 84.4% | +7.5 points |

The marginal scaling cost concentrates in the activation batch. The two pre-activation intervals do not grow in the paired instrumented medians, settlement→presentation is unchanged, and host/client CPU barely moves while Node CPU grows by more than the wall-clock median delta. Because the market composition includes warnings and failed rows, the evidence supports concentration, not a clean linear per-plugin activation cost.

## Absolute timing controls and comparability

The decomposition harness necessarily adds observation: it captures timestamped `RUST_LOG=info` stderr and polls `ps` every 50 ms. Those instrumented runs are appropriate for phase attribution, but their absolute medians are not a replacement for the uninstrumented launch matrix.

A same-day control reran the already committed `input-cold-bench.py` without the decomposition process monitor or stderr capture. The control inherited the same `RUST_LOG=info` environment but discarded stdout and stderr:

| measurement block | zero-market `input.ready` / `shell.live` median ms | count-20 `input.ready` / `shell.live` median ms |
|---|---:|---:|
| original goal-11 matrix | 1776 / 5690 | 1227 / 6253 |
| instrumented decomposition | 1244 / 4688 | 965 / 4794 |
| same-day canonical control | 988 / 3995 | 1348 / 7262 (n=3; two runs had no `shell.live` within 8 s) |

The control shows two things. First, stderr capture plus process polling can materially perturb absolute timing; the zero-market instrumented `shell.live` is slower than the same-day control. Second, count-20 activation is highly variable: the same-day canonical count-20 block had observed shells at 7184, 7262, and 7451 ms and two runs still not live at the 8 second sampling cutoff, while the instrumented count-20 block completed between 4337 and 6651 ms. Treat small-sample absolute medians as environment- and run-dependent. For the loader proof, rerun the same harness on before/after binaries back-to-back; do not compare a post-loader run only against these one-time medians.

## Method

The measured artifact is the packaged app documented in the goal-11 matrix: `dsh` 0.2.3-alpha.2, packaged Node v24.22.3, measured `dsh-native` SHA-256 `c892d72035f3c8b230be48be73319c4e0da7bb97e2105ed57b6b45e5c6d77a67` after ad-hoc structural signing. No recompilation, resigning, app modification, or post-loader source was measured.

For each composition:

1. Copy the count-0 or count-20 fixture store into a private temporary root, excluding `.credentials.yaml`.
2. Copy `Contents/MacOS/dsh-native` into that root, matching `input-cold-bench.py`'s binary-copy layout.
3. Run one untimed preflight and stop it when `process.start`, `frame.first.presented`, `input.ready`, and `focus.ready` exist. This is the same preflight completion rule as the goal-11 input harness. The race is composition-dependent in the recorded evidence: the zero-market preflight has `first_node: null`, while the count-20 preflight first observes the Node worker at 393 ms because `focus.ready` does not arrive until 521 ms. Count-20 preflight does not reach `activation settled`, but it does partially warm worker script/module state before termination.
4. Run five measured launches, one at a time. Run `sudo -n /usr/sbin/purge` before every measured launch. Do not run any other measurement concurrently.
5. Capture launch traces and timestamped stderr with `RUST_LOG=info` for 12 seconds. Externally poll the process tree every 50 ms and record the first descendant whose command is the packaged `runtime/bin/node`, plus client/worker RSS and cumulative CPU.
6. Scrub local web `token=` values before writing evidence.

Exact decomposition commands:

```sh
/opt/homebrew/bin/python3.12 /Users/devin/g11d-shell-decomp.py \
  --store /Users/devin/g11p-stores/count-0 \
  --out /Users/devin/g11p-results/decomp-default-cold \
  --label default-cold --runs 5 --observe-seconds 12

/opt/homebrew/bin/python3.12 /Users/devin/g11d-shell-decomp.py \
  --store /Users/devin/g11p-stores/count-20 \
  --out /Users/devin/g11p-results/decomp-count20-cold \
  --label count20-cold --runs 5 --observe-seconds 12
```

The same-day control commands used the committed input harness with the packaged host/runtime environment bound exactly as in the goal-11 matrix:

```sh
export DSH_DESKTOP_HOST=/Users/devin/g13-app/DSH.app/Contents/Resources/dsh
export DSH_DESKTOP_RUNTIME_DIR=/Users/devin/g13-app/DSH.app/Contents/Resources
export DSH_RUNTIME_DIR=/Users/devin/g13-app/DSH.app/Contents/Resources
export DSH_NODE_EXECUTABLE=/Users/devin/g13-app/DSH.app/Contents/Resources/runtime/bin/node

/opt/homebrew/bin/python3.12 rust/apps/dsh-gpui-web/docs/architecture/goal-11-measurements/input-cold-bench.py \
  --binary /Users/devin/g13-app/DSH.app/Contents/MacOS/dsh-native \
  --plugin-cohort /Users/devin/g11p-stores/count-0 \
  --jsonl /Users/devin/g11p-results/control-count0-inputcold.jsonl \
  --runs 5 --observe-seconds 8 --block decomposition-control-count0

/opt/homebrew/bin/python3.12 rust/apps/dsh-gpui-web/docs/architecture/goal-11-measurements/input-cold-bench.py \
  --binary /Users/devin/g13-app/DSH.app/Contents/MacOS/dsh-native \
  --plugin-cohort /Users/devin/g11p-stores/count-20 \
  --jsonl /Users/devin/g11p-results/control-count20-inputcold.jsonl \
  --runs 5 --observe-seconds 8 --block decomposition-control-count20
```

## Evidence map

- `goal-11-measurements/shell-live-decomposition/shell-live-decomp.py` — byte copy of the decomposition harness as run.
- `goal-11-measurements/shell-live-decomposition/default-cold/` — five instrumented zero-market runs, timestamped stderr, launch marks, and process samples.
- `goal-11-measurements/shell-live-decomposition/count20-cold/` — five instrumented count-20 runs with the same evidence shape.
- `goal-11-measurements/shell-live-decomposition/control-count0-inputcold.jsonl` and `control-count20-inputcold.jsonl` — same-day canonical controls.
- `goal-11-measurements/shell-live-decomposition/analyze-shell-live-decomposition.py` — derivation script for interval shares and CPU estimates.
- `goal-11-measurements/shell-live-decomposition/derived.json` — exact per-run intervals, shares, CPU estimates, and medians used in this report.

## Limitations

- No per-row or per-plugin activation timing exists in the measured packaged binary. The report does not infer one from untimestamped plugin diagnostics.
- Node worker boot and plugin apply are separable only by CPU attribution, not by a worker-ready timestamp. The report does not claim an exact boot-versus-apply split.
- The instrumented harness observes the app and can perturb it. The goal-11 input harness without the decomposition observer remains the absolute timing control; this decomposition explains where the gap goes.
- Market-plugin rows have real warnings and failures in the 0.2.3-alpha.2 runtime. The count-20 measurement is the cost of this installed composition, not a normalized cost of 20 successful plugins.
- Memory was recorded in the raw evidence but is not analyzed here because the assigned question is startup-time decomposition; the goal-11 matrix already owns the memory comparison.
- The canonical preflight race is asymmetric in this evidence: count-20 partially warmed the worker before its first measured run, while zero-market did not. This matches the goal-11 input harness, but it means the comparison is not a perfectly uniform first-ever-activation experiment.
