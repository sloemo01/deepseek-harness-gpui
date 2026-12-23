# Cold input residual verdict — 2026-12-09

Measured: 2026-12-09 19:40–19:55 PST
Repository: `sloemo01/deepseek-harness-gpui`
Branch: `claude/inspiring-dirac-t3bb9n`
Branch head inspected: `4e93c6c87b7cd09476fe4a4befd04852ce4ee911`
Host: Apple M4 Pro (Virtual), macOS 26.6.2

This is a measurement record, not a product document. It answers whether the remaining purge-cold `input.ready` residual can be closed by a safe behavior-preserving startup edit. The verdict is **no**: in the packaged zero-composition control, the clearly application-controlled composer/platform portion of the input path is single-digit milliseconds, while the residual target gap is 212.5 ms. The measured cost is concentrated before Rust `main`, in AppKit application initialization, and in native window creation.

No product code was changed. Therefore the zero-composition control, warm start, and memory cannot regress as a result of this assignment. The loader-enabled warm-start and memory-scaling measurement was not started; that remains gated on the orchestrator saying the host side has landed.

## Artifact currency

The packaged application remains `/Users/devin/g13-app/DSH.app`; measured `Contents/MacOS/dsh-native` SHA-256 is `c892d72035f3c8b230be48be73319c4e0da7bb97e2105ed57b6b45e5c6d77a67` after the ad-hoc structural signature used for packaging verification.

The branch has moved since that package was assembled, but the native input path has not materially changed. Since cold-start measurement commit `79134af30f29b42622d3b586c4e539981f571a88`, the only commit touching the inspected startup/font files is `fc4f0f4079757b6e1fae2d91992978c2e6db7e00`; it adds wasm-only sequential font conversion while preserving the existing native parallel prewarm path. The large loader and guard commits affect backend/worker activation after the input path measured here, although any added code can still contribute to the binary page-in cost discussed below.

## Final optimized input decomposition

The previous same-harness optimized release-binary measurement had cold `input.ready` median 769.5 ms. Its committed full-trace decomposition after `process.start` was:

| phase after `process.start` | median ms |
|---|---:|
| launch claim + backend spawn | 7 |
| AppKit application initialization | 300.5 |
| platform/UI initialization | 4 |
| native window creation before renderer spawn | 148 |
| root and composer construction | 13 |
| post-main `input.ready` | 476 |

Thus the optimized input path already had only about 17 ms of platform/UI/composer work outside OS application and window initialization. Backend spawn was parallel and 7 ms. The packaged zero-composition measurement below independently confirms that distribution in the shipping artifact.

## Packaged zero-composition decomposition

The zero-composition fixture has no session rows and produces no Node worker. This removes plugin activation, sidebar reconciliation, and worker startup from the input measurement. Five purge-cold runs used the packaged binary copied by the same APFS-clone policy as the existing goal-11 input harness, with `RUST_LOG` unset. Stage-local medians below are medians of each mark across runs; as with all median timelines, adjacent differences are descriptive rather than exact per-run interval medians.

| interval or mark | median ms | evidence |
|---|---:|---|
| external launch → `process.start` | 585 | executable/dyld/shared-cache cost before the first Rust mark |
| `process.start` → `gpui.callback` | 439 | `NSApplication` startup through `applicationDidFinishLaunching` |
| `gpui.callback` → `window.open.start` | 3 | application/platform initialization under DSH control |
| `window.open.start` → `window.root.start` | 257 | native window creation and GPUI window platform wiring before root construction |
| `window.root.start` → `input.ready` | 3 | root and composer construction under DSH control |
| external launch → `input.ready` | **1287** | complete measured cold input path |

Per-run interval medians tell the same story: AppKit initialization is 489 ms, post-callback application initialization 4 ms, native window setup 257 ms, and root/composer construction 3 ms. The application-controlled portion available for ordinary startup optimization is therefore about **7 ms**, not 212.5 ms.

The same zero-composition runs reached `frame.first.presented` at a median 1367 ms and `focus.ready` at 1845 ms. `shell.live` is absent by design because the zero-composition control has no backend-reconciled session row.

Exact command:

```sh
/opt/homebrew/bin/python3.12 \
  rust/apps/dsh-gpui-web/docs/architecture/goal-11-measurements/cold-input-residual/input-path-zero-decomp.py \
  --store /Users/devin/g11p-stores/zero-composition \
  --jsonl /Users/devin/g11p-results/copy-zero-input-nolog.jsonl \
  --runs 5 --observe-seconds 4 --copy-binary
```

