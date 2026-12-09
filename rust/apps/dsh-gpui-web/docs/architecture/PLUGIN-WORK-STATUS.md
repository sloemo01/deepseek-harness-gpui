# DSH plugin work: what is done and what is left

Status as of 2026-12-09.

| | |
|---|---|
| Repository | `github.com/sloemo01/deepseek-harness-gpui` |
| Branch | `claude/inspiring-dirac-t3bb9n` |
| Worktree on the VM | `~/repos/dsh-wk/.env/wt` |
| Release build output | `~/repos/dsh-wk/.env/target-release` |
| Weekly usage budget | cap 34% (raised from 27% by the user); 21% used at the end of item 1 |
| Full plan for goals 10–13 | `DEVIN-PLAN-GOALS-10-13.md` (handed to Devin) |

## Done

### Goal 7: client-half deferral in the slim runtime

Commits 9ed89cd71 and a follow-up.

- **When each client half applies:**
  - Inert halves never apply.
  - A half whose every slot is `settings.section` applies on the first read of the settings page.
  - Other deferred halves apply 1.5 s after paint.
- **Off switch:** `DSH_CLIENT_DEFER=off`.
- **Packaged proof:** six fixtures, each applied once.
- **Not proven:** a live plugin that depends on a held one; stale verdicts on the first launch after an outside package change; remembered settings-section selection (reasoned from code only).

### Goal 8: false-lazy audit of the v6 classifier, and classifier v7

Commits 3ae745942 and 39563d835.

- **Audit:** 223 re-cloned packages, an independent TypeScript auditor, hand adjudication and 20 blind reads.
- **v6 was wrong at least 16.1% of the time** (weighted, strict pre-registered definition). Visible errors were at least 9.9%. lazy_candidate was at least 27 of 70 visible.
- **v7 (schema 5):**
  - adds `uncovered-surface` host evidence: prompt sections, web routes, skills, agent presets, `tools.restrict`, adapters;
  - adds `theme-override` client evidence;
  - catches 19/19 of the independently found visible cases, in-sample.
- **Packaged proof:** a `systemPrompt.section` fixture is classified eager in `DSH.app`'s schema-5 index.

### v7 market rescan

- 29,454 repos scanned, giving 35,098 packages. 38 repos are now deleted or private.
- Host classes: 31,842 eager, 2,566 inert, 671 lazy (v6 had 1,118), 19 client-only.
- Client classes: 961 deferred.
- Results are on the VM at `~/rescan-v7/results`.

### Goal 9: market plugin compatibility sweep

Commits 988296e6d (pre-registration) and b5f701e91 (results).

- **Method:**
  - Seed 9, stratified, 115 valid of 134 tried.
  - Sandboxed `pnpm add --ignore-scripts`, using `sandbox-exec` with `tools/vm-harness/g9/g9.sb`, which blocks `~/.ssh`, `~/.config`, git credentials and the secrets folder.
  - Each plugin runs in the oracle host and in the packaged `DSH.app`; an observer plugin dumps loader states on both sides.
- **Result:**
  - **110/115 = 95.7% compatible** (95% CI 90.1–98.6%); 96.5% weighted by stratum population.
  - 76/79 = 96.2% where the oracle activates every host entry.
  - 24 plugins load in neither app.
- **The five mismatches.** None is caused by the loader: `DSH_NATIVE_LAZY_LOAD=off` gives the same result.
  Causes as traced in item 1 (the first-pass guesses for ctxfold and fork-tree were wrong):
  1. `dsh-ctxfold`: its top-level `require` hits `ERR_REQUIRE_ESM_RACE_CONDITION` in the oracle (4/4 runs) and the plugin falls back; native fails. Works in the original through its fallback, fails in native; the race is not emulated.
  2. `dsh-helloworld`: `!!js` config expressions were anchored at the wrong base. **Fixed** in d09478994.
  3. `fork-tree`: native provides no JS-visible `sessionController`. Goal 10 work.
  4. `dsh-ultracode`: native's worker loader view has no `options.config` and no `ctx.baseUrl`. Deferred to the on-demand loader's send-once config channel.
  5. `dsh-plugin-auto-update`: native is the permissive side. Recorded, not tightened.
- **Version-gate message:** **fixed** in f92c26aee.
- **Not compared:** client-half parity, tool results, and tool execution.
- **Files:**
  - Report: the end of `rust/apps/dsh-gpui-web/docs/architecture/PLUGIN-LOAD-MODE.md`.
  - Ledger and harness: `tools/vm-harness/g9/`.
  - Saved dumps: on the VM at `~/dsh-test/g9/dumps`.

### Devin's six tasks: done and verified on the branch

- composer input (70967c4a)
- vibrancy (6b6f59ac…9709c877)
- fetch-models (f89dd7c6)
- checkpoint proof (d0d434ba)
- performance benchmarks (e942c15d, 31a7d86c): cold start 1,116 ms median against a ≤557 ms target
- DMG pipeline (9c7238a3)

