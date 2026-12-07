# Market plugin inventory

Snapshot: 2026-12-07T07:11:21+00:00. Scope: interface. The scan attempted **4,590** of **4,590** in scope (29,657 in the market). **4,568** cloned successfully, **22** failed, and **0** are unattempted.

## Architecture buckets

| Bucket | All scanned repos | Repos with detected client/UI code | All interface repos | Top 25 interface repos | Top 100 interface repos |
| --- | --- | --- | --- | --- | --- |
| Inspected repos / stars | 4,568 / 41,548 | 4,476 / 41,470 | 4,568 / 41,548 | 25 / 30,746 | 100 / 35,534 |
| A · Pure backend | 92 / 2.01% / 0.19% | 0 / 0.00% / 0.00% | 92 / 2.01% / 0.19% | 0 / 0.00% / 0.00% | 0 / 0.00% / 0.00% |
| B · Token/theme/static UI | 0 / 0.00% / 0.00% | 0 / 0.00% / 0.00% | 0 / 0.00% / 0.00% | 0 / 0.00% / 0.00% | 0 / 0.00% / 0.00% |
| C · Clean slot React UI | 337 / 7.38% / 0.47% | 337 / 7.53% / 0.47% | 337 / 7.38% / 0.47% | 0 / 0.00% / 0.00% | 0 / 0.00% / 0.00% |
| D · DOM/browser or unresolved UI | 4,139 / 90.61% / 99.34% | 4,139 / 92.47% / 99.53% | 4,139 / 90.61% / 99.34% | 25 / 100.00% / 100.00% | 100 / 100.00% / 100.00% |

Bucket cells report repo count / repo percentage / star-weighted percentage. Percentages use successful inspections and their catalog stars; failed clones have no observed bucket. Bucket D includes otherwise unclassified client UI; its evidence ranking separates fallback cases from observed escape hatches. These buckets do not measure runtime cost or frame rate.

## Architecture decision counts

| Detection | All scanned repos | Repos with detected client/UI code | All interface repos | Top 25 interface repos | Top 100 interface repos |
| --- | --- | --- | --- | --- | --- |
| Successfully inspected / attempted | 4,568 / 4,590 | 4,476 / 4,476 | 4,568 / 4,590 | 25 / 25 | 100 / 100 |
| Runtime raw CSS injection | 3,374 (73.86%) | 3,374 (75.38%) | 3,374 (73.86%) | 22 (88.00%) | 89 (89.00%) |
| Style tag injection | 3,369 (73.75%) | 3,369 (75.27%) | 3,369 (73.75%) | 22 (88.00%) | 89 (89.00%) |
| Adopted stylesheets | 60 (1.31%) | 60 (1.34%) | 60 (1.31%) | 4 (16.00%) | 8 (8.00%) |
| Styles insertion service | 77 (1.69%) | 77 (1.72%) | 77 (1.69%) | 1 (4.00%) | 7 (7.00%) |
| CSS files or imports | 723 (15.83%) | 723 (16.15%) | 723 (15.83%) | 11 (44.00%) | 48 (48.00%) |
| Out-of-slot DOM patches | 3,568 (78.11%) | 3,568 (79.71%) | 3,568 (78.11%) | 22 (88.00%) | 92 (92.00%) |
| Body or document portal mounts | 1,490 (32.62%) | 1,490 (33.29%) | 1,490 (32.62%) | 20 (80.00%) | 62 (62.00%) |
| Direct document.body mounts | 1,278 (27.98%) | 1,278 (28.55%) | 1,278 (27.98%) | 20 (80.00%) | 59 (59.00%) |
| Portals mounted to document targets | 311 (6.81%) | 311 (6.95%) | 311 (6.81%) | 3 (12.00%) | 15 (15.00%) |
| Uses official slots | 3,543 (77.56%) | 3,543 (79.16%) | 3,543 (77.56%) | 21 (84.00%) | 82 (82.00%) |
| Strictly slot-compliant | 522 (11.43%) | 522 (11.66%) | 522 (11.43%) | 0 (0.00%) | 1 (1.00%) |
| Slots and an escape hatch | 3,021 (66.13%) | 3,021 (67.49%) | 3,021 (66.13%) | 21 (84.00%) | 81 (81.00%) |
| Escape hatch without slots | 736 (16.11%) | 736 (16.44%) | 736 (16.11%) | 3 (12.00%) | 15 (15.00%) |
| Out-of-slot DOM without slots | 684 (14.97%) | 684 (15.28%) | 684 (14.97%) | 2 (8.00%) | 13 (13.00%) |

Percentages use successfully inspected repos in each column. Failures are unknown, not negatives. The JSON also gives the percentage of all attempted repos. Client/UI membership requires a successful scan. The top 25 and top 100 are fixed by catalog stars, not by which repos succeeded.

A plugin can count in several rows. Runtime CSS includes style tags, adopted stylesheets, and the styles insertion API; CSS assets alone do not count as injection. Out-of-slot DOM requires page-targeting evidence such as `document`, a node queried from the page, or a known page selector. Local element queries without that evidence do not count. Body/portal mounts count separately.

Strictly slot-compliant means an official slot API or service declaration without runtime CSS injection, a page DOM patch, a body/portal mount, or an index injection match. Escape hatch without slots means one or more of those signals without an official slot match.

This is static source inspection, not a native compatibility test. A repository counts once per row. Pattern matches can come from tests, metadata, or generated source outside excluded directories. A slot key can be a direct API argument or a nearby string reference; the slot API counts are reported separately. The scanner caps selectors and CSS variables per repo, so their counts are lower bounds on observed matches.

The architecture counts exclude conventional test, example, fixture and docs paths and use JS, TS, HTML and CSS source. Pattern matching cannot resolve every DOM alias or dynamic selector, and a matched pattern does not establish that a line executes at runtime. Exact selector rankings contain static strings only; inferred product regions can overlap.

The successful scans read 161,026 files. 695 files exceeded 512 KiB, 13 were not recognized as text, and 0 repos reported 0 read or parse errors. Client classification is heuristic: 4,476 successful repos had detected client files. Slot percentages count matches **among those client repos**.

The [machine-readable inventory](market-inventory.json) includes the ranked detail and up to 50 interface plugins with per-plugin breakdowns. The tables use catalog stars to select examples, not to weight frequencies.

## Top 30 UI slot IDs

| Slot ID | Repos | Star sum | % of UI repos |
| --- | --- | --- | --- |
| `settings.section` | 931 | 21878 | 20.7998% |
| `shell.overlay` | 769 | 7984 | 17.1805% |
| `main` | 360 | 620 | 8.0429% |
| `sidebar.panellist` | 353 | 474 | 7.8865% |
| `settings.general.item` | 350 | 1956 | 7.8195% |
| `sidebar.footer.action` | 327 | 1660 | 7.3056% |
| `sidebar.right.pane.tab` | 219 | 15750 | 4.8928% |
| `conversation.input.dock` | 204 | 2828 | 4.5576% |
| `conversation.composer.dock` | 189 | 856 | 4.2225% |
| `plugins.bundle.config` | 174 | 1293 | 3.8874% |
| `conversation.session.header.utilities` | 164 | 6375 | 3.6640% |
| `conversation.input.right` | 132 | 786 | 2.9491% |
| `conversation.input.left` | 126 | 639 | 2.8150% |
| `settings.section.icon` | 103 | 6147 | 2.3012% |
| `sidebar.right.pane.tab.title` | 92 | 5865 | 2.0554% |
| `conversation.view` | 88 | 1029 | 1.9660% |
| `conversation.session.header.actions` | 84 | 508 | 1.8767% |
| `conversation.input.overlay` | 80 | 503 | 1.7873% |
| `tool.call.toolview` | 76 | 2339 | 1.6979% |
| `conversation.chat.node` | 72 | 884 | 1.6086% |
| `conversation.hero.brand.mark` | 72 | 139 | 1.6086% |
| `conversation.chat.turnTail` | 70 | 1190 | 1.5639% |
| `sidebar.brand.mark` | 67 | 124 | 1.4969% |
| `conversation.input.model` | 66 | 205 | 1.4745% |
| `sidebar.brand.name` | 65 | 195 | 1.4522% |
| `settings.plugins.tab` | 64 | 556 | 1.4298% |
| `sidebar.workspaces` | 63 | 164 | 1.4075% |
| `plugins.row.config` | 61 | 267 | 1.3628% |
| `settings.plugin.item` | 56 | 442 | 1.2511% |
| `contextMenu.icon` | 47 | 508 | 1.0500% |

## Manifest and Host launch signals

| Signal | Count |
| --- | --- |
| Repositories declaring `dsh.client` | 4,294 |
| Repositories declaring `dsh.client.immediately: true` | 2,028 |
| Repositories with Cordis YAML | 4,511 |
| Repositories using `!!js` | 100 |
| Parsed `!!js` expressions | 333 |
| Host rows inserted | 5,203 |
| Cordis YAML parse errors | 0 |
| Repositories containing `.node` addons | 1 |

## Exact out-of-slot DOM selectors

| Pattern | Repos |
| --- | --- |
| `style[data-plugin-css=` | 364 |
| `button` | 214 |
| `#root` | 205 |
| `style[data-plugin-css="` | 176 |
| `*` | 147 |
| `[data-composer-card]` | 119 |
| `[data-conversation-scroll]` | 108 |
| `[` | 104 |
| `[data-composer-seat]` | 68 |
| `[role="dialog"]` | 64 |
| `[data-shell-overlay]` | 61 |
| `body *` | 51 |
| `nav` | 51 |
| `[data-slot="sidebar"]` | 50 |
| `[role="menu"]` | 50 |
| `[data-composer-input]` | 48 |
| `textarea` | 48 |
| `[data-chat-flow]` | 45 |
| `.` | 44 |
| `#stage` | 43 |
| `#status` | 43 |
| `[data-conversation-content]` | 42 |
| `#app` | 41 |
| `[contenteditable="true"]` | 39 |
| `[data-row-key^="session:"]` | 37 |
| `span` | 37 |
| `[data-conversation-session]` | 36 |
| `style` | 36 |
| `canvas` | 34 |
| `[data-slot]` | 32 |

## Out-of-slot product regions

| Pattern | Repos |
| --- | --- |
| `app_shell_root` | 3336 |
| `other` | 2849 |
| `sidebar` | 461 |
| `composer_input` | 442 |
| `modal_dialog_overlay` | 403 |
| `toolbar_status` | 200 |
| `settings` | 171 |
| `transcript_messages` | 169 |
| `header_titlebar` | 148 |
| `code_block_markdown` | 88 |

## Host-targeting CSS selectors

