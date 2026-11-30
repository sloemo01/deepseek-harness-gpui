# GPUI vs oracle visual comparison (partial)

Scope of this pass: the **home / empty-state** screen only, light and dark, 1280×800, device scale factor 1.
All other screens in the brief (sidebar with sessions, chat turn, right sidebar, header menu, Trajectory, Settings, Plugins, Automation tasks, More menu, footer account menu, approval card, add-workspace dialog) are **not yet captured** and are not compared here.

## Setup used

- Oracle: `pnpm dsh web --patch apps/web/tests/pin-browse-picker.overlay.yml` at `http://127.0.0.1:3080/` (after `pnpm run build:artifacts`), isolated `DSH_HOME`, mock LLM via `DEEPSEEK_BASE_URL`.
- GPUI: `target/debug/dsh-web --port 3081 --dist apps/web/dist` from `rust/` against `gpui-rust-rewrite` @ `1a962cda`, GPUI dist built with `dsh-gpui-web-build --profile dev`.
- Browser: Playwright Chromium, 1280×800, `deviceScaleFactor: 1`, `colorScheme` set per theme. Login through the `?token=` URL, then `/` (oracle) and `/gpui/` (GPUI). Script: `compare/capture.mjs`.
- Screenshots: `compare/{oracle,gpui}-home-{light,dark}.png`.

## Home / empty state, light

