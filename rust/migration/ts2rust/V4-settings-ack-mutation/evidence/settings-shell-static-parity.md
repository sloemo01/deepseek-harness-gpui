# Native Settings shell static parity evidence

Lane: `vm5-visual4/V4-settings-ack-mutation`
Date: 2026-11-28

## Oracle sources inspected read-only

Captured in `evidence/oracle-extracts/`:

- `D10-settings-onboarding-flow-packages__client__ui-settings-general__src__client__SettingsRoot.tsx.txt`
- `oracle-SettingsRoot.module.css.txt`

The oracle CSS documents the exact Figma-derived shell contract:

- fixed full-viewport overlay;
- mask begins below `--dsh-frame-chrome-top`;
- wide dialog width `824px`;
- wide dialog height `min(800px, calc(100vh - 2 * max(24px, var(--dsh-frame-overlay-top, 24px))))`;
- max width `calc(100vw - 48px)`;
- panel grid columns `212px minmax(0, 1fr)` and areas `title header / nav options`;
- panel radius `--dsw-radius-panel`, layer-2 background, prominent elevation;
- nav title `16px/24px`, weight 500, padding `22px 12px 8px 24px`;
- nav rail padding `10px 12px 0`;
- nav cell height `40px`, gap `8px`, padding `9px 16px 9px 12px`, radius `md`, label `14px/22px`;
- active nav fill `--dsw-specific-sidebar-nav-item-active`;
- header height `54px`, padding `20px 14px 8px 10px`, close `28x28`, close icon `14px`;
- options padding `0 24px 24px`, independent vertical scrolling;
- compact browser layout below `768px`: full viewport, horizontal nav, nav cell minimum `108px`, options horizontal padding `16px`;
- compact layout is excluded on Windows custom captions and macOS native titlebars, matching platform chrome ownership.

## Native GPUI implementation evidence

The active shell calls `render_settings_panel` from `rust/apps/dsh-gpui/src/main.rs` (import at `main.rs:165`; render call at `main.rs:12664` onward). The implementation is in `rust/crates/client/ui-settings-general/src/units/u158b/views.rs:804-1144`.

Mechanical matches found in the active Rust implementation:

| Oracle measurement/behavior | Rust evidence | Status |
|---|---|---|
| compact threshold `<768px` | `uses_compact_panel` at `views.rs:658`; tests assert `767` compact and `768` not | match |
| compact browser layout excluded on macOS/Windows | `views.rs:658-681`; tests assert macOS/Windows 390px remain wide | match |
| wide design size `824x800` | `wide_panel_size`; test `views.rs:1201` asserts `(824,800)` at `1440x900` | match |
| viewport side air `48px` total | test `views.rs:1202` asserts width `452` at viewport `500` | match |
| frame overlay top reduces height | test `views.rs:1203` asserts height `764` with overlay top `68` | match |
| native frame overlay values | `views.rs:665-681`; test lines `1209-1215` assert Mac `68/20`, Windows `60/40`, Linux `24` | match |
| nav rail width `212px` | `NAV_RAIL_WIDTH` used at `views.rs:1047` | match |
| nav list gap `4px` | `views.rs:837` | match |
| nav cell `40px`, gap `8px`, radius md, `14/22` | `views.rs:847-864` | match |
| wide nav cell padding `12/16` horizontal | `views.rs:859` | match |
| compact nav min width `108px`, horizontal padding `14px`, centered | `views.rs:852-858` | match |
| active nav fill | `specific_sidebar_nav_item_active` at `views.rs:864` | match |
| title `16/24`, weight medium, wide padding `22/12/8/24` | `views.rs:978-990` | match |
| compact title padding top `22`, left `16` | `views.rs:987` | match |
| header wide height `54`, padding `20/14/8/10` | `views.rs:1003-1009` | match |
| compact header top `20`, right `16`, left `10` | `views.rs:1000-1002` | match |
| close control `28x28`, radius sm, close icon `14` | `views.rs:952-964` | match |
| options wide horizontal/bottom padding `24`; compact horizontal `16`, bottom `24` | `views.rs:1013-1024` | match |
| overlay mask starts below native chrome top | `views.rs:1085-1095` | match |
| panel radius/background/elevation | `views.rs:1097-1112` | match |
| mask click closes; panel click does not | `views.rs:1081-1083` and `1114-1116` | match |
| Escape closes | `views.rs:1123-1125` | match |
| modal tab focus cycle | `views.rs:763-789` and `1126-1140` | match |

## Validation

The crate's own geometry tests are present at `views.rs:1191-1216`. Lane validation run:

```text
cargo test -p dsh-client-ui-settings-general panel
# wide_panel_size_caps_at_design_size_and_viewport_air ... ok
# appearing_step_closes_an_open_settings_panel ... ok

cargo test -p dsh-client-ui-settings-general compact_layout
# compact_layout_is_linux_only_below_the_oracle_threshold ... ok
```

No live screenshot is claimed.

## Remaining visual-parity risk

This is static source/measurement parity for the shell frame, not a pixel screenshot. Individual section bodies (General font editors/select popovers, Account, Models editors, Plugins, right-sidebar rectangles) have separate implementations and still need live oracle-vs-Rust screenshots before claiming end-to-end pixel parity to Nehal.
