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
