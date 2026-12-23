# DSH Native — State of Everything

**Date**: 2026-12-06 · **Repo**: `github.com/sloemo01/deepseek-harness-gpui` · **Branch**: `claude/inspiring-dirac-t3bb9n` · **Tip**: `e08c14986`

---

## 1. The Mission (owner's words, distilled)

State-of-the-art, zero-bug, extreme-performance macOS chat app that:

- Beats **opencode-rune** on cold AND warm startup **with plugins loaded**, memory, and runtime speed — "on an extremely large scale"
- **No daemon** — every launch self-contained, no persistent service, no auto-respawn; user can quit everything
- **No cheating** — no cached/stale frames, no fake first paint; all content genuine fresh execution
- Startup time **constant** regardless of how many plugins are installed or how deeply the user customizes the UI ("user modifies all 131 slots, adds mascots — still instant")
- Typing usable in **0.1–0.2s**, everything visible loading almost instantly
- Full **oracle plugin-system compatibility** (131 UI slots) + marketplace plugin migration so users can move over
- Memory **extremely low** vs everything that exists; flat across long sessions (no leak)
- 60–120fps, flat long-session scrolling
- Final artifact: **Apple-Development-signed DSH.dmg**, fully verified

**Hard constraints**: never edit `packages/client` (oracle logic is the reference) · never force-push · never open PRs · measurement-first — no perf claim without canonical benchmark evidence · negative results recorded so they're never re-proposed · nothing half-merged.

---

## 2. The Competitive Bars (opencode-rune, measured)

| Metric | opencode-rune | DSH native today |
|---|---|---|
| input.ready warm | 477ms (daemon-assisted) | **278ms** ✅ beating |
| input.ready cold | 557ms | 1264ms ⚠️ behind |
| content.live warm/cold | 502/605ms | ~1300/3200ms ⚠️ behind |
| Session-open click→content | 552ms | **23.5ms** ✅ 23x better |
| Memory total | ~300–430MB incl. 242–278MB service | shell ~45MB + host tree now ~100MB lighter ✅ trajectory winning |
| 1000-session list | 75–83ms | virtualization in flight |
| Reliability | leaks +5.5MB/turn (oracle), white-screens on long soaks | zero crashes in soaks; own smaller leak under verdict |

---

## 3. DONE — landed, verified, pushed

### Performance
- **Pre-Host composer** (`5b358ceb6`): typing ready at **278ms warm / 1264ms cold** (was 2249/3978). Type before backend is up; input buffers and fires when live. All 7 parity scenarios pass.
- **Backend memory −100MB** (`8f84090b9`): V8 young-generation cap on the cordis worker — 457→356MB RSS, zero boot-time cost, independently verified by a second lane.
- **Shell memory 70+→~45MB** streaming/scrolling via four renderer cuts: lazy plugin runtime mounting (`e9d7ca221`), GPU backdrop eviction + region copy (`af66ef53f`, `0d99d96b9`), compact glyph instances (`e6238928e`), compact element-state keys (`c62767f7e`), demand-sized monochrome atlas (`5ebfc2156`), scene primitive indexing (`d8a710a03`).
- **Backdrop blur passes fused + downsampled** (`53b3b5718`, `c7852f2e3`).
- **Pi-ai chat-provider catalog deduplicated** in host parent (`44f34a1cd`).
- Click→content in running app: **23.5–32ms** (was already elite, held as gate).
- First frame ~160ms warm — at the measured hardware floor for an AppKit window on the VM.

### Correctness bugs fixed
- **P0 crash**: preview-text multibyte slice panic killed the whole app on em-dash/CJK/emoji boundaries (`a6ab511d3`) — found by the UI audit.
- **Emoji clipping**: Apple Color Emoji nonlinear side bearings; now measured at exact raster size (`77e5da82f`).
- **Timezone rejection**: `US/Pacific` legacy alias blocked sending entirely; canonicalized (`7e096f719`).
- **Plugins-page text clipping** off window edge → ellipsis truncation (`6b8bf80d6`).
- **Trash metadata atomicity** — delete-forever strips pin/sidebar only after confirmed log deletion, per owner's exact spec (`81ab39850`).
- **Permission preset flip** — user selection preserved while defaults load (`2addcf919`).
- **Composer prefill harness lifecycle** fixes (benchmark runner `bd281b0dd`, `de18aa0fa`, `8ef9d7103`, `56a2f7498`).

