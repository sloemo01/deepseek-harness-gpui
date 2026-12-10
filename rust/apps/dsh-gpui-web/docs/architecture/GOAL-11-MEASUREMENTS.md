# Goal 11 pre-loader measurements

Measured on 2026-12-09 PST / 2026-12-10 UTC, before the on-demand loader commits landed on the branch. These are the loader's before measurements, not a validation of the loader.

## Result summary

- Packaged DSH full default composition: cold `input.ready` median **1654 ms** (n=5), warm **227 ms**; cold total RSS **399,872 KiB / 390.5 MiB**, warm **402,256 KiB / 392.8 MiB**. The Rust Host is embedded in `dsh-native`, so the measured split is GPUI client versus Node worker, not a separate Host process.
- Packaged DSH true zero-composition control (`dsh.profile.bundles: []`): cold `input.ready` median **1609 ms**, warm **237 ms**; cold total RSS **97,504 KiB / 95.2 MiB**, warm **97,440 KiB / 95.2 MiB**. This control starts no Node worker and cannot emit `shell.live`, so it is a lower-bound control rather than a usable product composition.
- OpenCode (Rune), measured the same day on the same VM with the closest reproducible input proxy: cold input median **3257 ms**, daemon-assisted warm median **496 ms**; cold total RSS **536,080 KiB / 523.5 MiB**, warm **584,544 KiB / 570.8 MiB**. The warm median is close to the previously recorded 477 ms bar, which validates the proxy's scale but not bit-for-bit identity with DSH's in-product mark.
- Market-plugin scaling is visible in memory, not in the pre-host `input.ready` mark: worker RSS medians move **258,352 → 278,160 → 387,952 KiB** for 0/5/20 installed market plugins, and total RSS medians move **391,024 → 451,072 → 559,248 KiB** (+15.4%, then +43.0% over zero). `input.ready` medians are noisy/flat (1776/1255/1227 ms) because the mark is constructed before plugin backend readiness; `shell.live` remains the startup mark that visibly carries plugin/backend cost.

## Environment and artifact identity

| fact | value |
|---|---|
| Machine | macOS 26.6.2 build 25G83, arm64, Apple M4 Pro (Virtual), 16 GiB RAM |
| Measurement window | 2026-12-09 PST / 2026-12-10 UTC; one launch at a time, VM otherwise idle |
| Repo branch | `claude/inspiring-dirac-t3bb9n` |
| Measurement checkpoint | packaged app assembled around goal-13 commit `64141d1b70b9d20b1225be8543cd9d98b2b74741`; incoming loader implementation commits were not in the measured binary |
| DSH version | `dsh --version` = `0.2.3-alpha.2` |
| Measured packaged app | `/Users/devin/g13-app/DSH.app` assembled for goal 13 |
| Measured `dsh-native` SHA-256 | `c892d72035f3c8b230be48be73319c4e0da7bb97e2105ed57b6b45e5c6d77a67` after ad-hoc structural signing |
| Measured packaged `dsh` SHA-256 | `8ddf791ad5c8e0ef5d49c0cb0913e511ffe65e4854171003c4a205dbacbab6c7` after ad-hoc structural signing |
| Packaged Node | v24.22.3, SHA-256 `ba7073582822078d8c90bca3facacc46690bc5366fab4b815aeef9148cd6e854` |
| npm product closure | `@deepseek-ai/dsh` 0.2.3-alpha.2 closure assembled into the app |
| Rune artifact | `OpenCode-Rune-0.0.0-dev-570-macos-arm64.dmg`, sequence 121, published `2026-12-10T01:26:23Z` |
| Rune DMG | 198,833,064 bytes, SHA-256 `4206069ac1f046ff2f828ae564d205cf965c37eade618da03e77c0680e53995e` |
| Rune desktop executable | bundle version `0.0.0-dev-570` / `570`, SHA-256 `e24c76c44cd6debcb51f927b6a25ed43622fda76ec1a517b72197e6700fa96b0` |
| Rune service CLI | `opencode v0.0.0-dev-1425`, copied by the app under the isolated measurement home |

