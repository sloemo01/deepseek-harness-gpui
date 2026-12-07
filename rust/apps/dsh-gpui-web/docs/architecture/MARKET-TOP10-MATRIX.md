# Market top-10 plugin compatibility matrix

**Role:** ground-truth compatibility matrix for the highest-starred market plugins in the packaged DSH native macOS app.
**Measured build:** branch `claude/inspiring-dirac-t3bb9n` at `8d390829cf2d98c522bedcb6f75f8abae8f0dcad` (`Isolate shared plugin seat measurement`), including lazy/deferred plugin startup behind settled native content, isolated shared-seat measurement, intrinsic shared-seat measurement, first-frame WebKit mounting gating, install-time mechanism classification, forced plugin-runtime redraw, reduced accelerated surface counting, index-inject shared-runtime compositing, dynamic-only slot mirrors, additive-DOM ghost-root projection, deterministic desktop plugin storage origin, shared-overlay GPUI slot surfaces, and the slim anchor root. Packaged-app SHA-256 after the measurement VM's replacement signature: `dsh-native` `4ea08007723ecbdddf6490cd9675eb55559dae35133be6708b06046c5325b891`, embedded `dsh` `5b8b576ef9c2d18b43a53e8bd0ab268d402f45be188ad91558f2cabdb1efc6a4`.
**Runtime:** Apple M4 Pro VM, macOS 26.6.2, packaged `DSH.app`, Node v24.22.3, Command Code `deepseek/deepseek-v4.1-flash` with medium reasoning.

This document is measurement data for the bridge lanes. It does not propose or implement bridge fixes.

## Method

For every plugin:

1. Created a fresh packaged-app desktop profile with only `@deepseek-ai/dsh-base`, `@deepseek-ai/dsh-web-app`, and the market plugin in `package.json`; installed with pnpm/npm because the CLI refuses desktop-profile plugin installation.
2. Booted the signed packaged app and completed one real Command Code model turn. Every native run reported `backendReady=true`, `completedTurns=1`, and `sessionRows=1` (`assistantBytes=14` for the exact-echo probes; GenUI intentionally returned a longer JSON payload).
3. Repeated the same install and turn in the plain TypeScript web client (“oracle”) in Chrome.
4. Captured the composer after the turn, right panel, plugin detail page, Settings home, and plugin Settings section where the plugin registers one.
5. Recorded physical memory with macOS `footprint -j` immediately after the turn and again at the end of the replay.

The oracle is the rendering reference, not a claim that every oracle behavior is desirable. The native screenshots are the authoritative native result for this build.

### Evidence caveats

- **Settings bodies were captured 8 s after selecting the row in the current full matrix.** All five plugin bodies were blank or miscomposited, so this is not merely a capture deadline.
- **MarkText editor activation is not proven.** The current native Start page shows no MarkText entry by default, and this harness did not successfully open a Markdown file in either runtime. Treat MarkText as untested beyond install/boot/model-turn health, not as an editor acceptance test.
- **Memory is a whole-tree physical footprint, not marginal plugin heap cost.** In the current build every case had one WebContent process at both sample points, so the old process-startup race is gone. The end-state sample is still taken while Settings suppresses normal surfaces, and V8/WebKit allocator state makes small deltas noisy.
- `pluginUnhosted` is not used as per-plugin evidence: it contains many first-party pending slots and does not reliably identify the registrant.

## Executive matrix

