# Track D handover — native startup, memory, measurement tools

## State at handoff

- Repo `~/repos/deepseek-harness-gpui`, branch `claude/inspiring-dirac-t3bb9n`. Startup gate commit `3e0b1e39afd2818a3852da00bd67ee4e06ba59ed` is pushed on top of `db540fa4f` (unrelated plugin-page/bridge changes). The original measurement base was `51da8fc6d` (includes `3e9894502` and `0d99d96b9`). No oracle edits.
- **#9 closed**, landed as `d178563fa`: in-memory draft reuse only, no restart persistence. Long multiline draft prop-sync 14.21 → 13.42 µs median; short unchanged. Native/WASM, 13 focused tests and seven-scenario parity passed. Composer E2E `--sessions` timed out at line 1253; core completed 3 turns then failed at line 1932 on CSP and 404. Both reproduced on clean `08bf547a4`; evidence `~/dsh-draft-{head-e2e-sessions,head-e2e-core,e2e,e2e-core}.log`, raw draft timings `~/dsh-draft-{before,after}.jsonl`.
- **#12 closed**: initial bench `7a1e1c68b`, canonical tooling follow-up `59f4a373e`. `launch-bench.py`, `test_launch_bench.py`, `warm-gate.py`. **#13 closed** at `25b5e00f9`: opt-in `--launch-trace`, `--snap`, `--tree`, `--frame-dir`, `--replay`; see `native-inspection.md` and `~/dsh-inspection-artifacts/{before,after}/`. Replay click is traced immediately before mouse-up; it does not require global pointer dispatch. PNG capture needs a macOS drawable. The earlier agentation ID-allocation optimization landed separately as `fed1dfcee`. Agentation stays in release.
- **Cohort setup complete**: `setup-plugin-cohort.py`, `plugin-cohort.md`, fixture `~/dsh-plugin-cohort-final` and restart evidence `~/dsh-plugin-cohort-final.log`. Pins: `dsh-our-free-model@3.0.0` at `04976f4ca43f419f740f2da75305075c494c531f`, `huashu-design@3.5.0` at `40db3790f842e0cba5898127e7f5b18c558b31aa`, `@fixture/live-client@0.0.1` from `apps/web/tests/fixtures/plugins/fixture-live-client`. Setup searches a local format-1 Marketplace index, installs via `pluginManager/installBundle`, stages the desktop profile, and verifies activation after restart. A fixture-only overlay resolves huashu's skill directory. The Host warned `82 client packages failed to compose` (missing first-party browser artifacts); these numbers show Host activation, not Web plugin UI acceptance.
- **Shell gate shipped**: `src/app.rs`, `src/app/{sessions,shell}.rs`, `src/launch_trace.rs` observe the first presented sidebar with a real nonblank reconciled Host session row, not a draft or transcript fixture. Both session and workspace baselines are required. The observer is in the mounted list branch, including direct-to-session startup; the row scan is trace-gated. First occurrence only. `launch-bench.py --cold --release --plugin-cohort …` requires every sample to contain all three marks and each p90 to be strictly less than `shell.live 557 / input.ready 557 / content.live 605 ms`. The shell limit is a proxy, not a measured rune sidebar bar. These limits are the minimum to beat, not proof of winning by a large margin. Warm replay requires shell presence but has no separate warm shell time limit; gates remain median `input.ready <250 ms` and `click_to_content.live <300 ms`.
- **Verification/publication**: 7 Python tests `OK`; native, WASM, and agentation release built. Commit via Python with normal hooks; pre-commit Rust platform/native/WASM checks passed, pre-push typecheck `5 passed, 0 failed, 0 skipped`. Doc-sync was **not clean**: unrelated Cordis catalog, translation pairing, doc graphs, concrete terms, and repo references; no touched file named. Node `v24.21.0` was below the repo's `^24.22.3 || >=26.13.1` spec; use supported Node on a new machine.
- **Parity remains unverified** for this change. At `compact-width`, both the patch and a clean detached `51da8fc6d` with separately built clean native and WASM artifacts stopped before native replay: `renderer undefined did not start: no message`. Same Chrome profile/environment and frozen store; this failure predates the patch. It was documented in the commit body. Logs: `~/dsh-shell-live-walk-fixed.log` and `~/dsh-shell-live-ab/head-walk.log`; clean worktree `~/repos/dsh-shell-live-head`. Previous passing walk evidence is `~/dsh-draft-walk-private.log`, not a pass for the new build.
- **A/B complete**: same `51da8fc6d` frozen fixture, binaries with agentation, same supervised release Host, tracing on, same profile and observation interval per block. Alternated 10 each, then reversed order for 10 each. Did not reproduce the earlier noninterleaved +155–222 ms discrepancy. Residual median offsets exist; paired sample ranges straddle zero and input/content tails favor the patch in the pooled view. Not a proof of equivalence or zero nanoseconds. The observer runs after composer construction and the splash; no new pre-composer operation or timing-mark relocation. No A/B-specific code change was made. `~/dsh-shell-live-ab/{alternate.py,samples.jsonl,reverse-samples.jsonl}`.
- **In flight when restructuring arrived**: the final agentation build at pushed `3e0b1e39a` finished in 50.08s; canonical frozen and cohort runs had already been launched sequentially, no source changes. Inspect `~/dsh-shell-live-ab/pushed-{frozen,cohort}.{log,jsonl}` and confirm three summaries with 10 marks each before quoting them; absence of a summary means that mode did not finish. Earlier complete tables below. Commit/push evidence: `~/dsh-shell-live-ab/{commit,push}.log`. No additional code in flight.

