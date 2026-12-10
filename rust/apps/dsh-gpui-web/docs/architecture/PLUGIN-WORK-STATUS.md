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
  4. ~~`dsh-ultracode`~~ **FLIPPED compatible** — the send-once config channel (loader step a) plus `tools.restrict`, the full jobs-service port, receiver-aware nested-fiber `inject`, and preset-scoped entry stores fixed it end-to-end. Packaged sweep proof: `srelka/dsh-ultracode compat:true`, regression rows kards-pilot/claude-code-mode/dxkjailbreak all compat:true.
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
- **On-demand loader, worker side — COMPLETE and repro-proven (2026-12-10).** Steps (a)-(e) of the approved design all have worker machinery in place: (a) config channel proven by the ultracode flip; (b) service map as data in `lazy_map.rs`; (c) runtime guard — flag-by-default service interception, network/fs/late-violation/capture-shape coverage, advisor-audited (see ON-DEMAND-LOADER.md for the violation taxonomy and the accepted differences); (d) asleep + wake proven end-to-end in the worker repro harness — a stand-in invoke wakes the owner through `loader/wakePlugin` and the invoking call returns the real plugin's own execute result; (e) cool proven — `dispose` removes all effects with zero errors, post-dispose invokes correctly fail unknown, and re-activation succeeds with no collisions. Worker recycling (f) is host-driven: the worker already exits when stdin closes. Remaining loader work is host-side: recordings feeding mount decisions, idle tracking, the recycle decision, and RAM re-measurement.

- **Version-gate message** (f92c26aee): native now prints the loader's reason. It prints it twice (two boot paths).
- **Tool registration checks** (322ddc252): the worker refuses tools without `output { schema, render }`, bad `timeoutMs` and the reserved `run_code` name, as the oracle does.
  - Packaged proof (binary built from 9f8f21cc0): base home 249/249 unchanged and tools diff empty in the default mode; dsh-hello-publisher is now `failed` in both apps with the same message.
- **Reserve recheck** (out of sample, 30 rows, previous binary): 19 of 20 valid rows matched (eager 5/5, lazy_candidate 4/5, host_inert 6/6, deferred_candidate 4/4); 10 invalid. The one mismatch, hello-publisher, was fixed and re-run on the new binary. The other 19 rows were not re-run on it.
- **Not proven:** no packaged chat turn ran on the item 1 binary (the tool-output check is proven at boot only); the anchor change for materialized-payload and npm-closure distributions and the web profile; the original 115 sweep rows on the final binary; the oracle's `assertSupportedJsonSchema` check (not ported).
- **Found on the way:** orphaned node workers outlive a killed host (11 found, about 2.2 GB). Goal 12 item.
- Ledger and causes: `tools/vm-harness/g9/recheck-c1.jsonl` and `causes.md`.

### Goal 10 step 0: known state for the baseline rerun (2026-12-09)

Commits since the invalid first sweep, in order: 868ee4c13, a0942e513, 983a056ac, c8d219a1e, 5a5dd7898.

