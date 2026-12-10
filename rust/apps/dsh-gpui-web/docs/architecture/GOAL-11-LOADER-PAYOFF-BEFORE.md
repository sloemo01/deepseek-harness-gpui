# Goal 11 loader payoff baseline

Measured on 2026-12-09 PST / 2026-12-10 UTC with packaged `DSH.app` built at loader implementation commit `c0418b8d1b5d202af0996d3222665fb9c1842588`. This is the frozen before measurement for the boot-cost fix in `ee1417a2f22eb1399daa082ddef710d5ca307d43`; it is not the acceptance result for the fixed loader.

## Result summary

- The baseline refutes the loader payoff hypothesis on startup latency. Loader-ON median warm `shell.live` was **4616 ms** at 5 market plugins versus **2737 ms** with the strict eager control (+1879 ms), and **6994 ms** at 20 market plugins versus **4221 ms** (+2773 ms).
- Loader-ON did not make startup constant. Its `shell.live` scaling from zero market plugins was **+2234 ms** at 5 plugins and **+4612 ms** at 20 plugins; strict eager scaling was **+434 ms** and **+1918 ms** over the same rows.
- Total RSS still scaled with installed plugins in both modes. Median total RSS moved **389.7 → 449.4 → 555.7 MiB** loader-ON and **388.9 → 440.3 → 556.4 MiB** strict eager for 0/5/20 installed market plugins. Loader-ON reduced median worker RSS at count-20 by **15.6 MiB**, consistent with the two rows that stayed asleep, but that saving was invisible in total RSS because client memory noise is larger.
- `input.ready` remains the wrong scaling proof: it precedes backend/plugin readiness and its medians were noisy in both modes. It is reported below because the assignment required it, not because it carries the loader hypothesis.
- Only a small subset of rows actually deferred. The instrumented count-5 scan produced 5 `asleep-candidate` decisions but only `dsh-gate` mounted deferred; the count-20 scan produced 6 `asleep-candidate` decisions but only `dsh-gate` and `init` (`dsh-init-command`) mounted deferred. No `deferred row activated on first use` log appeared in any instrumented probe, so those stand-ins were not woken during the observation window.
- The measured regression is therefore not explained by observed first-use wake cost. The evidence is consistent with scan/runtime recording-decision overhead dominating boot, but the packaged binary has no timestamps that prove the exact internal serialization point. That causal mechanism is an inference, not a directly measured fact.

## Acceptance-relevant medians

Five measured warm launches per cell, all five reached `shell.live` in every cell. Times are elapsed milliseconds from external launch. RSS is the canonical second memory sample one second after the first post-`shell.live` sample.

| market plugins | mode | `input.ready` median / p90 ms | `shell.live` median / p90 ms | client RSS MiB | worker RSS MiB | total RSS MiB median / p90 |
|---:|---|---:|---:|---:|---:|---:|
| 0 | strict eager OFF | 179 / 322 | 2303 / 2420 | 131.9 | 257.0 | 388.9 / 391.3 |
| 0 | loader ON | 114 / 195 | 2382 / 3005 | 133.5 | 256.6 | 389.7 / 406.2 |
| 5 | strict eager OFF | 135 / 384 | 2737 / 3754 | 169.3 | 271.1 | 440.3 / 444.7 |
| 5 | loader ON | 216 / 679 | 4616 / 5934 | 172.4 | 273.2 | 449.4 / 470.3 |
| 20 | strict eager OFF | 199 / 303 | 4221 / 5391 | 174.8 | 382.5 | 556.4 / 584.4 |
| 20 | loader ON | 309 / 758 | 6994 / 10788 | 175.5 | 366.9 | 555.7 / 561.9 |

### Deltas

| market plugins | ON minus OFF `input.ready` ms | ON minus OFF `shell.live` ms | ON minus OFF total RSS | ON minus OFF worker RSS |
|---:|---:|---:|---:|---:|
| 0 | -65 | +79 | +0.8 MiB | -0.4 MiB |
| 5 | +81 | +1879 | +9.1 MiB | +2.2 MiB |
| 20 | +110 | +2773 | -0.7 MiB | -15.6 MiB |