| Plugin | Market stars / tested package | Oracle reference | Packaged-native verdict | Exact missing or failing mechanism | Tier | Walls exercised |
|---|---:|---|---|---|---|---|
| Wallpaper Engine | 8.9K / `dsh-plugin-wallpaper-engine@1.5.2` | Dark liquid-glass transformation with mascot/overlay and first-run modal; no local external Wallpaper Engine scene was proven | **Broken/misrendered.** Conversation becomes a black low-contrast surface while sidebar/composer remain light; no mascot or oracle glass composition is visible | Direct `document.body` layer insertion; WebGL/WebGL2/canvas/video/iframe-capable scene machinery; broad destructive CSS and `[data-slot]` host patching. Native cannot map those host-DOM rewrites onto GPUI regions; the shared overlay exposes enough of the layer/global CSS to black out content but not enough for correct composition | **Hard-D** | 1, 2, 3, 7 |
| Whale Widget | 7.5K / `dsh-whale-widget@0.4.2` | Large chibi whale/maid overlay at bottom-right | **Absent.** Native remains stock; plugin page shows the unsupported badge | The plugin depends on boot HTML injection through `webserver/index-inject` / `webServer.tapIndex` loading `/dsh-whale/widget.js`, then direct `document.body` DOM/audio/menu nodes. The shared-runtime index-inject path now exists but the widget still does not appear; this run does not isolate whether the remaining failure is script fetch/execution, host API absence, or overlay compositing | **Fake D** | 3, 6, 7 |
| Better Sidebar | 5.4K / `dsh-better-sidebar@0.33.0` | Right panel becomes tiled Files/Git/Terminal/Tasks/Side Chat cards | **Major failure/regression.** Native right panel is completely empty rather than either the oracle tiled Better Sidebar cards or the stock standard cards; the plugin detail still reports one running component. Settings row is discovered but body blank; plugin is badged unsupported | Clean React registrations exist, but full behavior depends on host-layout DOM lookup/rewrites (`#root [data-slot="main.conversation"]` etc.), observers, sidebar service routes, editor/terminal surfaces, and State 2 ownership. At this build the shared runtime reports the component running while no right-panel surface reaches the reserved native region; `settings.section.icon` is also unhosted | **Hard-D** (with Bucket-C islands) | 2, 6, 7 |
| GenUI | 1.1K / `@changfenhuang/dsh-genui@0.17.0` | `dsh-ui` fenced reply becomes a rendered “GenUI Probe” stat card/sparkline | **Absent.** Native shows the raw JSON code block | `conversation.chat.markdown.fence` is a wrapper slot and `tool.call.toolview` is pending/unhosted, so fence interception and tool-view rendering never reach native. Full GenUI also includes canvas/3D/mermaid/iframe-capable rendering | **Hard-D overall** (simple cards are JSC-able subset) | 2, 6 |
| Claude Style | 789 / `dsh-claude-style@0.22.8` | Complete Claude-like shell: brand, right context meter, custom composer, crab mascot | **Main transformation absent.** Only minor warm accent leakage is visible; no Claude shell, context meter, or mascot. Unsupported badge shown | No slot registration boundary; extensive `querySelector`/`[data-slot]` selectors, MutationObserver-driven DOM replacement, global CSS/font/asset injection, direct body additions | **Hard-D** | 2, 3 |
| Plugin Hub | 587 / `dsh-plugin@2.4.4` | Settings section renders a complete marketplace: search, categories, 7,913 plugins, install buttons | **Discovered but body blank.** Native Settings nav shows `Plugin Hub`; selecting it leaves the body empty | The plugin is a clean `settings.section` React registration. The failure is therefore in the native settings viewport/surface path, not in plugin mechanism coverage; this run does not establish whether the surface never mounted or was occluded/transparent | **Bucket C true** | 6 |
| MarkText | 500 / `dsh-marktext@0.1.17` | No visible default composer change; editor requires file activation | **Not user-visible by default.** Native Start page shows only the stock standard cards; editor activation remains unverified | The editor body is an iframe hosting a Muya-like editor with host open/save messaging. Even though `sidebar.right.pane.tab` is mapped, the content is iframe/editor infrastructure rather than JSC-native UI | **Hard-D** | 1, 6 |
| Liang Skin | 426 / `@leon___/dsh-client-liang-intensity-skin@0.1.21` | Light-gray skin plus large right-side portrait/backdrop and composer intensity slider | **Broken/misrendered; regression from the slim-anchor pass.** Native is again a black low-contrast surface rather than the previous readable dark/gold composition; the portrait/backdrop and visible composer intensity control remain absent. The Settings capture is a miscomposited dark/transparent duplication with package-detail content bleeding through instead of the oracle Liang controls | Clean `settings.section`, bundle config, and `conversation.input.right` registrations coexist with body-level backdrop injection, MutationObservers, and global skin CSS. Across the shared-seat correction and deferred-startup/seat-measurement series those global/body mutations remain unisolated, and the readable partial composition has not returned | **Fake D** (with hard-D CSS tail) | 2, 3, 6 |
| Whale Girl | 422 / `whale-girl@0.2.4` | Bottom-right whale-girl mascot | **Absent.** Native remains stock; the detail page is badged unsupported | Mascot host is appended directly to `document.body`; dialog/inert state is synchronized with a MutationObserver. No declarative slot or index injection exists for the visible mascot | **Fake D** | 3, 6 |
| Codex UI | 323 / `@michengai/dsh-codex-ui@2.4.18` | Dramatically restyled shell: floating rounded navigation, narrower centered conversation, compact sidebar, input-history hint | **Mostly absent.** Native remains stock; no input-history/dock transformation; unsupported badge shown | Mixed clean dock/settings registrations plus destructive seam scanning, `querySelector`, MutationObservers, direct `innerHTML` mutation, composer/sidebar/theme DOM rewrites. Key regions (`conversation.hero.workspace`, `sidebar.session.action`, `contextMenu.icon`, composer internals) are pending or wrapper slots | **Hard-D** (with Bucket-C islands) | 2, 3, 6 |