The DSH binary hashes differ from the unsigned goal-13 inventory because ad-hoc structural signing rewrites Mach-O files. No Developer ID signing, notarization, stapling, or Apple submission occurred.

## Method

DSH measurements use the existing launch-trace method: `process.start`, `frame.first.presented`, `input.ready`, `focus.ready`, `shell.live`; purge before each cold launch, no purge before warm launches, five measured launches per mode, and memory sampled after an 8 second observation window. A launch is terminated after sampling before the next launch. `host_tree` sums descendant RSS; in the shipping default the Rust Host is embedded in the client and the visible descendant is the packaged Node worker.

RSS is resident set size, not physical footprint. Summing process RSS can count shared pages more than once. The raw JSONL rows also include `phys_footprint` where available; the tables below use RSS because that is the assigned metric.

OpenCode (Rune) has no `input.ready` launch-trace mark. The comparison harness instead launches the packaged desktop executable with `--inspect-socket` and polls the real window tree every 50 ms. The input proxy is the first wall-clock response containing the draft composer element with role `textbox`, key `prompt`, and `focusable: true`; focus is the first response where it is also focused. This is observational and can quantize or perturb timing by up to roughly one poll interval plus JSON-RPC cost. Cold Rune runs stop the isolated `opencode-cli serve --service` process before purge; warm Rune runs leave that service running, matching Rune's daemon-assisted normal shape.

## Baseline matrix

### Full default composition

This is the clean fixture profile with the two default bundles `@deepseek-ai/dsh-base` and `@deepseek-ai/dsh-web-app`, and zero market plugins.

| mode | `input.ready` median/p90 ms | raw input ms | `shell.live` median/p90 ms | client RSS median KiB | worker RSS median KiB | total RSS median KiB / MiB |
|---|---:|---|---:|---:|---:|---:|
| cold | **1654/2162** | `[1488,1545,1654,1699,2162]` | **6653/6788** | 133,504 | 266,528 | **399,872 / 390.5** |
| warm | **227/504** | `[120,142,227,302,504]` | **1825/2267** | 133,488 | 268,448 | **402,256 / 392.8** |

There is no separate host-backend process in this topology. Client RSS includes the embedded Rust Host. `content.live` is absent because this baseline intentionally launches Home without opening the fixture session.

### True zero-composition control

This control rewrites the copied desktop profile to:

```json
{"dependencies":{},"dsh":{"profile":{"bundles":[]}}}
```

It starts no Node worker. Because there is no web-app composition or reconciled session list, `shell.live` is unsupported and absent in every row.

| mode | `input.ready` median/p90 ms | raw input ms | client RSS median KiB | worker RSS median KiB | total RSS median KiB / MiB |
|---|---:|---|---:|---:|---:|
| cold | **1609/1838** | `[1085,1356,1609,1655,1838]` | 97,504 | 0 | **97,504 / 95.2** |
| warm clean rerun | **237/343** | `[180,202,237,248,343]` | 97,440 | 0 | **97,440 / 95.2** |

The original combined cold/warm zero-control file contains one warm row at 155,296 KiB after an accidental `dsh-native --version` launch during setup, so that file's warm summary is not reported. The clean warm-only rerun above is the reported control; it still has one smaller high-memory outlier (150,528 KiB) of undetermined cause, visible in its raw evidence.

## OpenCode (Rune) comparison

| mode | input proxy median/p90 ms | raw input ms | client RSS median KiB | service RSS median KiB | total RSS median KiB / MiB |
|---|---:|---|---:|---:|---:|
| cold, service stopped | **3257/3680** | `[1990,2456,3257,3440,3680]` | 146,416 | 389,088 | **536,080 / 523.5** |
| warm, service already running | **496/874** | `[409,434,496,530,874]` | 146,896 | 437,744 | **584,544 / 570.8** |

