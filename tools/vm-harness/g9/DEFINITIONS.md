# Goal 9 plugin compatibility sweep: pre-registered definitions

Written and committed before any market plugin was installed (2026-12-09).

## Question

For a seeded sample of market plugins installed the way the desktop app installs them, does each plugin reach the same activation outcome in the packaged native app (`DSH.app`, default configuration) as in the oracle (the TypeScript desktop host from the same branch)?

## Sample

- Frame: every package marked `ok` in the v7 market rescan (`~/rescan-v7/results`).
- Strata, from the v7 tier row:
  - host `load_mode` eager, host_inert, lazy_candidate or client_only;
  - plus client `client_load_mode` deferred_candidate, drawn independently of the host stratum.
- Targets for valid rows: eager 55, lazy_candidate 25, host_inert 15, deferred_candidate 15, client_only 5 (115 in all).
- For each stratum, `random.Random(9)` shuffles the frame once. Rows are taken in that order. The rows after the target form an ordered reserve.
- A row is valid only if all of these hold:
  1. `pnpm add` exits 0.
  2. The package lands in `node_modules` and declares `dsh.bundle`.
  3. Both sides produce an observer dump.
- An invalid row is replaced by the next reserve row of its stratum. Invalid rows are counted and reported by reason.
- Reserve rows left unused stay held back for the re-check after fixes.

## Install (identical for both sides)

- The base home is a clonefile copy of the stock test home plus these fixtures:
  - the observer;
  - three host controls: good, throws at apply, `systemPrompt.section`;
  - the goal-7 client fixtures, including an opening-screen footer.
- For each plugin, a fresh copy of the base runs `pnpm add --ignore-scripts <spec>` in the desktop profile.
  - The spec is `github:<owner>/<repo>`, with `#path:/<dir>` for monorepo packages.
  - A shared store is used.
  - New dependencies that declare `dsh.bundle` are added to `dsh.profile.bundles`, as the plugin manager's `reconcile` does.
- The commit pnpm resolved is recorded from `pnpm-lock.yaml`. Rows drift from the commit the rescan classified, and that is reported.
- Every step runs under `sandbox-exec` with `tools/vm-harness/g9/g9.sb`. That profile denies reads of `~/.ssh`, `~/.config`, git credentials and the secrets folder. `env.sh` is never sourced.

## Observation

- The observer is a plugin installed in both homes. Every 4 s it writes `ctx.loader.entries()` (id, name, disabled, fiber state, missing services) and the visible tool names.
- **Oracle:** `oracle_desktop_host.mjs` runs on the oracle runtime for 35 s.
- **Native:** the packaged `DSH.app` launches through cua for 60 s. Settings opens 25 s after the window appears, so settings-tier client halves wake.
- A native run without an observer dump is retried once.
- A missing dump is a harness failure: the row is invalid, never a pass.

## Outcome per plugin

1. **Plugin entries** are the loader entries whose `name` is an installed package or a subpath of one. This was amended after the pilot row and before any sampled row: diffing against the base run picked up oracle entries such as the directory picker, which get a fresh random id every run.
2. **State class** of each entry is one of:
   - `active`;
   - `failed`;
   - `pending` with its set of missing services;
   - `absent`: no entry, or `no-fiber` while not disabled.
   - Exception, fixed after the base runs and before any market row ran: native `no-fiber` on a row the native tier index marks `host_inert` counts as `mounted-inert`, which is equivalent to `active`. Native mounts proven-inert rows without importing them, by design. Those rows are also counted separately.
3. **Compatible** means every plugin entry has the same state class on both sides, matched by entry id, and native logs no mount or apply failure for the package that the oracle lacks.
   - Amended after the first sampled row: a plugin with no entries on either side ("neither loaded") matches on outcome. These rows are reported separately, with each side's stated reason, and they are outside the "oracle activates" denominator. Log lines count as the package's only when they name the package as a word, after the run's home path is replaced. The home folder is named after the repo, so every path matched before. The first row is recomputed from its saved dumps.
4. **Primary metric:** the share of valid rows that are compatible.
   - It is reported per stratum with exact Clopper-Pearson 95% intervals.
   - It is also reported weighted by the v7 stratum populations.
   - The denominator is all valid rows. A separate figure restricts to rows where the oracle activates every plugin entry.
5. **Secondary metric, not in the headline: tool parity.**
   - Oracle: the tools added versus the base run.
   - Native: the JS tool view does not list natively registered tools. The available signal is the v7 tier row's `tools` for lazy rows, so tool parity is reported only where both sides are observable.
6. **Client halves:** the oracle harness is host-only. They are reported as "native applies without failure" from `client half failed` log lines, not as parity.
7. **Diagnostic:** a mismatched row is re-run natively with `DSH_NATIVE_LAZY_LOAD=off`. If the mismatch disappears, it is attributed to the loader. This re-run does not change the primary metric.

## Failure causes

Every mismatch is labelled with one cause class after reading its errors, for example:

- missing native service;
- lazy stand-in divergence;
- ESM or CJS resolution;
- path or env difference;
- timing.

The top causes by count are fixed, and the fixed rows are re-checked. Re-check results on the same rows are labelled in-sample. Held-back reserve rows give the out-of-sample check.