| Pattern | Repos |
| --- | --- |
| `body` | 760 |
| `html` | 481 |
| `body[data-ds-dark-theme]` | 130 |
| `#root` | 124 |
| `textarea` | 117 |
| `.composer` | 108 |
| `pre` | 93 |
| `.status` | 85 |
| `.header` | 83 |
| `.sidebar` | 78 |
| `[data-composer-card]` | 68 |
| `body: JSON.stringify(` | 63 |
| `.footer` | 62 |
| `.toolbar` | 54 |
| `header` | 50 |
| `body::before` | 47 |
| `footer` | 44 |
| `#app` | 43 |
| `&lt;style&gt;html` | 41 |
| `[data-composer-seat]` | 34 |
| `[role="dialog"]` | 32 |
| `body::after` | 32 |
| `html body` | 32 |
| `body:not([data-ds-dark-theme])` | 30 |
| `.workspace` | 26 |
| `&lt;style&gt;body` | 26 |
| `.dialog` | 22 |
| `#status` | 21 |
| `html body[data-ds-dark-theme]` | 20 |
| `.titlebar` | 19 |

## Heavy or native dependencies

| Pattern | Repos |
| --- | --- |
| `playwright` | 69 |
| `playwright-core` | 54 |
| `@playwright/test` | 29 |
| `@codemirror/state` | 19 |
| `@codemirror/view` | 19 |
| `electron` | 19 |
| `@codemirror/commands` | 17 |
| `@codemirror/lang-markdown` | 17 |
| `@codemirror/language` | 17 |
| `three` | 17 |
| `sharp` | 14 |
| `@codemirror/lang-json` | 13 |
| `puppeteer-core` | 12 |
| `@codemirror/lang-css` | 11 |
| `@codemirror/lang-html` | 11 |
| `@codemirror/lang-javascript` | 11 |
| `@codemirror/lang-python` | 10 |
| `@codemirror/lang-xml` | 9 |
| `@codemirror/search` | 9 |
| `electron-builder` | 8 |
| `@codemirror/lang-yaml` | 7 |
| `@types/three` | 7 |
| `@codemirror/legacy-modes` | 6 |
| `@codemirror/lang-cpp` | 5 |
| `@codemirror/lang-go` | 5 |
| `@codemirror/lang-java` | 5 |
| `@codemirror/lang-rust` | 5 |
| `@codemirror/lang-sql` | 5 |
| `@tauri-apps/cli` | 5 |
| `codemirror` | 5 |

## Registered Host route prefixes

| Pattern | Repos |
| --- | --- |
| `/api/dsh/coordinator-binding` | 1 |
| `/api/dsh/session-tools/:action` | 1 |

## Host boot patterns

| Pattern | Repos |
| --- | --- |
| `registers_handlers` | 4126 |
| `lazy_until_invoked` | 2587 |
| `disk_scan` | 1370 |
| `spawn_child_process` | 773 |
| `network_call` | 372 |

## Bucket D evidence or fallback

| Pattern | Repos |
| --- | --- |
| `host_DOM_index_injection_targeting_CSS_or_browser_primitive` | 3977 |
| `unclassified_UI_retained_in_browser_bucket` | 162 |

## Coverage by category

| Category | In catalog | Attempted | OK | Failed | Client repos |
| --- | --- | --- | --- | --- | --- |
| `agent` | 1661 | 0 | 0 | 0 | 0 |
| `dev` | 2399 | 0 | 0 | 0 | 0 |
| `fun` | 921 | 0 | 0 | 0 | 0 |
| `integration` | 1900 | 0 | 0 | 0 | 0 |
| `interface` | 4590 | 4590 | 4568 | 22 | 4476 |
| `knowledge` | 1195 | 0 | 0 | 0 | 0 |
| `memory` | 948 | 0 | 0 | 0 | 0 |
| `model` | 2939 | 0 | 0 | 0 | 0 |
| `session` | 2384 | 0 | 0 | 0 | 0 |
| `tools` | 9835 | 0 | 0 | 0 | 0 |
| `workflow` | 885 | 0 | 0 | 0 | 0 |

## Compatibility mechanisms

| Pattern | Repos |
| --- | --- |
| `uses_host_endpoints` | 4285 |
| `uses_css_vars` | 4220 |
| `uses_dom_patching` | 4057 |
| `uses_slots` | 3707 |
| `uses_overlays` | 3595 |
| `uses_platform_specific` | 2812 |
| `uses_index_inject` | 450 |
| `host_only` | 120 |
| `uses_styles_insert` | 71 |
| `pure_theme` | 0 |
| `skill_or_prompt_only` | 0 |

## Catalog slot keys

