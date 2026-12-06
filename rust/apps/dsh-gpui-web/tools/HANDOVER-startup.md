# Native startup handover

## Checkpoint

- Integration: `claude/inspiring-dirac-t3bb9n`. Trace marks are already pushed. Recover the trace commit with `git log --all --oneline --grep='reconciled home presentation'`; the integration base at transfer is `git rev-parse origin/claude/startup-composer-wip^`.
- Composer: `origin/claude/startup-composer-wip` is the published, single-commit port onto that base. Fetch both branches and resolve the exact checkpoint with `git rev-parse origin/claude/startup-composer-wip`; do not use the superseded prototype under the artifact directory. The WIP branch is not an acceptance claim and has not been merged.
- Current-tip release/WASM/focused test/walk and benchmarks still need to complete. Builds and benchmark runs were stopped for the transfer. On the older candidate the agentation release build finished (1m 12s), WASM check finished (53.88s), focused test reported one pass, and all seven walk cases passed with zero differing shared lines. Those results do not validate the WIP tip. On the integration base, the canonical benchmark Python suite reported seven passes. The post-port release attempt logged `Blocking waiting for file lock on build directory`. No current-tip visual verification or live early-submit exercise was completed.
- Artifacts on the original machine: `$HOME/dsh-startup-baseline` (below, `A`), especially `composer-{release,wasm,focused}-final.log`, `composer-3e0b1e-*.log`, `walk-composer-{current,resume}.log`, `composer-{baseline,candidate}-{bare,market}-*.{jsonl,log}` where present, `host-phases-named.log`, `trace-{with,without}-agentation.log`, `composer-wip-{commit,push-retry}.log`. Preserve raw logs and the frozen store without staging either. The `startup-handover-probes/` directory preserves the old diagnostic scripts, not the acceptance runner. They expect the original machine's paths and artifact layout. On another machine, adapt the paths and copy the probes beside the fixtures before attempting a run; the named import probe matches the built worker source and may need updating when it changes. The local `lazy-activation-proposal.md` is superseded for transfer by the design notes below.
- Disk never reached the requested 15 GiB free. Check `df -h .` first; reclaim only stale generated targets/duplicates, never the store or logs. Prevent concurrent cargo jobs sharing the same target directory.

## Requirements and marks

Behavior must be indistinguishable except faster/lighter. **No daemon or resident Host, even warm. No cached first paint, saved sidebar, workspace or transcript shortcuts. Agentation remains in all release builds.** Do not re-architect the sidebar away from plugins. Do not move listener readiness before activation as a shortcut. Bare is a control; acceptance requires a realistic installed market cohort and functional plugins.

`src/launch_trace.rs`: `input.ready` is construction, not proof of actual typing; `focus.ready` is actual first composer focus-in. `shell.live` is the first presented Home scene with an open sidebar and real reconciled session rows and workspace/session baselines (see `src/app/shell.rs::render` and `sessions.has_live_sidebar_rows`). `content.live` is real transcript-row rendering, not Home. The GPUI scene presentation observer runs after presentation. Measure Home and frozen-session launches separately; also measure user action to real content on an already-running app, not just launch-open. Capture-visible usable UI is separate evidence; a trace mark alone does not prove it.

Beat opencode-rune with a self-contained supervised Host: input 477/557 ms warm/cold, stricter warm goal ~250 ms; session content 552/605 ms warm/cold, stricter warm action-to-content goal <300 ms; reconciled shell is first-class (working warm/cold bars ~502/605 ms), and capture-visible usable UI target <581 ms. Report medians, p90, n, and client plus Host-tree RSS; do not confuse RSS with physical footprint.

## Resume and verify the composer

The WIP changes `src/bootstrap.rs` (real composer mounted/focused before Host, holds early submit), `src/app.rs::new_after_bootstrap` (moves the same entity and reads current editor draft), `src/app/composer.rs::{flush_startup_submit,ensure_composer_session,session_create_destination}` (require both live workspace and preset at the actual request, retry with live context; preserve later edits), and `app/{sessions,composer_files,side_chat,trigger}.rs` (reconciliation, file gating, callers, conditional draft clearing). Check the exact sites with `git show origin/claude/startup-composer-wip`. Keep upstream `InputBar::update_with_draft` in `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs`; replacing the entity would lose editor state. Bootstrap still polls at 100 ms. An early submit must go only to the resolved real destination with both IDs, and later edits must remain in the editor. Independently verify typing, focus, early submit and handoff visually; the existing unit test checks the buffering/context and draft preservation logic, not the real UI interaction.

From the repository's `rust/` directory on macOS (commands for the successor; retest on the published WIP tip):

```sh
cargo build --release --locked -j 1 -p dsh -p dsh-gpui-web --features dsh-gpui-web/agentation --bin dsh --bin dsh-native
cargo check --locked -j 1 -p dsh-gpui-web --target wasm32-unknown-unknown
cargo test --release --locked -j 1 -p dsh-gpui-web --features agentation --lib submit_waits_for_the_live_destination_and_keeps_the_later_draft
A="$HOME/dsh-startup-baseline"
tools=apps/dsh-gpui-web/tools
DSH_WS="$A/walk" OUT="$A/walk/wip" "$tools/pre-handover.sh" "$tools"/scenarios/*.json
(cd "$tools" && /opt/homebrew/bin/python3.12 -m unittest test_launch_bench.py)
```

