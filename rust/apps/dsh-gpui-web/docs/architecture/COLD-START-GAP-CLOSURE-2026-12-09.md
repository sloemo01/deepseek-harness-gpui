# Cold-start gap closure measurement — 2026-12-09

Measured: 2026-12-09 09:50–10:35 UTC
Repository: `sloemo01/deepseek-harness-gpui`
Branch: `claude/inspiring-dirac-t3bb9n`
Host: Apple M4 Pro (Virtual), macOS 26.6.2

This is a measurement record, not a product document. It covers the wartime assignment to close the purge-cold `input.ready` gap against the recorded opencode-rune bar of 557 ms. The target was not reached. The input path improved substantially, but the remaining purge-cold cost is dominated by macOS shared-cache, AppKit, window creation, and binary page-in work that an application startup change cannot remove.

## Fixed artifacts

Raw launch rows are committed beside this document:

| artifact | contents |
|---|---|
| `cold-start-gap-2026-12-09/baseline-cold.jsonl` | 10 cold runs at pre-fix commit `377c56cfdc01dde2a3503072411231a489cbc1de` |
| `cold-start-gap-2026-12-09/fix1-defer-input-path-cold.jsonl` | 10 cold runs after deferring renderer and browser-menu setup |
| `cold-start-gap-2026-12-09/fix2-font-overlap-cold.jsonl` | first 10-run cold block after overlapping font conversion |
| `cold-start-gap-2026-12-09/fix2-repeat-allmodes-partial.jsonl` | repeated fix2 cold control plus 5 warm rows; the run stopped on the trace corruption fixed later |
| `cold-start-gap-2026-12-09/fix2-trace-cold1.jsonl` | one full detailed fix2 trace |
| `cold-start-gap-2026-12-09/final-allmodes.jsonl` | final 10 cold + 10 warm + 10 first-after-update rows |
| `cold-start-gap-2026-12-09/final-traces/` | full final cold and warm traces used for phase decomposition |

Measured final source commit at measurement time: `fe242fd085e5554ba0bdd334a77e4c756a94686b`.
After the required shared-branch rebase, the equivalent branch commit is `79134af30f29b42622d3b586c4e539981f571a88`.
The measurement predates incoming commits `d1edd28c5`, `b19f9f440` and `184c81a7c`; those commits are present under the rebased patch but were not part of the measured binary.
Binary identity for that final measurement:

| binary | SHA-256 |
|---|---|
| `rust/target/release/dsh-native` | `3107e58c0f4b4031ad5d33aedd7568fc2e8217770b28bdfed38cefe6624d0359` |
| `rust/target/release/dsh` | `8a02f6e4817d0cdc157292fd3dcbafb8ba4414ec8caa234b77dd88d54a861690` |

Pre-fix binary identity at `377c56cfdc01dde2a3503072411231a489cbc1de`:

| binary | SHA-256 |
|---|---|
| `rust/target/release/dsh-native` | `4f277b33358273acd430c9321e4c6b342da7237a80f2fa53d912ad73bb88d50b` |
| `rust/target/release/dsh` | `a933714c9707a236cec2e99a22c212f64784ba36e29c5126edde86ee951545fb` |

The fixture was the same `orig-count-0` copy used by the Goal 11 measurements: compatibility mode, zero installed synthetic plugins, session `session-b5b28b21-d7e8-4571-94ba-355782af7c57`, supervised embedded Host, release binaries, 8 second observation, one launch at a time. These are release-binary harness measurements, not packaged `DSH.app` measurements.

Exact final command:

```sh
cd /Users/devin/repos/deepseek-harness-gpui/rust
env -u DSH_PLUGIN_TREE \
  DSH_PLUGIN_LOAD_MODE=compat \
  DSH_NODE_EXECUTABLE=/Users/devin/g11-runtime/runtime/bin/node \
  DSH_NPM_EXECUTABLE=/Users/devin/g11-npm-offline \
  /opt/homebrew/bin/python3.12 apps/dsh-gpui-web/tools/launch-bench.py \
  --release --host supervised --runs 10 --rss --footprint \
  --observe-seconds 8 \
  --plugin-cohort /Users/devin/g11-fixtures/orig-count-0 \
  --plugin-count 0 \
  --fixture-session session-b5b28b21-d7e8-4571-94ba-355782af7c57 \
  --jsonl /Users/devin/cold-results/final-allmodes.jsonl
```

## Result against the recorded bar

Milliseconds are `median/p90`; memory is median KiB at 8 seconds. The target column refers to the recorded opencode-rune cold bars, not to a new oracle run.

