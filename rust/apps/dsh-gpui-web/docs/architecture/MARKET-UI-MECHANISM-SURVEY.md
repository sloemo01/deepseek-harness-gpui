# Market UI mechanism survey

## Summary

Of 56 systematically sampled awesome-dsh-plugin UI repositories, 49 called the Slots API and 37 used DOM selectors or observers; 33 did both. Two registered structured boot HTML injections. These are static source signals, not claims that a plugin installs or works in native DSH.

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
| Fixed positioning in CSS, JS, or a utility class | 31 | 3 |
| `settings.section` | 8 | 0 |
| `--dsh-*` CSS custom property assignment | 4 | 2 |
| CSS background image or JS assignment | 4 | 1 |
| `webserver/index-inject` | 2 | 1 |
| `tapIndex` raw HTML transform | 1 | 1 |
| Named Markdown/fence renderer hook or `conversation.chat.markdown.fence` | 0 | 0 |

The structured injection hits in the UI sample are `lxj5820/dsh-boot-animation` and `UniMars/dsh-whale-widget-dock`. The whale Bowl control uses structured injection and a Web-only `tapIndex` fallback. Its DOM matches include code for its own overlay and checks for the original composer. `dsh-status-rotator` instead targets the Web composer's status area: the same lexical signal describes two different compatibility needs.

The CSS variable tally includes local sizing and scrollbar variables, not four confirmed global skins. `dsh-theme-holo` registered slots and applied background images and DOM styles, but did not match a `--dsh-*` assignment. A Markdown-looking plugin name is not evidence of a renderer hook: `sevenhsu7/dsh-codex-like-markdown` matched DOM queries and `sidebar.right.tab.document`, not the fence slot.

### Literal slot keys

Literal first arguments to `slots.inject`/`slots.register` and `name` fields at the start of a registration object yielded these UI-sample keys. A registration can also use dynamic keys or a differently ordered object.

| Repositories per key | Keys |
|---:|---|
| 10 | `shell.overlay` |
| 8 | `settings.section` |
| 7 | `main`, `sidebar.panellist` |
| 6 | `sidebar.right.pane.tab` |
| 3 | `conversation.input.left`, `conversation.session.header.actions` |
| 2 | `conversation.chat.node`, `conversation.input.dock`, `conversation.input.overlay`, `conversation.input.right`, `conversation.session.header.utilities`, `conversation.view`, `sidebar.workspaces` |
| 1 | `contextMenu.icon`, `conversation.chat.text-interaction`, `conversation.composer`, `conversation.composer.dock`, `conversation.hero.agentPreset`, `conversation.hero.options`, `conversation.user.text.node`, `marginalia.chat.conversation`, `plugins.bundle.config`, `plugins.tab`, `settings.general.item`, `settings.plugin.item`, `settings.section.icon`, `sidebar.footer.action`, `sidebar.panellist.actions`, `sidebar.right.pane.tab.title`, `sidebar.right.tab.document`, `sidebar.session.action` |

The controls add one each for `conversation.input.right`, `conversation.session.header.utilities`, `plugins.bundle.config`, and `plugins.row.config`.

## Implications for native compatibility

- Support official slots first, including window overlays. A slot supplies an explicit mount and lifecycle; fixed positioning by itself does not imply a boot injection.
- An isolated boot injection document serves independent widgets and splash screens without claiming to expose the Web conversation DOM. Verify the whale Bowl's mount separately from its composer-aware behavior.
- Treat CSS translation as a mapping of supported color and wallpaper values, not as a CSS engine for native views. Verify themed UI separately from selector-based modifications.
- Do not label all selector users unsupported. Distinguish selectors local to plugin content from selectors that require the original Web client. See the [packaged-app reality test](MARKET-PLUGIN-REALITY-TEST.md) for observed behavior.