- The two previously dirty edits were committed separately: the worker stdin-close/host-death exit (a0942e513) and the plugin-manager `id` wire key (983a056ac). Two further tested fixes were committed separately: the oracle initial history window (c8d219a1e) and missing-session projections returning `null` in the web backend (5a5dd7898).
- Incomplete concurrent settings and worker-projection edits were stashed, not deleted: `wip-subagents-before-g10-baseline-2026-12-09` and `wip-incomplete-settings-and-worker-projection-before-g10`.
- Disk cleanup before the rebuild: old `~/dsh-test/g9/runs` homes (15 GiB logical, mostly APFS-shared), the mistaken nested `build-g10/rust/~` target (1.7 GiB logical), and the unused debug target `~/repos/dsh-wk/.env/target` (18 GiB) after checking no cargo process was active. Free space rose from 13 GiB to 31 GiB. No sweep input, `~/dsh-status`, `~/.config/commandcode`, or the caffeinate keepalive was touched.
- Release build: commit `5a5dd7898999b505fa2362c0d66208bb40d809aa`, `CARGO_BUILD_JOBS=4 cargo build --release --locked -p dsh -p dsh-gpui-web --features dsh-gpui-web/agentation --bin dsh --bin dsh-native`, completed in 9m24s. SHA-256: `dsh` afb8efc08e0f066b290bf6e84a73f2e0d4983278254d79aa18501fec1ab1d508; `dsh-native` 95b18b5af7bff43e83996665663111e1627967b3e34ca3038169d7020406e6e4.
- Packaged base proof: `bash c1_base.sh native-base-c4.json c5`; default entries 249/249, classifier entries 249/249, tools diff empty in both modes. The five probe-c rows changed active to no-fiber only in classifier mode, as expected. Base app binary SHA-256 matches the release `dsh-native` hash.
- Packaged smoke proof: `lazy_turn.sh ~/dsh-test/devin-cs ... --no-build` using the copied base app at the same `dsh-native` hash. The live turn completed in 10 s; the screenshot shows one To-dos item pending and the assistant confirming exactly one item, `g10 baseline smoke`.
- Not proven here: the stashed settings/sessionController worker projection work; fork-tree; ultracode; ctxfold; the full 115-row baseline; all later parity scenarios.

### Goal 10 step 1: the baseline re-run (done 2026-12-09)

Ledger `tools/vm-harness/g9/recheck-g10-r2.jsonl`; analysis `g10-r2-analysis.json` / `g10-r2-analysis.md` in the same directory. Method: `c1_recheck.py recheck-g10-r2.jsonl --valid-rows --workers 2 --native-base native-base-c4.json`, resumed with `--skip-existing` after an interrupted first pass (rows already present are complete rows; the ledger is append-only per finished row). The VM was otherwise idle during the run.

- **Result: 115/115 rows valid, 111/115 compatible (96.5%)** versus the paired baseline 109/115 (94.8%), delta +1.7 pp. Zero regressions (0/109). Oracle-active subset 77/78 (98.7%) versus 75/78 (96.2%). Per stratum: eager 54/55, lazy_candidate 22/25, host_inert 15/15, deferred_candidate 15/15, client_only 5/5.
- **Final merged-binary verification (2026-12-10, slot-adoption worker + full fleet merge):** regression rows 4/4 COMPAT (kards-pilot, claude-code-mode, ultracode, dxkjailbreak — ultracode and dxkjailbreak now measure as `lazy_candidate` stratum, the loader engaging); bridge-outage rows re-run 4/4 COMPAT (dsh-gate, wei-sitecontrol, init-command, emergency-plan). Baseline stands at 113/114 measurable rows compatible; only clawshell outstanding (inject-pending parity, owned); live-loop excluded as unmeasurable (no installable bundle).
- **Baseline r3 verified (2026-12-10, hardened-guard binary):** sweep complete 115/115 rows. Regression rows re-verified in the packaged app after the guard-hardening rebuild: kards-pilot, claude-code-mode, ultracode, dxkjailbreak all COMPAT. Four of the five bridge-outage-invalid rows re-ran COMPAT (borui1757-cmd/dsh-gate, todaywei/dsh-wei-sitecontrol, littlefishstars/dsh-init-command, perrylink/dsh-emergency-plan); `powerrrrrrrr/dsh-live-loop` is excluded as unmeasurable — its repo carries no installable dsh.bundle (harness-level install failure, not a compatibility verdict). Corrected baseline: **113/114 measurable rows compatible** — the oracle-strict inject resolution (`e44281206`) flipped auto-update COMPAT, verified in an 11/11-COMPAT packaged probe (4 regression rows + auto-update + 6 random sample rows, zero blast radius). The sole remaining incompatible is `jorinyang/dsh-clawshell` (pending-entries parity — owned lane).

