# memory-attribution — evidence

Lane: memory-attribution
Central commit under validation: b94d86436aaa20a324f00ddacd43788c1bc2ffb0 (origin/gpui-rust-rewrite)
Binary: /Users/devin/dsh-fleet40-runtime/bin/dsh-gpui
- binary_built_at (manifest): 2026-11-29T03:47:29Z; build finished 03:47:29Z, manifest written 03:47:59Z
- sha256 verified against manifest at 2026-11-29T03:49:38Z:
  dsh-gpui c6f6ed43f97e300dc4816310c1804ae33245baafcd71d496192b7663b425509a (match)
  dsh      88e21c83a448a8bb338eefc3829670fc96866879481caa1d96ed1119c78821a0 (match)
- launch timestamp: 2026-11-29T04:15:22Z (pid 24923), isolated DSH_HOME/DSH_DESKTOP_INSTANCE_DIR
- soak end / app kill: 2026-11-29T04:18:14Z; UI lock held 04:15:15Z–04:18:17Z
- screenshots: screenshot-baseline-041548.png (04:15:48Z), screenshot-typing-041618.png (04:16:18Z), screenshot-after-esc.png
- staleness: none — binary built 28 min before launch, exact central commit
- raw samples: rss-samples.tsv (timestamped, per-pid + TREE); analysis.json; soak-log.txt

## Headline findings

### F1 — The Rust process tree is dominated by a legacy Node.js runtime (DEFECT-scale residual)

The Rust `dsh` host spawns a **Node.js worker** running the complete TypeScript
oracle plugin set ("cordis service runtime" mirror, verified in the process
command line), loaded through `DSH_HOME/legacy-runtime-resolution-loader.mjs`,
and materializes a **720 MB legacy-plugin-payload** (697 MB node_modules,
~160 oracle plugin packages — full list captured in legacy-payload-evidence.txt)
into DSH_HOME at first launch, using a transient **npm** process.

Timestamped attribution (rss-samples.tsv):

| process | first RSS | steady/last RSS | peak RSS | note |
|---|---|---|---|---|
| dsh-gpui (native shell) | 22.4 MB (spawn) / 82.8 MB (first paint) | 101.2 MB plateau | 101.6 MB | flat from 04:16:36Z onward |
| dsh (rust host) | 15.2 MB | 53.1 MB | 53.1 MB | grew during payload materialization, then flat |
| node (legacy plugin worker) | 148.4 MB | 154.5–206.9 MB | 490.4 MB | first worker pid 24951 replaced by pid 25830 ~04:16 |
| npm (payload materializer) | 260.4 MB | — | **1243.9 MB** | transient, gone after boot |
| TREE total | 22.4 MB | ~309–361 MB | **1551.9 MB** | peak during materialization |

- Steady-state tree after warmup: ~350–360 MB of which the native shell is only
  ~101 MB; **node+payload runtime accounts for >60% of steady-state RSS**.
- Boot-time tree peak 1.55 GB with npm at 1.24 GB RSS while materializing the
  payload — a memory regression risk on memory-constrained machines and exactly
  the class of failure the oracle's Windows OOM reports (fusion doc #14132)
  describe. First-launch on a cold profile is the worst case.
- Oracle comparison: the oracle (Electron) carries Chromium+Node structurally,
  but its *distribution* ships the runtime prepared; here the **native** rewrite
  still pays the full Node memory cost at runtime PLUS performs an npm install
  at first launch (network + disk + memory). The memory advantage expected from
  removing Electron/Chromium is substantially eroded: measured native-only
  shell cost is ~101 MB, but the user-visible process tree is ~350 MB+ steady.

### F2 — No leak detected in the native shell across the interaction soak (PASS)

Per-phase TREE totals (KB), 2 s samples:

| phase | first→last KB | delta |
|---|---|---|
| idle-baseline (52 s) | 1480512→226784 | −1253728 (npm materializer finishing/exiting) |
| typing-soak (10 type bursts) | 344496→349776 | +5280 |
| send-soak (15 click+type+enter cycles) | 349792→361232 | +11440 |
| session-cycle (10 more cycles) | 361232→361232 | 0 |
| cooldown (30 s idle) | 361584→308976 | **−52608 (no monotonic growth)** |

- dsh-gpui stayed at 101200–101568 KB flat through typing, sending, hover grid,
  and cooldown — no per-interaction growth in the native layer.
- Cooldown shows memory *decreasing* (node worker GC / worker replacement);
  no leak signal by the lane heuristic (idle growth < 4 MB and < 5%).
- Caveat on interaction coverage: the typing clicks initially hit workspace
  selection and raised the **Preview Notice modal** (screenshot-typing-041618.png);
  later send clicks targeted the docked composer coordinates. Some fraction of
  the 25 send cycles may not have reached the composer input, so transcript-memory
  growth per *admitted message* is not isolated in this run. RSS deltas bounding
  all 35 interaction cycles total ≤ +16.7 MB tree-wide, +0 MB native.

