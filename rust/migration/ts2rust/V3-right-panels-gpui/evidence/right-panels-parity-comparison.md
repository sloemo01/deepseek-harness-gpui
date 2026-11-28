# V3 right panels GPUI parity evidence

Date: 2026-06-02
Lane: `vm5-visual3/V3-right-panels-gpui`

## Oracle-side reproduction evidence

The mismatch was reproduced mechanically from the TypeScript/React oracle and the pre-change GPUI tree; no backend composition is required for these static facts.

| Surface | TypeScript/React oracle measurement | Pre-change Rust/GPUI measurement | Status after this lane |
|---|---:|---:|---|
| Dock tab-strip outer row | 38 px total: `height:28px` plus `padding-top:10px`, start `10px`, end `6px`, gap `4px` (`packages/client/ui-dockkit/src/components/dockkit.module.css:239-249`) | 32 px row with border bottom (`rust/crates/client/ui-sidebar-right/src/units/u161a/view.rs` pre-lane) | Corrected to the same 38/28/10/6/4 contract |
| Tab chip | height `28px`, min width `80px`, max width `170px`, horizontal padding `10px`, radius `--dsw-radius-sm`, font `13px` (`dockkit.module.css:353-374`) | full-height 32px chip, padding `9/4px`, no 80/170 width contract | Corrected to 28/80–170/10/13 |
| Active tab fill | `--dsw-alias-markdown-tag`; inactive tabs transparent with hover `--dsw-alias-interactive-bg-hover` (`dockkit.module.css:474-484`) | active/inactive used base/layer backgrounds | Corrected to `alias_markdown_tag` and interactive hover |
| Tab close | overlaid 20×20 control, 4px top/right, 14px glyph; visible on active/hover/focus (`dockkit.module.css:393-445`) | in-flow 18×18 control, 10px glyph, always present | Corrected to overlaid 20×20/14px with active-or-group-hover visibility |
| Strip separators | 10px-wide slot, centered 0.5×14 hairline; hidden beside active tab (`dockkit.module.css:320-350`) | absent | Implemented with the same dimensions and active suppression |
| Strip controls | 28×28 ghost controls with 15px glyphs; add, split, fullscreen/exit fullscreen, collapse (`dockkit.module.css:507-543`, `SidebarRight.tsx:276-309`) | absent | Added all four controls and exact product artwork for the two sidebar fullscreen glyphs |
| Guide chip glyph | compass circle/needle SVG (`packages/client/ui-sidebar-right/src/client/tabs/guide/GuideTitle.tsx:18-24`) | invalid GPUI glyph names `fish`/`file`; neither exists in the native icon inventory | Added mechanically transcribed `compass-outline` native artwork and use it for guide tabs |
| Empty pane | padding `12px`, tertiary label, secondary content font (`dockkit.module.css:597-602`), localized key `dock.emptyPane` | centered literal fallback key `empty` because no such dictionary key exists | Corrected to padded tertiary localized `dock.emptyPane` |
| Missing tab body | localized `tab.unavailable`, padding `12px`, tertiary label (`SidebarRight.tsx:238-248`, `dockkit.module.css:198-203`) | blank body when no native body renderer was attached | Corrected to localized unavailable copy |
| Split orientation | horizontal left/right docking (`SidebarRight.tsx:362`, `dropZones="horizontal"`) | vertical primary/secondary stack with 1px horizontal divider | Corrected to horizontal panes and a 0.5px seam |
| Fullscreen mode | viewport width + 1px overlay while retaining the normal track (`SidebarRight.tsx:343-356`; comment lines 346-349); auto-fullscreen below 768px (`SidebarRight.tsx:403-405`) | no fullscreen mode at all | Added persisted mode, auto <768 behavior, viewport+1 absolute overlay, and retained track |
| macOS fullscreen strip inset | first pane strip start `88px`, second `10px` (`SidebarRight.module.css:120-138`) | absent | First native pane uses `88px` in fullscreen; subsequent panes use `10px` |
| Floating panes | fixed-position floating panels above dock layer, independent geometry (`SidebarRight.tsx:20-23`, `dockkit.module.css:151-168`) | model existed but floating panes were not rendered | Native floating panes now render with recorded x/y/width/height, 0.5px border, radius and shadow |
| Plugins main panel | sidebar entry opens the global `main` panel (`packages/client/ui-plugin-manager/src/client/index.ts:1-20,86-147`; `packages/client/ui-layout/src/client/AppFrame.tsx:45-50`) | left rail selected the row but the center stayed on conversation; `plugin_manager.rs` was not even declared as a module | Wired the native plugin surface into the center panel and routed Host RPC results to it |
| Automation tasks main panel | sidebar entry opens a global task manager page (`packages/client/ui-schedule` oracle; native adapter `rust/crates/client/ui-schedule/src/units/u149a/task_manager.rs:275-607`) | row selection had no center-panel effect | Wired the native task-manager list adapter with the exact empty-state/filter/toolbar geometry; backend records currently project as the empty state |

## Copy/token evidence

Right-sidebar copy is not reworded in Rust: `rust/crates/client/ui-sidebar-right/src/units/u161a/locales.rs` is already a verbatim transcription of `packages/client/ui-sidebar-right/src/client/locales.ts`, including `chrome.*`, `dock.*`, `menu.*`, and `tab.unavailable`. This lane consumes those keys instead of hardcoding or leaking key names.

Color usage is token-derived: `alias_markdown_tag`, `alias_interactive_bg_hover`, `alias_border_l4`, `alias_label_primary/secondary/tertiary`, and tooltip tokens. No literal replacement color was introduced in the right-sidebar shell.

## Geometry currently exact in the native shell

- strip: 38px outer height, 10px top inset, 10px start inset, 6px end inset, 4px control gap
- chip: 28px high, 80–170px wide, 10px horizontal padding, 13px text, 5px title-glyph gap
- close: 20×20px, 4px top/right inset, 14px glyph
- controls: 28×28px, 15px glyphs
- separator: 10px slot, 0.5×14px hairline
- pane seam: 0.5px, `alias_border_l4`
- panel edge: 0.5px, `alias_border_l4`
- empty/unavailable body: 12px padding, 13px text, tertiary ink
- fullscreen: viewport width + 1px, auto below 768px, macOS first strip inset 88px

## Remaining conversion gaps visible in this lane

1. GPUI does not yet implement the browser docking kit's animated slide/drag-drop physics, pointer-capture tab dragging, live horizontal tab scrolling masks, drop-zone scrims, or split resizing. These are interaction layers, not spacing/copy substitutions.
2. Floating panel coordinates are rendered inside the native right-panel coordinate space. Browser `position: fixed` descendants can cross the conversation; full cross-column escape requires a GPUI overlay compositor seam.
3. The native plugin surface now mounts and receives Host results, but its detailed interaction fidelity is still behind `crates/client/ui-plugin-manager/src/units/u151a/page_view.rs`; integrating that richer adapter is a follow-up composition task.
4. Automation tasks currently render the exact native list/empty geometry without live Host schedule records. Backend absence does not alter the static layout, but row/data parity still needs the schedule Host projection.
5. Live GPUI screenshots were not captured in this isolated lane because the app depends on backend composition/window runtime availability. The evidence above is host-independent static oracle-vs-Rust geometry/copy/source evidence, as permitted by the lane instructions.

## Validation artifacts

- `cargo check -p dsh-client-ui-sidebar-right` — passed (shared target, `CARGO_BUILD_JOBS=2`)
- `cargo check -p dsh-gpui` — passed (shared target, `CARGO_BUILD_JOBS=2`)