| build | mode | process.start | frame.first.presented | input.ready | shell.live | content.live | client RSS |
|---|---|---:|---:|---:|---:|---:|---:|
| pre-fix `377c56cf` | cold | 264.0/438 | 1345.0/1729 | 1286.0/1620 | 1503.5/1962 | 1507.0/1997 | 180,664 |
| fix1 | cold | 276.0/428 | 1020.0/1486 | 836.5/1174 | 1070.5/1644 | 1083.5/1659 | 158,320 |
| fix2 first block | cold | 425.0/465 | 1186.5/1304 | 919.0/1037 | 1187.0/1304 | 1196.0/1293 | 159,200 |
| fix2 repeated control | cold | 435.0/521 | 1183.5/1324 | 941.0/1069 | 1183.5/1324 | 1203.5/1339 | 159,224 |
| final | cold | 285.5/383 | 960.5/1055 | **769.5/836** | 2169.5/2805 | 2187.5/2829 | 159,920 |
| recorded bar | cold | — | — | **557** | **557** | **605** | — |

Final cold misses:

| mark | final median | bar | miss |
|---|---:|---:|---:|
| input.ready | 769.5 ms | 557 ms | +212.5 ms |
| shell.live | 2169.5 ms | 557 ms | +1612.5 ms |
| content.live | 2187.5 ms | 605 ms | +1582.5 ms |

The input path improved by 516.5 ms median from the pre-fix baseline. The target still missed. Even the best final cold run was 705 ms `input.ready`; no final run beat 557 ms.

## Warm and first-after-update regression check

The Goal 11 pre-fix warm control was measured at earlier commit `e68886068ed6c70b873ad63adcd1e6fd145f7a7a`; use it as a directional baseline, not an exact same-commit control.

| build | mode | frame.first.presented | input.ready | shell.live | content.live | client RSS |
|---|---|---:|---:|---:|---:|---:|
| Goal 11 pre-fix | warm | 187.5/234 | 171.0/214 | 256.5/431 | 252.5/423 | 180,376 |
| final | warm | 174.0/213 | **86.5/97** | **751.5/765** | **754.0/767** | 159,672 |
| Goal 11 pre-fix | first-after-update | 281.5/301 | 230.5/301 | 345.5/614 | 350.5/642 | 180,120 |
| final | first-after-update | 232.0/243 | **127.0/140** | **876.5/957** | **895.0/980** | 160,088 |

Input startup does not regress: warm `input.ready` improves by 84.5 ms and first-after-update `input.ready` by 103.5 ms. Client RSS improves by about 20 MiB; worker RSS is unchanged at about 156 MiB, and client physical footprint is effectively unchanged at about 107 MiB.

