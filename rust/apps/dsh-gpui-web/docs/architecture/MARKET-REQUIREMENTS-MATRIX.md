# Empirical Market Requirements Matrix (29,454 Repos / 587,649 Stars)

Automated empirical quantification of every Oracle slot, Host service, DOM API, DOM selector, CSS mechanism, browser primitive, and boot side effect across the entire **29,454-repository** (**587,649-star**) DSH plugin market catalog (`market-inventory.json`), cross-referenced against our native GPUI bridge (`apps/web/src/gpui-bridge-surfaces.ts`) and paired with the machine-readable dataset in `market-requirements-matrix.json`. Use this matrix to drive fleet build priority strictly by **real repos and stars unblocked**, never guesswork.

---

## 1. Full-Market Corpus Breakdown

| Metric | Repos | Stars | Share of Market Stars |
|---|---:|---:|---:|
| **Total Scanned Market Catalog** | **29,454** | **587,649** | **100.0%** |
| Bucket D (Host/mixed/full-stack plugins) | 16,065 | 418,367 | 71.2% |
| Bucket A (Pure Tier-0/1/clean plugins) | 7,275 | 121,648 | 20.7% |
| Bucket C (Heavy DOM/browser-primitive UI plugins) | 6,047 | 37,301 | 6.3% |
| Bucket B (Theme/token-only skins) | 67 | 10,333 | 1.8% |
| CSS: `both` (tokens + DOM selectors) | 5,931 | 336,485 | **57.3%** |
| CSS: `token-only` | 1,745 | 50,421 | 8.6% |
| CSS: `selector-targeting` | 7,729 | 41,057 | 7.0% |
| CSS: `none` | 14,049 | 159,686 | 27.2% |

**Headline Finding:** **15,405 repos (427,963 stars = 72.8% of all market stars)** ship CSS — and **57.3% of all stars** combine CSS tokens *and* DOM selector targeting (`css_type = both`). Fixing the CSS token cascade + non-color tokens + DOM-geometry/State-2 pipeline is the single highest-leverage unlock in the entire market.

---

## 2. Top Unhosted Oracle Slots Ranked by Market Stars (Build Order)

Cross-referencing all 29,454 repos against `MAPPED_SLOTS` in `apps/web/src/gpui-bridge-surfaces.ts` isolates the exact unhosted slots that unblock the most real repos and stars:

| Priority | Unhosted Slot | Market Repos | Market Stars | Representative Plugins |
|---:|---|---:|---:|---|
| 1 | `conversation.session.header.actions` | 968 | **28,605** | `dsh-routing-suite`, `dsh-pocket`, `dsh-claude-style` |
| 2 | `conversation.chat.node` | 629 | **27,417** | `dsh-wallpaper-engine`, `dsh-agent-teams`, `dsh-claude-style` |
| 3 | `conversation.composer.dock` | 1,480 | **25,599** | `dsh-routing-suite`, `dsh-pocket` |
| 4 | `settings.plugin.item` | 713 | **24,673** | `dsh-routing-suite`, `modlens`, `whale-girl` |
| 5 | `settings.general.item` | 808 | **23,957** | `dsh-wallpaper-engine`, `dsh-liang-skin`, `dsh-routing-suite` |
| 6 | `settings.section.icon` | 583 | **21,487** | `dsh-better-sidebar`, `dsh-windows-mcp` |
| 7 | `settings.plugins.tab` | 588 | **19,779** | `dsh-routing-suite`, `dsh-im` |
| 8 | `main.conversation` | 151 | **18,019** | `dsh-wallpaper-engine`, `dsh-better-sidebar`, `dsh-claude-style` |
| 9 | `conversation.chat.turnTail` | 529 | **12,883** | Turn-tail metadata/cost/mascot plugins |
| 10 | `conversation.chat.assistant-actions` | 516 | **11,243** | Message action-bar plugins |
| 11 | `conversation.session` | 290 | **9,548** | `dsh-better-sidebar`, `dsh-claude-style` |
| 12 | `sidebar.settings` | 265 | **8,833** | `dsh-claude-style`, sidebar skinners |

*(Already-hosted high-demand slots for reference: `settings.section` = 6,382 repos / 315,502 stars; `shell.overlay` = 3,948 / 81,386; `plugins.bundle.config` = 1,563 / 74,550; `sidebar.panellist` = 3,694 / 66,854; `sidebar.footer.action` = 1,931 / 61,344; `conversation.session.header.utilities` = 1,165 / 53,372; `sidebar.right.pane.tab` = 1,533 / 45,755; `conversation.input.right` = 1,143 / 44,310; `conversation.view` = 1,144 / 43,886; `conversation.input.dock` = 1,352 / 30,183.)*

---

## 3. Host Services, DOM APIs, Browser Primitives & Boot Side Effects (All 29,454 Repos)

### Top Host / Cordis Services by Market Stars