### UX features delivered
- **Tab-affordance chip** in composer suggestion ghost text (`5144843bc`).
- **Steering submissions** — send-while-streaming shows immediately (`644c4bd02`).
- **Inline compaction summaries** rendering in chat (`e08c14986`).
- **Oracle spacing/density parity pass** — 6 commits: settings modal frame/clearance, permission menu anchor, full-access dialog checkbox+widths, directory-picker header, scrollbar thumbs in settings/plugins/automation, dialog width caps (`9edcc2b73`, `2df646bff`, `0cdc7faeb`, `8964aed5e`, `fe8ee550f`, `9ca8a11fb`).

### Infrastructure/measurement
- launch-bench.py + warm-gate.py canonical harness with shell.live as first-class gate mark (`f0caaeb6e`, `3e0b1e39a`).
- Plugin-cohort benchmark infrastructure — 3 real plugins measuring the plugins-loaded tax (`3ae267956`).
- Comprehensive UI audit delivered (1 P0 found+fixed, 3 P1, 5 P2, long verified-good list).
- Unsigned DSH.dmg end-to-end pipeline + PACKAGING.md + make-dmg.sh (`6990bd6af`, `d0ff436d1`), 919MB image verified mounting.
- Two cold-start negative results recorded permanently (`0b9782cd8`): multi-call Mach-O ~8–16ms ceiling, order-file/F_RDADVISE ~16ms ceiling — do not re-propose.

---

## 4. IN PROGRESS — started but not finished

| Workstream | State |
|---|---|
| **Staged host readiness + no-Node-before-content.live** | the real startup architecture — listener binds after native rows, Node off critical path entirely. Design locked, implementation barely started |
| **Rust-parent memory diet** 75→25–35MB | heap profiling underway, no cuts landed yet |
| **Backend leak verdict** | soak showed +1.5–2.2MB/turn with an accelerating segment; decisive post-soak idle test not yet run. Debug-build caveat noted |
| **shell.live regression anomaly** | got slower in the composer validation run — unexplained, needs explain-or-fix in staged-readiness work |
| **Menus memory** last 2–3MB over the 45MB gate | remaining cost is CPU sprite representation high-water |
| **Scrollbar narrow-width behavior** | oracle also hides the rail <900px width — native matches oracle exactly; owner may want better-than-oracle; decision open |
| **Composer prefill contamination** (P1) | typed input concatenates with suggest-next-prompt prefill — users submit corrupted prompts; filed, unfixed |
| **Read-only mode in composer picker** | exists in the shared permission model but missing from the composer UI — likely catalog/filtering or Host advertisement bug; filed, unfixed |
| **iOS-simulator sidebar pane** | design-phase only: real simctl-driven device simulation (full device roster, Claude-desktop-style), boot-on-demand, memory-disciplined, right sidebar below browser, agent-aware. Owner-confirmed requirement |
| **Agent-aware in-app browser** | design-phase only: in-app browser as a first-class agent tool surface (navigate/search/read/interact) |
| **Queued-message oracle steering polish** | partial (steering submissions landed); full oracle-equivalent queue semantics unfinished |
| **Voice lazy-init** | feature unchanged; runtime loads on first use instead of at boot — identified, not implemented |
| **Chrome session import** | companion extension + native messaging host design; not started |
| **Plugin slots** | 18/131 wired; plugin-manager family runtime-verified with fixtures. Migration-critical order: plugins.tab → composer/input affordances → conversation/tool rendering → sidebar/settings expansion |
| **In-chat compaction dropdown** | deliberate better-than-oracle deviation: the transcript marker expands inline like a thinking block and also offers Oracle's right-sidebar `Context summary` document as a second access path |
| **dmg signing** | unsigned dmg pipeline works end-to-end; Apple Development signing deliberately deferred per owner until "everything is done"; signing happens on the owner's Mac |

---

## 5. NOT STARTED — the locked architecture roadmap

Ordered per the ultra architecture memos (canonical; **should be committed into the repo as docs**):