Warm and first-after-update `shell.live`/`content.live` do regress on the final integrated branch. That regression is not caused by the input-path commits here; see [Integrated-branch shell/content regression](#integrated-branch-shellcontent-regression).

## Final cold phase decomposition

Values are milliseconds after `process.start`, medians across the 10 committed full cold traces.

| phase | median | range |
|---|---:|---:|
| launch claim + backend spawn | 7 | 6–11 |
| AppKit application initialization | 300.5 | 262–330 |
| platform/UI initialization | 4 | 4–5 |
| native window creation before renderer spawn | 148 | 121–186 |
| root and composer construction | 13 | 10–53 |
| **post-main input.ready** | **476** | **449–524** |
| GPU initialization duration (overlapped) | 91.5 | 80–109 |
| input.ready to first presented frame | 195.5 | 73–252 |
| first frame to shell.live | 1228 | 1127–1819 |

The backend spawn and single-instance claim are not meaningful input costs. Composer construction is only about 13 ms. The input path is instead:

1. dyld/page-in before `main` (`process.start`, median 285.5 ms even for this unstripped release binary);
2. AppKit initialization, about 300 ms after `process.start`;
3. native window creation, about 148 ms;
4. about 17 ms of remaining platform/UI/input work.

The committed architecture verdict explains why the first three cannot reach the recorded bar after `sudo purge`: even a 70 KB empty AppKit control pays 190–440 ms before `main` and 800–1390 ms to first draw in that state because the faults are in the operating system's shared-cache and WindowServer paths. Adding the lowest observed empty-app pre-main floor (190 ms) to this build's post-main input median (476 ms) gives 666 ms, already above the 557 ms bar. This is the part of the gap that cannot be closed honestly under the purge-cold method. It also means the recorded opencode-rune bar was probably not produced in the same purge state; no oracle rerun was available here.

## Fixes and measured effect

### Fix 1: defer renderer and browser-menu setup

Measurement-time commit `1f96cef72`; after the final shared-branch rebase, equivalent branch commit `64d3a04c2cdd75badfa2c7dfb6db7537999f47b2` (`gpui-web: defer renderer and WebKit setup off input path`).

The Metal adapter/device/surface/pipeline initialization now starts on a renderer initialization thread instead of blocking window and composer construction. The browser Edit menu is installed when the first WebKit surface needs it rather than during platform installation.

Measured cold effect at the same pre-rebase base:

- `input.ready`: 1286.0 → 836.5 ms median (-449.5 ms);
- `frame.first.presented`: 1345.0 → 1020.0 ms median (-325.0 ms);
- client RSS: 180,664 → 158,320 KiB median.

The measurement combines the renderer and menu changes, so this record does not split the -449.5 ms between them.

### Fix 2: overlap embedded font conversion

Measurement-time commit `2b9d817dd`; after the final shared-branch rebase, equivalent branch commit `525ff31b864c1e209bef244fe8f3f5540a65d933` (`gpui-web: overlap bundled font conversion with launch`).

Bundled Inter, JetBrains Mono, and Montserrat WOFF2 conversion runs on worker threads while AppKit initialization is occupied; registration joins those conversions before first text use. Detailed traces show platform/UI initialization at 4–5 ms, but the repeated cold blocks did not isolate a statistically meaningful end-to-end improvement over fix1: post-main `input.ready` stayed in the same roughly 476–512 ms band. Treat this as a small structural overlap, not as a demonstrated large win.

### Fix 3: remove eager Metal device creation and repair trace writes

Measurement-time commit `fe242fd08`; after the final shared-branch rebase, equivalent branch commit `79134af30f29b42622d3b586c4e539981f571a88` (`gpui-web: keep Metal device setup off window creation`).

`new_layer` no longer creates the default Metal device merely to seed `CAMetalLayer`; `wgpu` assigns the device when configuring the surface. Detailed traces show native window creation before renderer spawn at 148 ms median, versus 171 ms in the fix2 traces. The layer is retained across asynchronous initialization instead of passing an unretained raw pointer. Launch trace rows are written with one append because concurrent renderer marks corrupted one warm JSONL row in the repeated fix2 run.

Final post-main cold `input.ready` is 476 ms median. The absolute final cold median improved to 769.5 ms because this block happened to have lower page-in cost than the fix2 blocks; process-start medians varied from 264 to 435 ms across identical-shape blocks, so do not attribute that whole absolute difference to code after fix1.

## Integrated-branch shell/content regression

The final branch contains orchestrator/session-parity commits that arrived while this work was underway. Those commits are outside the input path but change live Session lifecycle behavior in `rust/apps/web/src/backend.rs`, `rust/crates/cordis/src/js_bridge/node_worker.rs`, and `rust/crates/boot/app-boot/src/units/u093a/`.

The regression is visible by comparing the pre-rebase fix2 binary with the final post-rebase binary:

| binary | mode | shell.live | content.live |
|---|---|---:|---:|
| fix2 pre-rebase, 5 warm rows before the trace failure | warm | 206 ms median | 175 ms median |
| final post-rebase, 10 warm rows | warm | 751.5 ms median | 754.0 ms median |
| fix2 repeated pre-rebase cold control | cold | 1183.5 ms median | 1203.5 ms median |
| final post-rebase cold | cold | 2169.5 ms median | 2187.5 ms median |

Final traces show first paint at 174 ms warm / 960.5 ms cold, then no transcript or sidebar rows until about 750 ms warm / 2.0–2.8 seconds cold. The exact 750 ms warm plateau coincides with `TITLE_DEFER_LIMIT` in `rust/apps/web/src/title_plane.rs`, but this record does not prove that timer is the only cause. The relevant incoming diff also makes live rows decode through materialized Sessions, resumes Sessions through live agent resolution, and appends constructor/resume `session/end-seed` repair events.

No forbidden file was edited. The input-path fixes here did not need `node_worker.rs`, `backend.rs`, or `u093a`: the backend spawn is parallel and only 7 ms of the input path, and content data is not needed for composer construction.

Proposed orchestrator-owned direction, rather than a patch I can verify from the forbidden files:

1. In `rust/apps/web/src/backend.rs`, keep passive list rows and history pages on the indexed/non-activating read path even when a Session is incidentally materialized by lifecycle registration; use the live object only for rows that are genuinely active.
2. Emit the persisted history/list baseline before `resolve_agent` completion, then reconcile live follow events when activation finishes. Do not block the first passive `session/events` page behind live-agent construction or title repair work.
3. If the 750 ms title deferral is implicated, restrict it to newly admitted user turns rather than replayed historical events during Session resume.

I did not implement or measure that proposal because the owning files are forbidden and the exact oracle-lifecycle constraint belongs to the orchestrator.

## Behavior disclosures and remaining limits

- The native window can become visible before GPU initialization completes. The first presented content still arrives earlier than before, and focus remains close to first presentation, but there is a short window-chrome-before-content interval that did not exist in the synchronous renderer shape.
- The renderer's Metal surface operations now run on the initialization thread through `wgpu`'s thread-safe surface abstraction; the backing layer is retained for that handoff.
- `input.ready` is composer construction, not proof of visible feedback or completed transcript restore.
- The 0-plugin cohort measures no real plugin JavaScript or browser-hosted plugin surface.
- No packaged `DSH.app` or `dist` profile binary was measured. A smaller stripped binary can reduce page-in cost, but the empty-AppKit control floor shows binary-size work cannot by itself make purge-cold `input.ready` beat 557 ms.
- The worker remains about 156 MiB RSS even with zero plugins. That is a memory problem, but it is not the cold input.path bottleneck.