| Key | Repos | Interface | Client repos | % of client repos | Examples by stars |
| --- | --- | --- | --- | --- | --- |
| `settings.section` | 1012 | 1012 | 1012 | 22.6095% | `elysia395/dsh-wallpaper-engine`, `omdsh-dev/dsh-better-sidebar`, `6shenhonghong9/dsh-startup-screen` |
| `shell.overlay` | 858 | 858 | 858 | 19.1689% | `omdsh-dev/dsh-better-sidebar`, `d-dev0101/open-sea-skin`, `webkubor/dsh-bloom-theme` |
| `sidebar` | 687 | 687 | 687 | 15.3485% | `elysia395/dsh-wallpaper-engine`, `omdsh-dev/dsh-better-sidebar`, `nwflower/dsh-claude-style` |
| `root` | 593 | 593 | 593 | 13.2484% | `elysia395/dsh-wallpaper-engine`, `omdsh-dev/dsh-better-sidebar`, `omdsh-dev/dsh-genui` |
| `main` | 585 | 585 | 585 | 13.0697% | `elysia395/dsh-wallpaper-engine`, `omdsh-dev/dsh-better-sidebar`, `nwflower/dsh-claude-style` |
| `sidebar.panellist` | 453 | 453 | 453 | 10.1206% | `nwflower/dsh-claude-style`, `michengai/dsh-codex-ui`, `featherhunter/dsh-opencode-palette` |
| `sidebar.footer.action` | 425 | 425 | 425 | 9.4951% | `nwflower/dsh-claude-style`, `d-dev0101/open-sea-skin`, `hust-open-atom-club/oh-dsh` |
| `settings.general.item` | 388 | 388 | 388 | 8.6685% | `elysia395/dsh-wallpaper-engine`, `d-dev0101/open-sea-skin`, `hust-open-atom-club/oh-dsh` |
| `conversation.composer.dock` | 289 | 289 | 289 | 6.4567% | `michengai/dsh-codex-ui`, `mexiaosqwq/dsh-web-mobile`, `hilbert-beinghappy/deepseek-tui` |
| `conversation.input.dock` | 266 | 266 | 266 | 5.9428% | `omdsh-dev/dsh-genui`, `nwflower/dsh-claude-style`, `nagi-ovo/dsh-visualize` |
| `sidebar.right.pane.tab` | 238 | 238 | 238 | 5.3172% | `elysia395/dsh-wallpaper-engine`, `omdsh-dev/dsh-better-sidebar`, `roland0511/dsh-marktext` |
| `conversation.session.header.utilities` | 229 | 229 | 229 | 5.1162% | `omdsh-dev/dsh-better-sidebar`, `webkubor/dsh-bloom-theme`, `hust-open-atom-club/oh-dsh` |
| `plugins.bundle.config` | 209 | 209 | 209 | 4.6693% | `elysia395/dsh-wallpaper-engine`, `kingofsoysauce/dsh-liang-skin`, `pengyue-polaron/deepseek-harness-genui` |
| `sidebar.workspaces` | 185 | 185 | 185 | 4.1332% | `nwflower/dsh-claude-style`, `michengai/dsh-codex-ui`, `zkforge/dsh-ccd-style` |
| `conversation.input.right` | 182 | 182 | 182 | 4.0661% | `nwflower/dsh-claude-style`, `kingofsoysauce/dsh-liang-skin`, `hilbert-beinghappy/deepseek-tui` |
| `conversation.input.left` | 162 | 162 | 162 | 3.6193% | `mexiaosqwq/dsh-web-mobile`, `hilbert-beinghappy/deepseek-tui`, `hilbert-beinghappy/seektty` |
| `conversation.session.header.actions` | 155 | 155 | 155 | 3.4629% | `nwflower/dsh-claude-style`, `mexiaosqwq/dsh-web-mobile`, `hilbert-beinghappy/deepseek-tui` |
| `conversation.chat.node` | 148 | 148 | 148 | 3.3065% | `elysia395/dsh-wallpaper-engine`, `nwflower/dsh-claude-style`, `hilbert-beinghappy/deepseek-tui` |
| `conversation.input.model` | 136 | 136 | 136 | 3.0384% | `nwflower/dsh-claude-style`, `hanaayane/dsh-reasoning-effort`, `hilbert-beinghappy/deepseek-tui` |
| `conversation.view` | 133 | 133 | 133 | 2.9714% | `elysia395/dsh-wallpaper-engine`, `ayase34/gal-view`, `hilbert-beinghappy/deepseek-tui` |
| `sidebar.brand.mark` | 131 | 131 | 131 | 2.9267% | `mexiaosqwq/dsh-web-mobile`, `seaison/dsh-plugin-eva-theme`, `zkforge/dsh-ccd-style` |
| `sidebar.settings` | 128 | 128 | 128 | 2.8597% | `nwflower/dsh-claude-style`, `d-dev0101/open-sea-skin`, `michengai/dsh-codex-ui` |
| `conversation.input.overlay` | 120 | 120 | 120 | 2.6810% | `nwflower/dsh-claude-style`, `michengai/dsh-codex-ui`, `hilbert-beinghappy/deepseek-tui` |
| `settings.section.icon` | 114 | 114 | 114 | 2.5469% | `omdsh-dev/dsh-better-sidebar`, `webkubor/dsh-bloom-theme`, `michengai/dsh-codex-ui` |
| `conversation.hero.brand.mark` | 111 | 111 | 111 | 2.4799% | `zhu1090093659/dsh-skins`, `respawn-id/dsh-rhine-splash`, `kurosawageeker/dsh-moe-clean` |
| `sidebar.brand.name` | 107 | 107 | 107 | 2.3905% | `mexiaosqwq/dsh-web-mobile`, `seaison/dsh-plugin-eva-theme`, `xingxingbk-git/dsh-deepseek-chat` |
| `tool.call.toolview` | 100 | 100 | 100 | 2.2341% | `elysia395/dsh-wallpaper-engine`, `omdsh-dev/dsh-genui`, `nagi-ovo/dsh-visualize` |
| `sidebar.right.pane.tab.title` | 98 | 98 | 98 | 2.1895% | `omdsh-dev/dsh-better-sidebar`, `lishize20040802-rgb/dsh-deep-ptc-mode`, `chenruot/dsh-sidebar-qa` |
| `conversation.session` | 96 | 96 | 96 | 2.1448% | `omdsh-dev/dsh-better-sidebar`, `hilbert-beinghappy/deepseek-tui`, `hilbert-beinghappy/seektty` |
| `main.conversation` | 92 | 92 | 92 | 2.0554% | `elysia395/dsh-wallpaper-engine`, `omdsh-dev/dsh-better-sidebar`, `nwflower/dsh-claude-style` |
| `conversation.chat.turnTail` | 87 | 87 | 87 | 1.9437% | `nagi-ovo/dsh-visualize`, `hilbert-beinghappy/deepseek-tui`, `hilbert-beinghappy/seektty` |
| `conversation.composer` | 83 | 83 | 83 | 1.8543% | `nwflower/dsh-claude-style`, `michengai/dsh-codex-ui`, `hilbert-beinghappy/deepseek-tui` |
| `conversation.session.header` | 80 | 80 | 80 | 1.7873% | `omdsh-dev/dsh-better-sidebar`, `hust-open-atom-club/oh-dsh`, `mexiaosqwq/dsh-web-mobile` |
| `conversation.chat.flow` | 70 | 70 | 70 | 1.5639% | `nwflower/dsh-claude-style`, `featherhunter/dsh-opencode-palette`, `scorp1o117/dsh-motion-ui` |
| `plugins.row.config` | 69 | 69 | 69 | 1.5416% | `goodandready/dsh-russian-lang`, `kyomio/dsh-zen-remote`, `respawn-id/dsh-rhine-splash` |
| `conversation.composer.bar` | 68 | 68 | 68 | 1.5192% | `omdsh-dev/dsh-better-sidebar`, `nwflower/dsh-claude-style`, `d-dev0101/open-sea-skin` |
| `conversation.header` | 63 | 63 | 63 | 1.4075% | `nwflower/dsh-claude-style`, `phant0meow/dsh-meow-smooth`, `zhu1090093659/dsh-skins` |
| `conversation.chat.assistant-actions` | 59 | 59 | 59 | 1.3181% | `hust-open-atom-club/oh-dsh`, `hilbert-beinghappy/deepseek-tui`, `hilbert-beinghappy/seektty` |
| `contextMenu.icon` | 53 | 53 | 53 | 1.1841% | `michengai/dsh-codex-ui`, `xbzbing/dsh-git-panel`, `yinkaiyu/chat-in-dsh` |
| `rightbar` | 52 | 52 | 52 | 1.1618% | `elysia395/dsh-wallpaper-engine`, `nwflower/dsh-claude-style`, `hust-open-atom-club/oh-dsh` |
| `settings.launcher` | 52 | 52 | 52 | 1.1618% | `nwflower/dsh-claude-style`, `mexiaosqwq/dsh-web-mobile`, `zhu1090093659/dsh-skins` |
| `sidebar.workspaces.session.menu.item` | 47 | 47 | 47 | 1.0500% | `tkingxiao/dsh-any-background`, `yinkaiyu/chat-in-dsh`, `zkforge/dsh-ccd-style` |
| `sidebar.right.tab.document` | 45 | 45 | 45 | 1.0054% | `ash-qw/dsh-theme-prts`, `gameswu/dsh-plugin-vscode-sidebar`, `a961282799-crypto/dsh-region-edit` |
| `sidebar.session.row.leading` | 44 | 44 | 44 | 0.9830% | `nwflower/dsh-claude-style`, `featherhunter/dsh-opencode-palette`, `seaison/dsh-plugin-eva-theme` |
| `sidebar.panellist.actions` | 43 | 43 | 43 | 0.9607% | `featherhunter/dsh-opencode-palette`, `ash-qw/dsh-theme-prts`, `xinxing1708/dsh-codex-style` |
| `conversation.hero.workspace` | 41 | 41 | 41 | 0.9160% | `michengai/dsh-codex-ui`, `hilbert-beinghappy/deepseek-tui`, `hilbert-beinghappy/seektty` |
| `sidebar.workspaces.session.row.action` | 40 | 40 | 40 | 0.8937% | `featherhunter/dsh-opencode-palette`, `seaison/dsh-plugin-eva-theme`, `zkforge/dsh-ccd-style` |
| `conversation.input.permission` | 38 | 38 | 38 | 0.8490% | `nwflower/dsh-claude-style`, `seaison/dsh-plugin-eva-theme`, `zkforge/dsh-ccd-style` |
| `conversation.input.model.label` | 36 | 36 | 36 | 0.8043% | `hanaayane/dsh-reasoning-effort`, `0x2fovo/DSH-Codinput`, `overact/dsh-statusline-plus` |
| `sidebar.workspaces.directoryFlow` | 36 | 36 | 36 | 0.8043% | `michengai/dsh-codex-ui`, `huanlinoto/dsh-plugin-ya-workspace-sidebar`, `heathhe/dsh-worktree-panel` |
| `conversation.header.leading` | 35 | 35 | 35 | 0.7819% | `webkubor/dsh-bloom-theme`, `mexiaosqwq/dsh-web-mobile`, `aumisatori/dsh-ui-beautify` |
| `conversation.user.text.node` | 35 | 35 | 35 | 0.7819% | `respawn-id/dsh-rhine-splash`, `zephinel/dsh-intelligent-ui`, `geekhyt/dsh-genui-a2ui` |
| `conversation.hero.agentPreset` | 34 | 34 | 34 | 0.7596% | `nwflower/dsh-claude-style`, `hilbert-beinghappy/deepseek-tui`, `hilbert-beinghappy/seektty` |
| `sidebar.right.tab.document.actions` | 32 | 32 | 32 | 0.7149% | `mexiaosqwq/dsh-web-mobile`, `zkforge/dsh-ccd-style`, `zkforge/dsh-claude-desktop-theme` |
| `plugins.item` | 31 | 31 | 31 | 0.6926% | `lxj5820/dsh-boot-animation`, `lishize20040802-rgb/dsh-deep-ptc-mode`, `laplace-bit/dsh-smooth-stream` |
| `sidebar.session.row.trailing` | 30 | 30 | 30 | 0.6702% | `zkforge/dsh-ccd-style`, `zkforge/dsh-claude-desktop-theme`, `ash-qw/dsh-theme-prts` |
| `plugins.detail.section` | 27 | 27 | 27 | 0.6032% | `kazari-qwp/dsh-tiered-plugin-menu`, `xinxing1708/dsh-codex-style`, `jungenius-stack/dsh-zcode-ui` |
| `conversation.input.activity` | 26 | 26 | 26 | 0.5809% | `nwflower/dsh-claude-style`, `zkforge/dsh-ccd-style`, `zkforge/dsh-claude-desktop-theme` |
| `conversation.input.attachments` | 26 | 26 | 26 | 0.5809% | `nwflower/dsh-claude-style`, `michengai/dsh-codex-ui`, `zkforge/dsh-ccd-style` |
| `conversation.session.header.corner` | 25 | 25 | 25 | 0.5585% | `elysia395/dsh-wallpaper-engine`, `omdsh-dev/dsh-better-sidebar`, `webkubor/dsh-bloom-theme` |
| `sidebar.session.row.hover` | 25 | 25 | 25 | 0.5585% | `respawn-id/dsh-rhine-splash`, `the-latest-one/dsh-branch-workspace-folders`, `devzer0o0/dsh-grok-buddy` |
| `conversation.hero.workspace.directoryFlow` | 24 | 24 | 24 | 0.5362% | `huanlinoto/dsh-plugin-ya-workspace-sidebar`, `heathhe/dsh-worktree-panel`, `the-latest-one/dsh-branch-workspace-folders` |
| `sidebar.session.action` | 24 | 24 | 24 | 0.5362% | `michengai/dsh-codex-ui`, `xingxingbk-git/dsh-deepseek-chat`, `ash-qw/dsh-theme-prts` |
| `conversation.chat.reasoning.body` | 23 | 23 | 23 | 0.5139% | `laplace-bit/dsh-smooth-stream`, `gulagala001/dsh-intelligent-ui`, `ash-qw/dsh-theme-prts` |
| `conversation.hero.options` | 22 | 22 | 22 | 0.4915% | `nwflower/dsh-claude-style`, `kazari-qwp/dsh-tiered-plugin-menu`, `cqingwang/dsh-editor` |
| `settings.trigger` | 22 | 22 | 22 | 0.4915% | `hust-open-atom-club/oh-dsh`, `michengai/dsh-codex-ui`, `chouxiaohuai/dsh-uiskin-theme` |
| `conversation.input.plan` | 21 | 21 | 21 | 0.4692% | `hilbert-beinghappy/deepseek-tui`, `hilbert-beinghappy/seektty`, `lenonss/dsh_vscodemode` |
| `shell.bottom` | 21 | 21 | 21 | 0.4692% | `tkingxiao/dsh-any-background`, `dawnchl/dsh-islands-ui`, `tabmk/dsh-theme-ascetic` |
| `sidebar.right.tab.menu.item` | 21 | 21 | 21 | 0.4692% | `loadingvx/deepseek-harness-workbench-plugin`, `gameswu/dsh-plugin-vscode-sidebar`, `ruisenbai/dsh-annotation` |
| `settings.action` | 20 | 20 | 20 | 0.4468% | `mexiaosqwq/dsh-web-mobile`, `ash-qw/dsh-theme-prts`, `jungenius-stack/dsh-zcode-ui` |
| `conversation.hero.frame` | 19 | 19 | 19 | 0.4245% | `nwflower/dsh-claude-style`, `mexiaosqwq/dsh-web-mobile`, `tkingxiao/dsh-any-background` |
| `deliverables.file.actions` | 18 | 18 | 18 | 0.4021% | `zhu1090093659/dsh-skins`, `kyomio/dsh-zen-remote`, `drscrewdriver/dsh-tidy-display` |
| `conversation.chat.commandview` | 16 | 16 | 16 | 0.3575% | `hilbert-beinghappy/deepseek-tui`, `hilbert-beinghappy/seektty`, `lishize20040802-rgb/dsh-deep-ptc-mode` |
| `conversation.chat.message.images` | 16 | 16 | 16 | 0.3575% | `crisvollerei/dsh-persona-shell`, `spookysandwich/dsh-plugin-smooth-stream`, `drscrewdriver/dsh-tidy-display` |
| `settings.header` | 16 | 16 | 16 | 0.3575% | `michengai/dsh-codex-ui`, `ash-qw/dsh-theme-prts`, `jungenius-stack/dsh-zcode-ui` |
| `shell.leading` | 16 | 16 | 16 | 0.3575% | `xingxingbk-git/dsh-deepseek-chat`, `aumisatori/dsh-ui-beautify`, `ddtcorex/dsh-maestro-mobile` |
| `conversation.chat.markdown.fence` | 15 | 15 | 15 | 0.3351% | `zephinel/dsh-intelligent-ui`, `enderxiao/dsh-express-cards`, `hanmozhang0909/ai-dream` |
| `sidebar.right.tab.files.actions` | 15 | 15 | 15 | 0.3351% | `mexiaosqwq/dsh-web-mobile`, `zkforge/dsh-ccd-style`, `zkforge/dsh-claude-desktop-theme` |
| `conversation.input.model.options` | 12 | 12 | 12 | 0.2681% | `nwflower/dsh-claude-style`, `0x2fovo/DSH-Codinput`, `domitor-syh/dsh-ui-skin-switcher` |
| `sidebar.toggle.badge` | 12 | 12 | 12 | 0.2681% | `mexiaosqwq/dsh-web-mobile`, `xinxing1708/dsh-codex-style`, `ak-blank/dsh-plugin-offpeak-badge` |
| `contextMenu.content` | 10 | 10 | 10 | 0.2234% | `tlewa/dsh-sidebar-organizer`, `thinkofrain1213/dsh-project-groups`, `merusu/dsh-ui-controller` |
| `plugins.tab` | 10 | 10 | 10 | 0.2234% | `perrylink/dsh-talk`, `xizrsams/dsh-gui-hanhua`, `beellix-dev/beellix-dsh-ui` |
| `workspace.toast` | 10 | 10 | 10 | 0.2234% | `makerflyfly/dsh-better-classifier`, `dsh-plugin-collection/dsh-group-status`, `thinkofrain1213/dsh-project-groups` |
| `conversation.chat.text-interaction` | 9 | 9 | 9 | 0.2011% | `ruisenbai/dsh-annotation`, `ruisenbai/dsh-inline-comments`, `zhurongjun/dsh-rong-aio` |
| `conversation.session.header.lineage` | 9 | 9 | 9 | 0.2011% | `kyomio/dsh-zen-remote`, `ash-qw/dsh-theme-prts`, `donoteatme/dsh-local-link` |
| `plugins.detail.actions` | 9 | 9 | 9 | 0.2011% | `lukeinx/dsh-workboard`, `azetus/dsh-quorfloat`, `exoticknight/dsh-better-left-sidebar` |
| `rightbar.session` | 9 | 9 | 9 | 0.2011% | `zhu1090093659/dsh-skins`, `gxinnnnnn/dsh-sao`, `beellix-dev/beellix-dsh-ui` |
| `settings.close` | 9 | 9 | 9 | 0.2011% | `ash-qw/dsh-theme-prts`, `jungenius-stack/dsh-zcode-ui`, `shirolin/dsh-theme-splat-ui` |
| `conversation.approval.detail` | 8 | 8 | 8 | 0.1787% | `tkingxiao/dsh-any-background`, `merusu/dsh-ui-controller`, `silvercrossing/approval-note-card` |
| `sidebar.right.tab.document.action` | 8 | 8 | 8 | 0.1787% | `ruisenbai/dsh-annotation`, `ruisenbai/dsh-inline-comments`, `beibingyangliuying/dsh-doc-nav` |
| `deliverables.review.file.actions` | 7 | 7 | 7 | 0.1564% | `kyomio/dsh-zen-remote`, `ruisenbai/dsh-annotation`, `ruisenbai/dsh-inline-comments` |
| `conversation.session.header.views.actions` | 6 | 6 | 6 | 0.1340% | `featherhunter/dsh-opencode-palette`, `tkingxiao/dsh-any-background`, `zuojinxin/dsh-sidebar-manager` |
| `sidebar.right.tab.guide.actions` | 6 | 6 | 6 | 0.1340% | `featherhunter/dsh-opencode-palette`, `superltmajor-pixel/dsh-minimal-ui`, `lingtian303/dsh-layout` |
| `sidebar.right.tab.guide.entry` | 6 | 6 | 6 | 0.1340% | `zhu1090093659/dsh-skins`, `ruisenbai/dsh-annotation`, `ruisenbai/dsh-inline-comments` |
| `tool.view.cordis` | 6 | 6 | 6 | 0.1340% | `featherhunter/dsh-opencode-palette`, `dingyi222666/dsh-focus-chat`, `mengnanxyyyy/dsh-markdown-xyy` |
| `conversation.chat.user.images` | 5 | 5 | 5 | 0.1117% | `dddmuc/dsh-markdown-bubble`, `tianzeluo/dsh-chatgpt-ui`, `duanxin926/dsh-better-display` |
| `settings.models.footer` | 5 | 5 | 5 | 0.1117% | `sayzwx/dsh-xingkong-theme`, `swyc520/dsh-plugin-model-whitelist`, `hansomgar/dsh-settings-resize` |
| `settings.onboarding` | 5 | 5 | 5 | 0.1117% | `goodandready/dsh-lanmode`, `jungenius-stack/dsh-zcode-ui`, `boogoo619/dsh-focus-overlay` |
| `sidebar.right.tab.guide` | 5 | 5 | 5 | 0.1117% | `omdsh-dev/dsh-better-sidebar`, `zhu1090093659/dsh-skins`, `dayangtuo247/dsh-whale-theme` |
| `settings.launcher.notifications` | 4 | 4 | 4 | 0.0894% | `zkforge/dsh-ccd-style`, `zkforge/dsh-claude-desktop-theme`, `comlaigonnann/dsh-codex-rail` |
| `settings.models.provider-card` | 4 | 4 | 4 | 0.0894% | `sayzwx/dsh-xingkong-theme`, `hansomgar/dsh-settings-resize`, `leogottadothebest/dsh-settings-beautify` |
| `sidebar.right.tab.document.unpreviewable` | 4 | 4 | 4 | 0.0894% | `featherhunter/dsh-opencode-palette`, `haoqiya138-source/dsh-plugin-open-in-browser`, `night-ended-dawn-not-broken/dsh-sidebar-editor` |
| `tool.call.images` | 4 | 4 | 4 | 0.0894% | `a179-sanae/dsh-auto-collapse`, `jensentsts/dsh-independent-foundations`, `moh114514/dsh-image-context-menu` |
| `workspace.picker.directoryFlow` | 4 | 4 | 4 | 0.0894% | `thinkofrain1213/dsh-project-groups`, `garinz/dsh-sidebar-view`, `osman3n/dsh-workspace-browse-picker` |
| `conversation.chat.user.before` | 3 | 3 | 3 | 0.0670% | `chendefine/dsh-sidebar-vscode`, `duanxin926/dsh-better-display`, `xin-zimu/dsh-plugin-visualize` |
| `plugins.detail.badge` | 3 | 3 | 3 | 0.0670% | `cherrchen/dsh-theme-studio`, `daftai2026/pdsh`, `bryan-cmf/dsh-general-agentics` |
| `conversation.session.panel.section` | 2 | 2 | 2 | 0.0447% | `j62268781-alt/dsh-toolkit`, `hexa-center/dsh-octagon-alerts` |
| `plugins.bundle.activation` | 2 | 2 | 2 | 0.0447% | `martindye/dsh-voice`, `moonsand/dsh-ui-optimize` |
| `conversation.input.model.pane` | 1 | 1 | 1 | 0.0223% | `xuanfenglajiao/dsh-effort-menu` |
| `conversation.input.placeholder` | 1 | 1 | 1 | 0.0223% | `nwflower/dsh-claude-style` |
| `conversation.plan-review.actions` | 1 | 1 | 1 | 0.0223% | `jensentsts/dsh-independent-foundations` |
| `conversation.session.panel.indicator` | 1 | 1 | 1 | 0.0223% | `kaijia323/dsh-mobile-ui` |
| `conversation.session.panel.section.actions` | 1 | 1 | 1 | 0.0223% | `nwflower/dsh-claude-style` |
| `conversation.trajectory.images` | 1 | 1 | 1 | 0.0223% | `moh114514/dsh-image-context-menu` |
| `forge.changes.file.menu` | 1 | 1 | 1 | 0.0223% | `lenonss/dsh_vscodemode` |
| `forge.changes.toolbar` | 1 | 1 | 1 | 0.0223% | `lenonss/dsh_vscodemode` |
| `forge.diff.comment.actions` | 1 | 1 | 1 | 0.0223% | `lenonss/dsh_vscodemode` |
| `forge.diff.line.annotation` | 1 | 1 | 1 | 0.0223% | `lenonss/dsh_vscodemode` |
| `settings.models.sign-in` | 1 | 1 | 1 | 0.0223% | `tianzeluo/dsh-chatgpt-ui` |
| `settings.notice` | 1 | 1 | 1 | 0.0223% | `comlaigonnann/dsh-codex-rail` |
| `sidebar.chat.conversation` | 1 | 1 | 1 | 0.0223% | `jabingu/dsh-selection-group` |
| `sidebar.right.tab.document.office.pdf` | 1 | 1 | 1 | 0.0223% | `chanyuenpang/dsh-better-file-viewer` |
| `conversation.chat.aside` | 0 | 0 | 0 | 0.0000% | — |
| `conversation.session.panel.environment.row` | 0 | 0 | 0 | 0.0000% | — |
| `forge.change-request.card.actions` | 0 | 0 | 0 | 0.0000% | — |
| `forge.review.conversation` | 0 | 0 | 0 | 0.0000% | — |
| `plugins.add.actions` | 0 | 0 | 0 | 0.0000% | — |
| `settings.remoteConnection.content` | 0 | 0 | 0 | 0.0000% | — |
| `settings.remoteConnection.extensions` | 0 | 0 | 0 | 0.0000% | — |
| `shell.quota-notice` | 0 | 0 | 0 | 0.0000% | — |
| `sidebar.panellist.trailing` | 0 | 0 | 0 | 0.0000% | — |