### F3 — Static memory design vs oracle (see static-analysis.md for full matrix)

- Rust assembler deliberately leaner than oracle: no parallel raw-inputs map
  (oracle assembler.ts:251 retains every window event); byte/count budgets at
  browser.rs:42-51 — PASS, intentional improvement.
- No `settleAssistant` transient-retire equivalent in the Rust assembler;
  transient evidence bounded per-context by MAX_MATCHES_PER_CONTEXT=128 instead
  — bounded divergence, LOW severity (oracle reference assembler.ts:305-345).
- Transcript renders through virtualized `gpui::list` (main.rs:17163) — row data
  resident for the loaded window, same tradeoff as oracle; terminal rendering is
  windowed (main.rs:13536-13541) and vt100 scrollback line-bounded
  (terminal.rs:137-141,285) — parity with oracle scrollbackMaxBytes in kind.
- Live-window growth during long sessions is unbounded in BOTH oracle and clone
  (parity residual, documented in fusion/oom-and-operational-issue-research.md).

## Defects / residuals for fix lanes

1. **D1 (high)**: first-launch legacy-payload materialization peaks at ~1.55 GB
   process-tree RSS (npm alone 1.24 GB) and writes 720 MB to DSH_HOME. Repro:
   launch dsh-gpui with fresh DSH_HOME; sample process tree. Evidence:
   rss-samples.tsv 04:15:22Z–04:15:40Z, legacy-payload-evidence.txt.
   Fix direction: prebuild/ship the payload with the distribution or stream-
   install with byte-bounded concurrency; cap npm memory or eliminate npm from
   the runtime path.
2. **D2 (medium)**: steady-state node legacy worker at 154–207 MB RSS (peak
   490 MB during boot) — the dominant steady-state memory consumer in the tree.
   The worker was replaced once during boot (pid 24951→25830), briefly doubling
   node residency. Fix direction: migrate plugin execution to native or bound
   the worker heap (`--max-old-space-size`) and avoid the boot-time replacement.
3. **D3 (low)**: Preview Notice modal has no visible dismiss control in the
   captured frames (screenshot-typing-041618.png, screenshot-after-esc.png) and
   did not dismiss on Escape; interactions behind it are blocked. Not memory,
   flagged for the modal/onboarding lane. (May be by-design scroll/coverage —
   not re-verified.)
4. **D4 (low)**: no settlement-time retire of transient assistant matches
   (static; browser.rs) — bounded but divergent from oracle memory behavior.

## Pass/fail matrix

| check | result | evidence |
|---|---|---|
| binary freshness vs central commit | PASS | manifest sha256 match, built 03:47:29Z, launched 04:15:22Z |
| native shell leak across interactions | PASS (no leak) | dsh-gpui flat 101.2MB all phases; cooldown negative |
| process-tree regression vs native-only expectation | FAIL | tree steady ~350MB+, peak 1.55GB; node+npm dominate (D1/D2) |
| transcript memory bounded (static) | PASS | browser.rs budgets, gpui::list virtualization |
| oracle parity: terminal scrollback bounded | PASS (parity) | terminal.rs:137-141 vs terminal-bash config.ts:101 |
| oracle parity: transient settlement retire | FAIL (minor) | no settleAssistant equivalent (D4) |
| oracle mechanical RSS comparison | NOT RUN | Electron oracle not built in fleet constraints; documented oracle data cited instead |

## Exact commands

- verify: `shasum -a 256 /Users/devin/dsh-fleet40-runtime/bin/{dsh-gpui,dsh}` (verify-sha256.txt)
- launch: `env DSH_DESKTOP_INSTANCE_DIR=$ISO/instance DSH_HOME=$ISO/home /Users/devin/dsh-fleet40-runtime/bin/dsh-gpui`
- sampling: `rss-sampler.sh <pid> rss-samples.tsv 2` (2 s interval, process-tree recursive pgrep -P)
- driving: `runtime-soak.sh` + `ui-driver.swift` (CGEvent clicks/keys), UI lock held 04:15:15–04:18:17Z
- analysis: `analyze.py rss-samples.tsv analysis.json`

## Incident note (transparency)

At 2026-11-29T04:18:30Z a manual cleanup `rm -rf /tmp/dsh40-ui-lock` ran 13 s
after this lane's own lock release (04:18:17Z) and removed the lock newly
acquired by lane `memory-base-light` (owner file evidence). That lane's
isolation after 04:18:30Z may be compromised; its evidence should be
cross-checked for interference. This lane drove nothing after 04:18:14Z.

## Cleanup

- isolated-profile (720 MB payload) deleted at 04:18:30Z after capture;
  listing/sizes preserved in legacy-payload-evidence.txt.
- host-only probe directory deleted. Artifact dir is 5.1 MB (screenshots, logs,
  central-src extracts, samples).
- App process tree killed at 04:18:14Z; no fleet40 processes remain from this lane.
