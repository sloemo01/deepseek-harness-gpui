# Settings oracle-vs-GPUI comparison

## Captures

| Surface | Oracle TypeScript/React | Native GPUI/Rust |
| --- | --- | --- |
| Settings / General | `oracle-settings-general-light.png` (`packages/client`, fusion capture `S-L-01`, 1440×900) | `gpui-final-settings-general.png` (1600×1200 macOS capture) |
| Settings / Models | `oracle-settings-models-light.png` (`S-L-17`) | `gpui-final-settings-models-backend-blocked.png` (native Models panel; provider directory unavailable because desktop backend composition fails) |
| Settings / Agent presets | `oracle-settings-presets-light.png` (`S-L-19`) | `gpui-final-settings-presets-backend-blocked.png` (native Agent presets panel; backend data unavailable) |
| Plugins link behavior | Oracle `PluginsSettingsLink` closes Settings and opens the Plugins sidebar | `gpui-final-plugins-sidebar.png` captures the same native behavior |

## Exact oracle-derived shell geometry represented in Rust

Source measurements are from `packages/client/ui-settings-general/src/client/SettingsRoot.module.css` and the oracle `PreferenceRow`, `AppearanceRow`, and `FontSizeRow` CSS. Rust mapping is in `rust/crates/client/ui-settings-general/src/units/u158a/mod.rs` and `rust/apps/dsh-gpui/src/main.rs`.

| Token/geometry | Oracle | Rust/GPUI implementation |
| --- | --- | --- |
| Modal size | width `824px`; height `min(800px, calc(100vh - 48px))`; max width `calc(100vw - 48px)` | `PANEL_WIDTH=824`, `PANEL_MAX_HEIGHT=800`, `w(824)`, `h(800)`, max constraints |
| Modal corners/fill | radius `--dsw-radius-panel` = `28px`; background `alias-bg-layer-2`; prominent elevation | `rounded(radius::PANEL)` = 28, `alias_bg_layer_2`, `elevation_prominent` |
| Grid | `212px` nav rail plus flexible content | fixed `w(212)` left column plus `flex_1` right column |
| Nav title | padding `22px 12px 8px 24px`; font `16/24`, weight 500 | same padding, `text_size(16)`, `line_height(24)`, `FontWeight::MEDIUM` |
| Nav list | padding top `10px`, horizontal `12px`; row gap `4px` | same |
| Nav row | height `40px`; padding `9px 16px 9px 12px`; radius `12px`; font `14/22`, weight 400; icon gap `8px` | same |
| Header | height `54px`; padding `20px 14px 8px 10px`; actions at end | same |
| Options | padding `0 24px 24px`; independently scrollable | `px(24).pb(24)` plus `ScrollHandle` scroll area |
| General row | flex row, vertical padding `16px`, bottom border `0.5px alias-border-l2` | same |
| General row text | flex 1, min-width 0, gap `4px`, right gutter `48px` | same |
| Row title | `14px/22px`, weight 400, primary label | same; the erroneous zero-width ellipsis wrapper was removed |
| Row description | `12px/18px`, tertiary label | same |
| Selector pill | height `36px`, horizontal padding `14px`, radius `12px`, gap `12px`, module-platform fill | same for permission/language/link/enter/performance selectors |
| Appearance cards | row gap `8px`; each flex basis `180px`; padding `20px 32px`; radius `20px`; border `0.5px`; selected module fill/selected border | implemented as Light/Dark/System cards with the same metrics |
| Font size row | only text size visible initially; code/terminal rows behind disclosure | implemented with collapsed default and disclosure state |
| Font fields | text `fontSize` default 14 range 10–22; code `codeFontSize` default 11 range 10–16; terminal `terminalFontSize` default 13 range 10–20 | corrected field names/defaults in the native adapter |
| General row order | permission -20, language 0, appearance 10, font 11, transcript 12, developer tools 15, shortcuts 16, link opening 17, enter behavior 20, performance 30, session log 90, update channel 95, current version 100 | visible rows now follow this oracle order |

## Oracle copy keys used mechanically

Examples wired in Rust: `settings.title`, `settings.close`, `settings.openDocument`, `settings.general.nav`, `settings.general.currentVersion`, `settings.developerTools.*`; theme keys `appearance.*`, `fontSize.*`; shortcut keys `settings`, `description`, `view`; chat keys `settings.links.*`, `settings.performance.*`; permission key `preset.workspaceWrite`.

## Current capture observations and blockers

`gpui-final-settings-general.png` shows the corrected native General surface: row titles render, Appearance uses the oracle's three Light/Dark/System cards, only the primary font-size row is visible by default, and row order matches the oracle through Show coding view. The red `Failed to load` banner appears because the desktop backend is disconnected.

The desktop Host still fails in this isolated branch because profile bundles `@deepseek-ai/dsh-base` and `@deepseek-ai/dsh-web-app` cannot be resolved, so backend-backed provider/account/plugin/preset data is unavailable. Consequently Models and Agent presets captures show their native backend-error states rather than populated oracle data. CENTRAL reports `f02a1ab0b3` may fix boot composition/websocket/reactor blockers; retesting populated live captures after parent integration onto that revision is worthwhile.

Responsive narrow-layout behavior, full select-menu popovers, font-family editors, update-channel rows, and complete plugin-manager populated states remain unfinished parity gaps.

Oracle `S-L-01` shows the Settings panel centered at approximately x=308,y=50 in a 1440×900 browser capture, width 824 and height 800, with content starting after the 212px rail. The GPUI capture shows the same broad shell/nav geometry in a 1280×820 window on a 1600×1200 macOS screen. The underlying left-sidebar clipped text behind the modal remains unexplained and is not used as evidence of settings-shell geometry.