## Unknown or custom slot keys

| Key | Repos | Interface | Client repos | % of client repos | Examples by stars |
| --- | --- | --- | --- | --- | --- |
| `settings.plugins.tab` | 67 | 67 | 67 | 1.4969% | `ayase34/gal-view`, `pengyue-polaron/deepseek-harness-genui`, `featherhunter/dsh-opencode-palette` |
| `settings.plugin.item` | 57 | 57 | 57 | 1.2735% | `pengyue-polaron/deepseek-harness-genui`, `laplace-bit/dsh-smooth-stream`, `a179-sanae/dsh-auto-collapse` |
| `details` | 20 | 20 | 20 | 0.4468% | `hilbert-beinghappy/deepseek-tui`, `hilbert-beinghappy/seektty`, `yoli-mi/dsh-client-ui-custom` |
| `conversation` | 6 | 6 | 6 | 0.1340% | `hilbert-beinghappy/deepseek-tui`, `hilbert-beinghappy/seektty`, `ash-qw/dsh-theme-prts` |
| `dsh-family.tab` | 4 | 4 | 4 | 0.0894% | `drscrewdriver/dsh-switch-search`, `drscrewdriver/dsh-input-traffic`, `drscrewdriver/dsh-brief-sidebar` |
| `Rows_slot` | 3 | 3 | 3 | 0.0670% | `garinz/dsh-sidebar-view`, `longyi-0x0/dsh-workspace-sidebar`, `todrinkcho/dsh-better-sidebar-fold` |
| `background` | 3 | 3 | 3 | 0.0670% | `something11235/dsh-video-skin`, `featherhunter/dsh-opencode-palette`, `harveyzhang/dsh-appearance-media` |
| `fixture.reader` | 3 | 3 | 3 | 0.0670% | `drscrewdriver/dsh-tidy-display`, `cainiaono1/dsh-better-display`, `duanxin926/dsh-better-display` |
| `future.detail` | 3 | 3 | 3 | 0.0670% | `drscrewdriver/dsh-tidy-display`, `cainiaono1/dsh-better-display`, `duanxin926/dsh-better-display` |
| `primary` | 3 | 3 | 3 | 0.0670% | `featherhunter/dsh-opencode-palette`, `kyomio/dsh-zen-remote`, `activer007/dsh-skin-engine` |
| `secondary` | 3 | 3 | 3 | 0.0670% | `featherhunter/dsh-opencode-palette`, `activer007/dsh-skin-engine`, `sunxiuguo/dsh-a2ui` |
| `settings.550c.anim.550c` | 3 | 3 | 3 | 0.0670% | `zeki520/dsh-boot-nexus`, `6ch3oh/dsh-hust-langya-boot`, `6ch3oh/dsh-robomaster-boot` |
| `Slot` | 2 | 2 | 2 | 0.0447% | `dddbuchisuan/dsh-slot-manager`, `xsllo425/dsh-work-status` |
| `YDXeBa_slot` | 2 | 2 | 2 | 0.0447% | `heathhe/dsh-worktree-panel`, `zjuzhiyucai/dsh-ivory` |
| `a` | 2 | 2 | 2 | 0.0447% | `jungenius-stack/dsh-zcode-ui`, `kanmanjo/dsh-task-sfx` |
| `annotation.side-chat.conversation` | 2 | 2 | 2 | 0.0447% | `ruisenbai/dsh-annotation`, `ruisenbai/dsh-inline-comments` |
| `boot` | 2 | 2 | 2 | 0.0447% | `something11235/dsh-video-skin`, `harveyzhang/dsh-appearance-media` |
| `card` | 2 | 2 | 2 | 0.0447% | `nwflower/dsh-claude-style`, `xmlans/dsh-telegram-style` |
| `conversation.chat.turnStatus` | 2 | 2 | 2 | 0.0447% | `hirohana77/dsh-plugin-trajectory-tracker`, `ibrhr/dsh-peak` |
| `focus` | 2 | 2 | 2 | 0.0447% | `omdsh-dev/dsh-better-sidebar`, `oxygen-wang/dsh-cursorlike-sidebar` |
| `line-1` | 2 | 2 | 2 | 0.0447% | `leerolling/dsh-boot-suite`, `zeki520/dsh-boot-nexus` |
| `line-10` | 2 | 2 | 2 | 0.0447% | `leerolling/dsh-boot-suite`, `zeki520/dsh-boot-nexus` |
| `line-11` | 2 | 2 | 2 | 0.0447% | `leerolling/dsh-boot-suite`, `zeki520/dsh-boot-nexus` |
| `line-3` | 2 | 2 | 2 | 0.0447% | `leerolling/dsh-boot-suite`, `zeki520/dsh-boot-nexus` |
| `line-4` | 2 | 2 | 2 | 0.0447% | `leerolling/dsh-boot-suite`, `zeki520/dsh-boot-nexus` |
| `line-5` | 2 | 2 | 2 | 0.0447% | `leerolling/dsh-boot-suite`, `zeki520/dsh-boot-nexus` |
| `line-6` | 2 | 2 | 2 | 0.0447% | `leerolling/dsh-boot-suite`, `zeki520/dsh-boot-nexus` |
| `pending` | 2 | 2 | 2 | 0.0447% | `swcmb/dsh-context-bili-bridge`, `swcmb/dsh-ui-adapter` |
| `row-slot` | 2 | 2 | 2 | 0.0447% | `nwflower/dsh-claude-style`, `xmlans/dsh-telegram-style` |
| `send` | 2 | 2 | 2 | 0.0447% | `xi-kari/dsh-amphoreus`, `ilazarus/dsh-composer-shortcuts` |
| `unavailable` | 2 | 2 | 2 | 0.0447% | `swcmb/dsh-context-bili-bridge`, `swcmb/dsh-ui-adapter` |
| `warning` | 2 | 2 | 2 | 0.0447% | `featherhunter/dsh-opencode-palette`, `fallenwings27/dsh-provider-card-release` |
| `wnFoaW_slot` | 2 | 2 | 2 | 0.0447% | `arfrsa/dsh-sidebar-sections`, `mikeoborotov/dsh-tinker` |
| `x` | 2 | 2 | 2 | 0.0447% | `fxzeng-97/dsh-prompt-booster`, `kanmanjo/dsh-task-sfx` |
| `A1` | 1 | 1 | 0 | 0.0000% | `lijiawei255/dsh-status-chime` |
| `AM` | 1 | 1 | 1 | 0.0223% | `geekhyt/dsh-genui-a2ui` |
| `DSH_BG` | 1 | 1 | 1 | 0.0223% | `scottlc211/dsh-columbina-theme` |
| `Eve` | 1 | 1 | 1 | 0.0223% | `geekhyt/dsh-genui-a2ui` |
| `JoiKIa_slot` | 1 | 1 | 1 | 0.0223% | `zjuzhiyucai/dsh-ivory` |
| `N807zW_slot` | 1 | 1 | 1 | 0.0223% | `lllbjs/dsh-model-accordion` |
| `PM` | 1 | 1 | 1 | 0.0223% | `geekhyt/dsh-genui-a2ui` |
| `acp.conversation` | 1 | 1 | 1 | 0.0223% | `tolatolatop/dsh-acp-sidechat` |
| `actions` | 1 | 1 | 1 | 0.0223% | `ymf2317-tech/dsh-header-dock` |
| `alias` | 1 | 1 | 1 | 0.0223% | `jungenius-stack/dsh-zcode-ui` |
| `am` | 1 | 1 | 1 | 0.0223% | `percentcola3/dsh-designer` |
| `apphub.conversation` | 1 | 1 | 1 | 0.0223% | `cube-ai/dsh-apphub` |
| `apply` | 1 | 1 | 1 | 0.0223% | `NethielChou/dsh-turn-report` |
| `ascii.status.session` | 1 | 1 | 1 | 0.0223% | `tabmk/dsh-theme-ascetic` |
| `audio` | 1 | 1 | 1 | 0.0223% | `2524034412-boop/dsh` |
| `b` | 1 | 1 | 1 | 0.0223% | `kanmanjo/dsh-task-sfx` |
| `backgroundElement` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `backgroundPanel` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `betterClassifier.session.menu.item` | 1 | 1 | 1 | 0.0223% | `makerflyfly/dsh-better-classifier` |
| `betterClassifier.session.row.tags` | 1 | 1 | 1 | 0.0223% | `makerflyfly/dsh-better-classifier` |
| `betterClassifier.tree` | 1 | 1 | 1 | 0.0223% | `makerflyfly/dsh-better-classifier` |
| `betterClassifier.workspace.row.tags` | 1 | 1 | 1 | 0.0223% | `makerflyfly/dsh-better-classifier` |
| `boardLayerSlot` | 1 | 1 | 1 | 0.0223% | `lingtian303/dsh-layout` |
| `border` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `borderActive` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `brainstorm.native.conversation` | 1 | 1 | 1 | 0.0223% | `interrice/dsh-brainstorm-lab` |
| `breakfast` | 1 | 1 | 1 | 0.0223% | `cup113/personal-track` |
| `brunch` | 1 | 1 | 1 | 0.0223% | `cup113/personal-track` |
| `bubbleBg` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `c` | 1 | 1 | 1 | 0.0223% | `kanmanjo/dsh-task-sfx` |
| `categories.吃什么` | 1 | 1 | 1 | 0.0223% | `wwfzs/dsh-ui-stage` |
| `categories.小动作` | 1 | 1 | 1 | 0.0223% | `wwfzs/dsh-ui-stage` |
| `categories.文字` | 1 | 1 | 1 | 0.0223% | `wwfzs/dsh-ui-stage` |
| `categories.时节` | 1 | 1 | 1 | 0.0223% | `wwfzs/dsh-ui-stage` |
| `categories.玩耍` | 1 | 1 | 1 | 0.0223% | `wwfzs/dsh-ui-stage` |
| `chat.input.model` | 1 | 1 | 1 | 0.0223% | `zoehao2026/dsh-ui-model-selection-collapsible` |
| `child` | 1 | 1 | 1 | 0.0223% | `jungenius-stack/dsh-zcode-ui` |
| `clicks` | 1 | 1 | 1 | 0.0223% | `wwfzs/dsh-ui-stage` |
| `codeBlockBg` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `codeHeaderBg` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `command` | 1 | 1 | 1 | 0.0223% | `starrys147/dsh-prompt-edit` |
| `conversation.chat` | 1 | 1 | 1 | 0.0223% | `wzc520pyfm/dsh-nb-plugin` |
| `conversation.chat.message.avatar` | 1 | 1 | 1 | 0.0223% | `jensentsts/dsh-bubble-conversation` |
| `conversation.chat.message.header` | 1 | 1 | 1 | 0.0223% | `jensentsts/dsh-bubble-conversation` |
| `conversation.chat.navigator` | 1 | 1 | 1 | 0.0223% | `vibeinging/dsh-turn-navigator` |
| `conversation.chat.running.mark` | 1 | 1 | 1 | 0.0223% | `yingyu4451/dsh-whale-leap` |
| `conversation.hero.composer.dock` | 1 | 1 | 1 | 0.0223% | `yunmin311/dsh-universal-palette` |
| `conversation.input.datasource` | 1 | 1 | 1 | 0.0223% | `tieveto666-code/dsh-data-mode` |
| `conversation.message.user-text` | 1 | 1 | 1 | 0.0223% | `cslkkl/dsh-web-annotator` |
| `conversation.session.header.actions.subagent.footer` | 1 | 1 | 1 | 0.0223% | `rolfhu/dsh-subagent-model-tags` |
| `conversation.session.header.left` | 1 | 1 | 1 | 0.0223% | `jasondu/dsh-ui-mobile` |
| `conversation.summary.section` | 1 | 1 | 1 | 0.0223% | `hzthzt/dsh-summary-panel` |
| `corner` | 1 | 1 | 1 | 0.0223% | `ymf2317-tech/dsh-header-dock` |
| `designer.conversation` | 1 | 1 | 1 | 0.0223% | `percentcola3/dsh-designer` |
| `details.overlay` | 1 | 1 | 1 | 0.0223% | `limitinfinitude/dsh-right-sidebar` |
| `diffAdded` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `diffAddedBg` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `diffAddedLineNumberBg` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `diffRemoved` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `diffRemovedBg` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `diffRemovedLineNumberBg` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `dsh-mobile.session` | 1 | 1 | 1 | 0.0223% | `slicenferqin/dsh-mobile` |
| `dsh-selection-comments.sidechat` | 1 | 1 | 1 | 0.0223% | `aaronoho/dsh-plugin-selection-comments` |
| `dsh-split-panel.pane` | 1 | 1 | 1 | 0.0223% | `csbprd/dsh-split-view` |
| `empty` | 1 | 1 | 1 | 0.0223% | `harmlessfunny/dsh-background-by-model` |
| `error` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `events.balance` | 1 | 1 | 1 | 0.0223% | `wwfzs/dsh-ui-stage` |
| `events.whisper` | 1 | 1 | 1 | 0.0223% | `wwfzs/dsh-ui-stage` |
| `events.workStatus` | 1 | 1 | 1 | 0.0223% | `wwfzs/dsh-ui-stage` |
| `extensions.external.overlay` | 1 | 1 | 1 | 0.0223% | `haibala-aii/dsh-extensions-wallpaperskin` |
| `first` | 1 | 1 | 1 | 0.0223% | `xiaobaifly7/dsh-ai-hub-latency` |
| `fixture.icon-owner` | 1 | 1 | 1 | 0.0223% | `mikeoborotov/dsh-tinker` |
| `fixture.wav` | 1 | 1 | 1 | 0.0223% | `zeki520/dsh-boot-nexus` |
| `full` | 1 | 1 | 1 | 0.0223% | `ash-qw/dsh-theme-prts` |
| `greeting` | 1 | 1 | 1 | 0.0223% | `xi-kari/dsh-amphoreus` |
| `h-midautumn` | 1 | 1 | 1 | 0.0223% | `harmlessfunny/dsh-background-by-model` |
| `h-national-day` | 1 | 1 | 1 | 0.0223% | `harmlessfunny/dsh-background-by-model` |
| `h-nationalday` | 1 | 1 | 1 | 0.0223% | `harmlessfunny/dsh-background-by-model` |
| `header` | 1 | 1 | 1 | 0.0223% | `tarnish233/dsh-tui` |
| `ide-mode.chat` | 1 | 1 | 1 | 0.0223% | `sink-monster/dsh-ide-mode` |
| `idle` | 1 | 1 | 1 | 0.0223% | `fallenwings27/dsh-provider-card-release` |
| `info` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `inputBg` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `jiangmengli` | 1 | 1 | 1 | 0.0223% | `suzizhuo/dsh---superpower` |
| `jobs` | 1 | 1 | 1 | 0.0223% | `lotuc/dsh-attach` |
| `key` | 1 | 1 | 1 | 0.0223% | `zuoyunlai/dsh-zhuoer-theme` |
| `label` | 1 | 1 | 1 | 0.0223% | `percentcola3/dsh-designer` |
| `lib/preload-app.cjs` | 1 | 1 | 1 | 0.0223% | `nyanyahua4290/dsh-titlebar-restart` |
| `lunch` | 1 | 1 | 1 | 0.0223% | `cup113/personal-track` |
| `m1` | 1 | 1 | 1 | 0.0223% | `harmlessfunny/dsh-background-by-model` |
| `m2` | 1 | 1 | 1 | 0.0223% | `harmlessfunny/dsh-background-by-model` |
| `m3` | 1 | 1 | 1 | 0.0223% | `harmlessfunny/dsh-background-by-model` |
| `m4` | 1 | 1 | 1 | 0.0223% | `harmlessfunny/dsh-background-by-model` |
| `m5` | 1 | 1 | 1 | 0.0223% | `harmlessfunny/dsh-background-by-model` |
| `m6` | 1 | 1 | 1 | 0.0223% | `harmlessfunny/dsh-background-by-model` |
| `m7` | 1 | 1 | 1 | 0.0223% | `harmlessfunny/dsh-background-by-model` |
| `m8` | 1 | 1 | 1 | 0.0223% | `harmlessfunny/dsh-background-by-model` |
| `m9` | 1 | 1 | 1 | 0.0223% | `harmlessfunny/dsh-background-by-model` |
| `machine.detail.apps` | 1 | 1 | 1 | 0.0223% | `zhaochengggg/dsh-a2ui-studio` |
| `machine.telemetry` | 1 | 1 | 1 | 0.0223% | `yuqisun/dsh-theme-machine` |
| `main.page` | 1 | 1 | 1 | 0.0223% | `williamshi666/dsh-multiple-chat-panels` |
| `marginalia.chat.conversation` | 1 | 1 | 1 | 0.0223% | `yangdw2024/dsh-plugin-marginalia` |
| `markdownBlockQuote` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `markdownCode` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `markdownEmph` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `markdownHeading` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `markdownLink` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `markdownStrong` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `moves` | 1 | 1 | 1 | 0.0223% | `wwfzs/dsh-ui-stage` |
| `native.before` | 1 | 1 | 1 | 0.0223% | `wuzeno/dsh-inline-attachments` |
| `native.nested` | 1 | 1 | 1 | 0.0223% | `wuzeno/dsh-inline-attachments` |
| `nevstop-lab-flavor.dashboard.cell` | 1 | 1 | 1 | 0.0223% | `nevstop-lab/dsh-nevstop-lab-flavor` |
| `nevstop-lab-flavor.dashboard.newtask` | 1 | 1 | 1 | 0.0223% | `nevstop-lab/dsh-nevstop-lab-flavor` |
| `newline` | 1 | 1 | 1 | 0.0223% | `ilazarus/dsh-composer-shortcuts` |
| `nodes` | 1 | 1 | 1 | 0.0223% | `wuzeno/dsh-inline-attachments` |
| `other` | 1 | 1 | 1 | 0.0223% | `ash-qw/dsh-theme-prts` |
| `overflow:hidden` | 1 | 1 | 1 | 0.0223% | `ckarefulon/dsh-deepseek-webchat` |
| `panel` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `panel-iter` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `panel.header.utilities` | 1 | 1 | 1 | 0.0223% | `happy2git/dsh-compass` |
| `pm` | 1 | 1 | 1 | 0.0223% | `percentcola3/dsh-designer` |
| `pool` | 1 | 1 | 1 | 0.0223% | `kanmanjo/dsh-task-sfx` |
| `qitongwei` | 1 | 1 | 1 | 0.0223% | `suzizhuo/dsh---superpower` |
| `queue` | 1 | 1 | 1 | 0.0223% | `lotuc/dsh-attach` |
| `recover` | 1 | 1 | 1 | 0.0223% | `fallenwings27/dsh-provider-card-release` |
| `register` | 1 | 1 | 1 | 0.0223% | `xin-zimu/dsh-plugin-visualize` |
| `rong.side.conversation` | 1 | 1 | 1 | 0.0223% | `zhurongjun/dsh-rong-aio` |
| `s` | 1 | 1 | 1 | 0.0223% | `wzc520pyfm/dsh-nb-plugin` |
| `screensaver` | 1 | 1 | 1 | 0.0223% | `harveyzhang/dsh-appearance-media` |
| `service` | 1 | 1 | 1 | 0.0223% | `undefineken/dsh-theme-matrix-glass` |
| `sessionId` | 1 | 1 | 1 | 0.0223% | `hellohupc/dsh-git-branch` |
| `settings.550c.anim.ueg` | 1 | 1 | 1 | 0.0223% | `zeki520/dsh-boot-nexus` |
| `settings.550c.item` | 1 | 1 | 1 | 0.0223% | `zeki520/dsh-boot-nexus` |
| `settings.auroraSkin.item` | 1 | 1 | 1 | 0.0223% | `lastseek/dsh-aurora-glass` |
| `settings.bloubMood.item` | 1 | 1 | 1 | 0.0223% | `yuuhann1999/dsh-bloub-mood` |
| `settings.general.footer` | 1 | 1 | 1 | 0.0223% | `jungenius-stack/dsh-zcode-ui` |
| `settings.general.item.typo` | 1 | 1 | 1 | 0.0223% | `jeweis/dsh-skin-lab` |
| `settings.model-redirect.picker` | 1 | 1 | 1 | 0.0223% | `vb2250158/dsh-codex-model-selector` |
| `settings.nothingSkin.item` | 1 | 1 | 1 | 0.0223% | `cinnamobot/dsh-nothing-skin` |
| `settings.pluginInventory.detail` | 1 | 1 | 1 | 0.0223% | `imcp-pro/dsh-client-background` |
| `settings.pluginInventory.title` | 1 | 1 | 1 | 0.0223% | `imcp-pro/dsh-client-background` |
| `settings.threebody.item` | 1 | 1 | 1 | 0.0223% | `chenbocheng2568-dot/dsh-threebody-skin` |
| `settings.whale-theme.item` | 1 | 1 | 1 | 0.0223% | `dayangtuo247/dsh-whale-theme` |
| `shared` | 1 | 1 | 1 | 0.0223% | `jungenius-stack/dsh-zcode-ui` |
| `shared.child` | 1 | 1 | 1 | 0.0223% | `jungenius-stack/dsh-zcode-ui` |
| `shell.backdrop` | 1 | 1 | 1 | 0.0223% | `zengrz/dsh-matrix-theme` |
| `shell.background` | 1 | 1 | 1 | 0.0223% | `d-dev0101/open-sea-skin` |
| `shell.bottomPanel` | 1 | 1 | 1 | 0.0223% | `skylarking/dsh-sidebar` |
| `shell.hero.utilities` | 1 | 1 | 1 | 0.0223% | `skylarking/dsh-sidebar` |
| `shell.leading.actions` | 1 | 1 | 1 | 0.0223% | `losecher/dsh-dashboards` |
| `shell.rightPanel` | 1 | 1 | 1 | 0.0223% | `skylarking/dsh-sidebar` |
| `sidebar.button.panel` | 1 | 1 | 1 | 0.0223% | `fei-hang/ui-sidebar-idea` |
| `sidebar.button.tail` | 1 | 1 | 1 | 0.0223% | `fei-hang/ui-sidebar-idea` |
| `sidebar.button.top` | 1 | 1 | 1 | 0.0223% | `fei-hang/ui-sidebar-idea` |
| `sidebar.primary.action` | 1 | 1 | 1 | 0.0223% | `williamshi666/dsh-multiple-chat-panels` |
| `sidebar.right.tab.browser.annotations` | 1 | 1 | 1 | 0.0223% | `cslkkl/dsh-web-annotator` |
| `sidebar.right.tab.browser.toolbar` | 1 | 1 | 1 | 0.0223% | `cslkkl/dsh-web-annotator` |
| `sidebar.terminal.panel` | 1 | 1 | 1 | 0.0223% | `fei-hang/ui-sidebar-idea` |
| `sidebarBg` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `sidechat.conversation` | 1 | 1 | 1 | 0.0223% | `omdsh-dev/dsh-better-sidebar` |
| `splitview.pane` | 1 | 1 | 1 | 0.0223% | `yzyg6/dsh-splitview` |
| `square` | 1 | 1 | 1 | 0.0223% | `dawsondx/dsh-custom-logo` |
| `success` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `summon` | 1 | 1 | 1 | 0.0223% | `fallenwings27/dsh-provider-card-release` |
| `syntaxComment` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `syntaxFunction` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `syntaxKeyword` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `syntaxNumber` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `syntaxOperator` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `syntaxString` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `syntaxType` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `tabType` | 1 | 1 | 1 | 0.0223% | `starrys147/dsh-prompt-edit` |
| `test.shell.overlay` | 1 | 1 | 1 | 0.0223% | `hzthzt/dsh-summary-panel` |
| `text` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `textMuted` | 1 | 1 | 1 | 0.0223% | `featherhunter/dsh-opencode-palette` |
| `tiered-plugin-menu.active-session` | 1 | 1 | 1 | 0.0223% | `kazari-qwp/dsh-tiered-plugin-menu` |
| `timeline.rail` | 1 | 1 | 1 | 0.0223% | `zhangzheng25/dsh-timeline` |
| `title` | 1 | 1 | 1 | 0.0223% | `percentcola3/dsh-designer` |
| `toggle` | 1 | 1 | 1 | 0.0223% | `kinglhy2006/dsh-crt-theme` |
| `tool.call.presentation` | 1 | 1 | 1 | 0.0223% | `havingautism/dsh-ultra-ui` |
| `ui-quote.sidechat.body` | 1 | 1 | 1 | 0.0223% | `bangbang-03/dsh-client-ui-quote` |
| `utilities` | 1 | 1 | 1 | 0.0223% | `ymf2317-tech/dsh-header-dock` |
| `wallpaper` | 1 | 1 | 1 | 0.0223% | `harveyzhang/dsh-appearance-media` |
| `web-ui.plugin.item` | 1 | 1 | 1 | 0.0223% | `objectivex666/dsh-settings-search` |
| `wh7htW_slot` | 1 | 1 | 1 | 0.0223% | `bloodtmai-cmyk/dsh-activity-view` |
| `whale.panels` | 1 | 1 | 1 | 0.0223% | `chisaalter/dsh-pad` |
| `wide` | 1 | 1 | 1 | 0.0223% | `dawsondx/dsh-custom-logo` |
| `workbench.brand.mark` | 1 | 1 | 1 | 0.0223% | `lucky01222/dsh-workbench-theme` |
| `workbench.context.inspect` | 1 | 1 | 1 | 0.0223% | `blacstar7/dsh-fps-workbench` |
| `workbench.conversation` | 1 | 1 | 1 | 0.0223% | `flyfly6/dsh-panes` |
| `workbench.tile` | 1 | 1 | 1 | 0.0223% | `khglobal/dsh-universe` |
| `workboard.widget` | 1 | 1 | 1 | 0.0223% | `lukeinx/dsh-workboard` |
| `workspace-sidebar.bottom.view` | 1 | 1 | 1 | 0.0223% | `skylarking/dsh-sidebar` |
| `workspace-sidebar.right.view` | 1 | 1 | 1 | 0.0223% | `skylarking/dsh-sidebar` |
| `workspace-sidebar.view` | 1 | 1 | 1 | 0.0223% | `skylarking/dsh-sidebar` |
| `workspace.files` | 1 | 1 | 1 | 0.0223% | `zhangsan5213/dsh-right_sidebar` |
| `workspace.files.preview` | 1 | 1 | 1 | 0.0223% | `zhangsan5213/dsh-right_sidebar` |
| `workspace.panel` | 1 | 1 | 1 | 0.0223% | `zhangsan5213/dsh-right_sidebar` |
| `wst-slot` | 1 | 1 | 1 | 0.0223% | `cibudayi3906/dsh-workspace-nest` |