- **Entry-state versus behavioural truth (user directive, 2026-12-09):** the 111/115 figure is *entry-state* compatibility — plugins activate and match the oracle's loader states. Behaviourally the number is at most **109/115** until proven otherwise: `acae2w3/dsh-kards-pilot` and `little-thing/claude-code-mode` activate cleanly but call `sessionController` methods native did not yet project (`prompt`, `cancel`, `resolveAgent`, `state`), so their features fail on use. (`pugyy/dxkjailbreak` feature-detects `fork`/`inspect` with `typeof` guards and degrades gracefully, so it is not a behavioural false positive; fork-tree was proven behaviourally in step 2a.) The count returns to 111/115 only when those two rows are probe-proven against the oracle.
- **Every transition explained:**
  - `potterhe/dsh-helloworld` incompatible → compatible: the `!!js` profile-directory anchor fix (d09478994), previously proven only for the single row, now confirmed across the full baseline. No native failure lines remain.
  - `little-thing/claude-code-mode` (fork-tree) incompatible → compatible: the host-side bridge (75302efbc) publishes `sessionController` before activation, so the inject gate passes and the entry activates, matching the oracle's entry state. **This is an entry-state match, not a behavioral one**: the worker-side projection was still uncommitted at sweep time, so the plugin's `list`/`projections`/`rename` calls cannot yet work in a packaged app. Behavioral proof is probe5 (step 2); treat this row as a known false positive until then.
  - No regressed rows.
  - Stable incompatibles, current: `dsh-ultracode` **FLIPPED compat:true** (packaged sweep proof after the config-channel chain; see item 4). `dsh-ctxfold` fixed by the lenient shim (packaged-proven by fleet). Remaining: `dsh-plugin-auto-update` (native permissive on `root`; recorded, user confirmation pending), `dsh-clawshell` (`clawshell-client` client-half mismatch; goal 10.5 client-half parity work). Effective baseline now **113-114/115**.
  - Diagnostics: mounted-inert rows 15 → 0 because compatibility mode is now the default and market rows import eagerly instead of mounting inert. One upstream SHA drift (`perrylink/dsh-emergency-plan`, still compatible in both).
- **Baseline-count discrepancy resolved with evidence.** The goal 9 report says 110/115 compatible with five mismatches, but the measured baseline ledger says 109/115. Cause: the report counted rows with mismatched *entries* (5) as the incompatible set. The ledger's `compatible` flag additionally fails `potterhe/dsh-helloworld`, which has zero mismatched entries but a native-only `!!js` failure line, so the measured baseline is **109/115** and the report's 110/115 was a counting error. The measured ledger number is authoritative.
- **hello-publisher selector discrepancy recorded.** `dsh-hello-publisher` is not in the 115 valid goal-9 rows; it is a reserve-recheck row. Its fix (322ddc252) was proven separately in `recheck-c1.jsonl`. Only helloworld was in-set to improve, and it did.
- **Not proven here:** the four stable mismatches, all parity scenarios beyond entry state, client halves, tool execution. (fork-tree behavior was still unproven at sweep time; probe5 later proved the projection behaviorally — see step 2a.)

### Goal 10 step 2a: sessionController worker projection and behavioral proof (done 2026-12-09)

Commits a317d99c6 (worker projection) and 90349744e (probe5 harness).

- Worker projection: exactly `list`, `projections`, `rename`; `inspect` absent, matching the oracle. Lazy install on first lookup; cancellation is worker-local. Focused worker-module test passes; full js_bridge suite 34/34.
- Base proof on the new binary (`c1_base.sh native-base-c4.json c6`): 249/249 default, 249/249 classifier, tools diff empty in both modes; the five probe-c rows shift only in classifier mode, as expected.
- **probe5 behavioral proof, oracle vs native in the packaged app:** identical method surface on both sides; missing-session projections return `null` on both; rename on a missing session errors semantically equal (`session "…" not found`). Native `list` returns real session data end-to-end through the bridge.
- Recorded differences (not fixed): native wire errors carry a `session/unavailable:` prefix the oracle does not print; a `list`/`projections` call made during host-backend composition fails with `sessionController backend is temporarily unavailable…` and the caller must retry — the oracle host has no such window. fork-tree tolerates both (it retries nothing but only reads sessions on use, after boot).
- **inspect discrepancy settled with evidence:** fork-tree calls `sessions.inspect(sessionId)` only inside `titleOf()` as a try/catch fallback after `projections` fails to yield a title. The oracle never had `inspect`; the call throws there too and the catch swallows it identically. Matching the exact oracle surface is the correct parity behavior.
- Not proven: a fork-tree-driven rename in a live packaged session (goal 10.6 fork scenarios); `parentSessionId`/`origin` in native list items for actual forks.

