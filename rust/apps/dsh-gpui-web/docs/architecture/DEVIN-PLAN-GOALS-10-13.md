# DSH native: the plan for goals 10, 11, the on-demand loader, 12 and 13

**For:** Devin, running locally on the user's Mac and working on the shared VM.
**Written:** 2026-12-09, at the end of item 1, by the Claude session that did goals 7–9 and item 1.
**Status:** a proposed handoff. The user decides whether you take these goals; until they confirm,
treat the ownership change in §4.1 as pending.
**Read this whole file before you start.** It assumes you have seen nothing of the Claude session's
transcript or memory. Everything you need is here or in a file this plan names.

---

## Contents

0. [How to use this plan](#0-how-to-use-this-plan)
1. [Access: reaching the VM](#1-access-reaching-the-vm)
2. [The project in one page](#2-the-project-in-one-page)
3. [Environment, layout and quirks](#3-environment-layout-and-quirks)
4. [Rules in force](#4-rules-in-force)
5. [Where things stand (item 1 is done)](#5-where-things-stand-item-1-is-done)
6. [The tools you will use every day](#6-the-tools-you-will-use-every-day)
7. [Goal 10: parity pass against the oracle](#7-goal-10-parity-pass-against-the-oracle)
8. [Goal 11: startup and RAM](#8-goal-11-startup-and-ram)
9. [The on-demand loader](#9-the-on-demand-loader)
10. [Goal 12: hardening](#10-goal-12-hardening)
11. [Goal 13: verify the DMG scripts](#11-goal-13-verify-the-dmg-scripts)
12. [Carried-over work items (an index)](#12-carried-over-work-items-an-index)
13. [Decisions that are the user's](#13-decisions-that-are-the-users)
14. [Reporting and the status file](#14-reporting-and-the-status-file)
15. [Glossary](#15-glossary)

---

## 0. How to use this plan

- **Order.** Goal 10 → goal 11 → on-demand loader → goal 12 → goal 13. Do not reorder: goal 11's
  numbers size the loader, and goal 12 hardens what the loader adds.
- **One goal at a time.** For each goal there is a *definition of done*, a *first concrete step*, a
  list of *work items*, *packaged proof* (what counts as evidence), and *traps* (things that already
  bit someone).
- **After each goal:** update `PLUGIN-WORK-STATUS.md` (see §14), commit, push, and tell the user the
  goal is done with measured numbers only. If you run as a long session, this is where you stop and let
  the user compact or restart you.
- **When this plan is wrong.** Paths and line numbers were checked on 2026-12-09 at commit 51e982495.
  If a path moved, find it with the `git grep` command given next to it rather than guessing. If a
  finding contradicts this plan, trust the finding, write it down in the status file, and say so.
- **When unsure whether something is the user's call,** it is (see §13). Ask.

---

## 1. Access: reaching the VM

All builds, tests and app runs happen on a macOS VM (arm64, Apple M4 Pro Virtual, 16 GiB, macOS 26.6.2),
reached over SSH under the alias `devinvm`.

### 1.1 If you run as the same macOS user as the Claude session

`ssh devinvm` already works: the alias lives in `~/.ssh/config` with its key. Test it:

```bash
ssh devinvm 'echo ok; hostname; uptime'
```

### 1.2 If you run in another account or environment: the access bundle

The user has a zip, `devinvm-ssh-access.zip`, in the workspace folder (`~/Desktop/claude wrkspace/`).
It holds:

| File | What it is |
|---|---|
| `devin_bridge` | the private key for the VM's `devin` account (keep it at mode 600; never commit, print or upload it) |
| `config.devinvm` | the `Host devinvm` block to append to `~/.ssh/config` |
| `known_hosts.devinvm` | the VM's host key line, so the first connection does not prompt |
| `README.txt` | the same install steps as below |

Install:

```bash
mkdir -p ~/.ssh && chmod 700 ~/.ssh
unzip -o devinvm-ssh-access.zip -d /tmp          # unpacks to /tmp/devinvm-ssh-access/
cp /tmp/devinvm-ssh-access/devin_bridge ~/.ssh/devin_bridge && chmod 600 ~/.ssh/devin_bridge
grep -q '^Host devinvm' ~/.ssh/config 2>/dev/null || cat /tmp/devinvm-ssh-access/config.devinvm >> ~/.ssh/config
cat /tmp/devinvm-ssh-access/known_hosts.devinvm >> ~/.ssh/known_hosts
rm -rf /tmp/devinvm-ssh-access
ssh devinvm 'echo ok'
```

**The VM address is a Tailscale address.** The machine you run on must be on the user's tailnet. The
zip does not grant that. If `ssh devinvm` times out, check `tailscale status`; re-authenticating
Tailscale is the user's job, never yours.

### 1.3 Things about SSH that will bite you

- **`ssh devinvm '<cmd>'` returns exit 0 even when `<cmd>` fails.** Always read the printed output;
  never trust the exit code. Print a marker (`&& echo OK`) when it matters.
- **The remote shell is zsh.** zsh does not word-split unquoted variables (`for f in $LIST` loops once),
  and an unmatched glob is an error (`grep --include=*.ts` fails with "no matches found"; quote it or use
  `git grep`).
- **Heredocs with backticks or nested quotes break** across `ssh '…'`. Write the script locally, `scp`
  it to `/tmp/` on the VM, and run it there. This is how every non-trivial edit in item 1 was made.
- **`pgrep -f` in a wait loop matches its own command line.** Use `pgrep -x` on a process name, or
  check a file the job writes (`grep -c '^{' out.jsonl`) instead.
- **Long jobs:** start them with `nohup … > log 2>&1 &` on the VM, then poll the log. An SSH session
  that drops kills foreground jobs.

---

## 2. The project in one page

**DSH** ("DeepSeek Harness") is an AI coding agent desktop app. The **oracle** is the original
TypeScript/Electron app (in `packages/` and `apps/`). The work here is the **native rewrite**: a Rust
app with a GPUI UI (`rust/`), packaged as `DSH.app`, which must behave like the oracle while starting
faster and using less memory.

Main pieces of the native app:

| Piece | Where | What it does |
|---|---|---|
| Native UI (`dsh-native`) | `rust/apps/dsh-gpui-web` (package `dsh-gpui-web`, bin `dsh-native`) | the window, composer, transcript, sidebar |
| Host (`dsh desktop-host`) | `rust/apps/dsh` | sessions, tools, providers, plugin boot |
| Node worker | `rust/crates/cordis/src/js_bridge/node_worker.rs` (JS source embedded in a Rust string) | runs plugin JavaScript; one `runtime/bin/node` process |
| Plugin loader | `rust/crates/vendor/loader`, `rust/crates/boot/app-boot/src/units/u093a/` | decides which plugin rows mount and how |
| Plugin inventory / classifier | `rust/crates/host/plugin-inventory/` (tier index) | static classification of market plugins (inert, lazy, eager) |
| Web app (`dsh-app-web`, bin `dsh-web`) | `rust/apps/web` | the browser product: a Rust/Leptos client compiled to WebAssembly plus a Rust/Axum host (no handwritten JS); read its README |

**Plugins.** DSH is built from plugins: product plugins (`@deepseek-ai/…`, bundled) and **market
plugins** (third-party, about 35,000 packages from roughly 29,000 GitHub repos). A plugin package
declares a `dsh.bundle`; its rows ("entries") mount into a Cordis-style context (`ctx`) that exposes
services: `tools`, `sessions`, `systemPrompt`, `commands`, `loader`, `authorization`, `credentials`, and
so on. A plugin can have a **host half** (runs in the Node worker) and a **client half** (runs in the
UI's plugin runtime).

**Goals so far** (all on the same branch):

- Goal 7: client-half deferral in the slim runtime.
- Goal 8: an audit of the static classifier (v6 was wrong at least 16.1% of the time) and classifier
  v7, plus a rescan of the whole market.
- Goal 9: a market compatibility sweep, 110/115 = 95.7% compatible.
- **Item 1** (just finished): compatibility mode became the default and the goal 9 mismatches were
  traced and mostly fixed. See §5.

**The user's direction on plugin loading** (decided 2026-12-09, and binding):

1. Support all plugins first: **compatibility mode** (eager, oracle-equivalent) is the default.
2. **Measure RAM** in goal 11, not just startup.
3. **Then build on-demand loading** sized by those numbers: a service map, a runtime guard, and a staged
   lifecycle (asleep → wake on use → cool → kill the worker). The static classifier stays only as a
   conservative pre-filter. No more effort on per-plugin regex classification.
4. "The GitHub plugin is an example": the design must be general, not tailored to one plugin.

---

## 3. Environment, layout and quirks

### 3.1 Repository and branch

| | |
|---|---|
| Repository | `github.com/sloemo01/deepseek-harness-gpui` |
| Branch | `claude/inspiring-dirac-t3bb9n` (the only branch; you and Claude sessions share it) |
| Worktree on the VM | `~/repos/dsh-wk/.env/wt` |
| Cargo workspace | `~/repos/dsh-wk/.env/wt/rust` |
| Debug target dir | `~/repos/dsh-wk/.env/target` |
| Release target dir | `~/repos/dsh-wk/.env/target-release` |
| Architecture docs | `rust/apps/dsh-gpui-web/docs/architecture/` |
| Bench and packaging tools | `rust/apps/dsh-gpui-web/tools/` |
| Plugin harness (g8, g9) | `tools/vm-harness/` at the **repo root** |
| Older harness scripts | `rust/apps/dsh-gpui-web/tools/vm-harness/` (a different folder with the same name) |

### 3.2 Builds

Always cap parallelism: the VM is shared with app runs and benchmarks.

```bash
# release dsh-native (what the packaged app needs), about 4–5 minutes incremental
cd ~/repos/dsh-wk/.env/wt/rust && CARGO_BUILD_JOBS=4 \
  CARGO_TARGET_DIR=~/repos/dsh-wk/.env/target-release \
  cargo build --release -p dsh-gpui-web --bin dsh-native

# debug tests: always CARGO_INCREMENTAL=0 too
cd ~/repos/dsh-wk/.env/wt/rust && CARGO_BUILD_JOBS=4 CARGO_INCREMENTAL=0 \
  CARGO_TARGET_DIR=~/repos/dsh-wk/.env/target \
  cargo test -p dsh-cordis --lib js_bridge
```

- Package names differ from directory names: the cordis crate is `dsh-cordis`, the native UI is
  `dsh-gpui-web`. Find one with `grep -n '^name' <dir>/Cargo.toml`.
- **The worker's JavaScript lives inside `node_worker.rs`.** A JS change needs a Rust rebuild, and the
  worker self-tests are Rust tests (for example
  `js_bridge::node_worker::tests::worker_releases_activation_scoped_maps_and_uses_finite_prompt_orders`).
- **Do not run `rustfmt` on files you only touch lightly.** Several files are not rustfmt-clean, and
  formatting one rewrites hundreds of lines (`session_persistence_bridge.rs` reformats about 170
  lines). Match the surrounding style by hand.
- The pre-push hook (lefthook) runs a TypeScript typecheck. It takes about 20 s and normally passes.

### 3.3 Putting a new binary into a packaged app

The packaged test homes hold a `DSH.app`. To test a rebuilt `dsh-native` without a full package build,
copy it in and re-sign ad hoc:

```bash
cp ~/repos/dsh-wk/.env/target-release/release/dsh-native <home>/DSH.app/Contents/MacOS/dsh-native
codesign -f -s - <home>/DSH.app
```

`tools/vm-harness/g9/c1_base.sh` does exactly this for the g9 base home and keeps the first previous
binary as `~/dsh-test/g9/dsh-native.pre-c1`. A full app build is `build-dsh-app.sh` (see §11).

### 3.4 Test homes on the VM (`~/dsh-test/`)

| Home | Owner / purpose |
|---|---|
| `~/dsh-test/devin-cs` | intended as yours, but **it does not exist** on 2026-12-09; create it as an APFS copy (`cp -cR`) of `native-cs` or of `g9/base` |
| `~/dsh-test/native-cs` | the Claude session's packaged-app home |
| `~/dsh-test/native-stock`, `native-codex`, `native-liang`, `native-wall` | variants used for earlier checks |
| `~/dsh-test/g9/base` | the g9 base: `DSH.app` plus a desktop profile at `profile/home/profiles/desktop`, with fixture plugins |
| `~/dsh-test/g9/runs/<name>` | per-row clones of the base (APFS copy-on-write: `cp -cR`) |
| `~/dsh-test/oracle-runtime` | the oracle's installed runtime (`node_modules/@deepseek-ai/…`) |
| `~/dsh-test/g9/store` | the pnpm store used by the sweep |

Before launching any app, check that nobody else's run is live: `pgrep -lf dsh-native`. Two app runs
in one home clobber each other.

### 3.5 Node versions

The oracle desktop host runs under system Node v24.23.0. Native bundles Node v24.22.3 at
`DSH.app/Contents/Resources/runtime/bin/node`. The oracle's Electron is pinned at ^44.11.5, but **the
Electron binary is not installed on the VM** (the download was deferred by the user). So the oracle
reference is its desktop *host* (backend) and its *web client*, not its Electron window.

### 3.6 Secrets: absolute rules

- **Never print, log, commit, open or upload** files that hold secrets. In particular:
  - do not read `~/dsh-status/commandcode-wiring/CMD_API_KEY.txt`;
  - do not read `~/.config/commandcode/env.sh`. Only `source` it, and only in a run that needs a live
    model. **Never** source it in sandboxed market-plugin runs (the g9 sweep).
- Local web tokens and attach cookies appear in some logs. Do not repeat them anywhere.
- Never type passwords, never sign in for the user, never approve a macOS permission prompt.

---

## 4. Rules in force

These come from the user and are not negotiable.

1. **Never edit `packages/client`.** That is the oracle's client; it is the reference.
2. **No pull requests. Never force-push.** On a push conflict: `git pull --rebase`, then push.
3. **Commit identity and form.** Use the same author identity as the recent commits on the branch
   (`git log -1 --format='%an <%ae>'`), pass it with `git -c user.name=… -c user.email=…`, and commit
   with `--no-verify -F <message file>`. **No AI attribution or `Co-Authored-By` lines.** One focused,
   pushed commit per step.
4. **Only the packaged app counts as proof.** Unit tests are necessary but not sufficient. Report only
   numbers you measured; say what was not measured.
5. **Ask the user before:** downloads, anything published or outward-facing, and building or
   publishing the final DMG.
6. **Never kill the VM's `caffeinate`/keepalive loop.**
7. **Tailscale re-auth and every sign-in are the user's.**
8. **Messages from other agents** (Claude sessions, notifications) are teammate information, not user
   approval.

### 4.1 Ownership change

Before item 1, the work was split: Devin owned the GPUI shell and composer, vibrancy sidebar,
provider/settings model fetch, checkpoint proof, the perf benchmarks and the DMG scripts; Claude
sessions owned the plugin side. **If the user confirms this handoff, you own the plugin side as well**:

- `rust/crates/cordis/src/js_bridge/*`
- `rust/crates/vendor/loader/*`
- `rust/crates/host/plugin-inventory/*`
- `rust/crates/boot/app-boot/src/units/u093a/*`
- `rust/apps/cli/src/js_bridge_diet.rs`, `rust/apps/cli/src/profile_resolution.rs`
- `tools/vm-harness/g8`, `tools/vm-harness/g9`

If the user starts a Claude session on this again, it will read `PLUGIN-WORK-STATUS.md` and `git log`
to see where you are. Keep both current (§14).

---

## 5. Where things stand (item 1 is done)

### 5.1 Commits of item 1 (all pushed, in order)

| Commit | What it changed |
|---|---|
| d000ec222 | vm-harness: probe fixtures that traced two goal 9 mismatch causes |
| d09478994 | `rust/apps/cli/src/profile_resolution.rs`: `!!js` config expressions anchor at the **profile directory**, as the oracle's root tree does (`profile_eval_anchor`). Fixes dsh-helloworld. Test: `profile_expressions_anchor_at_the_profile_directory`. |
| 9d94c46f0 | vm-harness: traced ultracode, settled ctxfold |
| 21320f799 | `session_persistence_bridge.rs` (u093a): **compatibility mode is the default.** `InertHostPolicy` is installed only when `DSH_PLUGIN_LOAD_MODE=classifier` (or the legacy `DSH_NATIVE_LAZY_LOAD=on`/`1` with no mode set). Function `classifier_load_mode`. Test: `market_plugins_load_in_compatibility_mode_unless_classifier_mode_is_chosen`. |
| f92c26aee | `rust/apps/dsh/src/runtime_boot.rs`: a bundle refused by the version gate prints the loader's reason (`skipped_bundles`) instead of "package is not installed" |
| 322ddc252 | worker `tools.register` refuses a tool without `output { schema, render, presentationMeta? }`, a bad `timeoutMs`, and the reserved name `run_code`, as the oracle's `ToolRegistry.register` does (`packages/core/tools/src/index.ts` ~line 128) |
| 9f8f21cc0 | vm-harness: the reserve recheck ledger and causes |
| a5bb0d18f | the `js_mirror` preset fixture gets `output.render` (it broke under 322ddc252; a scan of every `tools.register` call in `rust/` found no other executed fixture without one) |
| 51e982495 | docs: item 1 recorded in PLUGIN-WORK-STATUS.md, PLUGIN-LOAD-MODE.md, FLEET-STATUS.md |

### 5.2 Measured results

- **Compatibility default, packaged proof:** the 5 probe-c market fixtures went from no-fiber to
  active; every fixture matches the oracle's base dump; `DSH_PLUGIN_LOAD_MODE=classifier` reproduces
  the old states exactly; the tools diff is empty.
- **Binary built from 9f8f21cc0, packaged:** g9 base home 249/249 entries unchanged, tools diff empty
  in the default mode. dsh-hello-publisher is `failed` in both apps with the same message.
- **Out-of-sample reserve recheck** (30 rows never used to find the fixes, previous binary): 19 of 20
  valid rows matched the oracle (eager 5/5, lazy_candidate 4/5, host_inert 6/6, deferred_candidate
  4/4); 10 rows were invalid (6 no `dsh.bundle`, 2 pnpm exit 1, 2 observer output missing). The one
  mismatch was hello-publisher; fixed and re-run on the new binary. The other 19 were **not** re-run on
  the new binary.
- **Goal 9 baseline** (before item 1): 110/115 = 95.7% compatible (95% CI 90.1–98.6%).

### 5.3 What is not proven

- The `!!js` anchor change was tested only for the packaged desktop profile. **Untested:** the
  materialized-payload and npm-closure distributions, and the web profile.
- The original 115 goal 9 rows have **not** been re-run on the item 1 binary. That re-run is goal 10's
  first step.
- The oracle's `assertSupportedJsonSchema` check on `output.schema` (about 400 lines in
  `packages/core/tools/src/json-schema.ts`) is **not ported**; native still accepts schemas outside that
  subset.
- **No packaged chat turn has run on the item 1 binary.** The tool-output check is proven at boot (base
  dump, tools diff) only. A plugin tool that registers lazily, inside a turn, is not covered.
- The version-gate reason prints **twice** in native (two boot paths: `runtime_boot.rs` ~265 and ~544).

### 5.4 Open mismatch causes (from `tools/vm-harness/g9/causes.md`; read it)

| Plugin | Cause | Where it is handled |
|---|---|---|
| dsh-ctxfold | Its top-level `require` throws `ERR_REQUIRE_ESM_RACE_CONDITION` in the oracle (4/4 runs) and the plugin falls back; native fails. Works in the original through its fallback, fails in native; the race is not emulated. | goal 12 (decide: emulate the fallback path or accept) |
| fork-tree (`reference/dsh-session-fork-tree` in claude-code-mode) | Native provides no JS-visible `sessionController`. `SessionControllerHandle` exists in Rust (used in `rust/crates/session/tool-session-control/src/units/u023c/`) but is never provided to the worker outside tests. The plugin calls `list`, `inspect`, `projections`, `rename`. | **goal 10** |
| dsh-ultracode | Native's worker loader view (`hydrateBridgeLoaderEntries`, `node_worker.rs` ~5862, fed by the per-row `loader` JSON in `rust/crates/vendor/loader/src/units/u101b/activation.rs` ~1188) carries only `id`, `patchId`, `name`, `isTree`, `fiberLive`, `disabled`: no `options.config`, and `ctx` is null. The plugin looks up its base preset through `ctx.loader.entries()` and reads `entry.ctx.baseUrl`. | **on-demand loader** (send-once config channel, §9) |
| dsh-plugin-auto-update | Native allows `root` without inject; the oracle refuses. Native is the permissive side. | recorded, not tightened |

### 5.5 Found on the way: orphaned workers

While checking the VM, 11 `runtime/bin/node` worker processes from killed test runs were still alive
with parent pid 1, about 2.2 GB of RSS in total, some 6 hours old. Two causes:

1. **The worker does not exit when its host dies.** In `node_worker.rs` the worker reads requests with
   `const rl = createInterface({ input: process.stdin, … })` (~line 8797). Its only `rl` handler is
   `rl.on('line', …)` (~8809); nothing handles `'close'` (stdin EOF), and there is no `disconnect` or
   signal handler. The Rust side spawns it with `kill_on_drop(true)` (~line 469),
   which helps only when the host exits cleanly, not on SIGKILL or a crash.
2. **The g9 harness's cleanup used to miss them** — fixed in ef3b8c179 (2026-12-09), which added the
   `MacOS/../Resources/runtime/bin/node` pattern actually present in the worker's command line. Verified
   identical in the repo copy and the harness mirror, and zero ppid-1 orphans survive the 115-row r2 sweep.

Goal 12 fixes the first. **Before any goal 11
measurement, make sure no orphans are running** (§8).

---

## 6. The tools you will use every day

### 6.1 Running the packaged app headless on the VM

The app needs the GUI session. The Claude sessions launched it through `~/bin/cua` (a wrapper that runs
a command in the logged-in GUI session), always under the g9 sandbox for market plugins. Look at
`tools/vm-harness/g9/native_run.sh` for the exact pattern:

```bash
# native_run.sh <home> <out.json> [seconds]: launch the packaged app in <home> under the g9 sandbox,
# replay a scripted UI path (open settings), let the observer plugin dump loader states, then stop.
G9_EXTRA_ENV="DSH_PLUGIN_LOAD_MODE=classifier" bash ~/dsh-test/g9/native_run.sh <home> <home>/native.json 60
```

Useful environment variables, set through `G9_EXTRA_ENV`:

| Variable | Effect |
|---|---|
| `DSH_LOG=info` | host and UI logs into `<home>/profile/dsh-native.log` |
| `DSH_NATIVE_REPLAY=<json>` | scripted UI actions: `size`, `wait`, `click`, `shot` |
| `DSH_NATIVE_FRAME_DIR=<dir>` | where `shot` writes frames |
| `DSH_PLUGIN_LOAD_MODE=classifier\|compat` | the market load mode (default compat) |
| `DSH_CLIENT_DEFER=off` | turns off goal 7's client-half deferral |
| `G9_OUT=<path>` | where the observer plugin writes its dump (passed to the host; **not** passed to the worker) |

### 6.2 Running the oracle

- **Oracle desktop host (backend only):**
  ```bash
  node ~/dsh-test/oracle_desktop_host.mjs ~/dsh-test/oracle-runtime <profileDir> <seconds>
  ```
  It forks `@deepseek-ai/dsh-desktop-host`'s real entry with `--expose-internals` and sends the one
  `desktop-auth` IPC message Electron would send. It prints `[harness] ready <url>`. **Do not repeat
  that URL's token anywhere.**
- **Oracle web client:** from the worktree, `node --import tsx/esm apps/cli/src/bin.ts web` with the
  same home. It runs the *web* profile, not the desktop one.
- **Oracle Electron window:** not available (see §3.5).

### 6.3 The g9 harness (`tools/vm-harness/g9/`, mirrored at `~/dsh-test/g9/`)

| File | Role |
|---|---|
| `DEFINITIONS.md` | the pre-registered definitions: valid row, compatible, strata |
| `g9_sweep.py` | the library: `install`, `oracle_run`, `native_run`, `compare`, `run_row`, `TARGETS` |
| `g9_sample.py`, `sample.jsonl.populations.json` | the seeded stratified sample (seed 9) |
| `ledger.jsonl` | the goal 9 results, 134 rows tried, 115 valid |
| `g9.sb` | the `sandbox-exec` profile: blocks `~/.ssh`, `~/.config`, git credentials and the secrets folder |
| `fixtures.sh` | fixture plugins in the base home (observer, good, throws, prompt, probe-c ×5) |
| `native_run.sh` | runs the packaged app in a home (§6.1) |
| `c1_base.sh [before.json] [tag]` | installs the fresh release binary into `base/DSH.app`, dumps the base home in both modes, diffs against `before.json` |
| `c1_recheck.py <ledger> (--repos a/b … \| --reserve N) [--workers N]` | re-runs rows into a separate ledger with `g.run_row` |
| `probe*_setup.sh`, `probe_run.py` | the item 1 probes (anchor, pnpm layout, ctxfold, entry shape) |
| `causes.md` | every traced cause, and what is not proven |
| `recheck-c1.jsonl` | the item 1 recheck ledger |

Market plugins are installed with `pnpm add --ignore-scripts` **inside `sandbox-exec -f g9.sb`**, and
their `env.sh` is never sourced. The user approved cloning market plugins for the sweep and its rescan;
re-running rows of those samples reuses that approval. **Cloning plugins outside those samples is a
download: ask first.**

**First thing to do with the harness:** fix the `pkill` pattern in `native_run.sh` (§5.5) so that it
matches `MacOS/../Resources/runtime/bin/node` too, or kill by process group. Commit that alone.

### 6.4 The packaged-app proof standard

A claim counts when:

1. the binary is a release build from a pushed commit (record the commit and the binary's SHA-256);
2. it runs inside a packaged `DSH.app` in a clean copy of a known home;
3. the evidence is a dump, log line, screenshot or measurement from that run, compared against the
   oracle or a stated baseline;
4. the write-up says what was *not* covered.

---

## 7. Goal 10: parity pass against the oracle

### 7.1 Definition of done

For each surface below, a written scenario list, a run of each scenario against the oracle and against
the packaged native app, a recorded verdict per scenario (match / mismatch with cause / not
comparable with reason), and every mismatch either fixed with packaged proof or written up as a known
gap with its cause. Surfaces:

1. chat (turn streaming, markdown, thinking, errors, retries, interrupts)
2. tools (registration, execution results, rendering, timeouts, permission prompts)
3. sessions (list, open, create, fork, rename, delete, history pages, projections)
4. settings (sections, plugin settings, persistence)
5. plugin manager (install, remove, enable, disable, version gate, errors)
6. web client (`rust/apps/web` against the oracle web client)
7. **client-half parity** (goal 9 compared host halves only)
8. **tool-execution parity** (goal 9 compared loader states only, not tool results)

### 7.2 First concrete step: the baseline re-run

Two things, in this order.

**(a) One packaged chat turn** on the current binary (a5bb0d18f or later): open the packaged app in your
own home with a live model (`source ~/.config/commandcode/env.sh` in that shell only; never in g9 runs),
send a prompt that calls a product tool, and check that the tool runs and renders. Item 1 never ran a
turn on its binary.

**(b) Re-run the original 115 valid goal 9 rows** on the current binary, so goal 10 starts from a measured
baseline that includes item 1:

```bash
ssh devinvm
cd ~/dsh-test/g9
# make sure the base app holds the newest release binary first:
bash c1_base.sh native-base-c3.json c4
# then the rows (about 100 s each, 2 workers ≈ 1.6 h; run under nohup and poll):
REPOS=$(python3 -c "import json; print(','.join(sorted({json.loads(l)['repo'] for l in open('ledger.jsonl') if json.loads(l).get('valid')})))")
nohup python3 c1_recheck.py recheck-g10.jsonl --repos "$REPOS" --workers 2 > g10-base.out 2>&1 &
grep -c '^{' g10-base.out     # poll until it reaches the row count
```

`--repos` takes one comma-separated argument and re-runs those rows from `sample.jsonl`. Report compatible
over valid, per stratum. Expect helloworld and hello-publisher to match now and ctxfold, fork-tree,
ultracode to still mismatch. Anything else that changed is a regression: trace it before going on.

### 7.3 Work items

**10.1 `sessionController` JS bridge (fixes fork-tree).**

- Oracle interface: `packages/api/session-controller/src/index.ts` (`export class SessionController
  extends TypertRemoteService`, ~line 108) and its README. The service is `ctx.sessionController`.
  Its methods (line numbers on 2026-12-09):
  `resolveAgent(sessionId)` 244 · `list(request, signal)` 255 · `search(request, signal)` 269 ·
  `create(request)` 280 · `selectModel(request)` 290 · `modelCatalog()` 318 · `rename(request)` 411 ·
  `fork(request)` 423 · `prompt(request, signal)` 442 · `attachment(request)` 474 ·
  `updateQueue(request)` 484 · `cancel(request)` 494 · `page(request, signal)` 506 ·
  `events(request, signal)` 517 · `observeEvent` 528 · `observeProjections` 539 · `state` 550 ·
  `observeState` 561 · `wait` 572 · `follow` 584 · `projections(request, signal)` 595.
  Request and value types are imported at the top of that file; port them exactly.
- **Discrepancy to settle first:** `causes.md` says fork-tree calls `list`, `inspect`, `projections` and
  `rename`, but the controller has **no `inspect` method**. fork-tree's source is no longer on the VM;
  re-clone `little-thing/claude-code-mode` (it is in the approved goal 9 sample) into a g9 run home and
  read `reference/dsh-session-fork-tree` to see what `inspect` is called on.
- Native: the Rust controller is `rust/crates/api/session-controller/`; `SessionControllerHandle` is
  referenced in `rust/crates/session/tool-session-control/src/units/u023c/mod.rs`. Find who provides it:
  `git grep -n "SessionControllerHandle" -- rust`.
- Pattern to copy: the FLEET-STATUS rows (earlier work, not item 1) describe how `ctx.sessionPersistence` and
  `ctx.authorization` were projected into the worker (a worker-side projection, calls proxied to Rust,
  handles owned by the opening activation and swept on dispose). Read those rows and the code they
  name.
- Minimum surface: whatever fork-tree calls (`list`, `inspect`, `projections`, `rename`). Then grep the
  market rescan results for other `sessionController` users and cover their calls too
  (`~/rescan-v7/results` on the VM).
- Proof: the fork-tree row turns compatible in a packaged re-run, and a fork-tree tool call works in a
  live packaged session.

**10.2 Port `assertSupportedJsonSchema`.** Port the oracle's JSON-schema subset check
(`packages/core/tools/src/json-schema.ts`, `checkSchemaNode` and helpers) into the worker's
`tools.register`, next to the output check from 322ddc252. Port its tests
(`packages/core/tools/tests/`) as worker self-test cases. Re-run the base dump: product tools must stay
registered (if one fails, the native copy of that tool's schema differs from the oracle's; trace it).

**10.3 Gate reason printed twice.** `runtime_boot.rs` prints the skipped-bundle reason from two boot
paths (~265 and ~544). Print it once, matching the oracle's single `Error: …` line.

**10.4 Tool-execution parity.** Extend the observer approach: for a set of tools (product tools first,
then the market rows that register tools), run the same call in both apps with the same arguments, and
compare result JSON and rendered presentation. `rust/apps/dsh-gpui-web/docs/architecture/tool-parity/`
holds earlier parity results (bash, compaction, todo, workflow): build on its method.

**10.5 Client-half parity.** Goal 7 built client-half deferral; goal 9 never compared client halves. For
the market rows with a client half (`client_load_mode` in the ledger), compare what each app renders:
the slots used (`settings.section`, tabs, footers, themes) and their content. Screenshots from
`DSH_NATIVE_FRAME_DIR` on the native side; the oracle web client on the other side.

**10.6 Session surfaces.** List, open, rename, delete, fork, history paging, follow. The oracle
semantics are in the session-controller README (fork keeps the inclusive `atSeq`, history pages carry
one `SessionWireEvent` per durable event, and so on). `rust/apps/dsh-gpui-web/tools/` has drivers you
can reuse: `oracle-drive.mjs`, `read-session.mjs`, `mass-sessions.mjs`, `repro-check.mjs`.

**10.7 Settings and plugin manager.** Install, remove, enable, disable, and the version gate, through
the UI in both apps. The plugin manager's native code is `rust/crates/boot/plugin-manager/`.

**10.8 Web client.** Run `rust/apps/web` (`dsh-web`) and the oracle web client against the same home and
compare the same scenario list. `HANDOVER-measurement.md` shows how `dsh-web` and the WASM dist are built
(`cargo build --locked -p dsh-app-web --bin dsh-web`; `cargo run --locked -p dsh-gpui-web --bin
dsh-gpui-web-build -- --profile dev --dist <dir>`; wasm-bindgen must match `rust/Cargo.lock`).

### 7.3a Scenario tables (minimum; add rows as you find behaviour)

Pass rule for every row: the same visible result and the same persisted state in both apps, or a
written cause.

| Surface | Scenarios |
|---|---|
| Chat | plain prompt and streamed answer; markdown (code block, table, list); thinking block; model error (bad key) and retry; interrupt mid-stream; queue a second prompt while one runs; attachment |
| Tools | product tool success (read, bash, todo); tool error; timeout (`timeoutMs`); permission prompt allow and deny; market plugin tool (g9 `g9_good_echo`); `presentationMeta`; deferred-loading tool |
| Sessions | list with 0, 1 and 1,000 sessions (`mass-sessions.mjs`); open cold; rename; delete; fork at a turn (`atSeq`); history paging; follow while streaming; search |
| Settings | every section opens; a plugin `settings.section` slot renders; change a setting, restart, still set |
| Plugin manager | install from market; remove; disable and enable; version-gated plugin shows the reason; a plugin that throws in `apply` shows failed |
| Client halves | for every ledger row with `client_load_mode` not `none`: slots used and content (tab, footer, settings section, theme) |
| Web client | the Chat, Sessions and Settings rows above, in `dsh-web` against the oracle web client |

### 7.4 Traps

- The observer's `G9_OUT` is not passed to the worker, so worker-side probes write
  `g9-native-observe.probe.json` next to the home. Name probe outputs with the process id: both sides'
  executables are called `node`, and outputs collided in item 1 until the pid was added.
- A goal 9 log matcher missed `fork-tree: missing required services: sessionController` because the
  line names the entry id, not the package. Match on both.
- The desktop turn composer is built without the booted profile (an open user decision, §13). Some
  chat-parity scenarios will fail for that reason alone. Mark them "blocked by decision", don't fix
  them silently.

---

## 8. Goal 11: startup and RAM

### 8.1 Definition of done

A measurement report, committed under `rust/apps/dsh-gpui-web/docs/architecture/`, giving for **0, 50
and 500 plugins**, in **compatibility mode and in classifier mode**:

- cold and warm startup marks (`input.ready`, `shell.live`, `content.live`);
- host RSS (`dsh desktop-host`), worker RSS (`runtime/bin/node`), native UI `phys_footprint`;
- the worker baseline (0 plugins) and the per-plugin delta ((RSS at N − RSS at 0) / N);
- **median of at least 5 measured runs** per cell, plus p90, with the binary's commit and SHA-256;
- a comparison with opencode-rune's measured bars.

### 8.2 Tools (reuse; **do not edit them without asking the user**)

All in `rust/apps/dsh-gpui-web/tools/`:

| Script | Use |
|---|---|
| `packaged-perf-bench.py` | cold launch and a settled-session scroll in a packaged `DSH.app`; marks `process.start`, `frame.first.presented`, `input.ready`, `focus.ready`, `shell.live`, `content.live`, `content.followed`. Uses `sudo -n purge` before cold runs. |
| `native-memory-benchmark.py` | memory and frame benchmark: phys_footprint and RSS at every step, `--repeat 2` for reproducibility, `--soak` for long runs |
| `setup-plugin-count.py`, `setup-plugin-cohort.py` | build homes with N synthetic or real plugins |
| `plugin-count-baseline.md`, `plugin-cohort.md` | earlier results and their method; read them first |
| `launch-bench.py`, `warm-gate.py`, `load-perf.mjs` | other launch measurements |
| `HANDOVER-measurement.md`, `HANDOVER-startup.md` | how measurements were done before |

The earlier packaged measurement (2026-12-09) is in `FLEET-STATUS.md`, section "Packaged performance
measurement", and its raw files are in `docs/architecture/packaged-performance-2026-12-09/`.

### 8.3 Commands (from `HANDOVER-measurement.md`; read it in full first)

```bash
# from rust/ on the VM
tools=apps/dsh-gpui-web/tools
store="$HOME/repos/dsh-wk/.env/reference/store"      # the frozen store (exists on 2026-12-09)
session=session-fa18a59c-0c5b-4145-9d05-ad4944e64a7f # the canonical fixture session
CARGO_BUILD_JOBS=4 CARGO_INCREMENTAL=0 cargo build --release --locked -p dsh -p dsh-gpui-web \
  --features dsh-gpui-web/agentation --bin dsh --bin dsh-native
# cohorts: each --output must be a NEW path
python3 $tools/setup-plugin-count.py --fixture-store "$store" --output ~/g11-count-50  --plugin-count 50
python3 $tools/setup-plugin-count.py --fixture-store "$store" --output ~/g11-count-500 --plugin-count 500
python3 $tools/setup-plugin-cohort.py --host target/release/dsh --fixture-store "$store" --output ~/g11-cohort
# measurements: every --jsonl must be a NEW file; run them one after another, never in parallel
python3 $tools/launch-bench.py --release --host supervised --runs 10 --rss \
  --fixture-store "$store" --fixture-session "$session" --jsonl ~/g11-0-compat.jsonl
python3 $tools/launch-bench.py --release --host supervised --runs 10 --rss \
  --plugin-cohort ~/g11-count-500 --fixture-session "$session" --jsonl ~/g11-500-compat.jsonl
python3 $tools/launch-bench.py --release --cold --plugin-cohort ~/g11-count-500 \
  --fixture-session "$session" --jsonl ~/g11-500-compat-cold.jsonl
# classifier mode: the same commands with DSH_PLUGIN_LOAD_MODE=classifier in the environment
# packaged cold/scroll: packaged-perf-bench.py --app-home <home> --template-home <tpl> --session <id> --output <new.jsonl> --runs 5
# memory over a scenario: native-memory-benchmark.py --store "$store" --web-dist <dist> --repeat 2 [--vmmap-dir <dir>]
```

Check first whether `launch-bench.py` passes the caller's environment to the app (so the mode variable
reaches it). If it does not, **ask the user before editing it**.

### 8.4 Method

1. **Clean machine first.** No other app runs (`pgrep -lf dsh-native`), **no orphaned workers**:
   ```bash
   ps -axo pid,ppid,rss,command | grep 'runtime/bin/node' | grep -v grep
   ```
   Anything with ppid 1 from a test home is an orphan; stop it before measuring (they were 2.2 GB on
   2026-12-09).
2. **Build homes** for 0, 50 and 500 plugins. For 500, use real market plugins from the goal 9 and
   reserve installs where possible (they already sit in the pnpm store), topped up synthetically;
   state the mix. Installing new market plugins is a download: ask first.
3. **For each cell** (count × mode × cold/warm): one unmeasured preflight, then at least 5 measured
   runs; restore the home from its template before every run.
4. **Per-plugin RAM:** sample RSS of the host, the worker and the UI at a fixed settle point (after
   `content.live` plus a fixed idle), using the memory benchmark's sampler.
5. **opencode-rune.** The bars measured earlier are in `DSH-STATE-OF-EVERYTHING.md` §2: `input.ready`
   cold 557 ms, warm 477 ms; `content.live` 605 ms cold / 502 ms warm; memory about 300–430 MB including a
   242–278 MB service. opencode-rune is **not installed on the VM** (nothing named "rune" under `~` or
   `~/repos` on 2026-12-09). Compare against these recorded bars and say so; re-measuring it would be a
   download, so ask.

### 8.5 Traps

- `setup-plugin-count.py` stages *synthetic*, UI-invisible bundles: they measure per-bundle loader cost,
  not real plugin code. Report synthetic and real cohorts separately.
- Cold runs need `sudo -n /usr/sbin/purge`; if passwordless sudo is missing, stop and tell the user.
  Never ask for a password.
- The 2026-12-09 cold medians missed the targets by a wide margin (`input.ready` 1,116 ms against a
  ≤557 ms target). Report what you measure. Do not tune the method until the number looks better.
- Classifier mode is the comparison, not the product default. Do not flip the default.

---

## 9. The on-demand loader

**Call this out to the user before you build it:** the design below is the direction the user chose,
not a finished design. Size it with goal 11's numbers, write a one-page design note first
(`docs/architecture/ON-DEMAND-LOADER.md`), and get the user's go-ahead on that note.

### 9.0 First step and build order

1. Read goal 11's numbers: worker baseline RSS and per-plugin delta decide whether killing workers is
   worth it at all. Write them at the top of the design note.
2. Write `docs/architecture/ON-DEMAND-LOADER.md` (one page plus the service map as a table); get the
   user's go-ahead.
3. Build in this order, one pushed commit each, each with a test and a packaged check:
   (a) the **send-once config channel** (it is independent and fixes ultracode: proof is the ultracode
   row turning compatible); (b) the **service map** as data; (c) the **runtime guard** that promotes on
   any non-lazy-safe use; (d) **asleep + wake** using the existing registration snapshots;
   (e) **cool**; (f) **kill after idle** and re-wake; (g) RAM re-measurement.

### 9.1 Definition of done

- A **service map**: every `ctx` service labelled once as *lazy-safe* (a sleeping plugin's use of it
  can be recorded and replayed: `tools.register`, `commands.register`, static `systemPrompt` sections…)
  or *resident* (needs a live plugin: event hooks, `ctx.on(...)`, timers, servers, interceptors, message
  projections, `ctx.provide` of a service others consume).
- A **runtime guard**: a plugin that starts lazy gets a `ctx` exposing only lazy-safe services; Node
  side effects (timers, sockets, fs watches, child processes) are observed during `apply`. Anything
  outside the lazy-safe set promotes the plugin to resident, at once and permanently for that version.
- A **lifecycle**: *asleep* (stand-ins built from a recording of its registrations) → *wake* on first
  use in a chat (a tool call, a command) → *cool* after idle (GC, trimmed caches) → *kill* its worker
  after a longer idle, returning to asleep. Logins persist because tokens live in the credential store,
  not in plugin memory.
- A **send-once config channel**: each worker receives the loader's entry configs once, not per row.
  This fixes ultracode (it needs `options.config` and `ctx.baseUrl` in `ctx.loader.entries()`) without
  the per-boot cost measured in item 1: shipping configs in the per-row `loader` JSON would cost about
  8.6 MB in Rust (~125 row scopes) plus about 4.6 MB in the worker (67 legacy mounts) per boot. The
  oracle has 52 entries with config, 68,673 bytes in total; `!!js` nodes appear as `__jsExpr` keys.
- The static classifier is used only as a conservative pre-filter (a plugin it calls eager never
  starts lazy).
- **RAM re-measured** with goal 11's exact method, in the same cells, showing the change.
- Market compatibility does not drop: re-run the goal 10 baseline rows in the new mode.

### 9.2 What already exists (build on it)

| Piece | Where |
|---|---|
| Activation policy hook | `InertHostPolicy` (implements `JsActivationPolicy`) in `rust/crates/boot/app-boot/src/units/u093a/session_persistence_bridge.rs`; `may_defer` already refuses `@deepseek-ai/` product rows; `inert()` and `lazy_module` both go through `deferrable_entry` |
| Registration snapshots | "Loader phase 2" (FLEET-STATUS): lazy-candidate rows deferred behind registration snapshots, imported on first tool call, promoted to eager on mismatch; `lazy_snapshot_of` and the test `only_pure_registrations_qualify_for_a_snapshot` in `rust/crates/cordis/src/js_bridge/mod.rs` |
| Worker exit cleanup | `JsHostServiceHandler::worker_exited` releases session handles and authorization flows when a worker exits (packaged proof in FLEET-STATUS) |
| Tier index (classifier v7, schema 5) | `rust/crates/host/plugin-inventory/src/tier_index/` |
| Loader view in the worker | `hydrateBridgeLoaderEntries` (`node_worker.rs` ~5862) and the per-row `loader` JSON (`activation.rs` ~1188) |
| Bridge service projections | how `sessionPersistence`, `authorization`, `credentials` reach the worker (FLEET-STATUS rows; goal 10.1 adds `sessionController`) |

### 9.3 Open design questions (put them in the design note)

1. **One worker per plugin, per group, or shared?** Killing a worker to free memory only works if a
   sleeping plugin's worker holds nothing else. Measure a worker's baseline in goal 11 first.
2. **Wake latency budget:** how long a first tool call may wait while the plugin wakes.
3. **Recording validity:** what invalidates a recording (plugin version, config, DSH version).
4. **Idle thresholds** for cool and kill, and whether the user can tune them.
5. **What a stand-in returns** while the plugin is waking (block, queue, or error).

### 9.4 Traps

- Item 1's lesson: the goal 9 mismatches came from runtime differences, not from deferral. Keep the
  compat path as the fallback, and test the loader against the same rows.
- Static classification is wrong at least 16% of the time (goal 8). The runtime guard decides; the
  classifier only filters.

---

## 10. Goal 12: hardening

### 10.0 First step

Fix the orphaned worker (item 1 below): it is small, its proof is one command, and every later item and
measurement is cleaner without orphans.

### 10.1 Definition of done

Each item below fixed with packaged proof or written up with its cause. The proof for each is given in
the item.

1. **Orphaned workers.** The worker exits when its host dies: handle `rl.on('close', …)` (stdin EOF)
   with a short graceful shutdown, and add a parent-liveness check (for example, poll `process.ppid`
   for a change to 1) as a backstop. Proof: SIGKILL the host of a packaged app, and no
   `runtime/bin/node` survives after a few seconds.
2. **Crash recovery and worker restarts.** Kill the worker mid-session; the host restarts it, sessions
   and credentials survive, and in-flight tool calls fail cleanly. Proof: `kill -9` the worker during a
   tool call in a packaged turn; the turn shows an error, the next turn works, `ps` shows one new worker. Earlier packaged proof exists for
   handle release (`tools/vm-harness/g5_probe.sh` under `rust/apps/dsh-gpui-web/tools/vm-harness/`).
3. **Long sessions.** Soak with `native-memory-benchmark.py --soak` (several hundred turns, a 30-minute
   idle tail) and `soak2.mjs`; report memory growth per turn (the oracle leaks about 5.5 MB per turn;
   record native's).
4. **Profile migration.** Open homes made by older builds and by the oracle; nothing lost, nothing
   duplicated. Proof: session count, settings and installed plugins equal before and after.

**Traps:** the VM's `caffeinate` keepalive is also a long-lived process; never kill it while cleaning
up workers. A soak occupies the VM for hours: tell the user before starting one.
5. **On-demand loader under failure:** a plugin that crashes while waking; a worker killed while cool;
   a recording that is stale.
6. **ctxfold:** decide with the user whether to emulate the oracle's fallback path (§5.4).
7. The auto-update `root` leniency: confirm with the user that it stays permissive.

---

## 11. Goal 13: verify the DMG scripts

### 11.1 Definition of done

Run the packaging pipeline once on the VM, as far as it can go without signing credentials, and
report what worked. **No real signing, notarization or publishing without the user's explicit
approval, and only on a Mac that holds the Developer ID certificate.** Never build or publish the final
DMG without asking.

### 11.2 First step and traps

First step: `sh package-dmg.sh --dry-run` on an app you already assembled, to see what it checks without
downloading anything. Traps: `build-dsh-app.sh`'s first run downloads Node and the npm plugin closure
(ask first); `package-dmg.sh` without `--dry-run` needs `DSH_SIGN_IDENTITY` and
`DSH_NOTARY_KEYCHAIN_PROFILE` and would submit to Apple: never run it on the VM.

### 11.3 Steps

All scripts are in `rust/apps/dsh-gpui-web/tools/`; read `PACKAGING.md` first.

1. Build: `cargo build --profile dist --manifest-path rust/Cargo.toml -p dsh-gpui-web -p dsh-app-web
   --features dsh-gpui-web/composer-e2e,dsh-gpui-web/agentation --target-dir <dir>` (with
   `CARGO_BUILD_JOBS=4`). Check with the user whether the `agentation` feature belongs in a shipping
   build; `native-memory-benchmark.py` says to build without it for measurements.
2. Assemble: `sh build-dsh-app.sh <target-dir> <out-dir>`. It caches Node and the npm plugin closure
   under `.cache/`, and the first run downloads them: **ask before the first run.**
3. Dry run: `sh package-dmg.sh --dry-run <out-dir>/DSH.app <out>/DSH.dmg`.
4. `sh make-dmg.sh <app> <dmg>` (unsigned image, Finder layout).
5. `sign-dsh-app.py` (inside-out signing): run it only with an ad hoc identity on the VM, to check that
   it finds every Mach-O file.
6. Launch the assembled app from the DMG in a clean home and run one packaged smoke test.

---

## 12. Carried-over work items (an index)

| Item | Goal |
|---|---|
| Re-run the original 115 goal 9 rows on the current binary (baseline) | 10 (first step) |
| `sessionController` JS bridge (fork-tree) | 10.1 |
| Port `assertSupportedJsonSchema` | 10.2 |
| Gate reason printed twice | 10.3 |
| Tool-execution and client-half parity | 10.4, 10.5 |
| ~~Fix `native_run.sh` `pkill` pattern~~ done in ef3b8c179 | — |
| Orphans cleared before RAM measurement | 11 |
| Ultracode: send-once config channel | loader |
| `!!js` anchor untested on materialized-payload, npm-closure and web profile | 10 (web) and 13 (assembled app) |
| Worker exits on host death | 12.1 |
| ctxfold decision; auto-update leniency confirmation | 12.6, 12.7 (user) |

---

## 13. Decisions that are the user's

Ask; do not decide these.

1. **The desktop turn composer lacks profile services.** `install_desktop_remote_with` opens
   `BrowserBackend` with `profile = None`, so desktop turns get only the native retry listener. This
   blocks profile-dependent chat parity. Since you now own the composer and the plugin side, you are
   the one who could fix it, but **the user must approve the approach.**
2. **cli-account, mcp-account, upstream-skills:** the packages exist in the oracle source but are not
   copied into `DSH.app/Resources`. Port them natively or bundle them? Also the `rankByName` skew.
3. **Per-region rendering** needs changes in the GPUI shell files (yours now).
4. **Image-offload worker dispatch conflicts with `llm-retry`:** dispatching `agent/request-error` to the
   worker would double retries behind the native one.
5. The on-demand loader design note (§9) before building.
6. Downloads (opencode-rune, a new market sample, the packaging caches) and the final DMG.

---

## 14. Reporting and the status file

- **The status file** is `rust/apps/dsh-gpui-web/docs/architecture/PLUGIN-WORK-STATUS.md` (committed).
  The user keeps a copy at `~/Desktop/claude wrkspace/PLUGIN-WORK-STATUS.md`; update both. After each
  goal:
  - move it to "Done" with its commits, packaged proof, and a "Not proven" list;
  - rewrite the "Resume here" section with the next goal and its first concrete step;
  - add a row to `FLEET-STATUS.md`.
- **This plan** is committed at `rust/apps/dsh-gpui-web/docs/architecture/DEVIN-PLAN-GOALS-10-13.md`.
  When you learn something that makes it wrong, correct it in the same commit as the finding.
- **Report to the user** in plain words, with measured numbers only, and say what was not covered.

---

## 14a. Reading list (in `rust/apps/dsh-gpui-web/docs/architecture/` unless noted)

| Read | For |
|---|---|
| `PLUGIN-WORK-STATUS.md` | where things stand; keep it current |
| `PLUGIN-LOAD-MODE.md` | classifier history, compat default, goal 9 report |
| `FLEET-STATUS.md` | every verified item, with evidence |
| `DSH-STATE-OF-EVERYTHING.md` | the product goals and the opencode-rune bars |
| `MASTER-PLAN.md` | the overall plan the goals come from |
| `HOST-MEMORY-DISSECTION.md` | where host memory goes (goal 11, loader) |
| `COLD-START-LAZY-PLUGIN-BRIDGE.md` | the lazy bridge that loader phase 2 built |
| `MARKET-REQUIREMENTS-MATRIX.md`, `MARKET-PLUGIN-REALITY-TEST.md` | what market plugins use |
| `tools/vm-harness/g9/causes.md`, `DEFINITIONS.md` (repo root) | mismatch causes; sweep definitions |
| `rust/apps/dsh-gpui-web/tools/HANDOVER-measurement.md`, `PACKAGING.md` | measurement and packaging recipes |

## 15. Glossary

| Term | Meaning |
|---|---|
| oracle | the original TypeScript/Electron DSH; the reference for behaviour |
| native | the Rust/GPUI rewrite (`DSH.app`) |
| packaged | running inside an assembled `DSH.app`, not `cargo run` |
| row / entry | one plugin entry mounted by the loader |
| product row | a bundled `@deepseek-ai/…` plugin row |
| market row | a third-party plugin row |
| fiber | the live activation of a row; "no-fiber" means it never activated |
| compat mode | market rows import eagerly, as in the oracle (default) |
| classifier mode | `DSH_PLUGIN_LOAD_MODE=classifier`: inert rows skipped, lazy candidates deferred |
| host half / client half | the plugin code that runs in the Node worker / in the UI's plugin runtime |
| inert, lazy_candidate, eager, deferred_candidate, client_only | the classifier's strata |
| `!!js` | a profile-config expression evaluated in JS, with `baseUrl` from the tree that declared it |
| g9 | the goal 9 compatibility sweep and its harness |
| reserve rows | sample rows held back from goal 9 and used only for the item 1 out-of-sample check |