## Environment and commands

Use an idle macOS machine with WindowServer, Chrome, and Accessibility permissions for `native-click`. Canonical cold is a system page-cache purge, not reboot or first-use profile setup; only run in an authorized dedicated environment with passwordless `sudo -n /usr/sbin/purge`. Each run launches a new supervised Host; one untimed preflight prepares the isolated profile. First-after-update replaces the executable with a fresh inode/mtime of the same build. Attach is always **B-ceiling**, never a user-launch claim. Host-tree RSS sums descendants (can double-count shared pages); it is not footprint. Keep build/benchmark logs in home, not the OS temp directory. Disk was about 12 GiB free before the clean-worktree builds; reuse Cargo targets where practical.

```sh
# From repo root: frozen store archive contains store/{home,web-backend,NOW}.
# Use only for a missing store, not to overwrite the pristine reference.
mkdir -p "$HOME/repos/dsh-wk/.env/reference"
tar -xzf "$HOME/attachments/e8ab26a8-048d-479c-809b-3b85d1151581/frozen-store.tar.gz" \
  -C "$HOME/repos/dsh-wk/.env/reference"

# From rust/:
tools=apps/dsh-gpui-web/tools
store="$HOME/repos/dsh-wk/.env/reference/store"
cohort="$HOME/dsh-plugin-cohort-final"
session=session-fa18a59c-0c5b-4145-9d05-ad4944e64a7f
CARGO_INCREMENTAL=0 cargo build --release --locked -p dsh -p dsh-gpui-web \
  --features dsh-gpui-web/agentation --bin dsh --bin dsh-native
cargo build --locked -p dsh -p dsh-gpui-web --features dsh-gpui-web/agentation \
  --bin dsh --bin dsh-native
cargo check --locked --target wasm32-unknown-unknown -p dsh-gpui-web
python3 -m unittest discover -s "$tools" -p 'test*.py'
# Setup only if needed; its --output must be a new path.
python3 "$tools/setup-plugin-cohort.py" --host target/release/dsh \
  --fixture-store "$store" --output "$cohort"
# Sequentially; all JSONL arguments must be new files.
python3 "$tools/launch-bench.py" --release --host supervised --runs 10 --rss \
  --fixture-store "$store" --fixture-session "$session" --jsonl "$HOME/frozen-NEW.jsonl"
python3 "$tools/launch-bench.py" --release --host supervised --runs 10 --rss \
  --plugin-cohort "$cohort" --fixture-session "$session" --jsonl "$HOME/cohort-NEW.jsonl"
python3 "$tools/launch-bench.py" --release --cold --plugin-cohort "$cohort" \
  --fixture-session "$session" --jsonl "$HOME/cold-gate-NEW.jsonl"
python3 "$tools/warm-gate.py" target/release/dsh-native "$store" \
  --launch-bench "$PWD/$tools/launch-bench.py"
```

Warm replay clicks the row for `session-6622e57c-01b2-401d-b0b1-01ebb2ecdb25`; the canonical hook opens the other session via `DSH_NATIVE_OPEN_SESSION`. Don't compare launch-to-content directly with a click on an already-running app. Earlier rune reference: warm input 477 ms, cold input 557 ms, session-open hot 552 ms / cold 605 ms. New warm targets above supersede the old warm bars.