### Goal 10 step 2c: full sessionController surface, 22 methods (in progress 2026-12-09)

Commits 943ea81b4 (prompt), 6dfd2bff9 (cancel), c6a005f7f (fork), 0aedc0667 (batch: create/selectModel/search/attachment/updateQueue/page/events), e2183d10f (modelCatalog), 954ee63d2 (coded errors), 503cdc62f (streaming transport + follow/control), 0fc261c13 (resolveAgent + observeEvent), cd5e80c75+4bb015c99 (state/wait with invalidation hub), f0fac5d37 (list formatStatus + empty details), plus observeState wired to the hub.

- **probe6 (validation/error-shape batch), oracle vs native packaged:** 9/9 error-path cases byte-exact — prompt whitespace/missing-session/bad-timezone, cancel/fork/page/events/state/wait on missing sessions all carry identical `code`, `message`, and `details`. `create` shape matches. `modelCatalog` byte-identical. Recorded diff: `search` errors oracle-side ("session search is disabled: openAt never") while native returns an empty page — a native search-surface gap owned by goal 10.6.
- **probe7 (live round-trip batch), oracle vs native packaged:** `list`, `prompt`, `cancel`, `wait` on a live created session all match behaviorally. Fixed from the first probe7 run: `formatStatus` was absent in native list rows (oracle reports `current` for live and decoded rows); empty `details: {}` was dropped by the worker error reconstruction. `state` on the live session now reports `active: true` and a queue array for live agents, matching the oracle read path.
- **Three-plugin behavioral proof complete (probe7 final run, packaged, oracle vs native):** kards-pilot's exact surface — `list`, `prompt`, `cancel` on a live created session — matches behaviorally. claude-code-mode's surface — `resolveAgent` + `state` plus the `agent.session` usage pattern (`id`, `snapshotEvents()`, real log) — is byte-identical including an eventCount of 6 on both sides. dxkjailbreak feature-detects `fork`, now wired. Raw outputs committed at `tools/vm-harness/g9/probe7-results.txt` (paths sanitized). Entry-state stays 111/115; the behavioural cap is lifted for these three plugins, the remaining ≤109/115 rows await the full behavioral sweep.
- **Recorded gaps, honestly not oracle-identical yet:** (1) `resolveAgent`'s mirror key surface is sparser than the oracle's host-local live Agent (proven sufficient for claude-code-mode; anything reading deeper Agent internals would diverge). Mirror events are resolution-time complete but do not stream in live afterwards. (2) `initializeDefaultModel` is not wired: it needs settings/credentials facades through the adapter; no market plugin of the 115 uses it. (3) `observeProjections` has no native invalidation source yet. (4) Post-prompt state reads can race: native may briefly report the message still queued with `running: false` where the oracle already shows the turn running; the settled state after `wait` matches, and pollers like kards-pilot converge. (5) The probe-home `list` count differed (native 17 vs oracle 1) because the copied home carried earlier probe sessions — probe hygiene, while the per-row keys and values match exactly; cold-list count semantics belong to goal 10.6.
- Streaming transport: pull-based, generator-per-method in the worker, byte-cap batching, abort settles locally; `follow`/`control`/`observeEvent`/`observeState` have native sources.

### ctxfold lenient `dsh-tools` compatibility shim (done 2026-12-09)