Raw rows: [copy-zero-input-nolog.jsonl](goal-11-measurements/cold-input-residual/copy-zero-input-nolog.jsonl).
Harness copy: [input-path-zero-decomp.py](goal-11-measurements/cold-input-residual/input-path-zero-decomp.py).

## Bare AppKit control

A 70 KB-class Objective-C control reproduced the same cost distribution without DSH, Rust, GPUI, wgpu, a backend, plugins, or a compositor scene. It measured `[NSApplication sharedApplication]`, `finishLaunching`, `NSWindow` creation, view setup, `makeKeyAndOrderFront`, and the final position write separately. Six purge-cold runs per variant produced these medians:

| control phase | normal ms | deferred-window ms | reposition-before-show ms |
|---|---:|---:|---:|
| process spawn before `main` | 386.0 | 383.0 | 388.5 |
| `NSApplication sharedApplication` | 617.5 | 657.5 | 542.5 |
| `finishLaunching` | 7.5 | 14.0 | 12.5 |
| `NSWindow` allocation/init | 408.0 | 322.5 | 429.5 |
| view/layer/responder setup | 2.0 | 1.5 | 1.5 |
| `makeKeyAndOrderFront` | 6.0 | 71.0 | 5.0 |
| post-show position write | 3.0 | 3.0 | 0.0 |
| in-process total | 1023.5 | 1075.0 | 1084.0 |
| external wall | 1425.0 | 1497.0 | 1536.0 |

Two possible window-call optimizations are excluded by this evidence:

- `defer:YES` only moves cost into `makeKeyAndOrderFront` and makes the total worse, not better.
- Moving the final top-left position write before showing the window removes only the 3 ms post-show write; it cannot matter against a 212.5 ms gap.

The control's view/layer/responder setup is only 1.5–2 ms, so the remaining window cost is not a collection of removable GPUI message sends. It is inside `NSWindow` creation itself. Likewise, `finishLaunching` is small; the dominant application cost is the initial `NSApplication` object/framework initialization.

Control source and raw output:

- [nswin-granular-test-param.m](goal-11-measurements/cold-input-residual/nswin-granular-test-param.m)
- [measure-granular-args.py](goal-11-measurements/cold-input-residual/measure-granular-args.py)
- [granular-variants.txt](goal-11-measurements/cold-input-residual/granular-variants.txt)

Exact control commands:

```sh
clang -O2 -fobjc-arc -framework Cocoa \
  /Users/devin/cold-results/nswin-granular-test-param.m \
  -o /Users/devin/cold-results/nswin-granular-test-param
/opt/homebrew/bin/python3.12 /Users/devin/cold-results/measure-granular-args.py
```

## Why the residual is not closable as assigned

The recorded target gap is +212.5 ms from the final same-harness cold `input.ready` median 769.5 ms to the recorded opencode-rune bar of 557 ms. The packaged zero-composition evidence leaves only two conceivable cost centers large enough to matter:

1. executable/dyld/shared-cache page-in before `process.start`; and
2. macOS AppKit/application/window initialization after it.

The first is influenced by binary size, but shrinking the 79 MB monolithic native binary is an architecture/feature-partitioning project, not a behavior-preserving startup edit. The second is framework and WindowServer cost. The measured DSH-controlled platform and composer work is single-digit milliseconds in the zero-composition input path. Even deleting all of it would not close the gap.

The recorded bar also does not appear to be a same-state purge-cold oracle measurement. In the committed same-machine goal-11 comparison, packaged OpenCode Rune's cold composer proxy median was **3257 ms**, while its warm median was **496 ms**. The recorded 557 ms “cold” bar is numerically close to the measured warm/daemon-resident floor, not to a purge-cold launch on this machine. Comparing DSH purge-cold input to that bar therefore mixes launch states.

This does not prove a universal theoretical macOS floor: purge cost varies with shared-cache and memory pressure, and the bare control is not the product. It does prove the narrower assignment verdict: there is no measured, safe, behavior-preserving application startup edit available that can plausibly remove 212.5 ms from this input path without merely moving work later or redefining readiness.

## Controls and boundaries

- Product code diff from this assignment: none.
- Zero-composition control: unchanged by construction; the repeated control remains far above the bar rather than showing a regression caused by a fix.
- Warm start and memory: unchanged by construction; no product-code delta exists to regress them.
- Loader-enabled warm-start/memory scaling: not started.
- The packaged-binary harness copies the same packaged executable bytes with an APFS clone before launch, matching the existing goal-11 input-harness methodology. It does not measure LaunchServices or the launcher trampoline.
