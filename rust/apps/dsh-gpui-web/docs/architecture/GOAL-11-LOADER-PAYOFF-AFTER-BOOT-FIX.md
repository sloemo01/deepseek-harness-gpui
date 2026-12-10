# Goal 11 loader payoff after the boot-cost fix

Measured on 2026-12-09 PST / 2026-12-10 UTC with packaged `DSH.app` built at loader commit `b6a124fdb233aa033788a12d045509cb7503db18`. That commit includes the shared boot-decision fix from `ee1417a2f22eb1399daa082ddef710d5ca307d43` plus the cheap promotion/recording fix in `b6a124fdb`. The measured binary does not include `c5ba0cad76c59f9412ed4ca4dabe5cb2bc090b22` or `686c668bebf6ed2cbf54700ad78248e4fd6a19ec`, both of which landed after the build was frozen; the first is the unrelated `dsh-web` destructuring compile fix and the second is fiber-state mirroring correctness rather than boot-path cost.

## Result summary

- The boot-cost regression is materially closed. Loader-ON median warm `shell.live` was **1823 ms** versus **1598 ms** strict eager at 5 market plugins (+225 ms), and **2721 ms** versus **2746 ms** at 20 market plugins (-25 ms). The count-5 distributions overlap (`1626–1870 ms` ON versus `1586–1786 ms` OFF), so the remaining count-5 median difference is within the observed run-to-run spread; this is not the 1.9–2.8 second regression measured before the fix.
- The loader payoff hypothesis remains refuted. Loader-ON startup is not constant: median `shell.live` grows by **898 ms** from 5 to 20 market plugins. Strict eager grows by **1148 ms** over the same rows. The loader removes only **250 ms** of that marginal slope.
- Memory still scales with installed plugins rather than awake plugins only. Loader-ON worker RSS grows by **110.6 MiB** from 5 to 20 market plugins, essentially the strict eager growth of **111.8 MiB**. Total RSS grows by **114.0 MiB** loader-ON and **113.8 MiB** strict eager. ON/OFF memory differences within each count are only 0.5–1.8 MiB for worker RSS and 1.5–1.7 MiB for total RSS.
- The reason is coverage, not first-use wake cost: only **2** count-20 rows actually mounted deferred (`init` and `dsh-gate`). In the same scan, 17 non-first-party rows were classified `awake` and 17 were classified `resident`. Most resident rows record service registrations, event listeners, web routes, or tool-function captures that the current data-only stand-ins cannot serve.
- `input.ready` remains a weak proof because it precedes backend/plugin readiness. It is included because the assignment required it.

## Acceptance medians

Five measured warm launches per cell, and all five reached `shell.live` in every cell. Times are elapsed milliseconds from external launch. RSS is the canonical second memory sample one second after the first memory sample, which itself started 10 seconds after `shell.live`.

| market plugins | mode | `input.ready` median / p90 ms | `shell.live` median / p90 ms | client RSS MiB | worker RSS MiB | total RSS MiB median / p90 |
|---:|---|---:|---:|---:|---:|---:|
| 5 | strict eager OFF | 108 / 150 | 1598 / 1786 | 175.5 | 273.3 | 451.3 / 466.6 |
| 5 | loader ON | 106 / 171 | 1823 / 1870 | 177.0 | 272.8 | 449.6 / 467.8 |
| 20 | strict eager OFF | 138 / 174 | 2746 / 2865 | 179.5 | 385.1 | 565.2 / 582.0 |
| 20 | loader ON | 155 / 167 | 2721 / 2803 | 180.7 | 383.4 | 563.6 / 567.7 |

### ON minus OFF deltas

| market plugins | `input.ready` ms | `shell.live` ms | total RSS | worker RSS |
|---:|---:|---:|---:|---:|
| 5 | -2 | +225 | -1.7 MiB | -0.5 MiB |
| 20 | +17 | -25 | -1.5 MiB | -1.8 MiB |

### Scaling from 5 to 20 market plugins