## Visual evidence index

Each link is committed under `market-top10/`.

| Plugin | Native after turn | Oracle after turn | Additional decisive evidence |
|---|---|---|---|
| Wallpaper Engine | [native](market-top10/wallpaper-engine-native-after.png) | [oracle](market-top10/wallpaper-engine-oracle-after.png) | [blank native settings body](market-top10/wallpaper-engine-native-settings-section.png), [oracle settings](market-top10/wallpaper-engine-oracle-settings-section.png) |
| Whale Widget | [native](market-top10/whale-widget-native-after.png) | [oracle](market-top10/whale-widget-oracle-after.png) | [native detail badge](market-top10/whale-widget-native-detail.png) |
| Better Sidebar | [native](market-top10/better-sidebar-native-after.png) | [oracle](market-top10/better-sidebar-oracle-after.png) | [blank native right panel](market-top10/better-sidebar-native-right.png), [tiled oracle right panel](market-top10/better-sidebar-oracle-right.png), [blank native settings](market-top10/better-sidebar-native-settings-section.png) |
| GenUI | [native raw code block](market-top10/genui-native-after.png) | [oracle rendered stat card](market-top10/genui-oracle-after.png) | [native detail](market-top10/genui-native-detail.png) |
| Claude Style | [native](market-top10/claude-style-native-after.png) | [oracle](market-top10/claude-style-oracle-after.png) | [native unsupported badge](market-top10/claude-style-native-detail.png) |
| Plugin Hub | [native](market-top10/plugin-hub-native-after.png) | [oracle](market-top10/plugin-hub-oracle-after.png) | [blank native settings body](market-top10/plugin-hub-native-settings-section.png), [oracle marketplace settings](market-top10/plugin-hub-oracle-settings-section.png) |
| MarkText | [native](market-top10/marktext-native-after.png) | [oracle](market-top10/marktext-oracle-after.png) | [stock native right panel](market-top10/marktext-native-right.png) |
| Liang Skin | [native](market-top10/liang-skin-native-after.png) | [oracle](market-top10/liang-skin-oracle-after.png) | [miscomposited native settings body](market-top10/liang-skin-native-settings-section.png), [oracle settings](market-top10/liang-skin-oracle-settings-section.png) |
| Whale Girl | [native](market-top10/whale-girl-native-after.png) | [oracle](market-top10/whale-girl-oracle-after.png) | [native unsupported badge](market-top10/whale-girl-native-detail.png) |
| Codex UI | [native](market-top10/codex-ui-native-after.png) | [oracle](market-top10/codex-ui-oracle-after.png) | [native unsupported badge](market-top10/codex-ui-native-detail.png), [blank native settings](market-top10/codex-ui-native-settings-section.png), [oracle settings](market-top10/codex-ui-oracle-settings-section.png) |