## Slot API calls

| Pattern | Repos |
| --- | --- |
| `slots.register` | 3501 |
| `slots.inject` | 3476 |
| `inject_slots_service` | 3349 |
| `ctx.slots.inject` | 2848 |
| `styles.insert` | 71 |

## Index-inject patterns

| Pattern | Repos |
| --- | --- |
| `index-inject` | 216 |
| `webserver/index-inject` | 214 |
| `head_body_hook` | 191 |
| `injectStyle` | 93 |
| `injectHtml` | 5 |
| `injectScript` | 5 |

## DOM selectors

| Pattern | Repos |
| --- | --- |
| `button` | 495 |
| `style[data-plugin-css=` | 361 |
| `*` | 272 |
| `style[data-plugin-css="` | 180 |
| `svg` | 167 |
| `[data-composer-card]` | 151 |
| `[` | 145 |
| `[data-conversation-scroll]` | 126 |
| `span` | 119 |
| `img` | 93 |
| `textarea` | 92 |
| `[data-composer-seat]` | 91 |
| `input` | 82 |
| `[role="dialog"]` | 79 |
| `[data-chat-flow]` | 75 |
| `nav` | 75 |
| `.` | 74 |
| `style` | 74 |
| `[data-composer-input]` | 70 |
| `[contenteditable="true"]` | 63 |
| `[data-shell-overlay]` | 60 |
| `[role="menuitem"]` | 54 |
| `canvas` | 54 |
| `button[aria-label]` | 49 |
| `pre` | 49 |
| `[role="menu"]` | 47 |
| `body *` | 47 |
| `div` | 47 |
| `[data-conversation-content]` | 44 |
| `button[aria-haspopup="menu"]` | 44 |