| mode | `shell.live` increase ms | total RSS increase | worker RSS increase |
|---|---:|---:|---:|
| strict eager OFF | +1148 | +113.8 MiB | +111.8 MiB |
| loader ON | +898 | +114.0 MiB | +110.6 MiB |

## Before versus after latency

The same harness measured the frozen before build at a 3 second memory settle and the fixed build at a 10 second memory settle. That settle change does not affect `input.ready` or `shell.live`, so the latency comparison below is valid. RSS before/after values are not directly comparable because the settle window changed.

| market plugins | mode | before `shell.live` ms | after `shell.live` ms | after minus before ms |
|---:|---|---:|---:|---:|
| 5 | strict eager OFF | 2737 | 1598 | -1139 |
| 5 | loader ON | 4616 | 1823 | -2793 |
| 20 | strict eager OFF | 4221 | 2746 | -1475 |
| 20 | loader ON | 6994 | 2721 | -4273 |

The strict eager controls also became faster after the fix. One plausible contributor is that recording writes moved off the async activation path even when the strict control invalidated recordings before each run, but this matrix does not isolate that cause.

## Environment and artifact identity

| fact | value |
|---|---|
| Machine | macOS 26.6.2 build 25G83, arm64, Apple M4 Pro (VirtualMac2,1), 16 GiB RAM |
| Measurement window | 2026-12-09 PST / 2026-12-10 UTC |
| Repo branch | `claude/inspiring-dirac-t3bb9n` |
| Measured commit | `b6a124fdb233aa033788a12d045509cb7503db18` (`loader: keep lazy promotions and warm recordings cheap`) |
| Packaged app | `/Users/devin/loader-acceptance-app/DSH.app` |
| `dsh-native` SHA-256 | `68e5e8f68489cf9701ceed20bb1f215f07a40879873dbcd04105fc2de0025a8f` |
| packaged `dsh` SHA-256 | `24d2f0043a75f6db32b15f0726dbaa2d241a2ecb136be9a473e64142ea1c780a` |
| packaged Node | v24.22.3 from the goal-13 closure |
| npm product closure | `@deepseek-ai/dsh` 0.2.3-alpha.2 |
| Host topology | Rust Host embedded in `dsh-native`; measured process split is client plus Node worker |
| Harness SHA-256 | `27028fc2a7fe635bda761d0f23f23f33865242897063ec43d7ecefafd47de746` |
| Acceptance runner SHA-256 | `25ccb5a84e6a0a56670fac4d10801be798cc09be8eb4bdb1e0a06c82e673e105` |