Parity setup: install the WASM target with `rustup target add wasm32-unknown-unknown`; use `wasm-bindgen --version` to confirm `0.2.130` matches `rust/Cargo.lock` (install if missing with `cargo install --locked wasm-bindgen-cli --version 0.2.130`). Install `playwright-core@1.65.2` beside `wasm-drive.mjs` if absent (`npm install --prefix "$PWD/$tools" --no-save --package-lock=false playwright-core@1.65.2`). For a detached worktree reuse the original install via `PLAYWRIGHT_REQUIRE` pointing to the original tools directory's `package.json` path. The walk expects `DSH_WS/reference/store`, `DSH_WS/web-dist`, `DSH_WS/target/debug/{dsh-web,dsh-native}`, and optionally `DSH_WS/profile-web/home/{dsh-runtimes,legacy-plugin-payload}`. Existing prepared workspace: `~/repos/dsh-wk/.env`, or private `~/dsh-draft-walk-ws` with symlinks. Build both Web distributions if missing (see app README); test with the rebuilt GPUI WASM app and same Web Host on both variants. Cold Chrome may overrun the probe's fixed 4 s startup wait; use the warmed `~/repos/dsh-wk/.env/pre-handover-chrome` when available; don't hide a failure by treating a load as parity.

```sh
cargo build --locked -p dsh-app-web --bin dsh-web
cargo run --locked -p dsh-gpui-web --bin dsh-gpui-web-build -- --profile dev \
  --dist "$HOME/repos/dsh-wk/.env/web-dist"
env -u DSH_LAUNCH_TRACE -u DSH_NATIVE_OPEN_SESSION -u DSH_NATIVE_REPLAY \
  -u DSH_NATIVE_SNAP -u DSH_NATIVE_TREE -u DSH_NATIVE_FRAME_DIR \
  DSH_WS="$HOME/repos/dsh-wk/.env" CHROME_PROFILE="$HOME/repos/dsh-wk/.env/pre-handover-chrome" \
  OUT="$HOME/dsh-parity-NEW" sh "$tools/pre-handover.sh" "$PWD/$tools"/scenarios/*.json
```

Use absolute scenario paths: the script changes into the tools directory. Seven scenarios are compact-width, frozen-long-session, link-hover, reference, settings-modal, sidebar-grip, terminal-content. Require `differing 0` plus a real walk in each. Comparison is shared shaped lines, not pixel equality. Keep screenshots and identify any visually unverified surfaces. The walk uses local port 3090 and may leave its own Host alive on failure.

Publication: shell has a Git function; use `command git fetch origin claude/inspiring-dirac-t3bb9n` and `command git merge --ff-only FETCH_HEAD` when a fast-forward is available; if already divergent, inspect and coordinate the merge instead of overwriting another session. Prescribed Python mechanism invokes `subprocess.run(["git","add","--", *explicit_paths], check=True)`, then `subprocess.run(["git","commit","-m",subject,"-m",body], check=True)` with hooks enabled. Verify a clean tree and run `command git push origin HEAD:refs/heads/claude/inspiring-dirac-t3bb9n`, then verify the remote SHA. Never open PRs, force-push, or edit `packages/client` oracle logic. No saved-state/cached-transcript first paint, no restart-persistent drafts, and no dropping agentation. Changes should be invisible except faster/lighter.

## Baselines

Times are median / p90 ms from spawn, release with agentation, fresh supervised Host per launch, ten per mode. RSS is client / descendant Host tree, each as median / p90 MiB. A dash means not measured by that run.

| SHA / workload | Mode | Process start | First frame | Input | Shell | Content | Client RSS | Host-tree RSS |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| ecaef2906 frozen | Cold | 224/240 | 766.5/828 | 3010/3091 | — | 3287/3392 | — | — |
| ecaef2906 frozen | Warm | 7.5/8 | 157/159 | 1745/1762 | — | 1983.5/1996 | — | — |
| ecaef2906 frozen | Update | 23.5/28 | 203.5/245 | 1790/1824 | — | 2064/2083 | — | — |
| 6a64c029a frozen | Cold | 223/239 | 786/830 | 3049/3336 | — | 3332.5/3620 | 94.6/94.8 | 351.7/353.3 |
| 6a64c029a frozen | Warm | 7/8 | 157.5/166 | 1769.5/1954 | — | 2009/2217 | 95.0/95.3 | 351.0/351.9 |
| 6a64c029a frozen | Update | 22.5/24 | 205/236 | 1822.5/1913 | — | 2099.5/2187 | 95.3/95.4 | 351.3/352.3 |
| 6a64c029a plugins | Cold | 223/235 | 747.5/767 | 3201/3432 | — | 3486.5/3723 | 111.9/111.9 | 416.9/421.0 |
| 6a64c029a plugins | Warm | 7/7 | 157/168 | 1867/1885 | — | 2128/2137 | 115.6/116.0 | 417.2/421.0 |
| 6a64c029a plugins | Update | 20.5/22 | 199.5/204 | 1907.5/1935 | — | 2181.5/2210 | 115.7/115.7 | 417.6/421.3 |
| 51da8fc6d frozen | Cold | 223/229 | 761.5/771 | 3001.5/3109 | — | 3284/3394 | 94.68/94.83 | 349.41/350.02 |
| 51da8fc6d frozen | Warm | 7/7 | 160.5/166 | 1749/1755 | — | 1990.5/2006 | 94.93/95.09 | 349.81/350.16 |
| 51da8fc6d frozen | Update | 21/22 | 198/204 | 1797.5/1809 | — | 2076.5/2082 | 95.05/95.31 | 349.13/349.67 |
| 51da8fc6d + shell patch frozen | Cold | 217.5/315 | 761/832 | 3157/3295 | 3401/3530 | 3455/3593 | 94.52/94.84 | 350.23/350.62 |
| 51da8fc6d + shell patch frozen | Warm | 6.5/8 | 165.5/190 | 1961.5/1985 | 2201.5/2227 | 2245/2282 | 95.03/95.20 | 349.91/350.67 |
| 51da8fc6d + shell patch frozen | Update | 21/22 | 202.5/210 | 2020/2048 | 2261/2301 | 2309/2345 | 95.09/95.33 | 350.20/350.72 |
| 51da8fc6d + shell patch plugins | Cold | 223/275 | 763/809 | 3254/3417 | 3491.5/3651 | 3548/3705 | 111.99/112.14 | 428.63/431.39 |
| 51da8fc6d + shell patch plugins | Warm | 7/7 | 164/171 | 2140.5/2282 | 2394/2482 | 2430.5/2526 | 115.61/115.88 | 427.66/429.45 |
| 51da8fc6d + shell patch plugins | Update | 21/22 | 206/215 | 2132/2236 | 2385.5/2481 | 2423.5/2522 | 115.71/115.97 | 425.15/427.73 |

