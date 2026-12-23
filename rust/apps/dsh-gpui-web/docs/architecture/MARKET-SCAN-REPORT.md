# DSH Plugin Market Code-Level Inventory Report

## 1. Coverage Stats
- **Catalog repos found:** 29,657 (587,862 total stars)
- **Attempted:** 29,657
- **Cloned & inspected (ok):** 29,454 (99.96% of all catalog stars)
- **Dead / private / failed:** 203
- **Manifest signals:** `dsh.client` present in 21,793 (74.0%), `immediately: true` in 7,642, `!!js` in `cordis.patch.yml` in 0

## 2. Bucket Percentages (Raw Count & Star-Weighted)
| Bucket | Count | Raw % | Stars | Star-Weighted % |
|---|---:|---:|---:|---:|
| A. Pure Backend (no UI) | 7,275 | 24.7% | 121,648 | 20.7% |
| B. Token/Theme/Static UI | 67 | 0.23% | 10,333 | 1.76% |
| C. Clean Slot React UI (JSC-ready) | 6,047 | 20.53% | 37,301 | 6.35% |
| D. Raw DOM / WebGL / Host-DOM Hacks | 16,065 | 54.54% | 418,367 | 71.19% |

## 3. CSS Types & Browser Primitives
- **CSS types:** {'none': 14049, 'selector-targeting': 7729, 'both': 5931, 'token-only': 1745}
- **DOM APIs:** {'css-selector': 24036, 'body.append': 13707, 'querySelector': 9767, 'getBoundingClientRect': 7174, 'querySelectorAll': 6191, 'getElementById': 5843, 'MutationObserver': 4140, 'getElementsByTagName': 42, 'getElementsByClassName': 7}
- **Browser primitives:** {'localStorage': 6804, 'canvas': 1834, 'audio': 1157, 'selection': 1034, 'iframe': 553, 'video': 524, 'webgl': 524, 'websocket': 493, 'indexedDB': 273, 'shadowDOM': 171}
- **Boot side effects:** {'child_process': 11272, 'fs': 10868, 'network': 10498}

## 4. Top 30 Slot IDs by Usage
| Slot ID | Repos | Stars |
|---|---:|---:|
| `settings.section` | 6382 | 315,502 |
| `shell.overlay` | 3948 | 81,386 |
| `sidebar.panellist` | 3694 | 66,854 |
| `sidebar.footer.action` | 1931 | 61,344 |
| `plugins.bundle.config` | 1563 | 74,550 |
| `sidebar.right.pane.tab` | 1533 | 45,755 |
| `conversation.composer.dock` | 1480 | 25,599 |
| `conversation.input.dock` | 1352 | 30,183 |
| `conversation.input.left` | 1213 | 22,783 |
| `conversation.session.header.utilities` | 1165 | 53,372 |
| `conversation.view` | 1144 | 43,886 |
| `conversation.input.right` | 1143 | 44,310 |
| `conversation.session.header.actions` | 968 | 28,605 |
| `settings.general.item` | 808 | 23,957 |
| `plugins.row.config` | 715 | 32,910 |
| `settings.plugin.item` | 713 | 24,673 |
| `conversation.chat.node` | 629 | 27,417 |
| `settings.plugins.tab` | 588 | 19,779 |
| `settings.section.icon` | 583 | 21,487 |
| `conversation.chat.turnTail` | 529 | 12,883 |
| `conversation.chat.assistant-actions` | 516 | 11,243 |
| `conversation.input.overlay` | 443 | 13,676 |
| `sidebar.workspaces.session.menu.item` | 426 | 1,768 |
| `sidebar.workspaces` | 418 | 5,818 |
| `conversation.input.model` | 353 | 7,072 |
| `conversation.session` | 290 | 9,548 |
| `sidebar.settings` | 265 | 8,833 |
| `conversation.composer` | 231 | 3,864 |
| `plugins.item` | 229 | 2,738 |
| `sidebar.brand.mark` | 193 | 2,047 |

