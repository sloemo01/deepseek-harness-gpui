# V3-theme-assets visual parity evidence

A live GPUI settings capture is blocked by the incomplete backend composition already evidenced in backend-composition-limitation.log (missing @deepseek-ai/dsh-base and @deepseek-ai/dsh-web-app profile bundles). The two copied PNGs are the existing first-run oracle/Rust captures; this artifact supplies the precise settings/control measurements for the mismatch and repair.

## Reproduced oracle-vs-Rust mismatches and repaired measurements

### Settings modal shell
- Oracle: `{'grid': '212px minmax(0,1fr); rows title/header then nav/options', 'panel': '824px wide; height min(800px, viewport less overlay air)', 'nav_title': '16/24 weight 500, padding 22/12/8/24', 'header': '54px high, padding 20/14/8/10', 'rail_border': 'none'}`
- Rust before: `{'structure': 'independent left/right columns', 'title_and_header_height': '56px', 'title': '16px semibold with 20px horizontal padding', 'rail_border': '0.5px alias-border-l2'}`
- Rust after: `{'structure': 'explicit top row title/header plus bottom row nav/options', 'title_and_header_height': '54px', 'title': '16/24 weight 500, padding 22/12/8/24', 'rail_border': 'none'}`

### Settings navigation cells and icons
- Oracle: `{'cell': '40px high, padding 9/16/9/12, gap 8, radius 12, 14/22 weight 400, primary color', 'active_fill': '--dsw-specific-sidebar-nav-item-active', 'icons': 'Medium stroke variants at size 16', 'list': 'gap 4; nav padding 10/12/0'}`
- Rust before: `{'cell': '36px high, 10px horizontal padding, radius 8, 14/20', 'inactive': 'secondary label/icon color', 'active_fill': 'interactive hover with medium font weight', 'icons': 'regular stroke', 'list': 'gap 2 with bottom padding 16'}`
- Rust after: `{'cell': '40px high, left 12/right 16, gap 8, radius 12, 14/22 normal primary', 'active_fill': 'specific_sidebar_nav_item_active', 'icons': 'medium stroke at size 16', 'list': 'gap 4; top 10, sides 12, no bottom padding'}`

### General settings rows and Language selector
- Oracle: `{'row_text': 'gap 4, padding-right 48', 'row': 'padding 16/0; hairline bottom', 'selector': '36px high, 14px horizontal padding, gap 12, radius 12, 14/22, module-platform fill, chevron present'}`
- Rust before: `{'row_text': 'gap 3, padding-right 24', 'row': 'padding 14/0', 'selector': '34px high, 12px horizontal padding, minimum width 88, 13px text, no chevron'}`
- Rust after: `{'row_text': 'gap 4, padding-right 48', 'row': 'padding 16/0', 'selector': '36px high, 14px horizontal padding, gap 12, radius 12, 14/22, chevron-down outline present'}`

### Appearance preference control
- Oracle: `{'structure': 'three icon-over-label cubes ordered Light, Dark, System', 'cube': 'flex 1 1 180px, padding 20/32, gap 4, 0.5px border, radius 20, 14/22', 'selected': 'module platform fill plus selected border', 'icons': 'Medium stroke'}`
- Rust before: `{'structure': 'one cycling selector pill showing only current preference', 'icons': 'none'}`
- Rust after: `{'structure': 'three independent icon-over-label cubes ordered Light, Dark, System', 'cube': 'flex 1, padding 20/32, gap 4, 0.5px border, radius 20, 14/22', 'selected': 'module platform fill plus selected border', 'icons': 'medium stroke'}`

### Shared switch control
- Oracle: `{'track': '36×20, padding 2, radius pill; off fill alias-border-l3, on fill alias-brand-primary', 'thumb': '16×16; off alias-switch-thumb, on alias-label-primary-foreground, translate 16px'}`
- Rust before: `{'settings_switches': 'off fill alias-border-l1; thumb always alias-label-on-color; duplicated hand-written geometry'}`
- Rust after: `{'shared_visual': 'one ui-prelude switch_visual used by Settings and ui-primitives switch_control', 'track': '36×20, padding 2; off alias-border-l3, on alias-brand-primary', 'thumb': '16×16; off alias-switch-thumb, on alias-label-primary-foreground'}`

### Brand font loading
- Oracle: `{'font_face': 'Montserrat 300/400/500 woff2 is declared by brand-font.css before brand stack use'}`
- Rust before: `{'ordering': 'Theme::init resolved installed families before register_brand_fonts; Montserrat was absent from all_font_names and brand_family permanently fell back to text_family'}`
- Rust after: `{'ordering': 'register_brand_fonts runs before Theme::init, so the initial installed-family resolution can select embedded Montserrat'}`

## Mechanical asset/token checks
- Montserrat woff2 byte equality: `True`
- Settings/appearance icon SVG byte equality: `True`
- Selected light/dark token equality: `True` (12 measurements)

The patch changes only fixed-size controls and static asset loading order. It introduces no lists, caches, retained media, timers, or unbounded UI state; existing ScrollHandle/ListState ownership and bounded row behavior are unchanged.