Direct comparisons, using medians:

| comparison | DSH full default | Rune | delta |
|---|---:|---:|---:|
| cold input | 1654 ms | 3257 ms | DSH lower by 1603 ms |
| warm input | 227 ms | 496 ms | DSH lower by 269 ms |
| cold total RSS | 390.5 MiB | 523.5 MiB | DSH lower by 133.0 MiB |
| warm total RSS | 392.8 MiB | 570.8 MiB | DSH lower by 178.0 MiB |

Interpretation limits:

- The input definitions are analogous, not identical. DSH uses an internal `input.ready` trace mark; Rune uses an inspect-socket composer-presence proxy.
- Rune warm memory includes a service that has survived prior app launches; that is intentional because it is the daemon-assisted shipping shape, but the service's age is not identical in every row.
- Rune's browser-engine background download began during the first measurement session. No browser-engine process appeared in the sampled process trees, but disk/network background work is a noise source. This is disclosed rather than hidden.
- The previously recorded Rune bars were cold input 557 ms, warm input 477 ms, and memory roughly 300–430 MiB including a 242–278 MiB service. The measured warm input median here (496 ms) is close to the recorded warm bar; the cold result is much slower because this measurement stops the service before purge and therefore includes service startup.

## Market-plugin count scaling

The count cohorts are full default composition plus 0, 5, or 20 market bundles. Cold runs only were measured for this matrix, five per count, purge before every run, 8 second observation. The zero-market cell in this scaling matrix uses the scaling harness and is therefore not expected to match the separately measured baseline row bit-for-bit.

| market plugins installed | `input.ready` median/p90 ms | raw input ms | `shell.live` median/p90 ms | raw shell ms | client RSS median KiB | worker RSS median KiB | total RSS median KiB / MiB |
|---:|---:|---|---:|---|---:|---:|---:|
| 0 | **1776/2103** | `[1583,1727,1776,2039,2103]` | **5690/6566** | `[5583,5673,5690,6531,6566]` | 132,928 | 258,352 | **391,024 / 381.9** |
| 5 | **1255/1419** | `[912,1130,1255,1382,1419]` | **4725/5523** | `[3630,3840,4725,4986,5523]` | 172,896 | 278,160 | **451,072 / 440.5** |
| 20 | **1227/1606** | `[1075,1204,1227,1431,1606]` | **6253/7337** | `[5382,5893,6253,7305,7337]` | 170,960 | 387,952 | **559,248 / 546.1** |

Memory deltas over zero market plugins:

| market plugins | worker RSS delta | total RSS delta |
|---:|---:|---:|
| 5 | +19,808 KiB / +19.3 MiB (+7.7%) | +60,048 KiB / +58.6 MiB (+15.4%) |
| 20 | +129,600 KiB / +126.6 MiB (+50.2%) | +168,224 KiB / +164.3 MiB (+43.0%) |

`input.ready` does not prove constant startup either way: it is emitted before plugin backend readiness and the medians move in the wrong direction within noise. The evidence that startup work is plugin-count-sensitive is the combination of worker memory and `shell.live`, especially the 20-plugin `shell.live` median 6253 ms versus 4725 ms at five plugins and the higher 20-plugin tail. This is exactly why the loader needs a before/after measurement that includes shell/backend readiness and memory rather than relying on `input.ready` alone.

### Activation evidence

A separate packaged launch captured profile boot lines:

- default composition: `composition settled entries=215`
- count 5: `composition settled entries=223`, no skipped market bundle lines
- count 20: `composition settled entries=257`, with one explicit skip

The count-20 skip is exact and important: `dsh-better-sidebar@0.34.0-alpha.4` declares `engines.dsh >=0.2.3-alpha.4 <0.3.0`, while the measured app is `0.2.3-alpha.2`, so DSH correctly skipped that bundle. Thus the 20-plugin cell has 20 installed market packages but at most 19 active market bundles. This makes the measured memory growth conservative rather than inflated.