## 5. Top 30 Host-DOM Selectors / CSS Patterns
| Pattern | Repos |
|---|---:|
| `body.append: document.body/head` | 13707 |
| `querySelector: style[data-plugin-css=` | 1543 |
| `css-selector: #root` | 497 |
| `getElementById: root` | 435 |
| `querySelectorAll: button` | 286 |
| `querySelector: [data-conversation-scroll]` | 268 |
| `querySelector: [data-composer-card]` | 205 |
| `querySelector: style[data-plugin-css=\` | 182 |
| `querySelectorAll: [` | 175 |
| `querySelector: [data-shell-overlay]` | 148 |
| `querySelector: [data-composer-seat]` | 118 |
| `querySelector: [` | 89 |
| `querySelector: style[data-plugin-css=${JSON.stringify(tagId)}]` | 89 |
| `querySelectorAll: *` | 88 |
| `querySelector: [data-chat-flow]` | 87 |
| `css-selector: #app` | 87 |
| `css-selector: [data-slot="sidebar"]` | 84 |
| `querySelector: [data-composer-input]` | 76 |
| `css-selector: [data-slot]` | 74 |
| `querySelectorAll: body *` | 70 |
| `querySelector: [data-conversation-session]` | 70 |
| `querySelectorAll: button[aria-label]` | 68 |
| `css-selector: [data-dsh-frame]` | 67 |
| `querySelector: textarea` | 66 |
| `querySelectorAll: textarea` | 65 |
| `querySelector: [data-conversation-tabs]` | 55 |
| `getElementById: app` | 54 |
| `querySelectorAll: [data-chat-anchor-key]` | 52 |
| `querySelector: [data-conversation-content]` | 50 |
| `querySelector: style[` | 47 |

## 6. Top 30 Host Services & HTTP Route Prefixes
| Cordis Service | Repos |
|---|---:|
| `slots` | 19318 |
| `webServer` | 13788 |
| `tools` | 10570 |
| `locale` | 10339 |
| `sessions` | 5657 |
| `connection` | 5046 |
| `systemPrompt` | 4351 |
| `remote` | 3259 |
| `llm` | 3176 |
| `agents` | 3005 |
| `settings` | 2938 |
| `commands` | 2141 |
| `skills` | 2120 |
| `configForms` | 1628 |
| `uiWorkspace` | 1426 |
| `credentials` | 1352 |
| `sidebarRightTabs` | 1329 |
| `layout` | 1308 |
| `workspaceRegistry` | 1240 |
| `workspaces` | 1164 |
| `sessionProjections` | 1025 |
| `sidebarRight` | 1015 |
| `timer` | 920 |
| `theme` | 889 |
| `sessionPersistence` | 881 |
| `subprocess` | 821 |
| `sessionQuery` | 797 |
| `fs` | 794 |
| `remote.session` | 720 |
| `agentDefaultModel` | 696 |

| HTTP Route Prefix | Repos |
|---|---:|
| `/api` | 1865 |
| `/plugins` | 204 |
| `/tmp` | 161 |
| `/v1` | 89 |
| `/etc` | 50 |
| `/x` | 49 |
| `/health` | 47 |
| `/Users` | 45 |
| `/home` | 41 |
| `/dsh-purge` | 37 |
| `/chat` | 31 |
| `/a` | 30 |
| `/usr` | 29 |
| `/user` | 27 |
| `/dsh-whale` | 25 |
| `/ws` | 23 |
| `/opt` | 22 |
| `/_dsh` | 21 |
| `/repo` | 21 |
| `/dsh-balance` | 21 |
| `/sidebar` | 18 |
| `/config` | 18 |
| `/Applications` | 18 |
| `/workspace` | 18 |
| `/plugin` | 18 |
| `/orchestrator` | 17 |
| `/status` | 16 |
| `/fixture` | 16 |
| `/p` | 16 |
| `/login` | 15 |
