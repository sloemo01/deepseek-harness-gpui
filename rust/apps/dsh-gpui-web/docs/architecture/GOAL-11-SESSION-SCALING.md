# Goal 11 existing-session and plugin scaling measurement

Measured: 2026-12-10 on the measurement VM (macOS 26.6.2, arm64, Apple M4 Pro, 16 GiB RAM).

This is the rewrite side of the oracle-versus-rewrite scaling matrix. The oracle app is installed only on the orchestrator VM, so the oracle cells were not executed here. The fixture format, plugin set, and replication instructions below are intended to make the oracle-side cells comparable.

Measured rewrite application:

- packaged app: `/Users/devin/loader-acceptance-app/DSH.app`
- source commit: `b6a124fdb233aa033788a12d045509cb7503db18`
- `dsh-native` SHA-256: `68e5e8f68489cf9701ceed20bb1f215f07a40879873dbcd04105fc2de0025a8f`
- packaged `dsh` SHA-256: `24d2f0043a75f6db32b15f0726dbaa2d241a2ecb136be9a473e64142ea1c780a`
- loader mode: default compatibility mode (`compat`)

## Results

Medians of 5 warm packaged launches per cell. Every memory sample passed the harness settle check. RSS values are process-tree RSS in MiB; the Rust host is embedded in the GPUI client in this packaged topology, so there is no separate host-process RSS row.

| plugins | existing sessions | input.ready ms | focus.ready ms | shell.live ms | client RSS MiB | worker RSS MiB | total RSS MiB | settled samples |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| none | 1 | 125 | 242 | 1558 | 136.5 | 255.6 | 392.8 | 5/5 |
| none | 2 | 141 | 390 | 1524 | 135.5 | 257.3 | 391.9 | 5/5 |
| none | 3 | 123 | 217 | 1479 | 136.2 | 257.0 | 392.8 | 5/5 |
| none | 4 | 88 | 202 | 1502 | 135.9 | 256.5 | 392.6 | 5/5 |
| none | 10 | 100 | 242 | 1492 | 135.7 | 256.2 | 392.5 | 5/5 |
| none | 20 | 123 | 401 | 1650 | 135.2 | 256.6 | 391.8 | 5/5 |
| market10 | 1 | 100 | 243 | 2495 | 179.2 | 378.2 | 557.3 | 5/5 |
| market10 | 2 | 118 | 201 | 2318 | 178.8 | 377.5 | 556.4 | 5/5 |
| market10 | 3 | 92 | 204 | 2413 | 178.4 | 378.2 | 556.7 | 5/5 |
| market10 | 4 | 90 | 201 | 2319 | 178.7 | 379.3 | 558.1 | 5/5 |
| market10 | 10 | 94 | 201 | 2409 | 179.4 | 378.0 | 557.6 | 5/5 |
| market10 | 20 | 81 | 209 | 2246 | 178.7 | 377.0 | 556.3 | 5/5 |

## Interpretation

Existing-session count had no material scaling effect in this fixture:

- `input.ready` is noise-flat from 1 through 20 sessions in both plugin cohorts.
- Settled RSS is flat within each cohort: about 392 MiB without market plugins and about 557 MiB with the 10-plugin fixture.
- `shell.live` changes only within noise across session count. The market10 series is slightly faster at 20 sessions than at 1 session, which is noise rather than a real improvement.

The dominant measured scaling effect is plugin installation itself. Comparing the medians at one existing session, the market10 cohort adds approximately:

- **+164.5 MiB total RSS** (557.3 versus 392.8 MiB)
- **+42.7 MiB client RSS**
- **+122.6 MiB worker RSS**
- **+937 ms shell.live** (2495 versus 1558 ms)

`input.ready` does not carry this cost because it is the composer-construction mark and precedes backend/plugin readiness. `focus.ready` is the closer input-usable signal in this report.

## Method

The harness is `session-scale-bench.py`, derived from the loader payoff harness. Each cell used an isolated copied config home. The harness:

1. copied the prepared fixture into a fresh isolated measurement home;
2. set `DSH_HOME`, `DSH_WEB_STATE_DIR`, desktop profile/instance directories, packaged resource paths, runtime paths, and the packaged Node executable;
3. ran one conditioning launch so first-boot recording/persistence work was outside the measured rows;
4. ran five warm launches one at a time;
5. recorded launch-trace marks;
6. sampled process-tree RSS 10 seconds after `shell.live`, requiring a one-second stability check;
7. terminated the instance before the next launch.

Reproduction shape:

```sh
/Users/devin/run-session-scale10-matrix.sh
```

The harness directly spawns `Contents/MacOS/dsh-native` with the packaged environment. It therefore measures launch-to-input faithfully for the executable but does not include literal Finder/icon-click LaunchServices overhead.

`CMD_API_KEY` was bound in the matrix shell environment according to the credential-wiring instruction. Its value is not present in the evidence.