| Service | Market Repos | Market Stars | Native Status |
|---|---:|---:|---|
| `webServer` | 13,788 | **408,080** | **PARTIAL** (works after activation; deferred on cold boot) |
| `connection` | 5,046 | **310,589** | **PARTIAL** (some RPC projections missing) |
| `llm` | 3,176 | **262,167** | **YES** (Node Host) |
| `commands` | 2,141 | **247,077** | **PARTIAL** (`/compact` engine unbound) |
| `agents` | 3,005 | **243,567** | **YES** (Node Host) |
| `credentials` | 1,352 | **224,041** | **YES** |
| `slots` | 19,318 | **219,875** | **PARTIAL** (26/137 real slots hosted) |
| `connection.authentication` | 45 | **214,112** | **YES** |
| `tools` | 10,570 | **180,998** | **PARTIAL** (`tool.call.toolview` unhosted; `subprocess.resolveExecutable` missing) |
| `locale` | 10,339 | **151,410** | **PARTIAL** (GPUI locale does not sync with plugin mutations) |

### Top DOM Mutation APIs & Browser Primitives by Market Stars

| Capability | Market Repos | Market Stars | Native Verdict & Required Mechanism |
|---|---:|---:|---|
| `body.append` (`document.body/head`) | 13,707 | **382,285** | **PARTIAL** — needs live `OVERLAY_VIEW` floating body layer + pointer hit-test + `UNDERLAY_VIEW` for background media |
| `localStorage` | 6,804 | **338,925** | **YES** (inside `OVERLAY_VIEW` same-origin `WKWebView`) |
| `getElementById` / `querySelector` / `querySelectorAll` | 4,907 | **242,303** | **NO** for native GPUI regions — requires live anchor-rect/data-attr mirror into `OVERLAY_VIEW` or State-2 DOM twin |
| `getBoundingClientRect` | 7,174 | **137,017** | **NO** for native GPUI regions — returns hidden Oracle DOM rects, not GPUI window coordinates |
| `MutationObserver` | 4,140 | **123,165** | **PARTIAL** — fires only inside `OVERLAY_VIEW`; GPUI state attributes (`data-chat-running`, `data-ds-dark-theme`) must mirror live |
| `<canvas>` / WebGL | 1,834 / 524 | **36,968 / 26,398** | **PARTIAL** — works in `OVERLAY_VIEW`, cannot render behind GPUI without `UNDERLAY_VIEW` |
| `<iframe>` | 553 | **36,782** | **YES** (inside `OVERLAY_VIEW`) |
| `<video>` / `<audio>` | 524 / 1,157 | **33,201 / 28,913** | **PARTIAL** — works in `OVERLAY_VIEW`; video wallpapers require `UNDERLAY_VIEW` |
| `WebSocket` | 493 | **24,065** | **YES** (inside `OVERLAY_VIEW`) |
| `indexedDB` / `Shadow DOM` | 273 / 171 | **8,623 / 1,425** | **YES** (inside `OVERLAY_VIEW`) |

### Boot-Time Host Side Effects (Why Node Activation Must Stay Off Frame 1)

| Side Effect | Market Repos | Market Stars | Architectural Implication |
|---|---:|---:|---|
| `child_process` | 11,272 | **440,533** | Confirms Node plugin boot can never sit on GPUI Frame 1 / `input.ready` |
| `fs` | 10,868 | **392,562** | Confirms O(N) plugin filesystem crawls must stay off the UI thread |
| `network` | 10,498 | **361,418** | Confirms network I/O at plugin boot must be strictly asynchronous post-content-ready |

---

## 4. Ranked Fleet Build Order (Strictly by Stars & Repos Unblocked)

1. **P0 — Fix Full CSS Cascade & Non-Color Tokens (`427,963 stars / 15,405 repos`):** Fix `plugin_theme.js` (`<link>`/`adoptedStyleSheets` + full `TOKEN_NAMES` computed diff for `var()` cascade) and apply typography, radii, shadows, Shiki, terminal, motion, and composer/sidebar layout vars in GPUI.
2. **P0 — Bridge Top 6 Imperative UI-Mutating Client Services (`219,875+ stars`):** Bridge `sidebarRight`, `layout`, `uiSession`, `uiConversation`, `contextMenus`, and `documentPreviews` over `dshBridge` (WebKit -> GPUI commands), and restore slim-runtime omitted first-party leaves (`004434454` / `90934c8b0`).
3. **P0 — Live GPUI->`OVERLAY_VIEW` Anchor-Rect & Data-Attr Sync + Pointer Capture Fix (`137,017–382,285 stars`):** Sync real GPUI rects (`composer`, `sidebar`, `rightbar`, `chat`) and live state attrs (`data-chat-running`, `data-ds-dark-theme`) into `OVERLAY_VIEW`, stop hiding plugin modals (`gpui-bridge.ts:526`), and fix `webkit.rs:101-120` `in_hole` capture drop.
4. **P1 — Host Top 12 Unhosted Market Slots (`28,605 -> 8,833 stars each`):** `conversation.session.header.actions`, `conversation.chat.node`, `conversation.composer.dock`, `settings.plugin.item`, `settings.general.item`, `settings.section.icon`, `settings.plugins.tab`, `main.conversation`, `conversation.chat.turnTail`, `conversation.chat.assistant-actions`, `conversation.session`, `sidebar.settings`, plus `sidebar.brand.mark` / `conversation.hero.brand.mark` and `tool.call.toolview`.
5. **P1 — Add `UNDERLAY_VIEW` for Video / WebGL / Canvas Wallpapers (`36,968 stars / 1,834 repos`):** Unblocks `dsh-wallpaper-engine` (8,930 stars), `dsh-liang-skin`, and all animated/WebGL background plugins behind GPUI's `CAMetalLayer`.
6. **P2 — Close Remaining Host Service Projections & Bridge `ctx.shortcuts` / `inputTriggers` / `useModalLayer`:** Unblocks `/compact`, `workflow` (`subprocess.resolveExecutable`), `dsh-talk-map`, and keyboard-intercepting plugins (`dsh-codex-ui`).