| # | Difference | Oracle | GPUI | Noticeability |
|---|---|---|---|---|
| 1 | Blocking "Preview Notice" modal on first load | Modal over the whole page (340–940 × 198–602 px, 600 px wide), with a Continue button | No modal | High |
| 2 | Warning banner at the top of the main area | Pale banner at 352–928 × 40–86 px reading "Unable to create default workspace. Use Choose workspace to select a folder." | No banner; the hero is shown without it | High |
| 3 | Version badge under the logo | Oracle shows a version string in a dark pill (`0.2.3-alpha.2-…`) | GPUI shows a smaller, different badge (`0.0.0`-like) | Medium |
| 4 | Hero title and preview pill | Hidden under the modal; not comparable | "Into the Unknown" at ~y 316 with a "Preview" pill, centred at x ≈ 740 | — (blocked by #1) |
| 5 | Composer position | Oracle composer is behind the modal; the visible edge is at y ≈ 392–508 px | GPUI composer at 421–1133 × 392–508 px | Low once #1 is cleared |
| 6 | Sidebar nav and Workspaces row x-offset | "Plugins" text at x=42; "Workspaces" icons at x≈193/225/257 | "Plugins" text at x=43; icons at x≈194/226/258 | Low (≈1 px) |
| 7 | Composer toolbar | Oracle shows the composer behind the modal | GPUI shows "Choose workspace" and "Standard mode" chips above the composer | To verify once #1 is cleared |

## Home / empty state, dark

| # | Difference | Oracle | GPUI | Noticeability |
|---|---|---|---|---|
| 8 | Page background | Near-black (≈ #0a0a0a, eyeballed) | Dark grey (≈ #141414, eyeballed) | Medium |
| 9 | Modal panel colour | Dark grey panel (≈ #2a2a2a, eyeballed) with a white Continue button | No modal | High (same as #1) |
| 10 | "New Session" button fill | Outlined, no fill | Filled grey button; may be a hover state from the pointer position at capture | Medium (verify without hover) |
| 11 | Composer fill | Hidden under the modal | Lighter grey (≈ #2a2a2a, eyeballed) with a dashed border | Medium once #1 is cleared |

Values marked "eyeballed" were read from the screenshot, not sampled from pixels. Exact colours need a pixel probe.

## Open items

1. Dismiss the oracle's Preview Notice (click Continue) and recapture, so the oracle hero, banner, and composer can be compared on equal terms. The GPUI host has no equivalent modal; confirm whether that is intentional or a parity gap, and whether the oracle modal state is persisted in its profile.
2. Investigate why the oracle reports "Unable to create default workspace" in this profile: it is a profile/config state, not a visual difference, and the GPUI host shows no such banner.
3. Capture the remaining screens listed in the brief: sidebar with sessions, a finished chat turn, right sidebar, header menu, Trajectory, each Settings section, Plugins, Automation tasks, More menu, footer account menu, approval card, add-workspace dialog. Settings is opened via the footer account menu → Settings on the GPUI side.
4. Measure the oracle and GPUI pixel colours for the backgrounds and sidebar with a pixel probe, rather than estimating from the screenshots.

## Pass 2: navigation screens, light (oracle + GPUI, same workspaces)

Both hosts were seeded with two workspaces (`cmp-ws-a`, `cmp-ws-b`) through `workspace/create`. Captures are in `compare/light-nav/`, named `{oracle,gpui}-{screen}-light.png`. Dark mode and the chat, Settings, Trajectory, right-sidebar, approval, and session-row screens are still outstanding.

| # | Screen | Difference | Oracle | GPUI | Noticeability |
|---|---|---|---|---|---|
| 12 | Sidebar, workspaces | Workspaces are listed under the "Workspaces" header | `oracle-cmp-ws-b` (expanded, with "New Session" row) and `oracle-cmp-ws-a` listed | Sidebar shows "No sessions yet" and no workspace rows, though the home chip reads `gpui-cmp-ws-b` | High |
| 13 | Home composer chip | Workspace chip label | Not shown: the oracle home has no chip set | `gpui-cmp-ws-b` chip plus "Standard mode" chip | Medium |
| 14 | Home composer placeholder | Placeholder text | "Choose a workspace to start" | "Describe what you want to build, / commands, @ files or sessions" | Low |
| 15 | Plugins page | Content state after 4 s | Fully loaded: Built-in plugin settings (Subagent, Web search and fetch, Agent loop, Shell) and Experimental plugins with toggles | Loading skeleton still showing; the Refresh and Add plugin buttons are disabled | High (may be slow load, not a layout difference; recheck) |
| 16 | Plugins header | Button state | Refresh and Add plugin enabled, dropdown chevron visible | Greyed out while loading | Medium (follows #15) |
| 17 | Sidebar nav and rows | Sidebar row geometry | Plugins row is highlighted with a full-width rounded fill (active) | Plugins row also highlighted; text 1 px right | Low |

Not yet measured: pixel colours, px sizes via probes, and every other screen. Pixel probes need the PNGs, not the DOM, for GPUI.

## Pass 3: chat, header menu, Trajectory, Settings, light

Captures are in `compare/light-chat/`. Both sides run the same mock turn in `*-ws-b`. Footer menu and right-sidebar captures are not verified by eye yet (see note below).

| # | Screen | Difference | Oracle | GPUI | Noticeability |
|---|---|---|---|---|---|
| 18 | Chat header | Tab underline | Blue underline under "Chat" (about x 308–337) | Dark underline under "Chat" (about x 300–346) | Medium |
| 19 | Chat header | Right icon cluster spacing | Icons at x ≈ 1182, 1218, 1254 | Icons at x ≈ 1178, 1216, 1254 | Low |
| 20 | Chat transcript | Column width | User bubble right edge at x ≈ 1117; reply column 437–1117 | User bubble right edge at x ≈ 1120; reply column 440–1120 (3 px right) | Low |
| 21 | Composer | Frame | Composer at x 421–1133, y 670–770, placeholder "Message or run a task…" | Composer at x 425–1136, y 666–766 | Low |
| 22 | Composer footer | Mode row | "Workspace Write" and model chip "DeepSeek-V4.1-Flash High" at the same positions | Same labels; 3 px right | Low |
| 23 | Header ... menu | Items | Copy Session as Markdown, Download session log, Feedback at y ≈ 64/98/139 | Same items at y ≈ 63/97/136; text 1 px right | Low |
| 24 | Trajectory | Search field | Narrower field, x 1102–1266 | Wider field, x 1094–1271 | Low |
| 25 | Trajectory | Timeline and rows | Row labels with grey pill tags; first row at y 174 | Same rows, same y; bar colours slightly more saturated | Low |
| 26 | Trajectory | Context content | Context row shows "Browser time zone: UTC" | Context row shows "Browser time zone: unavailable" | Data only, not layout |
| 27 | Settings modal | Vertical placement | Modal top y 24, bottom y 776, title at y 58 | Modal top y 50, bottom y 750, title at y 83 (content is 26 px lower, 752 px vs 700 px tall) | High |
| 28 | Settings nav | Item positions | General 108, Models 152, Plugins 196, Agent presets 240, Remote connection 284 | General 134, Models 178, Plugins 222, Agent presets 266, Remote connection 310 | Medium (follows #27) |
| 29 | Settings general | Show coding view | Toggle ON (dark) | Toggle OFF (light); the two profiles differ, so confirm this is not a settings default gap | Medium |
| 30 | Settings general | Keyboard shortcuts row | Not visible in the frame | "Keyboard shortcuts / Edit shortcuts" row visible at the bottom | Low (scroll position) |
| 31 | Settings appearance chips | Chip geometry | Light/Dark/System chips 182×84 at y 270 | Same width, y 283 (follows #27) | Low |
| 32 | Right sidebar | Opening state | Opens: "Start" header, Workspace files / New terminal / More tools cards | Not seen open in the capture; the script clicked the toggle twice, so this may be an open-then-close artefact. Recheck with a single click. | High (unverified) |

Notes
- `chat-open` (the session row click) now lands on the session. The earlier captures had hit "New Session" and are not used.
- The footer menu capture was not checked by eye, so I have no finding for it yet.
- Not captured yet: dark mode for every screen, approval card, session row hover and row menu, and pixel probes.

---

# Pass 4: full measured comparison (supersedes the eyeballed numbers above)

**Method.** Fresh isolated profiles for both hosts per theme, same mock model, two workspaces created through `workspace/create` before the page loads, Preview Notice dismissed on the oracle. Driver: `compare/compare.mjs` (extends the `composer-e2e.mjs` launch/RPC approach; GPUI clicked by coordinate, oracle by the same coordinates or DOM locators). 1280×800, DPR 1, Playwright Chromium, GPUI @ `gpui-rust-rewrite` `82f2b3fd`. Pairs live in `compare/light/` and `compare/dark/` as `{oracle,gpui}-<screen>.png`; `compare/late-empty/` holds the zero-session workspace-refresh check. Colours are sampled from PNG pixels. Positions are ink bounding boxes / row bands measured from the PNGs (text glyph extents, so ±1 px of antialiasing). Oracle sizes are from the screenshots; I did not need DOM computed styles because the oracle values are the same pixels. Positive px = GPUI further right/lower/larger than oracle.

Ignored as oracle-only environment items: Preview Notice, version string, stale oracle workspaces. Workspace names differ only by the `oracle-`/`gpui-` prefix. The workspace order differs between sides (see sidebar table).

**Not reachable with the keyless mock:** approval card (the mock sequence never requests a tool call needing approval), so no pair exists.

## Screen 1: Home (empty state), light and dark

`compare/{light,dark}/{oracle,gpui}-home.png`

| # | Difference | Oracle | GPUI | px / colour | Noticeability |
|---|---|---|---|---|---|
| 1 | Sidebar lists no workspaces at zero sessions | Workspaces listed (`ws-b` expanded with "New Session" row, `ws-a`) | "No sessions yet" empty state replaces the whole workspace list although the chip shows `gpui-cmp-ws-b` (workspaces exist: they appear as soon as one session exists; same after a workspace is created after load, see `late-empty/`) | 2 workspace rows missing | High |
| 2 | Composer toolbar row missing | Second row inside composer: "+", access mode "Workspace Write ⌄", model "DeepSeek-V4.1-Flash High ⌄", send button, row centred y≈484 | Only "+" and send button; no access-mode or model chip | 2 controls missing, composer same height (468–508) | High |
| 3 | Right-sidebar toggle missing from the hero | Panel icon at x 1248–1261, y 19–32 | Nothing at that position | 13×13 icon absent | Medium |
| 4 | Version badge | Black pill 16–168 × 36–48 (dev version string) | Pill 16–67 × 36–48 (`0.0.0`) | width −101 (oracle-only string) | Ignored (environment) |
| 5 | "New Session" button border | `#e0e0e0` light / `#616267` dark | `#f0f0f0` light / `#525458` dark | ΔL ≈ 16 lighter light, 15 darker dark | Low |
| 6 | Sidebar/main divider | `#dadbdc` (light) / `#3f3f40` (dark) at x 279 | `#f4f5f6` (light) / `#222223` (dark) | near-invisible in GPUI | Medium |
| 7 | Composer shadow | Soft ring starting y 378 under the card; hairline border | Shadow starts higher/darker (`#f8f8f8` at y 390 vs `#fcfcfc`), no border hairline | ≈ 1 level | Low |
| 8 | Workspace header y | "Workspaces" ink 243–258 (chat state) | 240–256 | −3 | Low |

Identical: hero logo, title, "Preview" pill, chip row (`302–329`, `363–378`), composer frame rows, background fills (`#ffffff`/`#f9fafb` light, `#151517`/`#1b1b1c` dark), nav rows (Plugins 130–146, Automation 165–179, More 199–213).

## Screen 2: Sidebar with workspaces and sessions (after one finished turn), light and dark

`compare/{light,dark}/{oracle,gpui}-sidebar-sessions.png`, `...-chat-turn.png`, `...-late-workspace.png`, `...-new-session.png`

| # | Difference | Oracle | GPUI | px / colour | Noticeability |
|---|---|---|---|---|---|
| 1 | Workspace list start / row pitch | "Workspaces" 243–258, `ws-b` 278–292, session 312–324, `ws-a` 347–362 | 240–256, 273–288, 308–320, 341–356 | −3, −5, −4, −6 (GPUI rows pack ~1–2 px tighter) | Medium |
| 2 | Workspace order | Newest workspace first: `late`, `b`, `a` | `b` (active), then `late`, `a` | ordering rule differs | Medium |
| 3 | Session-row title truncation | Ellipsis "Here is the answer from th…" ink 43–174 (hover) | Hard clip "Here is the answer from th" without ellipsis, 55–169 (hover)  | 12 px shorter, no "…" | Medium |
| 4 | Session-row indent | Session title ink starts x 43 (aligned with workspace name x 42) | Session title starts x 55 (workspace name x 42) | +12 | Low |
| 5 | Active-row fill | `#eceef0` light / `#2c2c2d` dark | `#eceef0` light / `#2d2d2e` dark | ≤1 level | None |
| 6 | Zero-session refresh | n/a | Workspace created after load listed only once a session exists (`late-empty/`) | see Home #1 | High |
| 7 | Workspace created after load, sessions present | Listed within 3 s, at top | Listed within 3 s, in third position | listed ✓ | None (works) |

## Screen 3: Add-workspace dialog ("Select Workspace Directory"), light and dark

`compare/{light,dark}/{oracle,gpui}-add-workspace.png`. Both open from the Workspaces "Add workspace" icon; dialog frame is the same 300–980 × 150–650.

| # | Difference | Oracle | GPUI | px / colour | Noticeability |
|---|---|---|---|---|---|
| 1 | Dialog surface in dark mode | `#2c2c2e` (raised surface) | `#151517` (same as page background; no elevation) | ΔL ≈ 23 | High (dark only) |
| 2 | Scrim colour in dark mode | `#0d0d0e` over sidebar, `#161617` over main | `#151515` over sidebar, `#212123` over main | lighter scrim in GPUI, sidebar 8 levels | Medium |
| 3 | Title and breadcrumb vertical position | Title ink y 176–192, breadcrumb "Home" y 209–219 | Title y 171–187, "Home" y 209–220 | title −5 | Low |
| 4 | Breadcrumb "Home" x | 325–360 | 331–366 | +6 | Low |
| 5 | Header separator under breadcrumb | y 234, `#e0e0e0` light / `#4d4d4f` dark | y 235, `#f0f0f0` light / `#28282a` dark | +1 px, much fainter (ΔL 16 light, 37 dark) | Medium |
| 6 | "New folder" button | 325–445 × 599–633 (120×34) | 324–428 × 603–631 (104×28) | −16 wide, −6 tall | Medium |
| 7 | "Show hidden files" label | x 455–564 | x 442–551 | −13 | Low |
| 8 | Cancel / Open buttons | Cancel 801–875 (74), Open 884–956 (72), y 598–634 | Cancel 809–882 (73), Open 890–956 (66), y 599–635 | Open −6 wide | Low |
| 9 | Footer separator above buttons | y 581, 1 px | y 582–583 (fainter) | +1 | Low |

## Screen 4: Session row hover and row menu, light and dark

`compare/{light,dark}/{oracle,gpui}-row-hover.png`, `...-row-menu.png`. Both show "…", Archive and Pin buttons on the hovered session row.

| # | Difference | Oracle | GPUI | px / colour | Noticeability |
|---|---|---|---|---|---|
| 1 | Hover tooltip card | None | Dark tooltip card (title, path, "now ago", "Idle") opens at about x 280–523, y 298–438 and stays open while the row menu is shown; it covers the transcript and the menu | extra ≈ 243×140 px overlay | High |
| 2 | Row title behaviour with buttons visible | Title fades/clips from the left ("e answer from the k") | Title hard-clipped at the right ("Here is the answe") before the buttons | text differs ~12 px | Medium |
| 3 | "More" tooltip on the ellipsis button | None | "More" label above the button | extra overlay | Low |
| 4 | Menu position | Menu left edge x 186, top y ≈ 380 (below the row) | Left edge x 183, top y ≈ 330 (next to it) | −3 x, −6 y (follows the sidebar offset) | Low |
| 5 | Menu items | Pin session, Rename, Mark as unread, Fork session, Copy Session ID, Archive session | Same six items, same order, 34 px pitch | none | None |
| 6 | Menu surface colour | `#fbfdfd` light / `#28282d` dark | `#ffffff` light / `#151517` dark (same as page: the menu has no raised fill in dark) | ΔL 4 light, 19 dark | High (dark) |
| 7 | Row fill | `#eceef0` / `#2c2c2d` | `#eceef0` / `#2d2d2e` | ≤1 level | None |

Note: clicking x=228 on the row (my first attempt) hit **Archive** in GPUI and archived the session immediately; the oracle row has the same button at x≈223, so this is the same hit target, not a difference.

## Screen 5: Finished chat turn, light and dark

`compare/{light,dark}/{oracle,gpui}-chat-turn.png`. Same mock reply on both sides; transcript text rows start at identical y (107, 190, 235, 275, 299, 340).

| # | Difference | Oracle | GPUI | px / colour | Noticeability |
|---|---|---|---|---|---|
| 1 | Composer position and height | Frame 669–771, placeholder ink 688–702, toolbar chips 739–754 | Frame ≈ 666–767, placeholder ≈ 684–698, chips 735–749 | −3 to −5 y | Medium |
| 2 | Composer edge treatment | Hairline `#efefef` light / `#222224` dark on the top edge, tight shadow | No hairline; shadow reaches 30 px higher and is darker (`#f8f8f8` vs `#fcfcfc` at y 664) | ≈ 1–2 levels | Low |
| 3 | Focus caret in composer | No caret (not focused) | Text caret drawn at the left of the placeholder after the turn | 1×16 px | Low |
| 4 | Status footer ("1 turns 1 steps · tok/s", "192 tok · Cache hit 0%", "0%") | y 778–790, three groups spread over ≈ 435 px with wide gaps | y 774–788, groups packed into ≈ 390 px with " · " separators | −4 y, ≈ −45 px width | Medium |
| 5 | Header title | Truncates with ellipsis "Here is the answer from the ke…", ink 309–524 | Clips the full title at the mode pill without an ellipsis, ink 309–536 | +12 | Medium |
| 6 | Header tab row y | "Chat"/"Trajectory" ink 53–66 | 56–69 | +3 | Medium |
| 7 | Tab underline | Blue `#4176e6` light / `#7aaaff` dark at y 74–75 (2 px, on the divider) | Same colours, y 73–74 plus grey `#e0e0e0`/`#3a3a3c` row at 75 | −1 y | Low |
| 8 | Overflow "…" next to tabs | x 458–469 | x 464–474 | +5/+6 | Low |
| 9 | Header icon x | 1176, 1213, 1248 | 1173, 1211, 1248 | −3, −2, 0 | Low |
| 10 | Transcript column x | right edge of bubble 1100 | 1102 | +2 | Low |
| 11 | Workspace list in the sidebar | See Screen 2 | See Screen 2 | | |
| 12 | User bubble / body colours | `#edf3fe` / `#2c2c2e` | same | 0 | None |

## Screen 6: Header "…" menu, light and dark

`compare/{light,dark}/{oracle,gpui}-header-menu.png`.

| # | Difference | Oracle | GPUI | px / colour | Noticeability |
|---|---|---|---|---|---|
| 1 | Menu surface in dark | `#2a2a2f` / `#26262b` | `#151517` (page colour) | ΔL 21 | High (dark) |
| 2 | Menu surface in light | `#fafcfd` | `#ffffff` | ΔL 3 | Low |
| 3 | Row positions | Copy 58–72, Download 92–106, Feedback 133–145, bottom edge 160 | 58–71, 92–105, 131–143, bottom edge 158 | Feedback −2, edge −2 | Low |
| 4 | Text extent | x 1086–1255 | x 1087–1257 | +1/+2 | None |

## Screen 7: Right sidebar open (Start tab), light and dark

`compare/{light,dark}/{oracle,gpui}-right-sidebar.png`. Single toggle click at (1254, 24); transcript column and sidebar divider x (704) are identical.

| # | Difference | Oracle | GPUI | px / colour | Noticeability |
|---|---|---|---|---|---|
| 1 | Start cards vertical position | Compass glyph centre y ≈ 249; cards "Workspace files" ≈ 333, "New terminal" ≈ 415, "More tools" ≈ 500 | ≈ 268, 349, 431, 515 | +16 to +19 lower | Medium |
| 2 | Card borders | Visible 1 px border on every card (bands at y 308–310, 318–319, …) | Border barely visible (not detected at ΔL 30) | border fainter | Medium |
| 3 | "New terminal" chevron | Inline after the title ("New terminal ⌄") | Right-aligned at the card edge (x≈1156) | ≈ 190 px apart | Medium |
| 4 | Tab strip | Plain "Start" label with icon (x 726–775) | "Start" chip with fill plus a "+" new-tab button (x 827–840) | extra control | Medium |
| 5 | Divider line colour | `#d6d6d6` light / `#434345` dark | `#e0e0e0` light / `#3a3a3c` dark | ΔL 10 / 9 | Low |
| 6 | Composer in the narrowed column | Placeholder clipped with "…" ("Message or run a task, / commands, @ files or sessi…"), width ≈ 296–680 | Full placeholder, composer ≈ 296–687, 3–4 px higher | +7 wide, −4 y | Low |
| 7 | Header icon x | 1190, 1222, 1254 | 1190, 1222, 1254 | 0 | None |

## Screen 8: Trajectory tab, light and dark

`compare/{light,dark}/{oracle,gpui}-trajectory.png`.

| # | Difference | Oracle | GPUI | px / colour | Noticeability |
|---|---|---|---|---|---|
| 1 | Timeline bar colours | Grey `#83878b`, green `#61ba84`, purple `#886bae` (light); `#abaeb1`, `#4fa671`, `#9575bd` (dark) | `#61666b`, `#36a762`, `#886bae` (light); `#cfd3d6`, `#59c984`, `#9474bc` (dark) | green darker in light (ΔL −22), lighter in dark (ΔL +25); grey ±25 | Medium |
| 2 | "Turn 1" gutter marker | "Turn: 1" label plus a dot at the assistant row | "Turn 1" label, no dot | small | Low |
| 3 | Header list icon (top right) | Dimmed (disabled) on the Trajectory tab | Full strength | contrast | Low |
| 4 | Filter chips row | Chips at x 294–356, 371–415, 427–467, 479–540 | 293–357, 373–417, 431–470, 484–544 | +1…+5 spacing | Low |
| 5 | Search field | x 1094–1272, y 80–104 | text field ink 1108–1260, y 81–97 | field narrower/shorter in GPUI | Low |
| 6 | Row y positions | System 170–182, User 193–212, Assistant 229–242 | 169–181, 191–211, 228–241 | −1/−2 | Low |
| 7 | Tab row y | 53–66 | 56–69 | +3 | Low |
| 8 | Context row content | Timezone "UTC" | "unavailable" | data difference in the page environment, not layout | Ignored |

## Screen 9: Footer account menu (and the same menu from "More"), light and dark

`compare/{light,dark}/{oracle,gpui}-footer-menu.png`, `...-account-menu.png` (identical states).

| # | Difference | Oracle | GPUI | px / colour | Noticeability |
|---|---|---|---|---|---|
| 1 | Menu width | Card x 11–136 | Card x 11–250 (spans the sidebar) | +114 | High |
| 2 | Menu height / item pitch | Card y 625–755 (130 tall), items Settings 643–658, Feedback 684–696, Sign in 724–738 (40 px pitch) | Card y 644–754 (110 tall), items 658–672, 693–705, 727–740 (34 px pitch) | −20 tall, −6 pitch | High |
| 3 | Item left inset | Icon x 27 (≈16 from card edge) | Icon x 24 | −3 | Low |
| 4 | Card edge | 1 px border `#ecedee` light / `#2c2c2c` dark, | No border, shadow only | border missing | Low |
| 5 | Menu surface | `#fbfdfd` light / `#28282d` dark | `#fdfefe` light / `#26272b` dark | ΔL ≤ 4 | None |
| 6 | "More" trigger row | Pill fill `#eceef0` | Pill fill `#ebedef` | ≤ 1 level | None |

## Screen 10: Settings modal, each section, light and dark

`compare/{light,dark}/{oracle,gpui}-settings-{general,models,plugins,presets,remote}.png`, opened through the footer account menu → Settings. Sections are re-opened for each capture. In both products the **Plugins** item closes the modal and routes to the Plugins page (Screen 11), so `settings-plugins` shows that page.

General section (frame and rows):

| # | Difference | Oracle | GPUI | px / colour | Noticeability |
|---|---|---|---|---|---|
| 1 | Modal surface in dark | `#2c2c2e` | `#151517` (page colour; the modal outline vanishes against the page) | ΔL 23 | High (dark) |
| 2 | Modal vertical extent | y 24–776 (752 tall), title ink centre ≈ y 58 | y 50–750 (700 tall), title centre ≈ y 83 | top +26, bottom −26 | High |
| 3 | Scrim in dark | `#0d0d0e` (sidebar), `#0a0a0b` (main) | `#151515`, `#101011` | GPUI lighter by 8 / 6 levels | Low |
| 4 | Nav selected fill | `#ebeef2` light / `#43454a` dark | `#f1f3f5` light / `#353638` dark | ΔL 4 / 14 | Medium |
| 5 | Nav item y (General…Remote connection) | 108, 152, 196, 240, 284 | 134, 178, 223, 267, 310 | +26 (same pitch) | Medium (follows #2) |
| 6 | Row spacing in the content column | Permission title y ≈ 105, Language 189, Appearance 251, Font size 398, Work details 476, Collapse 553, Replies 629, Coding view 724 | ≈ 124, 201, 260, 404, 469, 534, 598, 663 | +19, +12, +9, +6, −7, −19, −31, −61 (GPUI rows 3–12 px shorter) | Medium |
| 7 | "Replies After Collapse" description | Wraps to two lines at x≈630 | Single line | −16 px row height | Low |
| 8 | "Show coding view" toggle | ON (dark pill) | OFF (light pill) and a "Keyboard shortcuts / Edit shortcuts" row visible at the bottom | different profile default or settings state; confirm | Medium |
| 9 | Dropdown/control fill in dark | `#2c2c2e`-family pills | Lighter pills (≈ `#353638` on `#151517`) | follows the surface change | Low |
| 10 | Divider lines between rows | `#e0e0e0` light | `#f0f0f0` light | ΔL 16, fainter | Low |

Other sections:

| # | Section | Difference | Oracle | GPUI | Noticeability |
|---|---|---|---|---|---|
| 11 | Models | "Add model provider" card border | Dashed 1 px | Solid 1 px | Medium |
| 12 | Models | Provider card / "Edit" button | Heavier border on "DeepSeek API" card | Lighter border | Low |
| 13 | Agent presets | Built-in presets listed | Four cards in a 2×2 grid: Standard (default), PTC mode, Minimal mode, Creator mode | Two cards: Standard and Creator mode only | High |
| 14 | Agent presets | "Custom" section | "Let the agent help me create a preset" button | Absent | High |
| 15 | Agent presets | Standard card title | Truncated with ellipsis ("Standa…") before the "New task default" pill | Title overlaps the pill and is cut ("Standarc") | Medium |
| 16 | Remote connection | Content | Orange warning banner ("This address cannot be used to sign in from another device…"), "Access address" card with the tokenised URL and a "Copy link" button, "Pairing requests" card with instructions | Two plain rows: "Access address http://127.0.0.1:3081" and "QR code login / Create QR code" (disabled) | High |
| 17 | All | Heading y inside the content column | "Models"/"Agent presets"/"Remote connection" at y ≈ 89 | y ≈ 121 | Low (follows #2) |

## Screen 11: Plugins page (waited 3 s and 15 s), light and dark

`compare/{light,dark}/{oracle,gpui}-plugins-3s.png`, `...-plugins-15s.png`. The GPUI page loaded within 3 s in this pass (no skeleton); the 3 s and 15 s captures are pixel-identical on both sides. The earlier skeleton report is not reproducible with fresh profiles.

| # | Difference | Oracle | GPUI | px / colour | Noticeability |
|---|---|---|---|---|---|
| 1 | "Built-in plugin settings" section | Subagent, Web search and fetch, Agent loop, Shell (four rows at y 158–399) | Section absent | 4 rows missing, everything below shifts ≈ 324 px | High |
| 2 | "Custom plugin indexes" toggle | OFF | ON (blue) | state differs between profiles; confirm default | Medium |
| 3 | Experimental plugin icons | Blue-tinted glyph set (waveform, grid, shield, pull-request) | Orange/amber tinted glyphs for Custom plugin indexes, Auto authorization review, Change requests | colour scheme differs | Medium |
| 4 | Row pitch | 68 px (158, 226, 294, 362 …) | 66 px (168, 234, 300, 366) | −2 per row | Low |
| 5 | Descriptions | Truncated with "…" at the toggle column (x ≈ 1150) | Hard-clipped at the toggle column ("…runs allowed calls at o") | no ellipsis | Low |
| 6 | Subtitle | y 65–78 | y 68–81 | +3 | Low |
| 7 | Header buttons | "Refresh" and split "Add plugin" at y 28–60 | Same y; Refresh border `#f0f0f0` vs `#e0e0e0` | border fainter | Low |
| 8 | Content right edge | 1232 | 1232 | 0 | None |

## Screen 12: Automation tasks, light and dark

`compare/{light,dark}/{oracle,gpui}-automation.png`. Layout is nearly identical.

| # | Difference | Oracle | GPUI | px / colour | Noticeability |
|---|---|---|---|---|---|
| 1 | Page content width | Right edge 1223 (scrollbar gutter reserved) | Right edge 1232 | +9 (New button 1119–1223 vs 1128–1232) | Low |
| 2 | "+" icon inside the "New" button | White | Dim grey | contrast | Low |
| 3 | Tab "Enabled" chip fill | `#e4e5e7` light / `#39393b` dark | `#f2f3f4` light / `#28282a` dark | ΔL 14 light, 17 dark | Medium |
| 4 | Search field border | `#e0e0e0` light / `#3a3a3c` dark, 1 px, y 126–162 | `#f0f0f0` / `#28282a` | fainter | Medium |
| 5 | Search placeholder x | text starts ≈ 363 | ≈ 359 | −4 | Low |
| 6 | Recommended grid | Second column starts x ≈ 796 | ≈ 800 | +4; descriptions wrap at different words ("follow-up," vs "follows") | Low |
| 7 | Tab text x | Enabled 339–391 | 339–390 | 0 | None |

## Screen 13: "More" menu in the sidebar, light and dark

`compare/{light,dark}/{oracle,gpui}-more-menu.png`.

| # | Difference | Oracle | GPUI | px / colour | Noticeability |
|---|---|---|---|---|---|
| 1 | Popover contents | "Browse other plugins", "Create your plugin" | Same two rows | none | None |
| 2 | Popover position | Icon x 21, text x 42 | Icon x 22, text x 43 | +1 | None |
| 3 | Trigger row fill | `#eceef0` / `#2c2c2d` | `#eceef0` / `#2d2d2e` | ≤1 | None |
| 4 | Workspace rows behind popover | Start y 240 | y 239 | −1 | None |

## Oracle computed styles (DOM probe, 1280×800)

From `getComputedStyle`/`getBoundingClientRect` on the oracle (`compare/probe` run, light → dark). Rect is the text node, box is the nearest button/block. The oracle font stack starts with `-apple-system, BlinkMacSystemFont`; on this Linux host it resolves to the same Inter-like face as in the screenshots, so GPUI text matches within 1 px.

| Element | Rect / box (x,y,w,h) | Font (size/line-height weight family) | Text colour | Box fill | Border, radius |
|---|---|---|---|---|---|
| Nav row "Plugins" | [42, 127, 48, 22] / box [11, 122, 258, 32] | 14px/22px 400 -apple-system | rgb(15, 17, 21) → rgb(249, 250, 251) | rgba(0, 0, 0, 0) → rgba(0, 0, 0, 0) | 0px rgb(15, 17, 21) → 0px rgb(249, 250, 251), r 12px |
| Nav row "Automation tasks" | [42, 161, 114, 22] / box [11, 156, 258, 32] | 14px/22px 400 -apple-system | rgb(15, 17, 21) → rgb(249, 250, 251) | rgba(0, 0, 0, 0) → rgba(0, 0, 0, 0) | 0px rgb(15, 17, 21) → 0px rgb(249, 250, 251), r 12px |
| "Workspaces" header | [19, 240, 82, 20] / box [8, 232, 268, 36] | 14px/20px 400 -apple-system | rgb(129, 133, 140) → rgb(173, 178, 184) | rgba(0, 0, 0, 0) → rgba(0, 0, 0, 0) | 0px rgb(129, 133, 140) → 0px rgb(173, 178, 184), r 12px |
| "New Session" button | [107, 74, 87, 22] / box [12, 66, 256, 38] | 14px/22px 500 -apple-system | rgb(15, 17, 21) → rgb(249, 250, 251) | rgb(255, 255, 255) → rgb(67, 69, 74) | 1px rgba(0, 0, 0, 0.12) → 1px rgba(255, 255, 255, 0.16), r 12px |
| Hero title | [653, 300, 218, 32] / box [429, 300, 696, 32] | 26px/32px 500 -apple-system | rgb(15, 17, 21) → rgb(249, 250, 251) | rgba(0, 0, 0, 0) → rgba(0, 0, 0, 0) | 0px rgb(15, 17, 21) → 0px rgb(249, 250, 251), r 0px |
| Mode chip | [667, 360, 95, 20] / box [639, 356, 149, 28] | 13px/20px 500 -apple-system | rgb(15, 17, 21) → rgb(249, 250, 251) | rgba(0, 0, 0, 0) → rgba(0, 0, 0, 0) | 0px rgb(15, 17, 21) → 0px rgb(249, 250, 251), r 8px |
| Access chip | [505, 474, 107, 20] / box [473, 470, 161, 28] | 13px/20px 500 -apple-system | rgb(97, 102, 107) → rgb(207, 211, 214) | rgba(0, 0, 0, 0) → rgba(0, 0, 0, 0) | 0px rgb(97, 102, 107) → 0px rgb(207, 211, 214), r 8px |

Sidebar: [0, 0, 280, 800], fill rgb(249, 250, 251) → rgb(27, 27, 28), right border 1px rgba(0, 0, 0, 0.12) → 1px rgba(255, 255, 255, 0.16). Body fill rgb(255, 255, 255) → rgb(21, 21, 23). The 1 px alpha borders (`rgba(0,0,0,.12)` light, `rgba(255,255,255,.16)` dark) composite to the `#dadbdc` / `#3f3f40` divider and `#e0e0e0` / `#616267` button border sampled above; GPUI's matching lines are `#f4f5f6` / `#222223` and `#f0f0f0` / `#525458`, i.e. roughly half the alpha.

## Cross-cutting findings

| # | Pattern | Evidence |
|---|---|---|
| A | Hairlines (borders, dividers, field outlines) have about half the contrast in GPUI | Sidebar divider `#dadbdc`→`#f4f5f6`; New Session border `#e0e0e0`→`#f0f0f0`; dialog separator `#e0e0e0`→`#f0f0f0`; automation search border `#e0e0e0`→`#f0f0f0`; Enabled chip `#e4e5e7`→`#f2f3f4`. Dark: `#3f3f40`→`#222223`, `#4d4d4f`→`#28282a`, `#3a3a3c`→`#28282a` |
| B | In dark mode GPUI overlays (modals, dialogs, menus) use the page colour `#151517` instead of the raised `#2c2c2e`/`#28282d` | Settings, add-workspace, header menu, row menu |
| C | Sidebar content below "Workspaces" drifts upward by ≈ 1.5 px per row | −3 (header), −4, −6, −7, −8 over four rows |
| D | GPUI hard-clips overflowing text where the oracle truncates with "…" | Header title, session rows, plugin descriptions, Agent-preset title |
| E | Feature gaps, not styling | Zero-session workspace list, home composer chips and right-sidebar toggle, Built-in plugin settings, Agent presets (PTC, Minimal, Custom), Remote connection content |

## Top 20 differences, ranked by noticeability

1. Sidebar shows "No sessions yet" and no workspaces while there are zero sessions (Screens 1–2; workspaces created before or after load).
2. Dark mode: Settings modal, add-workspace dialog, header menu and row menu use the page colour instead of the raised surface (`#151517` vs `#2c2c2e`/`#28282d`).
3. Settings modal is 52 px shorter (y 50–750 vs 24–776) and all content sits 26 px lower.
4. Plugins page lacks the "Built-in plugin settings" section (four rows), shifting the page ≈ 324 px.
5. Settings → Agent presets shows 2 of 4 presets and no "Custom" section; Standard title collides with its pill.
6. Settings → Remote connection has different content (no warning, no tokenised link/Copy link, no Pairing requests; adds a QR row).
7. Home composer has no access-mode and model chips; home has no right-sidebar toggle.
8. Footer account menu is 239 px wide and 110 px tall instead of 125 × 130.
9. Session-row hover opens a dark tooltip card that stays over the row menu and transcript; plus a "More" tooltip.
10. All hairlines are about half the oracle's contrast in both themes (sidebar divider, buttons, search field, chips).
11. Workspace list drifts up by 4–8 px and sorts differently (active workspace first vs newest first).
12. Session titles hard-clip without ellipsis and are indented 12 px more.
13. Right sidebar Start cards are 16 px lower, have almost no border, the chevron sits at the card edge, and an extra "+" tab button appears.
14. Chat header: title clips without ellipsis; tab row 3 px lower; underline 1 px higher.
15. Chat composer 3–5 px higher with a different shadow; stats footer 4 px higher and ≈ 45 px narrower.
16. Trajectory bar colours differ (green `#61ba84` vs `#36a762` light, `#4fa671` vs `#59c984` dark).
17. Add-workspace buttons: "New folder" 104×28 vs 120×34; "Show hidden files" −13 px; title −5 px.
18. Automation: Enabled chip and search border lighter; content 9 px wider; "+" icon in New button dim.
19. Plugin icon tints (orange vs blue) and the "Custom plugin indexes" toggle state (ON vs OFF).
20. Settings: "Show coding view" ON vs OFF, Models "Add model provider" dashed vs solid, row spacing 3–12 px tighter.

## Corrections to the earlier passes

- Pass 3 row 18 (tab underline "dark in GPUI") is wrong: both use `#4176e6` (light) / `#7aaaff` (dark); GPUI's underline is 1 px higher.
- Pass 2 row 12 ("workspaces not listed after load") is more exact as: the workspace list is hidden while there are zero sessions; with at least one session, workspaces created after load appear within 3 s.
- Pass 2 row 15 (Plugins stuck on skeleton) did not reproduce: GPUI loaded in under 3 s with fresh profiles.
- Pass 3 row 32 (right sidebar not open): it opens with a single click; differences are in Screen 7.