### Scaling from zero market plugins

| mode | count | `shell.live` increase ms | total RSS increase | worker RSS increase |
|---|---:|---:|---:|---:|
| strict eager OFF | 5 | +434 | +51.4 MiB | +14.0 MiB |
| strict eager OFF | 20 | +1918 | +167.5 MiB | +125.4 MiB |
| loader ON | 5 | +2234 | +59.8 MiB | +16.6 MiB |
| loader ON | 20 | +4612 | +166.1 MiB | +110.3 MiB |

## Environment and artifact identity

| fact | value |
|---|---|
| Machine | macOS 26.6.2 build 25G83, arm64, Apple M4 Pro (VirtualMac2,1), 16 GiB RAM |
| Measurement window | 2026-12-09 PST / 2026-12-10 UTC |
| Repo branch | `claude/inspiring-dirac-t3bb9n` |
| Measured commit | `c0418b8d1b5d202af0996d3222665fb9c1842588` (`worker: slot adoption for prompt sections + fiber cleanup on unregister`) |
| Packaged app | `/Users/devin/loader-app/DSH.app` |
| `dsh-native` SHA-256 | `8e21309d83cd2de2a16fd7b88ce4903f8aadeb64269563f4fef7597dfaf4a1b8` |
| packaged `dsh` SHA-256 | `b9487d8b85b8c4fa2c89664527b0f17b1f75246104be3a6fd189e4c803edeb45` |
| dist build duration | 14 min 20 s |
| packaged Node | v24.22.3 from the goal-13 closure |
| npm product closure | `@deepseek-ai/dsh` 0.2.3-alpha.2 |
| Host topology | Rust Host embedded in `dsh-native`; measured process split is client plus Node worker |

## Fixture

The count-5 fixture contains exactly these market rows:

| package | version | source | resolved commit |
|---|---:|---|---|
| `@local/kards-pilot` | 0.1.0 | `github:acae2w3/dsh-kards-pilot` | `1535ab3f40d12c6aded67454d5960d54616d2bf8` |
| `claude-code-mode` | 0.3.6 | `github:little-thing/claude-code-mode` | `92c86ea67c000a5accac2a3df14a9d61da26594f` |
| `dxkjailbreak` | 1.4.3 | `github:pugyy/dxkjailbreak` | `ce633f7b5f9336ba04b80edb5a57c738fdbf4f4f` |
| `@srelka/dsh-ultracode` | 1.6.0 | `github:srelka/dsh-ultracode` | `89777a903e5357269b031079f01444239e4dee47` |
| `dsh-gate` | 0.1.0 | `github:borui1757-cmd/dsh-gate` | `aebae2a5d63b4dd925cb49c696c2165297b1dffa` |

The count-20 fixture contains those five plus:

| package | version | source | resolved commit |
|---|---:|---|---|
| `dsh-claude-style` | 0.22.9 | `github:nwflower/dsh-claude-style` | `2c5f43ce1a86a6e2552b05047a33d4ee1a372836` |
| `@michengai/dsh-codex-ui` | 2.4.18 | `github:michengai/dsh-codex-ui` | `cf7c6f92d8e6e76a19050975d8dac364bf736a0f` |
| `@changfenhuang/dsh-genui` | 0.18.0 | `github:omdsh-dev/dsh-genui` | `40a9050620778887ad8c62bd172e0d1244cf8e39` |
| `@leon___/dsh-client-liang-intensity-skin` | 0.1.21 | `github:kingofsoysauce/dsh-liang-skin` | `89d1243c54c1a51d35a260d374e9d3262d963980` |
| `dsh-plugin` | 2.4.4 | `github:dshplugin/dsh-plugin-hub` | `bfb21486df8daa7a5c984b4bfc7a03f33c781713` |
| `dsh-plugin-wallpaper-engine` | 1.5.2 | `github:elysia395/dsh-wallpaper-engine` | `ea383a2c96d1f60295a70b9653f99ebbd6f77fd8` |
| `whale-girl` | 0.2.4 | `github:vlln/whale-girl` | `c3f4afb400755062991c7e9991b745b3016abeeb` |
| `dsh-whale-widget` | 0.4.2 | `github:meteornox/deepseek-balance-whale-widget` | `5247dd6813d6e4430728f39ccc63d43cda046022` |
| `dsh-marktext` | 0.1.18 | `github:roland0511/dsh-marktext` | `24bd16235d9392a8dfe8215441d3ca026b216116` |
| `dsh-our-free-model` | 3.0.1 | `github:ebony-vinyl/dsh-our-free-model` | `2d2ae9103632aee3644f51aa50db75aedc69e69f` |
| `huashu-design` | 3.5.0 | `github:alchaincyf/huashu-design` | `a57cad3f11bbe0e6e32fc2900675c3cab9b1634a` |
| `dsh-ctxfold` | 0.4.0 | `github:mrfeng-rancheng/dsh-ctxfold` | `2536582585d6ee9e158f1860b443e4f18bb74eb3` |
| `@aaayeaaa-p1ws/dsh-plugin-auto-update` | 1.1.2 | `github:aaayeaaa-p1ws/dsh-plugin-auto-update` | `5f03c4a430cfa721c043151912fd0dafde77192f` |
| `dsh-init-command` | 0.1.0 | `github:littlefishstars/dsh-init-command` | `f82894fbb3d6c52c085d48f5af887ac6984caf6f` |
| `dsh-wei-sitecontrol` | 0.1.0 | `github:todaywei/dsh-wei-sitecontrol` | `c42d1d7d996877242bb3f024feca88099c7e1f6f` |

## Method

The frozen harness is [`loader-payoff-bench.py`](goal-11-measurements/loader-payoff-before/loader-payoff-bench.py), driven by [`run-loader-payoff.sh`](goal-11-measurements/loader-payoff-before/run-loader-payoff.sh). The fixture builder is [`prepare-loader-stores.py`](goal-11-measurements/loader-payoff-before/prepare-loader-stores.py).

For each cell the harness copied the prepared store into a fresh isolated home, copied the packaged binary fresh, and ran one conditioning launch followed by five measured warm launches. This makes every measured launch second-boot-or-later: the conditioning boot creates the lazy recordings that loader-ON consumes. One launch ran at a time. No purge ran before these warm launches.

`DSH_PLUGIN_LOAD_MODE=classifier` is loader-ON. The exposed compatibility mode is not a strict eager control once recordings exist, because runtime lazy-module lookup can still consult those recordings. The strict OFF control therefore runs `DSH_PLUGIN_LOAD_MODE=compat` and deletes only 64-hex recording JSON files before every measured launch. It preserves package-hash and support stores. Strict OFF still pays current-host recording write/scan costs during the run, but it does not reuse recordings to defer rows.

Memory was sampled after `shell.live` plus a 3 second settle delay; a second sample one second later replaced the first as canonical and its per-role delta is stored in `_stability_delta_kib`. Count-5 strict eager was not perfectly quiescent: client RSS still grew by up to 2672 KiB in one one-second stability interval. Other cells were within 96 KiB. This does not change the startup-latency conclusion and is too small to explain the total-memory result.

Instrumented probes set `RUST_LOG=info` and ran one launch per mode. They are mechanism evidence, not timing evidence, because logging changes the workload.

## Mechanism evidence

Single instrumented warm probes:

| count | mode | `input.ready` ms | `shell.live` ms | scan decisions | deferred mounts |
|---:|---|---:|---:|---|---:|
| 5 | strict eager OFF | 96 | 2480 | 193 native, 154 awake, 14 group | 0 |
| 5 | loader ON | 194 | 3909 | 193 native, 113 resident, 34 awake, 14 group, 5 asleep-candidate, 2 session-lazy-candidate | 1 (`dsh-gate`) |
| 20 | strict eager OFF | 151 | 3676 | 193 native, 183 awake, 14 group | 0 |
| 20 | exposed `compat` without invalidation | 84 | 3268 | same as loader-ON below | 2 |
| 20 | loader ON | 85 | 3916 | 193 native, 127 resident, 48 awake, 14 group, 6 asleep-candidate, 2 session-lazy-candidate | 2 (`dsh-gate`, `init`) |

The count-5 `asleep-candidate` rows were `dsh-gate` plus four scoped `tool-ask-user` rows; the count-20 rows were `init`, `dsh-gate`, and the same four scoped `tool-ask-user` rows. Actual deferred mount logs only name `dsh-gate` and, at count-20, `init`. The exposed `compat` probe proves why deleting recordings is necessary: without invalidation it behaves like classifier for the measured deferral mechanism.

## Fixture activation caveats

The fixture is not 5 or 20 perfectly clean successful activations. In both modes, `dxkjailbreak` failed during apply with `cannot get property "__dshPurgeRoleCapture" without inject`. At count-20, `whale-girl` failed during apply with `ctx.jobs.events.subscribe is not a function`. Preset activation also emitted duplicate `skill-filesystem` provider warnings. These failures are mode-independent in the probes, so they do not explain the ON/OFF regression, but they mean the absolute scaling understates a hypothetical composition in which every market row applies cleanly.

## Reproduction commands

The binary was built and assembled with:

```sh
CARGO_BUILD_JOBS=4 cargo build --profile dist --locked \
  --manifest-path rust/Cargo.toml \
  -p dsh -p dsh-gpui-web -p dsh-app-web \
  --features dsh-gpui-web/composer-e2e,dsh-gpui-web/agentation \
  --target-dir rust/target
sh rust/apps/dsh-gpui-web/tools/build-dsh-app.sh rust/target /Users/devin/loader-app
```

The matrix was run with:

```sh
sh /Users/devin/run-loader-payoff.sh
```

Individual cells have this shape:

```sh
python3 /Users/devin/loader-payoff-bench.py \
  --binary /Users/devin/loader-app/DSH.app/Contents/MacOS/dsh-native \
  --plugin-cohort /Users/devin/loader-stores/count-5 \
  --jsonl /Users/devin/loader-results/count5-on.jsonl \
  --log-dir /Users/devin/loader-results/logs/count5-on \
  --load-mode classifier \
  --runs 5

python3 /Users/devin/loader-payoff-bench.py \
  --binary /Users/devin/loader-app/DSH.app/Contents/MacOS/dsh-native \
  --plugin-cohort /Users/devin/loader-stores/count-5 \
  --jsonl /Users/devin/loader-results/count5-off-eager.jsonl \
  --log-dir /Users/devin/loader-results/logs/count5-off-eager \
  --load-mode compat \
  --invalidate-recordings-each-run \
  --runs 5
```

## Raw evidence

Committed raw evidence is under [`goal-11-measurements/loader-payoff-before/`](goal-11-measurements/loader-payoff-before/):

- `count0-on.jsonl`, `count0-off-eager.jsonl`, `count5-on.jsonl`, `count5-off-eager.jsonl`, `count20-on.jsonl`, `count20-off-eager.jsonl`: measured rows and summaries.
- `probe-count5-on.jsonl`, `probe-count5-off-eager.jsonl`, `probe-count20-on.jsonl`, `probe-count20-off-eager.jsonl`, `probe-count20-off-toggle.jsonl`: instrumented mechanism probes.
- `logs/`: exact application stderr/stdout logs for conditioning, measured, and probe runs.
- `loader-payoff-bench.py`, `run-loader-payoff.sh`, `prepare-loader-stores.py`: the frozen harness and fixture builder.

No product code was changed for this measurement.