## Cross-plugin ground truths

### 1. The current unsupported-mechanism detector is useful but still not a compatibility verdict

At `8d390829c`, the `Unsupported in native app` badge is visible on the captured detail pages for Whale Widget, Better Sidebar, GenUI, Claude Style, Plugin Hub, Liang Skin, Whale Girl, and Codex UI. Wallpaper Engine's detail capture is not a reliable badge probe because the plugin has already blacked out/misrouted the Plugins page. MarkText is the important remaining false negative: no badge appears even though the editor body depends on iframe infrastructure.

The badge still does not identify the failing mechanism or prove that the plugin's main surface is destructive. Plugin Hub is the example: its primary marketplace is a clean React `settings.section`, yet it carries the badge and its Settings body is blank. Conversely, absence of a badge must not be interpreted as compatibility. The Whale Widget badge is also a detector-staleness signal in the other direction: index-inject now has a partial shared-runtime implementation, yet the badge still says unsupported and the widget still does not render.

### 2. Settings section discovery is ahead of settings body rendering

Wallpaper Engine, Better Sidebar, Plugin Hub, Liang Skin, and Codex UI all appear as native Settings navigation rows. Wallpaper Engine, Better Sidebar, Plugin Hub, and Codex UI still show a blank selected body. Liang Skin is not blank-white, but its capture is a dark/transparent duplicated composition with package-detail content bleeding through rather than the oracle Liang controls. Plugin Hub remains the decisive control because it is a clean React `settings.section` plugin with a rich oracle UI. This means the settings-body failure is not explained by destructive DOM patching.

### 3. Clean slot registration does not imply user-visible parity

Better Sidebar and Codex UI register many mapped slots, but their defining user value comes from restructuring host regions. At this build Better Sidebar reports one running component while the native right panel is empty, so even the stock fallback does not survive; Codex UI leaves the stock shell intact. MarkText no longer exposes the erroneous raw internal Start-page entry after the dynamic-entry filtering commit, but its actual editor path remains unverified.

### 4. Body overlays are common and currently invisible

Both mascot plugins render in the oracle by escaping the slot system. Whale Widget additionally depends on boot HTML injection; Whale Girl directly appends its host. Neither appears natively even after the shared-runtime index-inject/compositing commits. These remain good “Fake D” validation cases, but the exact remaining failure stage is not yet isolated.

### 5. GenUI is the clearest transcript-hosting failure

The oracle converts the fenced `dsh-ui` payload into a rendered stat card. Native renders the raw JSON code block. This isolates the missing `conversation.chat.markdown.fence` / `tool.call.toolview` hosting path without ambiguity.

## Memory ground truth

Current no-plugin control at `8d390829c`, measured with a fresh profile and one completed real turn:

- **After-turn footprint: 312.5 MiB**, three processes and **zero** WebContent processes (`node` 218.9 MiB, `dsh-native` 50.9 MiB, `dsh` 42.8 MiB). At this point the no-plugin run has not needed the plugin WebKit runtime, so this is not shape-matched to the plugin cases, which already have one WebContent process.
- **End-state Settings footprint: 531.4 MiB**, six processes, one `com.apple.WebKit.WebContent` (`node` 218.9 MiB, WebContent 184.5 MiB, `dsh-native` 61.1 MiB, `dsh` 46.7 MiB, GPU 11.0 MiB, Networking 9.6 MiB). This control opens the right panel, Plugins page, and Settings, but has no plugin detail page to open.