The exact market fixture, package versions, and resolved source commits are unchanged from [the frozen baseline](GOAL-11-LOADER-PAYOFF-BEFORE.md#fixture).

## Method

The frozen harness is [`loader-payoff-bench.py`](goal-11-measurements/loader-payoff-after-boot-fix/loader-payoff-bench.py), unchanged from the baseline. The matrix driver is [`run-loader-acceptance-10s.sh`](goal-11-measurements/loader-payoff-after-boot-fix/run-loader-acceptance-10s.sh). Derived tables are in [`analysis.txt`](goal-11-measurements/loader-payoff-after-boot-fix/analysis.txt), produced by [`analyze-loader-acceptance.py`](goal-11-measurements/loader-payoff-after-boot-fix/analyze-loader-acceptance.py).

For each cell the harness copied the prepared store into a fresh isolated home, copied the packaged binary fresh, and ran one conditioning launch followed by five measured warm launches. Every measured launch was therefore second-boot-or-later: the conditioning boot created the lazy recordings that loader-ON consumed. One launch ran at a time, and no purge ran before these warm launches.

`DSH_PLUGIN_LOAD_MODE=classifier` is loader-ON. Strict OFF runs `DSH_PLUGIN_LOAD_MODE=compat` and deletes only 64-hex recording JSON files before every measured launch while preserving package-hash and support stores. This remains necessary because exposed compatibility mode otherwise reuses recordings once they exist.

The initial acceptance pass used the baseline harness's 3 second post-`shell.live` memory settle. Its one-second stability deltas showed up to about 2.5 MiB of continuing growth because recording writes are now asynchronous. A validation run with a 10 second settle produced a zero one-second stability delta. The canonical acceptance matrix therefore uses `--settle-after-shell-ms 10000`; final stability deltas were 0 KiB in every count-5 sample and within ±48 KiB in every count-20 sample. The validation evidence is under [`memory-validation/`](goal-11-measurements/loader-payoff-after-boot-fix/memory-validation/).

Instrumented probes set `RUST_LOG=info` and ran one launch per mode. They are mechanism evidence, not timing evidence, because logging changes the workload.

## Deferral coverage evidence

Single instrumented count-20 probes:

| mode | scan decisions | deferred mounts |
|---|---|---:|
| strict eager OFF | 193 native, 182 awake, 1 resident, 14 group | 0 |
| loader ON | 193 native, 127 resident, 48 awake, 14 group, 6 asleep-candidate, 2 session-lazy-candidate | 2 |

The two actual count-20 deferred mounts were `init` (`dsh-init-command`) and `dsh-gate`. The other four `asleep-candidate` decisions were scoped `tool-ask-user` rows. The count-5 instrumented probe had the same first-party/native distribution as the baseline and one actual deferred mount, `dsh-gate`.

Non-first-party count-20 rows classified `awake` were:

- `claude-code-mode`
- `dxkjailbreak`
- `dsh-claude-style` (`ui-skin-claude-style`)
- `@changfenhuang/dsh-genui`
- `dsh-plugin-wallpaper-engine` plus its about-notice, mascot-avatar, media-bridge, pet-link, fx, parallax, fonts, and glass rows
- `whale-girl`
- `dsh-whale-widget`
- `@dxkjailbreak/dsh-scanner-tools`
- `@dxkjailbreak/dsh-semgrep-audit`

Non-first-party count-20 rows classified `resident` were:

| row | recorded reasons |
|---|---|
| `kards-pilot` | `capture:tools.functionMember`, `node.childProcess`, `node.fsReadOutside`, `node.timer` |
| `ultracode-view` | `service:sessionProjections.register` |
| `preset-ultracode` | `agentPresets.register`, `ctx.extend`, `service:agentPresets.register`, `service:loader.entries` |
| `codex-ui-session-title` | `service:loader.entries`, `service:sessionTitle.register` |
| `codex-ui-settings-skin` | `ctx.webRoute`, `service:webServer.register`, `webServer.register` |
| `codex-ui-composer` | `ctx.inject`, `ctx.webRoute`, `node.fsReadOutside`, `service:webServer.register`, `webServer.register` |
| `codex-ui-sidebar` | `ctx.webRoute`, `service:webServer.register`, `webServer.register` |
| `codex-ui-theme` | `ctx.webRoute`, `service:webServer.register`, `webServer.register` |
| `codex-ui-desktop-menu` | `ctx.webRoute`, `service:webServer.register`, `webServer.register` |
| `codex-ui` | `ctx.inject`, `ctx.on:plugin-manager/install-state`, `ctx.webRoute`, `node.fsReadOutside`, `service:webServer.register`, `webServer.register` |
| `liang-intensity-skin` | `ctx.webRoute`, `node.fsReadOutside`, `service:webServer.register`, `webServer.register` |
| `dsh-plugin` | `ctx.inject`, `ctx.webRoute`, `service:webServer.register`, `webServer.register` |
| `dsh-marktext` | `ctx.webRoute`, `service:webServer.register`, `webServer.register` |
| `our-free-model` | late violations for `ctx.emit`, `ctx.provide`, and agent/session event listeners |
| `dsh-ctxfold` | `capture:tools.functionMember` |
| `dsh-plugin-auto-update` | `capture:tools.functionMember`, `ctx.webRoute`, `node.fsReadOutside`, `node.timer`, `service:webServer.register`, `webServer.register` |
| `site-manager` | `ctx.webRoute`, `service:webServer.register`, `webServer.register` |

No `deferred row activated on first use` log appeared in the instrumented probes. As in the baseline, the evidence does not show observed first-use wake cost; it shows insufficient deferral coverage.

## Fixture activation caveats

The fixture is not 5 or 20 perfectly clean successful activations. In both modes, `dxkjailbreak` failed during apply with `cannot get property "__dshPurgeRoleCapture" without inject`. At count-20, `whale-girl` failed during apply with `ctx.jobs.events.subscribe is not a function`. Preset activation also emitted duplicate `skill-filesystem` provider warnings. The count-20 activation-settled probe reported 208 active rows and 17 warnings; count-5 reported 191 active rows and 5 warnings. These failures are mode-independent in the probes, so they do not explain the ON/OFF comparison, but they mean the absolute scaling understates a hypothetical composition in which every market row applies cleanly.

## Reproduction commands

The measured binaries were built directly with the dist profile because the full aggregate dist build at `b6a124fdb` hit the unrelated `dsh-web` destructuring compile error fixed later in `c5ba0cad7`. The direct binaries are exactly the artifacts consumed by `build-dsh-app.sh`:

```sh
CARGO_BUILD_JOBS=4 cargo build --profile dist --locked \
  --manifest-path rust/Cargo.toml \
  -p dsh -p dsh-gpui-web \
  --bin dsh --bin dsh-native \
  --target-dir /Users/devin/loader-acceptance-target
sh rust/apps/dsh-gpui-web/tools/build-dsh-app.sh \
  /Users/devin/loader-acceptance-target \
  /Users/devin/loader-acceptance-app
```

The matrix was run with:

```sh
sh /Users/devin/run-loader-acceptance-10s.sh
```

Individual cells have this shape:

```sh
python3 /Users/devin/loader-payoff-bench.py \
  --binary /Users/devin/loader-acceptance-app/DSH.app/Contents/MacOS/dsh-native \
  --plugin-cohort /Users/devin/loader-stores/count-5 \
  --jsonl /Users/devin/loader-acceptance-results-10s/count5-on.jsonl \
  --log-dir /Users/devin/loader-acceptance-results-10s/logs/count5-on \
  --load-mode classifier \
  --runs 5 \
  --settle-after-shell-ms 10000

python3 /Users/devin/loader-payoff-bench.py \
  --binary /Users/devin/loader-acceptance-app/DSH.app/Contents/MacOS/dsh-native \
  --plugin-cohort /Users/devin/loader-stores/count-5 \
  --jsonl /Users/devin/loader-acceptance-results-10s/count5-off-eager.jsonl \
  --log-dir /Users/devin/loader-acceptance-results-10s/logs/count5-off-eager \
  --load-mode compat \
  --invalidate-recordings-each-run \
  --runs 5 \
  --settle-after-shell-ms 10000
```

The `/Users/devin/loader-stores` fixture preparation is documented in [the baseline report](GOAL-11-LOADER-PAYOFF-BEFORE.md#reproduction-commands).

## Raw evidence

Committed raw evidence is under [`goal-11-measurements/loader-payoff-after-boot-fix/`](goal-11-measurements/loader-payoff-after-boot-fix/):

- `count5-on.jsonl`, `count5-off-eager.jsonl`, `count20-on.jsonl`, `count20-off-eager.jsonl`: measured rows and summaries.
- `probe-count5-on.jsonl`, `probe-count20-on.jsonl`, `probe-count20-off-eager.jsonl`: instrumented mechanism probes.
- `logs/`: exact application stderr/stdout logs for conditioning, measured, and probe runs.
- `memory-validation/`: the 10 second settle validation cell.
- `loader-payoff-bench.py`, `run-loader-acceptance-10s.sh`, `analyze-loader-acceptance.py`, `analysis.txt`: harness, driver, analyzer, and derived tables.

No product code was changed for this measurement.