1. **Staged host readiness** — listener after native session/settings/storage rows; late services wait per-service, not on "boot" (est. shell/content → 230–300ms warm). 1–2 weeks.
2. **No Node before content.live** — legacy rows behind activation events; drop 69 `dsh-client-*` rows from native startup; complete native `!!js` expression table. 2–3 weeks. Host tree floor ~35–45MB idle.
3. **Bridge protocol fix** — loader entries once+deltas (kill O(n²) serialization), `inject` metadata in manifest, batched preload. 1 week.
4. **Bundle + userland startup snapshot** for first-party JS — Node ready ≤100–150ms after first need. 1–2 weeks.
5. **In-process JavaScriptCore plugin UI** — THE plugin architecture: declarative trees evaluated in embedded JSC, rendered natively by GPUI in first frame (measured spike: 40 plugins/120 slots in 7.5ms, 9MB). Component kit + React reconciler migration path for existing plugins. 3–6 weeks incremental.
6. **Tier 2 shared WebView** — one shared webview for DOM-essential rich content only (charts/mermaid/embeds), shell-served WKURLSchemeHandler, never launch focus, native reserved geometry. 3–4 weeks.
7. **Contribution model** — manifest `contributes` (Tier 0 declarative: themes/mascots/layout/icons) + activation events. What makes "constant regardless of customization" literally true.
8. **First-frame trim** — signposts, defer tokio runtime/fonts/single-instance claim. warm 160→~110–130ms. 1 week.
9. **Lazy framework loading** — WebKit already prototyped (inconclusive, not landed); AVFoundation/CoreAudio candidates remain. Measure purge-cold properly.
10. **Pointer-compressed custom Node** (optional spike) — heap −30–40%.

### Gates adopted (from the memos)
| Mark | Warm p90 | Cold (purge) p90 |
|---|---|---|
| input.ready | 200ms | 450ms |
| shell.live/content.live | 300ms | 650ms |
| First Tier-2 plugin pixel | 500ms | 1000ms |
| Send live | 600ms | 1200ms |
| Host tree, no JS live | 45MB | — |
| Host tree, JS plane live | 120MB | — |
| Shell+Host+WebKit heavy customization | 300MB | — |
| Marks at 50 plugins vs 0 | within noise | same |

**Honest impossibles**: purge-cold 200ms (OS/dyld floor ~220ms before any app code — measured on a 70KB empty app); web-rendered plugin UI at 200ms (WebKit process launch alone exceeds it). Both dissolve under the architecture above: purge-cold isn't a real user state, and ~95% of launch-visible customization is native-renderable.

---

## 6. The handoff prompt for Claude Code

```
You are taking over development of DSH native, a macOS desktop AI chat app:
Rust/GPUI native shell embedding WKWebView plugin surfaces, Node cordis
backend, oracle-compatible plugin ecosystem. Repo:
github.com/sloemo01/deepseek-harness-gpui, branch
claude/inspiring-dirac-t3bb9n. Read these in-repo docs first:
rust/apps/dsh-gpui-web/tools/HANDOVER-startup.md,
HANDOVER-measurement.md, MEMORY-TRACK-NOTES.md.

MISSION (owner verbatim): state-of-the-art, zero-bug, extreme-performance
app that beats opencode-rune on cold/warm startup WITH plugins loaded,
memory, and speed — no daemon ever, no cached/stale content tricks,
startup time constant regardless of how many plugins the user installs or
how deeply they customize the UI. Full oracle plugin-system compatibility
(131 UI slots) with marketplace migration. Ship an
Apple-Development-signed DSH.dmg at the end.

HARD RULES: never edit packages/client (oracle logic is the reference);
never force-push or open PRs; measurement-first — every perf claim needs
canonical benchmark evidence (tools/launch-bench.py + warm-gate.py +
native-memory-benchmark.py; use /opt/homebrew/bin/python3.12, observe=8);
negative results get recorded so they're never re-proposed; one verified
commit at a time, nothing half-merged.

[Section 3 DONE list, Section 4 IN-PROGRESS, Section 5 ROADMAP +
gates — copy everything above this block into the prompt so Claude Code
has the full state.]
```

---

## 7. Key reference documents

| What | Where |
|---|---|
| Startup handover | `rust/apps/dsh-gpui-web/tools/HANDOVER-startup.md` (repo) |
| Measurement handover | `rust/apps/dsh-gpui-web/tools/HANDOVER-measurement.md` (repo) |
| Memory track notes | `rust/apps/dsh-gpui-web/tools/MEMORY-TRACK-NOTES.md` (repo) |
| Host memory dissection | session attachment (recommend committing) |
| Ultra memo v1 — architecture verdict | session attachment (recommend committing) |
| Ultra memo v2 — impossible-to-possible | session attachment (recommend committing) |
| UI audit findings | session attachment (recommend committing) |
| Packaging pipeline | `rust/apps/dsh-gpui-web/tools/PACKAGING.md` (repo) |

**Recommendation**: commit the four attachment documents into `docs/architecture/` so any future agent (Claude Code included) has them permanently.