| Plugin | After-turn footprint | After-turn WebContent processes | End-state footprint | End-state WebContent processes |
|---|---:|---:|---:|---:|
| Wallpaper Engine | 588.5 MiB | 1 | 604.2 MiB | 1 |
| Whale Widget | 532.0 MiB | 1 | 556.2 MiB | 1 |
| Better Sidebar | 582.7 MiB | 1 | 568.2 MiB | 1 |
| GenUI | 545.6 MiB | 1 | 551.1 MiB | 1 |
| Claude Style | 543.5 MiB | 1 | 541.9 MiB | 1 |
| Plugin Hub | 526.4 MiB | 1 | 676.8 MiB | 1 |
| MarkText | 503.9 MiB | 1 | 515.4 MiB | 1 |
| Liang Skin | 517.6 MiB | 1 | 534.3 MiB | 1 |
| Whale Girl | 499.7 MiB | 1 | 511.8 MiB | 1 |
| Codex UI | 557.9 MiB | 1 | 548.0 MiB | 1 |

Independent before/after validation of the shared-runtime memory work:

- In the pre-shared-runtime `aa8157260`-shape build, the same harness produced **six or seven simultaneous WebContent processes** and **1.4–2.0 GiB** after-turn totals for Wallpaper Engine, Better Sidebar, GenUI, Claude Style, Plugin Hub, MarkText, Liang Skin, and Codex UI.
- In the `8d390829c` build, every one of the ten cases has **exactly one WebContent process both after the turn and at end state**, with after-turn totals of **499.7–588.5 MiB**. The one-WebContent memory breakthrough therefore still holds.
- Plugin Hub is the one large end-state outlier: its `node` process rises from **227.8 MiB after the turn** to **328.5 MiB at end state** (+100.7 MiB) after the Settings marketplace probe. This is a footprint observation, not yet leak attribution.
- These totals still do not isolate plugin live-heap cost. End-state values below the **531.4 MiB** no-plugin control are measurement variance/allocator state or replay-shape differences, not negative memory use. A controlled GC/heap snapshot harness is still needed for marginal per-plugin memory.

## Validation of the post-`59fa` bridge commits

Five full ten-plugin validation passes were run after the initial `59fa9eeb7` matrix:

1. At the `086160569` code shape (`4cd1cb9b8` additive-DOM ghost-root projection, `0d9640128` event-driven bridge lifecycle, and `086160569` deterministic desktop plugin storage origin), every plugin outcome remained materially unchanged.
2. At the `99a84e3ca` shared-overlay GPUI slot-surface build, plugin outcomes again remained materially unchanged while the one-WebContent memory shape held.
3. At the `cd12018a3` slim-anchor-root build, nine plugins remained materially unchanged. Liang Skin improved from a black low-contrast surface to a readable dark/gold composition, but still lacked the oracle portrait/backdrop and composer intensity control and still lacked correct settings-body rendering. After-turn memory dropped in every paired case by **29.6–75.4 MiB** versus `99a84e3ca`; the no-plugin control dropped by **30.3 MiB**.
4. At the `c451ebc97` build (after the five-commit series ending in `Correct shared plugin seat rendering`), no plugin reached oracle parity. Two user-visible regressions appeared relative to `cd12018a3`: Better Sidebar no longer showed even the stock right-panel fallback (the panel was empty while the plugin detail reported one running component), and Liang Skin returned from the readable dark/gold partial composition to a black low-contrast surface. Plugin Hub's Settings body remained blank, GenUI remained a raw code block, both mascots remained absent, and Wallpaper Engine/Claude Style/Codex UI remained materially non-parity. Because five commits landed together, that pass did not attribute either regression to a single commit without a bisection.
5. At the current `8d390829c` build (after `fbce265f1` deferred plugin startup and `8d390829c` isolated shared-seat measurement), no plugin reaches oracle parity. The two `c451ebc97` regressions persist: Better Sidebar's right panel is still empty despite one running component, and Liang Skin is still black/low-contrast rather than the prior readable partial composition or the oracle light-gray skin. Plugin Hub's Settings body remains blank, GenUI remains raw JSON, both mascots remain absent, and Wallpaper Engine/Claude Style/Codex UI remain materially non-parity. One positive correction is visible: the static `Unsupported in native app` badge reappears on the observed detail pages for Whale Widget, Better Sidebar, GenUI, Claude Style, Plugin Hub, Liang Skin, Whale Girl, and Codex UI after being absent in the `c451ebc97` captures. Because the two commits landed together, this matrix does not attribute the badge restoration or the persistent regressions to a single commit without a bisection.