## DOM APIs

| Pattern | Repos |
| --- | --- |
| `createElement` | 3616 |
| `appendChild` | 3081 |
| `document.head` | 3066 |
| `querySelector` | 2847 |
| `document.body` | 2547 |
| `querySelectorAll` | 2170 |
| `window.addEventListener` | 2122 |
| `document.addEventListener` | 2053 |
| `MutationObserver` | 1646 |
| `getElementById` | 1613 |
| `innerHTML` | 1075 |
| `insertBefore` | 708 |
| `shadowRoot` | 130 |
| `getElementsByClassName` | 13 |

## DSH CSS variables

| Pattern | Repos |
| --- | --- |
| `--dsh-scrollbar-thumb` | 213 |
| `--dsh-content-font-size` | 204 |
| `--dsh-chat-content-width` | 202 |
| `--dsh-scrollbar-thumb-hover` | 195 |
| `--dsh-composer-side-clearance` | 193 |
| `--dsh-composer-card-max-width` | 191 |
| `--dsh-content-font-size-secondary` | 188 |
| `--dsh-content-font-delta` | 155 |
| `--dsh-frame-top-clearance` | 152 |
| `--dsh-windows-titlebar-height` | 145 |
| `--dsh-content-font-delta-secondary` | 119 |
| `--dsh-scrollbar-width` | 104 |
| `--dsh-sidebar-inline-padding` | 75 |
| `--dsh-composer-dock-inset` | 74 |
| `--dsh-font-family-text` | 74 |
| `--dsh-chat-user-width` | 63 |
| `--dsh-frame-overlay-top` | 63 |
| `--dsh-frame-chrome-top` | 58 |
| `--dsh-sidebar-row-padding` | 57 |
| `--dsh-composer-model-text-display` | 55 |
| `--dsh-frame-leading-clearance` | 53 |
| `--dsh-sidebar-width` | 53 |
| `--dsh-font-family-code` | 52 |
| `--dsh-composer-model-icon-display` | 50 |
| `--dsh-code-font-size` | 48 |
| `--dsh-composer-height` | 47 |
| `--dsh-conversation-column-width` | 47 |
| `--dsh-sidebar-paint-inset` | 47 |
| `--dsh-font-family-text-default` | 46 |
| `--dsh-sidebar-label-gap` | 46 |

