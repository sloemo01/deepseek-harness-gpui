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