Walk expects `$DSH_WS/target/debug/{dsh-native,dsh-web}` (symlinks are fine; use candidate native and the correct Web Host), `reference/store`, and `web-dist/index.html` containing `#root` plus `web-dist/gpui` WASM assets. Read `pre-handover.sh` for tool/Chrome requirements; resolve `playwright-core` beside `wasm-drive.mjs`, keep native foreground, and use an isolated port. Check results/screenshots for compact-width, frozen-long-session, link-hover, reference, settings-modal, sidebar-grip, and terminal-content. Missing/dangling web assets previously caused `dist directory ... does not contain index.html` or `web security: shell HTML is missing #root`. Standalone `rust/vendor/gpui` tests failed under `--locked` because that vendored lockfile needed updating; don't edit it for this track.

## Benchmark recipe and evidence

[launch-bench.py](launch-bench.py) is the canonical runner (startup workstream owns spec, D implemented it). `--host supervised` starts a fresh Host on every launch; attach is a B-ceiling diagnostic only. Standard invocation emits cold, warm, first-after-update; `--cold` is a cold-only acceptance mode that requires `--release --plugin-cohort`. Use Python 3.12 on the original Mac (system 3.9 failed on `ignore_cleanup_errors`). Use the same isolated profile/fixture recipe for baseline and candidate, idle machine, and new output filenames; verify binaries' source revisions and pair each with its matching Host. The old baseline executable at `$A/walk/bin/dsh-native-pre-composer` is diagnostic, not necessarily a matched baseline for WIP. Run both binaries from fresh checkouts or preserve their artifacts before rebuilding.

```sh
store="$PWD/apps/dsh-gpui-web/reference/store"
cohort="$A/composer-market-cohort"
session=session-fa18a59c-0c5b-4145-9d05-ad4944e64a7f
py=/opt/homebrew/bin/python3.12
# No --fixture-session for Home. Repeat with --fixture-session "$session" for real transcript.
"$py" "$tools/launch-bench.py" --host supervised --release --binary "$PWD/target/release/dsh-native" --runs 10 --rss --observe-seconds 12 --fixture-store "$store" --jsonl "$A/wip-bare-home.jsonl"
"$py" "$tools/launch-bench.py" --host supervised --release --binary "$PWD/target/release/dsh-native" --runs 10 --rss --observe-seconds 12 --plugin-cohort "$cohort" --jsonl "$A/wip-market-home.jsonl"
target/release/dsh-native --launch-trace "$A/manual.jsonl"
```

Recreate the cohort with `"$py" "$tools/setup-plugin-cohort.py" --host target/release/dsh --fixture-store "$store" --output "$cohort"`; see [plugin-cohort.md](plugin-cohort.md) for exact source revisions/checks. Existing manifest is at `$cohort/plugin-cohort.json`: `dsh-our-free-model` 3.0.0, `huashu-design` 3.5.0, and `@fixture/live-client` 0.0.1. For session workload the runner sets `DSH_NATIVE_OPEN_SESSION`; the integration revision requires real sidebar rows for `shell.live`. At handover, no WIP-tip benchmark cohort had completed. Check that the runner actually collects `focus.ready` (upstream marks list omits it); collect from raw traces or extend the runner and its existing test suite before relying on its summary.

Prior supervised market release diagnostics, N=10 per mode, median/p90 in ms, **not** WIP-tip acceptance:

| Workload/mark | Baseline cold | Older composer cold | Baseline warm | Older composer warm |
| --- | ---: | ---: | ---: | ---: |
| Home input | 3134/3344 | 976/1176 | 1519/1598 | 168/186 |
| Home focus | 3156.5/3369 | 1308.5/1497 | 1529.5/1614 | 371.5/400 |
| Home shell | 3400.5/3599 | 3503.5/3684 | 1778/1835 | 1745.5/1822 |
| Launch-to-transcript | 3364/3687 | 3389/3444 | 1804/1837 | 1767.5/1805 |

Warm Home baseline → candidate median/p90 client RSS: 110016/110288 → 110480/110784 KiB; Host plus descendants: 540088/542432 → 538296/543536 KiB. Warm input construction met the stricter goal on the older candidate, but cold input, real shell, and launch-to-content did not. No matched action-to-content or capture-visible timing.

Five instrumented supervised warm launches: listener ready 1266.9 ms median; activation 1211.4 ms; activation-settled to listener 13.9 ms; nested import spans 822.7 ms and activation handlers 82.9 ms (overlap, not additive). Named import medians: schedule 70.1, permission-presets 68.0, API session controller 63.6, MCP manager 44.2, session title 30.0 ms. These are directional diagnostics, not demonstrated savings.