## Session fixture

The session fabricator wrote format-v4 zstd session files with unique internal header IDs. Each fabricated session is small: header plus seven events. The fixture therefore measures session-count/list overhead, not large-session history size.

The rewrite cells place these files below the web-backend state root (`web-backend/sessions`). The oracle persistence configuration uses `<DSH_HOME>/sessions`; the same files can be copied there for oracle cells. `fabricate-oracle-sessions.mjs` is the oracle-side generator:

```sh
mkdir -p /Users/devin/Documents/deepseek-harness/default-workspace
node fabricate-oracle-sessions.mjs <isolated-DSH_HOME> <count>
```

The fabricator removes and replaces only `<isolated-DSH_HOME>/sessions`.

Recognition was verified directly rather than inferred from directory count. A packaged validation boot of the count-4 market10 fixture was launched with `DSH_NATIVE_TREE`; the inspected UI tree contained all four fabricated session IDs:

- `session-00000000-0000-4000-8000-000000000001`
- `session-00000000-0000-4000-8000-000000000002`
- `session-00000000-0000-4000-8000-000000000003`
- `session-00000000-0000-4000-8000-000000000004`

No `session-list-index` files were written in these runs. That absence is therefore not evidence of non-recognition; the inspected UI tree is the recognition evidence.

## Market10 plugin fixture

The exact ten market plugin packages are:

| source | package/version |
|---|---|
| `acae2w3/dsh-kards-pilot` | `@local/kards-pilot@0.1.0` |
| `pugyy/dxkjailbreak` | `dxkjailbreak@1.4.3` |
| `srelka/dsh-ultracode` | `@srelka/dsh-ultracode@1.6.0` |
| `borui1757-cmd/dsh-gate` | `dsh-gate@0.1.0` |
| `littlefishstars/dsh-init-command` | `dsh-init-command@0.1.0` |
| `todaywei/dsh-wei-sitecontrol` | `dsh-wei-sitecontrol@0.1.0` |
| `aaayeaaa-p1ws/dsh-plugin-auto-update` | `@aaayeaaa-p1ws/dsh-plugin-auto-update@1.1.2` |
| `dshplugin/dsh-plugin-hub` | `dsh-plugin@2.4.4` |
| `roland0511/dsh-marktext` | `dsh-marktext@0.1.18` |
| `ebony-vinyl/dsh-our-free-model` | `dsh-our-free-model@3.0.1` |

The fixture was pruned from the already approved market count-20 materialized profile with `pnpm remove --ignore-scripts`; no new downloads were made. `dsh.profile.bundles` was corrected to the remaining bundle set after pruning. Every selected package entry file exists in the materialized profile.

For oracle replication, copy the fixture's `profiles/desktop` directory over `<isolated-DSH_HOME>/profiles/desktop`, then launch the oracle with that `DSH_HOME`. The exact `package.json`, lockfile, patch file, and manifest are committed in the evidence directory.

Validation of the rewrite fixture: activation settled with `active=197 warnings=4`; the count-4 UI tree contained exactly the four fabricated sessions. These are real installed/imported market plugins, but not proof of ten fully functioning plugin behaviors. In particular, `dxkjailbreak` imports but its apply still fails on the current rewrite bridge, and validation includes four boot warnings.

## Caveats

- Oracle cells are absent because the oracle app exists only on the orchestrator VM.
- Warm launches are measured after one conditioning launch; these are not purge-cold results.
- RSS is resident set size, not exact physical footprint. Compression can distort absolute values, although all rows use the same method.
- Fabricated sessions are intentionally small. They test count/list scaling, not large transcript replay scaling.
- The count-20 result must not be interpreted as proof that large real sessions are free.
- The 10-plugin fixture contains real package code and boot composition, but one plugin has an apply failure on the current rewrite bridge. Treat the plugin-cost rows as installation/activation-cost evidence, not proof of full plugin behavior.

## Evidence

Raw evidence is committed under `goal-11-measurements/session-scaling/`:

- `session-scale-bench.py`: frozen measurement harness
- `run-session-scale10-matrix.sh`: exact matrix driver
- `raw-jsonl/*.jsonl`: per-cell launch and memory samples
- `analyze-session-scale10.py`, `session-scale10-analysis.txt`: derived table
- `fabricate-session-counts10.mjs`: rewrite fixture generator
- `fabricate-oracle-sessions.mjs`: oracle session generator
- `market10-fixture-manifest.json`, `market10-profile-package.json`, `market10-profile-pnpm-lock.yaml`, `market10-profile-cordis.patch.yml`, `plugin10-prune.log`: exact plugin fixture metadata
- `session-scale10-validation.jsonl`, `session-scale10-validation.out`, `validation-condition.log`, `session-scale10-tree.json`: recognition and activation validation
- `session-scale10-matrix.out`: matrix output