---

## 5. Per-Plugin Verdicts & Mathematical Gap-Closure Proof (All 29,454 Repos)

Every single repository in the **29,454-repo** (**587,649-star**) market catalog now has a machine-readable mechanism dependency verdict in `full-market-coverage.json` (`repos: [{ r, s, b, deps }]`), enabling exact honest coverage computation and targeted regression lists whenever any mechanism lands.

### Cumulative Honest Market Coverage Curve

| Milestone | Fully Covered Repos | Repo Coverage % | Fully Covered Stars | Star Coverage % |
|---|---:|---:|---:|---:|
| **Today Baseline** (current native GPUI) | 9,751 | 33.11% | 142,718 | 24.29% |
| **After P0** (CSS cascade + imperative services + DOM/overlay sync) | 18,317 | 62.19% | 410,160 | **69.80%** |
| **After P0 + P1** (+ top-12 unhosted slots + `UNDERLAY_VIEW`) | 23,333 | 79.22% | 458,053 | **77.95%** |
| **After P0 + P1 + P2** (+ Host projections + shortcuts/modal layer) | 24,493 | 83.16% | 480,981 | **81.85%** |
| **After Gap Closure (100% Union)** | **29,454** | **100.00%** | **587,649** | **100.00%** |

### Gap-Closure Proof: What P0–P2 Alone Missed (`4,961` Repos / `106,668` Stars = `18.15%`)

Cross-checking the union of P0–P2 against all 29,454 repos PLUS the 24 live dynamic Oracle traces in `FORENSIC-DYNAMIC-TRACES.md` proved that P0–P2 alone still leaves **4,961 repos (106,668 stars)** uncovered. Adding **three explicit Gap-Closure mechanisms** drives residual uncovered repos and stars to **exactly 0**:

1. **`GAP_LONG_TAIL_SLOTS` (`4,027 repos / 96,490 stars`) — Generic Fallback State-2 Slot Host:** Hand-porting only the top-12 unhosted slots still leaves 96,490 stars stranded across long-tail slots (`conversation.content` 8,005 stars, `conversation.session.header` 7,819, `conversation.input.model` 7,072, `conversation.chat.commandview` 6,855, `settings.acp.*` 8,522, `settings.appearance.set` 8,520, etc.). Instead of hand-hosting 111 slots individually, `gpui-bridge-surfaces.ts` + `OVERLAY_VIEW` must provide a **generic fallback State-2 slot host** that auto-mounts *any* declared Oracle slot inside its nearest live GPUI parent anchor rect.
2. **`GAP_SELECTION_INDEXEDDB_SHADOWDOM` (`1,418 repos / 25,946 stars`) — Selection Mirror, Persistent Storage & Shadow-Root CSS Scan:**
   - `window.getSelection()` / `selectionchange` (`1,034 repos / 17,817 stars`): Mirror native GPUI transcript/document text selection into `OVERLAY_VIEW` so annotation, inline-comment, and quote-reply plugins work.
   - `indexedDB` (`273 repos / 8,623 stars`): Ensure `OVERLAY_VIEW` uses a persistent non-ephemeral `WKWebsiteDataStore` so plugin IndexedDB state survives app restarts.
   - `Shadow DOM` (`171 repos / 1,425 stars`): Walk `el.shadowRoot` stylesheets in `plugin_theme.js` and hit-test shadow-rooted overlays cleanly.
3. **`GAP_DYNAMIC_ONLY_RUNTIME` (from `FORENSIC-DYNAMIC-TRACES.md`) — Gradients, `transparent` Base, Global `paste@document`, Async Post-`1s` Mounts & IME-Guarded `keydown`:**
   - Support CSS Color 4 `radial-gradient(...)` / `linear-gradient(...)` on `body.backgroundImage` (`dsh-codex-ui`).
   - Support literal `transparent` `--dsw-alias-bg-base` + `body.backgroundColor` override independent of `data-ds-dark-theme` (`dsh-liang-skin`).
   - Bridge `paste@document` (`@liustack/modlens`) and IME-guarded `compositionstart` + `keydown` (`dsh-codex-ui`, `dsh-claude-style`) between GPUI and `OVERLAY_VIEW`.
   - Keep `OVERLAY_VIEW` slot/style observation continuous past `t = 1 s` (`dsh-claude-style` mounts 15 more slots between `1 s` and `2.5 s`) and honor high-z (`99999` / `2147483000`) direct `<body>` fixed overlays.