## Other CSS variables

| Pattern | Repos |
| --- | --- |
| `--dsw-alias-label-primary` | 3199 |
| `--dsw-alias-label-secondary` | 3021 |
| `--dsw-alias-border-l2` | 2549 |
| `--dsw-alias-label-tertiary` | 2204 |
| `--dsw-alias-bg-layer-1` | 2124 |
| `--dsw-alias-bg-layer-2` | 2094 |
| `--dsw-alias-border-l1` | 2072 |
| `--dsw-alias-interactive-bg-hover` | 2059 |
| `--dsw-alias-brand-primary` | 1989 |
| `--dsw-alias-state-error-primary` | 1869 |
| `--dsw-alias-bg-base` | 1852 |
| `--dsw-alias-state-business-primary` | 1333 |
| `--dsw-alias-state-success-primary` | 1283 |
| `--dsw-alias-border-l3` | 1213 |
| `--dsw-alias-bg-overlay` | 1169 |
| `--dsw-alias-state-warn-primary` | 1090 |
| `--dsw-alias-bg-layer-3` | 1057 |
| `--dsw-alias-label-caption` | 984 |
| `--dsw-alias-bg-module-platform` | 859 |
| `--dsw-specific-sidebar-fill` | 778 |
| `--dsw-alias-border-l4` | 776 |
| `--dsw-alias-button-primary-fill` | 714 |
| `--dsw-alias-interactive-bg-active` | 703 |
| `--dsw-alias-label-dimmed` | 695 |
| `--dsw-alias-label-primary-foreground` | 681 |
| `--dsw-alias-button-primary-hover` | 653 |
| `--dsw-radius-md` | 643 |
| `--dsw-radius-sm` | 630 |
| `--dsw-alias-markdown-code-block` | 609 |
| `--dsw-alias-scrollbar-bg-l2` | 550 |

## Style insertion

| Pattern | Repos |
| --- | --- |
| `inline_style` | 1456 |
| `styles_insert` | 71 |

## Overlay patterns

| Pattern | Repos |
| --- | --- |
| `z_index` | 2819 |
| `overlay` | 2564 |
| `position_fixed` | 2423 |
| `dialog` | 1829 |
| `floating` | 1314 |
| `modal` | 1162 |
| `toast` | 1109 |
| `createPortal` | 573 |
| `custom_window` | 391 |

## Cordis services