| A/B block (n=10/build) | Clean first frame | Patch first frame | Clean input | Patch input | Clean content | Patch content |
|---|---:|---:|---:|---:|---:|---:|
| Clean then patch | 167/178 | 182/199 | 1923/1996 | 1986.5/2078 | 2226/2260 | 2245/2351 |
| Patch then clean | 168.5/198 | 183/200 | 1951/2077 | 1988.5/2006 | 2211/2335 | 2252.5/2270 |
| Both blocks (n=20/build) | 167/198 | 182/200 | 1923/2077 | 1987.5/2032 | 2226/2335 | 2252.5/2274 |

Pooled paired median differences: first frame +9 ms, input +51.5, content +18.5. Approximately 95% order-statistic intervals for paired medians: −4 to +23, −37 to +135, −42 to +82 ms, respectively. The interval from input to content was **shorter** with the patch (268 / 287 vs 281 / 339 ms). No timing regression beyond run-to-run noise established; if a new controlled run shows one, keep marking semantics fixed and separate Host readiness, composer construction, and present-observer work before attributing it.

Warm replay input / click-to-content: `ecaef2906` 1958/2086 vs 23.5/29; `51da8fc6d` 1913.5/1967 vs 32/47; shell patch 1951.5/2011 vs 32/47, plus shell 2180/2275. Each missed the 250 ms warm composer target; each passed the 300 ms click gate. Shell patch cohort cold p90 3651/3417/3705 (shell/input/content) failed all three limits. Evidence: `~/dsh-ecaef2906-{canonical,warm}.jsonl`, `~/dsh-6a64c029a-{canonical,cohort}.{jsonl,log}`, `~/dsh-51da8fc6d-{canonical,warm}.{jsonl,log}`, `~/dsh-shell-live-{canonical,cohort}.{jsonl,log}`, `~/dsh-shell-live-warm.jsonl`.

## Resume in this order

1. Read any final pushed-head JSONL summaries from the existing run; if incomplete, record what finished and rerun only what is missing on an idle machine. Do not reopen the resolved A/B without new evidence; if needed repeat alternating in both orders and record raw marks, including Host milestone timing if there is a repeatable delay. No cache shortcuts.
2. Restore a working parity environment. Determine why Chrome produces no renderer log with clean HEAD (navigation/served artifacts/runtime/startup timeout), then run flags-unset seven-scenario parity on the target build. Keep it separate from the timing run. Never change the oracle or lower the gate.
3. Standby gate after A/E pushes; fetch/poll about every 20 min while on duty and run supervised canonical frozen + plugin cohort with RSS and warm replay. Report exact SHA, deltas from preceding comparable SHA, and acceptance by mode. If needed report the first frozen table before plugins finish. Real sidebar and transcript require a fast Host; the pre-Host composer alone does not satisfy cold acceptance.
4. Not started: design and run a genuinely cold **session click** test against 605 ms; the launch-open mark isn't that test. Keep the running-app warm replay gate as a separate measurement.
5. Not started: build missing browser artifacts and validate plugin UI activation/interaction visually on the loaded cohort. Add one validated real hub widget/sidebar package and one hub tool-renderer/aggregator when feasible; record exact pins and compare a new named cohort rather than silently replacing the existing baseline.
