# Market UI mechanism survey

## Summary

Of 56 systematically sampled awesome-dsh-plugin UI repositories, 49 called the Slots API and 37 used DOM selectors or observers; 33 did both. A second pass found 40 raw CSS injection signals and confirmed at least eight repositories modifying host-owned DOM outside a slot. Two registered structured boot HTML injections. These are source observations, not claims that a plugin installs or works in native DSH.

## Sample and method

The [catalog snapshot](https://github.com/awesome-dsh-plugin/awesome-dsh-plugin/blob/9dd2d8e54f1f69150042be8d15e1c8b95afabe1b/README.md#ui-enhancements) contained 2,917 UI Enhancements entries and 2,883 distinct GitHub repositories. This is a different population from all repositories indexed by dsh-plugin.org; it also differs from the earlier count of 1,266 UI entries.

In catalog order, keep the first link for each case-insensitive repository name and remove the targeted controls. Take the midpoint of each of 56 equal-width intervals: zero-based rank `floor((2i+1)N/112)`, for `i = 0..55` and pool size `N`. For monorepo links, scan only the linked plugin subtree. The four controls are `dsh-status-rotator`, `dsh-whale-widget-bowl`, `dsh-theme-holo` (from Themes & Appearance), and `dsh-composer-expand`. Controls do not contribute to the 56-repository rates.

One authenticated GitHub Git Trees API request per repository supplied paths and a revision for raw.githubusercontent.com downloads; no GitHub code search was used. The final pass read 801 files from the UI sample and 78 from the controls, with no failed fetches or truncated trees. It searched JavaScript, TypeScript, Vue, Svelte, CSS, SCSS, HTML, YAML and JSON files under 1 MB, excluding common build, test, dependency, docs, and example paths. Each repository was capped at 32 files, favoring source and entrypoint names and then shallower paths. Six sample repositories and one control hit the cap.

## Mechanism tally

Counts are repositories, not calls. A repository may contribute to more than one row. The lexical scan ignores matches on common comment lines, but can find dormant code, plugin-owned selectors, and demo styles. It misses dynamically built names, omitted files, CSS aliases other than those searched, and mechanisms implemented entirely in dependencies.

| Source signal | UI sample (56) | Controls (4) |
|---|---:|---:|
| `slots.inject` or `slots.register` | 49 | 2 |
| `querySelector`, `querySelectorAll`, or `MutationObserver` | 37 | 4 |
| Runtime raw CSS injection signal | 40 | 3 |
| Confirmed out-of-slot host DOM mutation (lower bound) | ≥8 | ≥2 |
| Fixed positioning in CSS, JS, or a utility class | 31 | 3 |
| `settings.section` | 8 | 0 |
| `--dsh-*` CSS custom property assignment | 4 | 2 |
| CSS background image or JS assignment | 4 | 1 |
| `webserver/index-inject` | 2 | 1 |
| `tapIndex` raw HTML transform | 1 | 1 |
| Named Markdown/fence renderer hook or `conversation.chat.markdown.fence` | 0 | 0 |

The structured injection hits in the UI sample are `lxj5820/dsh-boot-animation` and `UniMars/dsh-whale-widget-dock`. The whale Bowl control uses structured injection and a Web-only `tapIndex` fallback. Its DOM matches include code for its own overlay and checks for the original composer. `dsh-status-rotator` instead targets the Web composer's status area: the same lexical signal describes two different compatibility needs.

The CSS variable tally includes local sizing and scrollbar variables, not four confirmed global skins. `dsh-theme-holo` registered slots and applied background images and DOM styles, but did not match a `--dsh-*` assignment. A Markdown-looking plugin name is not evidence of a renderer hook: `sevenhsu7/dsh-codex-like-markdown` matched DOM queries and `sidebar.right.tab.document`, not the fence slot.

For raw CSS, the second scan used the same tree/raw cache and counted JavaScript creation of a style element, CSSOM rule insertion or adopted stylesheet assignment, and structured style rows. It excluded tools, scripts, demos, studio, and test/preview HTML paths, and did not count plain CSS imports or inline style attributes. This includes styles for plugin-owned content; it is not a count of global skins.

For out-of-slot mutation, count affirmative evidence of writing to an existing host element or inserting within a host-owned subtree, excluding plugin-owned elements, read-only observation, and raw CSS alone. Spot checks confirmed `dsh-quiet`, `dsh-sidebar-fold`, `dsh-cot-en2cn`, `dsh-answer-highlighter`, `dsh-view-manager`, `dsh-assist-chat`, `dsh_vim`, and `dsh-ui-block`, and controls `dsh-status-rotator` and `dsh-composer-expand`. The remaining repositories are not classified negatives. The owner's separate top-25 hand-check found 15 raw CSS injections and 11 out-of-slot DOM mutations; the CSS rate is comparable in scale, but the DOM lower bound does not estimate prevalence and the two samples are not pooled.

### Compatibility buckets

Assign each repository once by its most demanding observed client behavior. D includes runtime raw stylesheet injection (even for plugin-owned content), boot HTML changes, browser-rendered panels, dependencies on host DOM, and WebGL. C includes slots or equivalent view registries without a D signal; browser utilities such as clipboard and visibility are migration work, not host selectors. B requires token or static wallpaper contributions without a richer client runtime. A has no functional client contribution. These are source classifications, not installation results or market-wide estimates. A D plugin that only styles its own content could move to C after its styles are translated.

| Bucket | UI sample | Exact share | Controls |
|---|---:|---:|---:|
| A — Pure backend | 1/56 | (25 ÷ 14)% ≈ 1.79% | 0/4 |
| B — Token theme / static | 0/56 | 0% | 0/4 |
| C — Clean slot / React | 9/56 | (225 ÷ 14)% ≈ 16.07% | 0/4 |
| D — Raw DOM / WebGL / host hacks | 46/56 | (575 ÷ 7)% ≈ 82.14% | 4/4 |

- **A:** `dsh-session-theme` (host title-projection warmer with an empty client stub).
- **C:** `dsh-tool-explorer`, `dsh-agent-preset-switch-ui`, `dock-images` (viewer registry), `dsh-workspace-organize`, `dsh-icon-changer`, `dsh-prompt-enhancer`, `dsh-scope-plugins`, `dsh-pomodoro-clock`, `dsh-novel-generator`.
- **D:** All 46 other UI-sample repositories and all four controls. For example, `dsh-plugin-ui-zoom` changes the document root, `dsh-chat-search` reads the host chat region, and `dsh-float-panel` renders a slot-owned HTML document. The latter two illustrate why D is broader than host DOM mutation. `dsh-jianxian-widget` and `dsh-claude-slider` are provisional D: the scanned files indicate Web-specific client delivery but do not contain the delivered client entry.

### Top 30 literal slot IDs

Literal first arguments to `slots.inject`/`slots.register` and `name` fields at the start of a registration object yielded 32 UI-sample keys. The table shows the top 30 by repository count, breaking ties alphabetically. The remaining keys (`sidebar.right.tab.document` and `sidebar.session.action`) occur once each. A registration can also use dynamic keys or a differently ordered object.

| Repositories per key | Keys |
|---:|---|
| 10 | `shell.overlay` |
| 8 | `settings.section` |
| 7 | `main`, `sidebar.panellist` |
| 6 | `sidebar.right.pane.tab` |
| 3 | `conversation.input.left`, `conversation.session.header.actions` |
| 2 | `conversation.chat.node`, `conversation.input.dock`, `conversation.input.overlay`, `conversation.input.right`, `conversation.session.header.utilities`, `conversation.view`, `sidebar.workspaces` |
| 1 | `contextMenu.icon`, `conversation.chat.text-interaction`, `conversation.composer`, `conversation.composer.dock`, `conversation.hero.agentPreset`, `conversation.hero.options`, `conversation.user.text.node`, `marginalia.chat.conversation`, `plugins.bundle.config`, `plugins.tab`, `settings.general.item`, `settings.plugin.item`, `settings.section.icon`, `sidebar.footer.action`, `sidebar.panellist.actions`, `sidebar.right.pane.tab.title` |

The controls add one each for `conversation.input.right`, `conversation.session.header.utilities`, `plugins.bundle.config`, and `plugins.row.config`.

### Top host-DOM selector families

Count literal composer, chat and sidebar attribute selectors once per UI-sample repository and attribute, regardless of value or operator. Exclude tools, scripts, demos, studio, and test/preview HTML. Matches do not distinguish reads, writes, or plugin markup copying a host convention. Generic classes and dynamically constructed selectors are not ranked.

| UI sample repositories | Selector families |
|---:|---|
| 7 | `[contenteditable]` (all seven use `[contenteditable="true"]`) |
| 4 | `[data-lexical-editor]` |
| 3 | `[data-chat-flow]`, `[data-row-key]` |
| 2 | `[data-chat-flow-kind]`, `[data-conversation-region]` |
| 1 | `[data-composer-card]`, `[data-composer-input]`, `[data-composer-seat]`, `[data-conversation-content]`, `[data-conversation-scroll]`, `[data-conversation-session]`, `[data-conversation-tabs]`, `[data-slot]` |

The status rotator control requires `[data-slot="conversation.composer.bar"]`. The whale control looks for `[data-composer-seat]`, `[data-composer-input]`, or an editable composer, among other markers.

## Implications for native compatibility

- Prioritize the genuine Web client and boot injection for D; design the native slot path for C. A slot supplies an explicit mount and lifecycle; fixed positioning by itself does not imply a boot injection.
- An isolated boot injection document serves independent widgets and splash screens without claiming to expose the Web conversation DOM. Verify the whale Bowl's mount separately from its composer-aware behavior.
- Treat CSS translation as a mapping of supported color and wallpaper values, not as a CSS engine for native views. Verify themed UI separately from selector-based modifications.
- Do not label all selector users unsupported. Distinguish selectors local to plugin content from selectors that require the original Web client. See the [Tier-2 session design](MARKET-LEGACY-DOM-COMPAT.md) and the [packaged-app reality test](MARKET-PLUGIN-REALITY-TEST.md).