| Pattern | Repos |
| --- | --- |
| `slots` | 3348 |
| `locale` | 1982 |
| `webServer` | 1284 |
| `sessions` | 848 |
| `theme` | 572 |
| `connection` | 518 |
| `remote` | 497 |
| `tools` | 300 |
| `layout` | 258 |
| `workspaces` | 208 |
| `uiWorkspace` | 193 |
| `configForms` | 187 |
| `systemPrompt` | 169 |
| `llm` | 168 |
| `agents` | 153 |
| `sidebarRightTabs` | 151 |
| `sidebarRight` | 148 |
| `uiSession` | 123 |
| `remote.session` | 122 |
| `settings` | 106 |
| `timer` | 95 |
| `uiConversation` | 90 |
| `modelDirectories` | 89 |
| `conversation` | 88 |
| `invariants` | 86 |
| `sessionProjections` | 86 |
| `workspaceRegistry` | 86 |
| `settingsScope` | 82 |
| `fs` | 69 |
| `commands` | 68 |

## HTTP, RPC and WebSocket routes

| Pattern | Repos |
| --- | --- |
| `http://127.0.0.1:` | 49 |
| `/api/*` | 29 |
| `/api/remote.mux` | 29 |
| `/api/file` | 28 |
| `/api/health` | 20 |
| `/api/x` | 19 |
| `https://api.deepseek.com/user/balance` | 19 |
| `/api/...` | 17 |
| `/api/${method}` | 16 |
| `/api/events.mux` | 16 |
| `/api/state` | 16 |
| `/api/session/list` | 15 |
| `/api/` | 14 |
| `/api/status` | 14 |
| `/api/session/create` | 13 |
| `/` | 12 |
| `/api/session.export` | 12 |
| `/api/changes.summary` | 11 |
| `/api/events.host` | 11 |
| `/api/session/prompt` | 11 |
| `/api/sessions` | 10 |
| `/api/settings` | 10 |
| `/api/ping` | 9 |
| `/api/session/uploadFileBinary` | 9 |
| `/api/workspace/create` | 9 |
| `https://registry.npmjs.org/` | 9 |
| `https://api.github.com/repos/` | 8 |
| `https://example.com` | 8 |
| `/api/present.open` | 7 |
| `/api/settings/describe` | 7 |

## Cordis event topics

| Pattern | Repos |
| --- | --- |
| `theme/change` | 348 |
| `session/event` | 329 |
| `webserver/index-inject` | 157 |
| `approval/request` | 105 |
| `agent/created` | 97 |
| `agent/status` | 96 |
| `session/disposed` | 93 |
| `connection/reset` | 90 |
| `agent/disposed` | 84 |
| `user-questions/request` | 80 |
| `dispose` | 68 |
| `agent/pre-step` | 67 |
| `loader/volatile-update` | 56 |
| `locale/change` | 52 |
| `tools/pre-execute` | 51 |
| `llm/stream` | 49 |
| `agent/assistant-stream` | 45 |
| `session/created` | 36 |
| `agent/error` | 35 |
| `tools/result` | 33 |
| `agent/turn-stopping` | 30 |
| `internal/service` | 30 |
| `settings/document-updated` | 29 |
| `subagent/end` | 29 |
| `system-prompt/assemble` | 28 |
| `subagent/start` | 26 |
| `slots/changed` | 24 |
| `api-session/status` | 23 |
| `agent/request` | 18 |
| `tools/execute` | 17 |

## Host APIs

| Pattern | Repos |
| --- | --- |
| `fetch` | 2389 |
| `webserver` | 2170 |
| `ctx.on` | 1280 |
| `WebSocket` | 451 |
| `ctx.emit` | 137 |
| `ctx.route` | 5 |
| `ctx.server` | 2 |

## Platform patterns

| Pattern | Repos |
| --- | --- |
| `child_process` | 1679 |
| `win32` | 1595 |
| `darwin` | 1350 |
| `linux` | 1324 |
| `process.platform` | 988 |
| `electron` | 874 |
| `native_node` | 772 |
| `powershell` | 724 |
| `napi` | 217 |
| `cmd.exe` | 194 |
| `osascript` | 99 |
| `window.dshDesktop` | 65 |
| `applescript` | 56 |
| `ipcRenderer` | 49 |
| `tauri` | 41 |
| `ffi` | 19 |

## Out-of-slot DOM APIs

| Pattern | Repos |
| --- | --- |
| `appendChild` | 2757 |
| `querySelector` | 2219 |
| `querySelectorAll` | 1530 |
| `getElementById` | 1401 |
| `MutationObserver` | 1315 |
| `setAttribute` | 983 |
| `remove` | 665 |
| `getBoundingClientRect` | 641 |
| `append` | 638 |
| `classList` | 489 |
| `closest` | 370 |
| `innerHTML` | 261 |
| `insertBefore` | 165 |
| `prepend` | 136 |
| `matches` | 114 |
| `getElementsByTagName` | 37 |
| `insertAdjacentHTML` | 27 |
| `outerHTML` | 27 |
| `replaceWith` | 17 |
| `after` | 13 |
| `insertAdjacentElement` | 8 |
| `before` | 7 |
| `getElementsByClassName` | 5 |

## Raw CSS techniques

| Pattern | Repos |
| --- | --- |
| `style_tag` | 3369 |
| `raw_css_files` | 704 |
| `css_imports` | 383 |
| `styles_insert` | 77 |
| `adopted_stylesheets` | 60 |

## Body and portal mount methods

| Pattern | Repos |
| --- | --- |
| `document.body.appendChild` | 1039 |
| `createPortal(document.body)` | 309 |
| `document.body.append` | 261 |
| `document.body.prepend` | 91 |
| `document.body.insertBefore` | 64 |
| `document.documentElement.appendChild` | 39 |
| `document.documentElement.append` | 6 |
| `createPortal(document.getElementById)` | 2 |
| `document.documentElement.insertBefore` | 1 |

## CSS style types

| Pattern | Repos |
| --- | --- |
| `selector_targeting` | 2151 |
| `none` | 1781 |
| `mixed` | 538 |
| `token_only` | 6 |

## Browser-only primitives

| Pattern | Repos |
| --- | --- |
| `localstorage_indexeddb` | 2036 |
| `canvas` | 750 |
| `video_audio` | 454 |
| `window_get_selection` | 258 |
| `iframe` | 228 |
| `embedded_editor` | 217 |
| `websockets` | 212 |
| `webgl_live2d` | 181 |

## Top interface plugins

| Repository | Stars | Result | Detected mechanisms |
| --- | --- | --- | --- |
| `elysia395/dsh-wallpaper-engine` | 8930 | ok | `uses_slots`, `uses_index_inject`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `meteornox/deepseek-balance-whale-widget` | 7554 | ok | `uses_index_inject`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `omdsh-dev/dsh-better-sidebar` | 5433 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `omdsh-dev/dsh-genui` | 1110 | ok | `uses_slots`, `uses_index_inject`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `6shenhonghong9/dsh-startup-screen` | 906 | ok | `uses_slots`, `uses_index_inject`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `nwflower/dsh-claude-style` | 789 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `dshplugin/dsh-plugin-hub` | 587 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `roland0511/dsh-marktext` | 500 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `kingofsoysauce/dsh-liang-skin` | 426 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `d-dev0101/open-sea-skin` | 396 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `lxj5820/dsh-boot-animation` | 380 | ok | `uses_slots`, `uses_index_inject`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `nagi-ovo/dsh-visualize` | 356 | ok | `uses_slots`, `uses_index_inject`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `webkubor/dsh-bloom-theme` | 345 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `hust-open-atom-club/oh-dsh` | 327 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `michengai/dsh-codex-ui` | 323 | ok | `uses_slots`, `uses_index_inject`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `huiliyi37/dsh-tianshu-tui` | 320 | ok | `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `oil-oil/dsh-oil-ui` | 290 | ok | `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `hanaayane/dsh-reasoning-effort` | 289 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `01virex/dsh-status-rotator` | 241 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `ayase34/gal-view` | 223 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `mindlab-research/dsh-generative-ui` | 215 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `leerolling/dsh-boot-suite` | 208 | ok | `uses_slots`, `uses_index_inject`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `e2mcc/dsh-popout-sidebar` | 205 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_styles_insert`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `mexiaosqwq/dsh-web-mobile` | 201 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `hilbert-beinghappy/deepseek-tui` | 192 | ok | `uses_slots`, `uses_index_inject`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `hilbert-beinghappy/seektty` | 192 | ok | `uses_slots`, `uses_index_inject`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `ymh0000123/dsh-theme-endfield` | 183 | ok | `uses_slots`, `uses_index_inject`, `uses_dom_patching`, `uses_css_vars`, `uses_styles_insert`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `omdsh-dev/dsh-annotation` | 174 | ok | `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `something11235/dsh-video-skin` | 146 | ok | `uses_slots`, `uses_index_inject`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `hancao97/hanai-investment-dsh` | 129 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `pengyue-polaron/deepseek-harness-genui` | 129 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `featherhunter/dsh-opencode-palette` | 115 | ok | `uses_slots`, `uses_index_inject`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `polinnizhong/dsh-personal-center` | 114 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `lishize20040802-rgb/dsh-deep-ptc-mode` | 111 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `laplace-bit/dsh-smooth-stream` | 106 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `tasihi89/dsh-talk-map` | 105 | ok | `uses_slots`, `uses_index_inject`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `jsdvjx/dsh-strata` | 96 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints` |
| `plolpl789/dsh-raw-html` | 96 | ok | `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `slin-code/dsh-custom-skin` | 90 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `nonamelego/dsh-catppuccin` | 89 | ok | `uses_slots`, `uses_index_inject`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `nonamelego/dsh-catppuccin-theme` | 89 | ok | `uses_slots`, `uses_index_inject`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `awu12277/dsh-stock-watch` | 88 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints` |
| `yiheng-guo/dsh-boot-animation-pro` | 83 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `goodandready/dsh-russian-lang` | 82 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `chenruot/dsh-sidebar-qa` | 68 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `phant0meow/dsh-meow-smooth` | 68 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `songoao25/dsh-bottom-info-bar` | 66 | ok | `uses_slots`, `uses_index_inject`, `uses_dom_patching`, `uses_css_vars`, `uses_styles_insert`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `xbzbing/dsh-git-panel` | 66 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `tkingxiao/dsh-any-background` | 64 | ok | `uses_slots`, `uses_index_inject`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |
| `berhbro/dsh-cyrene-theme` | 63 | ok | `uses_slots`, `uses_dom_patching`, `uses_css_vars`, `uses_overlays`, `uses_host_endpoints`, `uses_platform_specific` |

## Clone failures by reason

| Pattern | Repos |
| --- | --- |
| `not_found` | 20 |
| `http_403` | 2 |
