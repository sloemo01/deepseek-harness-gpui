# DSH plugin work: what is done and what is left

Status as of 2026-12-09.

| | |
|---|---|
| Repository | `github.com/sloemo01/deepseek-harness-gpui` |
| Branch | `claude/inspiring-dirac-t3bb9n` |
| Worktree on the VM | `~/repos/dsh-wk/.env/wt` |
| Release build output | `~/repos/dsh-wk/.env/target-release` |
| Weekly usage budget | cap 34% (raised from 27% by the user); 20% used at the end of goal 9 |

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
  1. `dsh-ctxfold`: native's resolution loader hands the plugin the real `defineTool`, which rejects an output schema without `additionalProperties`. *Module resolution.*
  2. `dsh-helloworld`: the plugin cannot resolve its own package name for its skills directory. *Module resolution.*
  3. `fork-tree` (claude-code-mode `reference/dsh-session-fork-tree`): native silently never creates a fiber. *Not yet traced.*
  4. `dsh-ultracode`: native applies the `unavailable` fallback entry that the oracle skips, and it fails on a missing "standard" preset.
  5. `dsh-plugin-auto-update`: the oracle rejects `root` without inject, while native allows it. *Native is more permissive.*
- **Message bug:** for version-gated bundles, native says "package is not installed" (`rust/apps/dsh/src/runtime_boot.rs:259`).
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

## To do, in order

1. **Make compatibility mode the default for market plugins.**
   - Load eagerly in the Node host, with module resolution matching the oracle.
   - Fix the mismatch causes: module resolution first, then fork-tree, ultracode, the auto-update inject leniency, and the version-gate message.
   - Re-check on the held-back reserve rows of `~/dsh-test/g9/sample.jsonl`, which are out of sample.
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