Thus the newer commits are important architecture and memory enablers, but they still do **not** produce oracle parity for any of these ten market plugins. The committed native screenshots and memory table above are from the current `8d390829c` run; oracle screenshots remain the rendering reference for the same plugin versions.

## Oracle tool and compaction parity

Measured in the packaged native app and the plain TypeScript web oracle at `c451ebc97`, using one explicit real Command Code turn that required exactly one foreground `workflow` call with two child agents. Session-event evidence was read from the durable `session.v4.jsonl.zstd` files rather than inferred from visible text.

### `workflow` execution

**Verdict: packaged-native execution fails before the workflow starts.**

| Runtime | Durable execution evidence | Transcript evidence |
|---|---|---|
| Oracle web | 1 `workflow` tool call/result, 0 tool errors, 1 `tool-workflow/run-start`, 2 `tool-workflow/agent-start`, 2 `tool-workflow/agent-end`, 1 `tool-workflow/run-end`; result text contains `workflow "native-parity-probe" completed (2 agents)` and `workflow-parity-complete` | Dedicated workflow card appears while running and completes; right sidebar lists two subagents |
| Packaged native | 1 `workflow` tool call/result, 1 tool error, zero run-start/agent/run-end events | No workflow card or progress chrome can appear; the final transcript only has generic `Called tools` chrome with a red `Run workflow` error row |

The exact native tool error is:

```text
Error: workflow run failed: workflow execution failed (worker-exit): this.ctx.subprocess.resolveExecutable is not a function
```

The parent assistant still says `workflow-parent-done` because it was instructed to reply after the tool result; that text is not evidence of successful workflow execution. The blocking mechanism is therefore backend/host capability exposure (`subprocess.resolveExecutable`) before workflow run events exist, not merely missing transcript chrome.

### `workflow` transcript chrome

Oracle running state shows a separate durable workflow node beneath the generic `Run workflow` row:

- root card `native-parity-probe · 2 members · Running`;
- nested `probe · 2 members · Running 2` phase;
- child rows `child one` and `child two`, each `Running`;
- run and phase disclosure rows are expanded (`aria-expanded=true`);
- the right sidebar shows `Subagents · 2 in progress`.

Oracle completed state keeps the dedicated card: the root run disclosure remains expanded while the phase disclosure is collapsed (`aria-expanded=false`), and the sidebar changes to `2 completed`. Native never reaches this state. During the native turn the transcript shows only context-injection rows plus `Deep diving`; afterward it shows ordinary `Completed … / Called tools` chrome with the red workflow error row. There is no native `[data-workflow-run]`-equivalent card, no phase tree, no child rows, and no subagent sidebar entries.

Evidence: [oracle running](tool-parity/oracle-workflow-progress.png), [oracle completed](tool-parity/oracle-workflow-final-expanded.png), [native in-progress](tool-parity/native-workflow-progress.png), [native failed final chrome](tool-parity/native-workflow-final-expanded.png).

### Compaction command and presentation

**Execution verdict: manual `/compact` fails in packaged native.** The command is parsed and submitted, but native returns `compaction is not available for this agent`; durable native evidence has zero `compaction/start`, `compaction/summary`, and `compaction/end` events. The same command in oracle succeeds with one of each event and one `command/done` row. Evidence: [native command failure](tool-parity/native-compact-command-unavailable.png).