### Item 1: compatibility mode default and mismatch fixes (done 2026-12-09)

Commits, in order: d000ec222, d09478994, 9d94c46f0, 21320f799, f92c26aee, 322ddc252, 9f8f21cc0, 51e982495, a5bb0d18f (a test fixture that lacked `output.render`).

- **Compatibility mode is the default** (21320f799). Market rows import eagerly as in the oracle; `DSH_PLUGIN_LOAD_MODE=classifier` restores the tier-index policy. Product rows are never deferred in either mode.
  - Packaged proof: the 5 probe-c market fixtures went no-fiber → active; every fixture matches the oracle base; classifier mode reproduces the previous states exactly.
- **`!!js` anchor at the profile directory** (d09478994). helloworld is fixed: base home 249/249 unchanged, the real row is compatible.
- **Version-gate message** (f92c26aee): native now prints the loader's reason. It prints it twice (two boot paths).
- **Tool registration checks** (322ddc252): the worker refuses tools without `output { schema, render }`, bad `timeoutMs` and the reserved `run_code` name, as the oracle does.
  - Packaged proof (binary built from 9f8f21cc0): base home 249/249 unchanged and tools diff empty in the default mode; dsh-hello-publisher is now `failed` in both apps with the same message.
- **Reserve recheck** (out of sample, 30 rows, previous binary): 19 of 20 valid rows matched (eager 5/5, lazy_candidate 4/5, host_inert 6/6, deferred_candidate 4/4); 10 invalid. The one mismatch, hello-publisher, was fixed and re-run on the new binary. The other 19 rows were not re-run on it.
- **Not proven:** no packaged chat turn ran on the item 1 binary (the tool-output check is proven at boot only); the anchor change for materialized-payload and npm-closure distributions and the web profile; the original 115 sweep rows on the final binary; the oracle's `assertSupportedJsonSchema` check (not ported).
- **Found on the way:** orphaned node workers outlive a killed host (11 found, about 2.2 GB). Goal 12 item.
- Ledger and causes: `tools/vm-harness/g9/recheck-c1.jsonl` and `causes.md`.

## Resume here

Item 1 is done. Goals 10, 11, the on-demand loader, 12 and 13 are proposed for Devin (pending the user's confirmation), with the full plan in `DEVIN-PLAN-GOALS-10-13.md` (workspace) and `rust/apps/dsh-gpui-web/docs/architecture/DEVIN-PLAN-GOALS-10-13.md` (committed). A Claude session picking this up should read that plan, check `git log` for Devin's progress, and continue from the first goal whose definition of done is not met.

## To do, in order

1. ~~Make compatibility mode the default for market plugins.~~ Done (item 1 above).
2. **Goal 10:** parity pass against the oracle for chat, tools, sessions, settings, plugin manager and web client. Include client-half and tool-execution parity.
3. **Goal 11:** startup and **RAM** with 0, 50 and 500 plugins, median of at least 5 runs, against opencode-rune.
   - Measure host RSS, per-plugin deltas and worker baseline.
   - Reuse Devin's bench method and scripts. Don't edit Devin's scripts without asking the user.
4. **Build the on-demand loader,** sized by goal 11's numbers.
   - **Service map:** label each DSH `ctx` service once as lazy-safe or resident.
   - **Runtime guard:** a lazy plugin gets a restricted ctx, and Node effects (timers, net, fs) are watched. Anything outside the lazy-safe set falls back to resident.
   - **Lifecycle:** asleep (stand-ins from a recording) → wake on use in a chat → cool (GC and trimmed caches) → kill the worker after idle. Logins persist through the credential store.
   - The static classifier stays only as a conservative pre-filter.
   - Then re-measure RAM.
5. **Goal 12:** hardening. Covers crash recovery, worker restarts, long sessions and profile migration.
6. **Goal 13:** run Devin's DMG scripts once to verify them. The real signing and notarization happen on a credentialed Mac, and only with the user's approval.

## Decisions still open (the user's)

- The desktop turn composer lacks profile services. This blocks goal 4 on desktop and affects goals 6 and 10.
- Port or bundle `cli-account`, `mcp-account` and `upstream-skills`, plus the `rankByName` skew.
- Per-region rendering needs Devin's GPUI shell files.
- Image-offload worker dispatch conflicts with `llm-retry`.

## Rules in force

- Never edit `packages/client`.
- No pull requests and no force-push; use `pull --rebase` on push conflicts.
- Commit as Nehal K with `--no-verify`, with no AI attribution lines.
- Never print or commit secrets.
- Stay out of Devin's areas: the GPUI shell and composer, sidebar styling, provider/settings model fetch, packaging scripts and the perf benchmarks.
- Only the packaged app counts as proof.
- Ask before downloads, anything outward-facing, and the final DMG.
- Use `CARGO_BUILD_JOBS=4`.
- VM quirk: `ssh devinvm` returns exit 0 even when the remote command fails. Check printed output, not exit codes.