### Exact market package versions and pins

| package | version | source pin |
|---|---|---|
| `@local/kards-pilot` | 0.1.0 | `acae2w3/dsh-kards-pilot` `1535ab3f40d12c6aded67454d5960d54616d2bf8` |
| `claude-code-mode` | 0.3.6 | `little-thing/claude-code-mode` `92c86ea67c000a5accac2a3df14a9d61da26594f` |
| `dxkjailbreak` | 1.4.3 | `pugyy/dxkjailbreak` `ce633f7b5f9336ba04b80edb5a57c738fdbf4f4f` |
| `@potterhe/dsh-helloworld` | 1.5.0 | `potterhe/dsh-helloworld` `94eddfa125f792e73b51ebd3e03ebe3410f66730` |
| `@srelka/dsh-ultracode` | 1.6.0 | `srelka/dsh-ultracode` `89777a903e5357269b031079f01444239e4dee47` |
| `dsh-better-sidebar` | 0.34.0-alpha.4 | `omdsh-dev/dsh-better-sidebar` `3d81d619f455200d33e94d1b4bc6bcc97fdc5431` |
| `dsh-claude-style` | 0.22.9 | `nwflower/dsh-claude-style` `2c5f43ce1a86a6e2552b05047a33d4ee1a372836` |
| `@michengai/dsh-codex-ui` | 2.4.18 | `michengai/dsh-codex-ui` `cf7c6f92d8e6e76a19050975d8dac364bf736a0f` |
| `@changfenhuang/dsh-genui` | 0.18.0 | `omdsh-dev/dsh-genui` `40a9050620778887ad8c62bd172e0d1244cf8e39` |
| `@leon___/dsh-client-liang-intensity-skin` | 0.1.21 | `kingofsoysauce/dsh-liang-skin` `89d1243c54c1a51d35a260d374e9d3262d963980` |
| `dsh-plugin` | 2.4.4 | `dshplugin/dsh-plugin-hub` `bfb21486df8daa7a5c984b4bfc7a03f33c781713` |
| `dsh-plugin-wallpaper-engine` | 1.5.2 | `elysia395/dsh-wallpaper-engine` `ea383a2c96d1f60295a70b9653f99ebbd6f77fd8` |
| `whale-girl` | 0.2.4 | `vlln/whale-girl` `c3f4afb400755062991c7e9991b745b3016abeeb` |
| `dsh-whale-widget` | 0.4.2 | `meteornox/deepseek-balance-whale-widget` `5247dd6813d6e4430728f39ccc63d43cda046022` |
| `dsh-marktext` | 0.1.18 | `roland0511/dsh-marktext` `24bd16235d9392a8dfe8215441d3ca026b216116` |
| `dsh-our-free-model` | 3.0.1 | `ebony-vinyl/dsh-our-free-model` `2d2ae9103632aee3644f51aa50db75aedc69e69f` |
| `huashu-design` | 3.5.0 | `alchaincyf/huashu-design` `a57cad3f11bbe0e6e32fc2900675c3cab9b1634a` |
| `dsh-ctxfold` | 0.4.0 | `mrfeng-rancheng/dsh-ctxfold` `2536582585d6ee9e158f1860b443e4f18bb74eb3` |
| `@aaayeaaa-p1ws/dsh-plugin-auto-update` | 1.1.2 | `aaayeaaa-p1ws/dsh-plugin-auto-update` `5f03c4a430cfa721c043151912fd0dafde77192f` |
| `dsh-clawshell` | 0.2.0 | `jorinyang/dsh-clawshell` `80e2a54db6ef911286dc68f83202e9f41b3e1612` |