Agentation A/B (older sequential warm cohorts, N=10 each): idle Home median physical footprint off 47,950,592 B, on 48,212,800 B (+256.1 KiB/+0.55%). Off → on median/p90 ms: first frame 183.70/191.35 → 179.09/184.41; input 1287.45/1367.40 → 1223.70/1390.66; focus 1293.45/1381.40 → 1236.07/1402.66; shell 1316.11/1420.35 → 1295.91/1404.66. Startup effect inconclusive. On frame p50/p95 16.58/19.66 ms over ten 240-frame windows; off frame counters weren't enabled, so no delta. Upstream already added the inspector-open element-ID gate; verify comparable windows before proposing more changes. Do not ship a feature-off build.

## Ordered work after transfer

1. Finish and land the composer on the integration branch only after the current-tip checks, actual interaction exercise and before/after data. Send SHA, benchmark numbers, and any cold-start blockers. No cache or daemon exceptions.
2. Compile-cache A/B (not run to completion): in supervised Host spawn use profile-scoped `NODE_COMPILE_CACHE` only for the treatment; control must disable any ambient cache. Interleave randomized or alternating off/on, N=10 per arm for primed warm and fresh cache cold-ish runs, plus canonical cold cohort. Fresh V8 cache is not equivalent to cold OS launch. Measure listener, frame/input/focus, real shell and transcript, idle RSS, and walk equivalence. `$A/measure.py 10 <new-label> --host-phases --cache-ab [--profile-cold]` is an older diagnostic; extend the canonical runner for acceptance. Commit the env/boot change only on a measured win with no behavioral drift.
3. Parallel/bundled imports (not started): audit eval side effects and dependency order before parallelizing preparation independently of mounting. Preserve registrations, disposal and startup error semantics. Boot path: `rust/apps/dsh/src/desktop.rs::boot_options` → `runtime_boot.rs::boot_profile` → app-boot `u093a::boot_with` → loader `u101b::activate_with`, then `activate_dynamic_client_entries`; audit the client bridge and config-eval transitively.
4. Lazy activation (design only): constant launch marks for 0 versus N **user-installed/marketplace plugins**, including 50 with heavy customization, plus non-startup core deferral. Benchmark must assert identical marks within a predeclared baseline noise tolerance; trace must assert exactly zero non-allowlisted startup plugin JS evaluations, including transitive imports and evaluated config. Preserve the existing live sidebar architecture. Explicit candidate eager roots, pending traced dependency-closure audit: authenticated listener/gateway/Web connection for RPC; session controller/index/list/follow/projection for real sidebar and transcript; workspace service/follow for reconciliation and identity; preset/permission registry for safe early submit. Optimize that minimal core separately via compile cache, bundling and parallel import. Global `required_startup_entry_ids()` is not a verified Desktop-only allowlist. Audit config and client bridges too; no startup package scan or per-plugin resolution hidden behind a declarative index.

   Evaluate user modules asynchronously on first surface-open/invocation, using validated install-time metadata and a trigger index. A first-turn barrier must preserve tool schemas, event registrations, and model-visible order even if implementations load only on dispatch. Preserve Cordis dependency and effect ordering, single-flight concurrent triggers, dispose on disable/update, reject stale generations and surface actionable startup/first-use failures at the correct boundary. Legacy plugins that change a visible first frame need a declarative equivalent or an audited demand boundary, not a silent behavior change. Test zero imports with startup sentinels, exact first-turn tool/event parity, actual marketplace provider and live-client first-use, failure/concurrency/disposal, and first-use latency separately. Interleave 0/50 and retain the realistic market cohort and absolute gates. A few milliseconds is a goal for first-use imports, not an established result.
5. #4 transport/poll removal (not started): trace from supervisor ready signal to Rust/Web connection and bootstrap handoff before replacing polling with event-driven notification. Do not drop updates, duplicate Host activation or weaken close/error behavior. #6 only if an actual restore path exists; no cached transcript or first-frame work. Do not resume the cancelled persistent-host proposal.

## Publication

Stage explicit paths, never the reference store. The pre-push hook needs a local `gpui-rust-rewrite` ref; if it says `fatal: bad revision 'gpui-rust-rewrite'`, restore the missing ref with `command git fetch origin refs/heads/gpui-rust-rewrite:refs/heads/gpui-rust-rewrite` (used successfully for WIP). Use `command git push` to avoid shell wrappers. Keep normal hooks and use the authorized identity:

```sh
# Put the intended commit message in /tmp/msgfile, then:
python3 -c 'import subprocess; subprocess.run(["git","-c","user.name=Nehal K","-c","user.email=sloemodzn@gmail.com","commit","-F","/tmp/msgfile"])'
command git push
```

The authorized Python command does not propagate subprocess status: check hook output and `git status`/HEAD before pushing. Do not bypass hooks. Earlier `doc-sync` reported missing bilingual pairing for the app README and `docs/architecture.md: 2457 words exceeds the 2410-word ceiling`; the trace README edit was removed and the architecture count was pre-existing. If the actual hook blocks on an unrelated failure, capture it and escalate; do not change unrelated documentation. Verify published refs with `command git ls-remote --heads origin claude/inspiring-dirac-t3bb9n claude/startup-composer-wip`.