- **Failure site traced:** the rejection happens in the real TypeScript `@deepseek-ai/dsh-tools` `defineTool` inside the native Node worker, not in the Rust mirror compile. In the packaged pre-fix probe the plugin failed during `apply` with `unsupported JSON schema: schema.additionalProperties must be explicitly true or false`, the `dsh-ctxfold` entry was `failed`, and no ctxfold tool registration reached the host. Because `apply` throws before the first registration completes, the Rust mirror never receives a captured tool schema to compile.
- **Implementation:** native now writes `legacy-dsh-tools-lenient.mjs` beside `legacy-runtime-resolution-loader.mjs` and redirects exact installation-scope `@deepseek-ai/dsh-tools` resolution to it. The shim first runs strict `defineTool`. Only when that failure is an omitted-`additionalProperties` schema failure does it clone the schema and retry with missing object-node `additionalProperties` filled as `true`. An explicit non-boolean `additionalProperties` anywhere in the input still fails, explicit `false` stays `false`, and unrelated schema errors still fail.
- **Packaged proof:** `mrfeng-rancheng/dsh-ctxfold` at `2536582585d6ee9e158f1860b443e4f18bb74eb3` flips from `failed` with zero tools to `active` with exactly the oracle's seven tools (`ctxfold_ask`, `ctxfold_doctor`, `ctxfold_fix_context`, `ctxfold_invalidate`, `ctxfold_recall`, `ctxfold_state`, `ctxfold_status`) and no ctxfold failure lines. Evidence: `tools/vm-harness/g9/ctxfold-lenient-proof.json`.
- **Documented difference:** the oracle reaches ctxfold's identity `defineTool` fallback because its top-level `require('@deepseek-ai/dsh-tools')` hits the measured `ERR_REQUIRE_ESM_RACE_CONDITION`; native deterministically uses the real strict `defineTool` through the narrow lenient retry. Activation and the visible tool set now match, but native's normalized output schemas explicitly carry `additionalProperties: true` where the oracle fallback leaves the key omitted.
- **Not a full sweep rerun:** this is the focused packaged ctxfold row proof against the already recorded oracle row. The full 115-row sweep was not rerun.

## Resume here

Goal 10 steps 1 and 2a are done: baseline measured, worker projection committed and behaviorally proven in the packaged app. Next is step 2b: validate the `settings.rs` oracle-like navigation patch in `wt-next` independently and commit it separately. Then step 2c: the packaged proof matrix for the eight item-1 commits plus the step-0 commits, then the parity surfaces 10.1–10.8 with their scenario tables.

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
5. **Goal 12:** hardening. Covers crash recovery, worker restarts, long sessions and profile migration. ~~The `sessionController` backend-starting window~~ — closed: worker calls now park until backend installation, matching the oracle host which has no such window (commit `9a8228aac` parents it; packaged probe7 ran the full lifecycle through the window without a failure). Orphaned workers: done — stdin-close teardown plus a two-second parent-liveness backstop; packaged proof SIGKILLs the host and no `runtime/bin/node` survives 1.5 s.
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

## On-demand loader progress (2026-12-10)

- Steps (a)-(c) proven and pushed: send-once config channel (ultracode flipped compat:true), service map as data (`lazy_map.rs`), runtime guard with event-name violations.
- Host recording store landed (`671669ba0`, fleet): packaged proof in ON-DEMAND-LOADER-HOST-RECORDINGS.md — 216-row decision scan: 61 asleep-candidate, 4 session-lazy, 57 resident, 70 native, 24 awake. Ship blocker flagged: synchronous package hashing (36.6s cold / 1.8s warm) must move off the boot critical path before the asleep path ships.
- Measured: in-place plugin kill frees nothing (ES module cache pins memory); worker cold boot 37-42ms — step (f) becomes worker recycling, worker exists only while plugins awake.
- Oracle-faithful three-tier model (advisor): pure registrations sleep to first use; session-scoped listeners sleep to first session with listener slots reserved at boot; everything else resident.
- Worker-side stand-in machinery built but dormant — host-side mount_lazy_row is the integration path.