**Presentation verdict: native compaction chrome is not oracle parity.** Oracle does not use an inline dropdown. Its marker is a row reading `compact · Compacted 6 history items (~1396 tokens)`; the button has no `aria-expanded` state. Clicking it opens a right-sidebar document tab titled `Context summary` containing the formatted compaction summary; the transcript itself does not expand. Evidence: [oracle marker](tool-parity/oracle-compaction-marker.png), [oracle sidebar summary](tool-parity/oracle-compaction-sidebar-summary.png).

To isolate rendering independent of the native command failure, the oracle-generated compacted session file was copied verbatim into the packaged native session store and reopened. Native renders the marker, but clicking it toggles an inline expansion: the chevron changes direction and the full summary appears as a bordered card inside the transcript. The right sidebar does not gain a `Context summary` tab. Evidence: [native compacted marker](tool-parity/native-compacted-marker.png), [native inline expansion](tool-parity/native-compaction-inline-expanded.png).

The precise delta is therefore:

| Surface | Oracle | Packaged native |
|---|---|---|
| Manual `/compact` execution | Succeeds | Fails: `compaction is not available for this agent` |
| Compaction marker behavior | Opens right-sidebar `Context summary` document | Expands/collapses summary inline in transcript |
| Inline summary | Not shown | Shown in bordered card under marker |
| Sidebar tab | `Context summary` appears | No `Context summary` tab appears |

The copied-session test is only a rendering probe. Its subagent sidebar load errors are an artifact of copying the parent session without child-session state and are not counted as product defects.

### `todo_write` auxiliary execution and presentation check

**Verdict: pass in both packaged native and oracle.** A separate explicit real Command Code turn required exactly one `todo_write` call replacing the whole list with `alpha todo probe` (`pending`) then `beta todo probe` (`in_progress`). Durable evidence is identical in both runtimes: one tool call, one tool result, zero tool errors, one `todo/write` event, the exact expected two-item list, result text `Updated todo list: 1 pending, 1 in progress, 0 completed.`, and final parent text `todo-parent-done`.

The visible transcript chrome is also equivalent: both runtimes collapse the todo state into a `To-dos · 1 in progress · 1 pending` disclosure immediately above the composer. Evidence: [native todo final](tool-parity/native-todo-final.png), [oracle todo final](tool-parity/oracle-todo-final.png).

## Validation use for wall-breaking work

Minimum acceptance checks implied by this matrix:

1. **Wall 6 / JSC expansion:** Plugin Hub must render its marketplace in native Settings; Whale Girl must appear as a native overlay; Liang's intensity control must appear in the composer.
2. **Wall 3 / compositing:** Wallpaper Engine must layer video/WebGL/canvas beneath native content without blacking out the conversation or inverting contrast; mascots must remain above the shell without blocking input.
3. **Wall 2 / State 2:** Better Sidebar's tiled right-panel start page and Codex UI's shell/composer transformation must reproduce the oracle layout, not merely open the stock panel or mount isolated slots.
4. **Wall 1 / memory:** preserve the independently measured shared-runtime/slim-anchor result: one WebContent process and roughly 500–589 MiB after-turn in these single-plugin cases. The next memory target is reducing the fixed no-plugin floor (**531.4 MiB end-state at this build**), not merely eliminating the old six/seven-process spike.
5. **Wall 7 / backend:** Whale Widget and Better Sidebar need their host routes/services to work in the packaged embedded backend, not only in the oracle web server.
6. **Transcript hosting:** GenUI's fenced probe must render the stat card rather than raw JSON.

## Raw harness provenance

The working harness and full artifacts remain outside the repo in `/Users/devin/repos/dsh-lane-d-testing/artifacts` on the measurement VM. Committed screenshots are the stable evidence set. The harness used fixed-coordinate replay and CDP automation; it is suitable for this matrix but not yet a general CI gate.
