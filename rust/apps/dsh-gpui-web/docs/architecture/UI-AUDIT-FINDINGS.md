# Native GPUI app — comprehensive UI audit (wartime window, 2026-12-05 23:00-23:30 PST)
Method: live-clicked every reachable surface on the release build (target-release, soak profile with real sessions), screencapture evidence per surface. Window 1440x900 at (80,150). Oracle = TS/React client. Capture px == CGEvent pts 1:1 on this VM.

## P0 — correctness, users hit these
1. **App-crash panic in session preview** — `preview_text` byte-sliced `&part[..limit*2]` and panicked `end byte index is not a char boundary` whenever a preview crossed a multibyte char (em-dash, CJK, emoji). This is not theoretical: it killed the soak client mid-run. Sessions with rich unicode content are a hard crash on open/scroll. **FIXED + pushed: a6ab511d3** (char-boundary clipping + regression test).

## P1 — functional gaps vs oracle
2. **Trajectory view renders empty for rich sessions** — a 30-turn/601-step session shows "No timing data" and a bare lowercase "empty" placeholder; filter chips (Duration/Turns/Calls/Subcalls) present but no content. Either unwired data path or broken load. Evidence: audit/22-traj-crop.png. **Root cause (2026-12-06):** the Trajectory `session/follow` snapshot (400 messages with assistant streams) exceeded the transports' 1 MiB mux-frame cap, a milestone-2 constant, so the frame was dropped (`trajectory follow: mux frame exceeded the size limit`) and the view stayed on "Loading trajectory…". Reproduced by reopening a real 6-turn/266-step DeepSeek V4.1 Flash session; live sessions rendered because their frames are small. **FIXED:** both transports accept frames up to tungstenite's 64 MiB `max_message_size`, which the socket already enforced, and name the frame size when they reject one. **Remaining:** native requests only the newest 400 messages and drops `LoadOlder`, so older turns of very long sessions are unreachable from Trajectory and the window can start mid-turn; the oracle pages older history (`hasOlderRecords`/`onLoadOlder`).
3. **Plugins page: experimental plugin descriptions clipped at window right edge** — text runs off mid-sentence with no wrap/ellipsis; toggle column collides with description text (Auto authorization review, Change requests & worktrees rows). Evidence: audit/07-plugins-loaded.png.
4. **Prefill contamination in composer** — suggest-next-prompt feature prefills composer text ("Add an on_evict callback…"); typed input concatenates with it unless cleared. Users typing quickly will submit corrupted prompts. Needs focus-clear or distinct visual treatment. (Observed during soak driving: multiple sessions titled "Daily brief and…" are prefill-corrupted artifacts.)

## P2 — polish/rough edges
5. **"empty" placeholder styling** — trajectory empty state is a lone lowercase grey word floating mid-panel, no illustration or guidance (compare oracle empty states which are styled).
6. **Settings modal content extends past bottom edge** — Keyboard shortcuts row half-clipped at 1440x900 window; modal needs internal scroll affordance verification (content continues below visible area).
7. **Recommended automation grid bottom row clipped** — "Weather and travel" row half-cut at window bottom on Automation tasks page; unclear if scrollable.
8. **Two "More" entries in sidebar** — nav "More" (plugins browse/create submenu) and bottom "… More" (Settings/Feedback/Sign in) are confusingly duplicative naming for different menus.
9. **Settings/Feedback/Sign-in popup compact but keyboard shortcut glyphs render as small greyed symbols** — verify against oracle shortcut display (low confidence, needs oracle side-by-side).

## Verified working well
- Home view, sidebar sessions list with relative timestamps, workspace section
- Session markdown rendering: bold/italic/inline code/headings/bullets all correct, unicode math renders
- Streaming: long turns stream continuously, status bar telemetry live (turns/steps/tok/s, cache hit %)
- Model/effort/agent-teamwork picker popup: clean three-row menu above composer
- Settings pages: General, Models (provider status dots correct — red for missing key, green for live), plugin drill-in (Agent loop config with save)
- Environment panel overlay, Trash page (empty state correct), Automation tasks empty state + recommended templates
- User message bubbles right-aligned with timestamp

## Untested surfaces (input tooling limits)
- Right-click context menus (native-click lacks right-click support — worth adding)
- Scroll-back behavior in long sessions, scroll-pinning during stream
- Dialogs (delete session confirmation), Trash restore flow end-to-end
- Workspace picker flows, "+" composer menu (click missed or no popup — needs retest)
- Browser pane, voice input UI (experimental plugin disabled by default)
- Oracle side-by-side spacing/density comparison — recommend dedicated pass with both apps visible

## Systemic spacing note
No gross density violations observed on the surfaces swept; paddings/margins visually consistent within the native app. The oracle side-by-side is required to catch subtle parity gaps — not completed in this window.