The first five are the orchestrator-named sweep samples. The other fifteen are additional goal-9 sweep/sample rows selected for the 20-plugin cell. They were fetched through `pnpm add` GitHub specs because the VM inventory did not contain materialized samples; the resolved commits are pinned above. This was not mass-cloning, but it is disclosed as package downloading beyond the exact five names.

## Exact commands

Paths are the measurement VM paths. The evidence copies of the two ad hoc harnesses are committed next to the raw JSONL under `goal-11-measurements/`; they intentionally preserve the hardcoded measurement paths rather than pretending they were parameterized.

### Full default DSH baseline

```sh
env \
  DSH_DESKTOP_HOST=/Users/devin/g13-app/DSH.app/Contents/Resources/dsh \
  DSH_DESKTOP_RUNTIME_DIR=/Users/devin/g13-app/DSH.app/Contents/Resources \
  DSH_RUNTIME_DIR=/Users/devin/g13-app/DSH.app/Contents/Resources \
  DSH_NODE_EXECUTABLE=/Users/devin/g13-app/DSH.app/Contents/Resources/runtime/bin/node \
  /opt/homebrew/bin/python3.12 \
  /Users/devin/repos/deepseek-harness-gpui/rust/apps/dsh-gpui-web/tools/launch-bench.py \
  --binary /Users/devin/g13-app/DSH.app/Contents/MacOS/dsh-native \
  --fixture-store /Users/devin/g11-fixtures/store-original \
  --rss --footprint \
  --block packaged-default-0-market \
  --jsonl /Users/devin/g11p-results/default.jsonl \
  --runs 5 --observe-seconds 8
```

### Zero-composition control

The control store was assembled by copying the zero-market store and removing every dependency and profile bundle:

```sh
rm -rf /Users/devin/g11p-stores/zero-composition
cp -R /Users/devin/g11p-stores/count-0 /Users/devin/g11p-stores/zero-composition
python3 - <<'PY'
import json
from pathlib import Path
path = Path('/Users/devin/g11p-stores/zero-composition/home/profiles/desktop/package.json')
package = json.loads(path.read_text())
package['dependencies'] = {}
package['dsh']['profile']['bundles'] = []
path.write_text(json.dumps(package, indent=2) + '\n')
PY
```

The measurement command was:

```sh
env \
  DSH_DESKTOP_HOST=/Users/devin/g13-app/DSH.app/Contents/Resources/dsh \
  DSH_DESKTOP_RUNTIME_DIR=/Users/devin/g13-app/DSH.app/Contents/Resources \
  DSH_RUNTIME_DIR=/Users/devin/g13-app/DSH.app/Contents/Resources \
  DSH_NODE_EXECUTABLE=/Users/devin/g13-app/DSH.app/Contents/Resources/runtime/bin/node \
  /opt/homebrew/bin/python3.12 /Users/devin/g11p-input-cold-bench.py \
  --binary /Users/devin/g13-app/DSH.app/Contents/MacOS/dsh-native \
  --plugin-cohort /Users/devin/g11p-stores/zero-composition \
  --jsonl /Users/devin/g11p-results/zero-composition.jsonl \
  --runs 5 --observe-seconds 8 \
  --block packaged-zero-composition --modes cold,warm
```

The clean warm-only control rerun used the same command with `--jsonl /Users/devin/g11p-results/zero-composition-warm.jsonl` and `--modes warm`.

### Market count scaling

```sh
/opt/homebrew/bin/python3.12 /Users/devin/g11p-prepare-market-stores.py
```

The three measured commands are reproduced exactly by this loop:

```sh
for count in 0 5 20; do
  env \
    DSH_DESKTOP_HOST=/Users/devin/g13-app/DSH.app/Contents/Resources/dsh \
    DSH_DESKTOP_RUNTIME_DIR=/Users/devin/g13-app/DSH.app/Contents/Resources \
    DSH_RUNTIME_DIR=/Users/devin/g13-app/DSH.app/Contents/Resources \
    DSH_NODE_EXECUTABLE=/Users/devin/g13-app/DSH.app/Contents/Resources/runtime/bin/node \
    /opt/homebrew/bin/python3.12 /Users/devin/g11p-input-cold-bench.py \
    --binary /Users/devin/g13-app/DSH.app/Contents/MacOS/dsh-native \
    --plugin-cohort "/Users/devin/g11p-stores/count-${count}" \
    --jsonl "/Users/devin/g11p-results/count${count}-inputcold.jsonl" \
    --runs 5 --observe-seconds 8 \
    --block "packaged-market-${count}" --modes cold
done
```

The preparation script records the mutable GitHub specs used at installation time. For exact reconstruction, use the package versions and resolved commit pins in the table above; the script itself is evidence of what was run, not a pinned replay artifact.

### OpenCode (Rune)

The approved download was exactly:

```sh
curl -fL \
  https://anoma.ly/release/opencode/desktop-rune/dev/macos-arm64-dmg \
  -o /Users/devin/g11p-opencode/OpenCode-Rune-0.0.0-dev-570-macos-arm64.dmg
```

The DMG was mounted, `OpenCode (Rune).app` was copied to `/Users/devin/g11p-opencode/`, and the measurement command was:

```sh
/opt/homebrew/bin/python3.12 /Users/devin/g11p-opencode-bench.py \
  --runs 5 --observe-seconds 8 \
  --jsonl /Users/devin/g11p-results/opencode-rune.jsonl
```

The harness isolates `HOME`, `XDG_STATE_HOME`, `XDG_CONFIG_HOME`, and `XDG_DATA_HOME` under `/Users/devin/g11p-opencode/bench-home`; it does not use the operator's real home or service state.

## Evidence files

- `goal-11-measurements/default.jsonl` — full default DSH cold/warm/first-after-update baseline samples and summaries.
- `goal-11-measurements/zero-composition.jsonl` — true zero-composition cold/warm control.
- `goal-11-measurements/zero-composition-warm.jsonl` — clean warm-only zero-composition rerun.
- `goal-11-measurements/count0-inputcold.jsonl` — full default composition plus zero market plugins, scaling method.
- `goal-11-measurements/count5-inputcold.jsonl` — five market plugins.
- `goal-11-measurements/count20-inputcold.jsonl` — twenty market plugins installed.
- `goal-11-measurements/opencode-rune.jsonl` — OpenCode (Rune) cold/warm inspect-socket measurements.
- `goal-11-measurements/input-cold-bench.py` — byte copy of the DSH scaling harness as run.
- `goal-11-measurements/opencode-rune-bench.py` — byte copy of the Rune harness as originally run.
- `goal-11-measurements/prepare-market-stores.py` — byte copy of the cohort preparation script as run.

## Not covered / cautions

1. These are pre-loader measurements. Loader implementation commits later in the branch must not be compared against this document without repeating the same harness after the loader lands.
2. DSH memory is RSS, not physical footprint; the raw evidence carries footprints separately. RSS totals can double-count shared pages.
3. `input.ready` is a pre-host composer construction mark in DSH and does not include plugin backend readiness. Do not use it alone to claim constant startup.
4. The zero-composition control is not a usable product configuration: no Node worker starts and `shell.live` cannot occur.
5. The Rune input measurement is an external tree proxy, not an internal product mark. Warm agreement with the recorded bar supports it, but it remains an approximation.
6. The 20-plugin cell contains one correctly skipped incompatible bundle (`dsh-better-sidebar`), so it measures 20 installed packages but at most 19 active market bundles.
7. Memory is sampled at the fixed 8 second observation point used by the existing harness. It is an after-settle sample, not a proof that every plugin reached a quiescent idle state; in the slowest cold rows `shell.live` occurs only about 0.7–1.4 seconds before sampling.
8. No live model calls, tool execution, plugin interaction, screenshots, visual pixel proof, signed-app measurements, or post-loader measurements were performed.
