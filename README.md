# DSH, a native rewrite of DeepSeek Harness

English | [中文](README.zh.md)

DSH is a coding agent for the Mac, written in Rust. It rewrites [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness), an open-source agent app built with TypeScript, React and Electron. DSH draws its own window on the GPU, runs in a browser from the same code, runs the original's JavaScript plugins, and can hand work to Claude Agent, Codex and any model you set up.

> **State on 31 December 2026:** I use DSH every day on my own Mac. It is still an experiment. There is no download at the moment, so you have to build it yourself. It is built and tested on Apple Silicon only. [What is missing](#what-is-missing) lists the known gaps.

**Contents:** [Where it stands](#where-it-stands) · [What it does](#what-it-does) · [Claude Agent](#claude-agent) · [Subagents](#subagents) · [Plugins](#plugins) · [Browser and phone](#browser-and-phone) · [Computer use](#computer-use) · [How it is built](#how-it-is-built) · [Measurements](#measurements) · [Testing](#testing) · [What is missing](#what-is-missing) · [Next](#next) · [History](#history) · [Build it yourself](#build-it-yourself) · [Privacy](#privacy) · [Documentation](#documentation) · [License and credits](#license-and-credits)

## Where it stands

| Part | State |
|---|---|
| Mac app | Works, in daily use |
| Backend in Rust: chats, agent loop, tools, storage | Works. Some bundled add-ons still run as the original's JavaScript |
| JavaScript plugins of the original | Work. 283 were compared with the original, see [Plugins](#plugins) |
| Browser version | Works in Chromium and in Safari's engine, with the same screens as the Mac app |
| Phone, through the browser version | Works over Wi-Fi or Tailscale. Some parts are untested on a real iPhone |
| Claude Agent | Works through your own Claude Code |
| Codex | Works with a ChatGPT plan, as a model provider and for subagents |
| Subagents | Work. In a test one chat started 5,000, and all of them finished |
| Computer use | Works, app by app and only with your permission |
| Languages | English, Chinese, Japanese, Spanish, French, German, Russian and Portuguese |
| Download | None right now |
| Intel Macs, Windows, Linux | Not tested. A Windows version is being tried |

DSH follows the original's version 0.4.0-rc.2. Not taken over yet: folders on another machine over SSH, chat channels for QQ and Lark, and some new places where plugins can draw. The original's JavaScript packages that DSH brings along are those of 0.4.0-rc.2.

## What it does

| Area | What you can do |
|---|---|
| **Chat** | Read answers as they stream, with their steps, code, formulas, diffs and files. Send a message to steer a running answer. Select, quote and copy text |
| **Finding chats** | Search titles, prompts, answers, thinking and tool calls of all chats. Pin, archive, select several, and restore from the trash |
| **Side panels** | Open files with previews of code, Markdown, PDF, Word, Excel, PowerPoint, images and HTML, search in code files, and use a terminal, a browser, code review and side chats. Mark parts of a web page with notes for the agent. Drag a tab out to give it a window of its own |
| **Models** | Choose from one menu with search, favorites, thinking level, speed and Agent teamwork. GMI Cloud is built in as a provider. Chat titles, translation, Timeline and Auto review can use a model of their own |
| **Pictures** | Draw on a picture and number your notes before you send it |
| **Automation** | Schedule tasks and see their history. Let chats continue after a restart |
| **Git** | Start a chat in its own worktree, compare branches, and stage or restore files |
| **Workspaces** | Give a workspace several folders |
| **Voice** | Speak instead of typing, with a speech model that runs on your Mac. Choose between a large one and a small one that writes while you speak |

## Claude Agent

Claude Agent is a provider in the model menu. DSH runs your own, unmodified Claude Code through Anthropic's [Claude Agent SDK](https://code.claude.com/docs/en/agent-sdk/overview) and shows the work as a normal DSH chat.

- **Sign-in:** With a Claude subscription or an Anthropic Console account. Claude Code signs in by itself, in your browser, and keeps the login. DSH never reads, stores or sends it.
- **Permissions:** Read only, Workspace write, Full access and Auto review, as in other chats. You can switch while a chat runs.
- **Cards:** permission requests, questions and plans appear in the chat.
- **Ultracode:** a toggle in the model menu lets Claude split larger tasks between many agents. It is off in a new chat because it uses many more tokens.
- **Context:** a circle shows how full the context is, what fills it and when Claude compacts it.
- **Commands:** the commands Claude runs are listed at the top of the chat with their output and a stop button.
- **Settings:** Settings → Claude Agent shows how much of your plan is left and lets you sign out.

This repository contains neither Claude Code nor the Agent SDK. The build script downloads one fixed version of the SDK from npm and compares its checksum.

## Subagents

A chat can hand tasks to subagents and choose the model and thinking level of each. A DeepSeek chat can start Claude subagents, and a Claude chat can start DeepSeek ones. They stay inside the chat that started them.

You set how many work at the same time under Plugins → Subagent. The rest wait and start by themselves. A finished subagent is saved and leaves memory, and a message brings it back.

Claude Code in a terminal can use the same subagents. A switch in Settings → Claude Agent adds DSH to it as an MCP server with five tools: list models, start, check, message and stop.

Tested on 28 December with a pretend model that answers after a few seconds. These subagents only answered and read no files:

| Subagents started by one chat | Result |
|---|---|
| 1,000 | All finished after 64 seconds without an error, and all reports reached the main chat. DSH used at most 403 MB |
| 5,000 | All finished after about 19 minutes without an error, and all reports reached the main chat. DSH used at most 1.2 GB |

At most 136 of them worked at the same moment. In the run with 5,000, no new one started for about 90 seconds near the beginning, because Claude Code was busy taking in the calls. A chat with 5,000 subagents could be opened again afterwards without an error. A real provider may allow fewer requests at once than the pretend model.

Subagents that read files need more memory. With 160 of them, the app used 445 to 529 MB after two minutes, and the plugin process 205 to 241 MB. For a moment the plugin process took 326 MB.

## Plugins

In the original, almost every feature is a plugin, and people have published thousands more. An automated scan in early December sorted 29,657 public plugin repositories. In about 55% of them the code works on the page directly, for example by searching or changing its elements, instead of using only the places meant for plugins. DSH therefore runs plugins unchanged instead of asking for new ones.

- **The background part** of a plugin runs in a Node process beside DSH and talks to the Rust backend.
- **The visible part** runs in a web page that DSH places into its own window.
- **A plugin that rebuilds the whole interface** gets the original's full page. DSH decides this by reading the plugin's code, and you can switch back.

On 26 December, 283 plugins ran in DSH and in the original (0.3.0-rc.4) side by side, in a closed test folder without internet or accounts and with a pretend model.

| Test | Plugins | No fault of DSH found |
|---|---|---|
| Mac app, clicked through | 106 | 105 |
| Mac app, started and every page opened | 177 | 176 |
| Browser version in Chromium, clicked through | 106 | 106 |
| Browser version in Safari's engine, clicked through on 29 December | 106 | 106 |

Both faults were fixed afterwards. Plugins that need an account or a paid service were tested only up to that point.

On 28 and 29 December the 106 were clicked through again, in the browser version and in the Mac app. That found a fault which the first comparison had missed in both. `dsh-email` and `dsh-ppt` share a helper that shows their updates, and DSH didn't let a plugin start such a helper. This is fixed and was checked again in both versions. Installing an update through the helper is untested, because the test folder has no internet.

On 29 December the 106 were also clicked through in Safari's engine. No fault in a plugin was left. The round showed that DSH's own card for the Safari setup covered Send and the model picker on wide windows. It is at the top of the page now.

`@ebony-vinyl/dsh-our-free-model` checks its own catalog right after it starts, and its page waits for that. In the browser version on a quiet Mac it now appears after 4.0 to 4.9 s instead of 6.5 to 7.9 s.

Some differences stay on purpose:

- DSH doesn't tell the model provider which plugins you have installed.
- A plugin may answer permission requests only after you switch that on for it.
- DSH has its own computer use tools and not the original's `cua` and `cua_run_code`.
- After a restart DSH opens a new chat. The original opens the last one.

## Browser and phone

- The browser version is the same app code, compiled to WebAssembly.
- **Use on phone** shows a code. The phone that scans it gets its own key, which you can remove again. DSH stores only a hash of it.
- On the same Wi-Fi the connection is encrypted only after you install the Mac's certificate on the phone. DSH has a short setup for that. With Tailscale it is always encrypted.
- On a phone the sidebars open with a swipe, and the keyboard opens only when you tap a text field.

## Computer use

With your permission the agent can see and use apps on your Mac. It runs in a helper program based on [trycua's Cua Driver](https://github.com/trycua/cua).

- You allow each app separately, and one **Revoke** button makes DSH ask again.
- It works in the background where it can. Taking over the mouse and keyboard needs a separate yes.
- One call can hold up to 64 steps. A step can wait for something, depend on something, repeat until something shows, or act on every match, such as ticking all open checkboxes. While a longer call runs, the agent can already plan the next one.
- It reads the desktop and the Dock by name. A picture of the whole screen needs its own yes in each chat, and leaves out DSH and the apps you set to **Always deny**.
- DSH asks every time before the agent empties the Trash, deletes files at once, locks the screen, logs out or shuts down, and before it types a command that runs a download, deletes whole folders or overwrites a disk. Menu items for these are recognized by their English names only.
- It can draw and paint with a pen: smooth curves with pressure and tilt, and hundreds of strokes in one step. Positions belong to the canvas, so they still fit after zooming. While it draws, DSH watches the window and corrects the strokes that are still to come: it follows a canvas that moves, and makes up for a brush that trails the pen. Rectangles and polygons are drawn corner by corner at exact positions. Each step can end with a sharp picture of a part of the canvas, and the agent can already plan the next strokes while DSH still draws. It sees single pictures, not a video. This was tested with a small paint program and in Excalidraw, not yet with Photoshop.
- It can open Control Center and use its switches and sliders, such as Wi-Fi, sound and brightness. In every app the agent reads whether a switch is on and where a slider stands, and it sets the sliders of web pages without bringing the browser to the front. Where Blender is installed, the agent models in it with Python and Blender's own sculpt and paint brushes, in a window of its own in the background. DSH asks you first, as for any app, and closes it again when the agent is done.
- **Live view** shows you the window the agent works in, with its pointer and what it is doing. You can switch it off. Those pictures stay on your Mac. The screenshots the agent takes for its own work go to the model you chose.

## How it is built

| Folder | What it holds |
|---|---|
| `rust/apps/dsh-gpui-web` | The app: every screen, for the Mac and the browser |
| `rust/apps/dsh-native` | The Mac program that opens it |
| `rust/apps/web` | The backend both versions use |
| `rust/crates` | Rust versions of the original's packages |
| `rust/crates/cordis` | The plugin system and its Node process |
| `rust/crates/subagent/subagent-claude-code` | Claude Agent chats and subagents |
| `rust/computer-use` | The computer use helper |
| `rust/vendor/gpui`, `rust/vendor/gpui_platform` | DSH's own copy of GPUI, with its Mac and browser parts |
| `packages`, `apps` | The original TypeScript app, kept as the reference for how things should behave |

- **One process for the app.** The window, the chats and the agent loop share one process. Plugins get a second one, and computer use and Claude Code run in programs of their own.
- **Nothing keeps running.** DSH has no background service. When you quit it, the programs it started end too.
- **No stand-ins at the start.** The first picture is drawn fresh and not taken from a saved copy.
- **Limits on memory.** Long chats, terminals and pictures keep only what is needed in memory.

## Measurements

All on a MacBook with an M3 Pro and 18 GB of memory, with release builds. Each row names its date, because later builds can differ.

| What | Result | Date |
|---|---|---|
| Time to the first picture, 450 chats | 0.15 to 0.16 s | 28 December |
| Time until you can type, app opened after a simulated break | 0.21 to 0.28 s | 28 December |
| App opened after a real break of five minutes, one start | You can type after 0.26 s, first picture after 0.34 s | 29 December |
| Time until all add-ons are ready, 450 chats | 1.39 to 1.53 s on a quiet Mac, 1.70 to 1.79 s beside other work | 28 and 29 December |
| Memory 20 s after the start, 450 chats | 126 to 129 MB for the app, 127 to 129 MB for the plugin process | 30 December |
| Memory with an invented 66.8 MB chat open, all processes together, one run each | At most 0.92 GB, before 5.8 GB | 23 December |
| Energy the window process used in a 90 s tour of the app, mean of two runs | 63 J, before 90 J | 23 December |

macOS checks a new build once before it starts. That start took about 5.6 s.

Earlier versions of this page gave targets and early measurements for start time and memory. The numbers here replace them.

## Testing

| Check | Result |
|---|---|
| Tests of the changed Rust packages, 31 December | 4,266 passed, 0 failed, 58 ignored |
| Tests of the packages changed later that day, for computer use and attachments | 3,026 passed, 0 failed, 37 ignored |
| Tests of the packages changed on 1 January, for motion, the model menu and computer use | 3915 passed, 0 failed, 37 ignored |
| Tests of the packages changed later on 1 January, for the sliders, Claude's limits, the phone page, Blender and the browser's annotation toolbar | 3,981 passed, 0 failed, 40 ignored |
| Tests of the packages changed in the evening of 1 January, for voice input, clicks in dialogs, Blender and the browser toolbars | 4,842 passed, 0 failed, 53 ignored |
| Tests of the packages changed on 2 January, for computer use, with those of the Mac driver | 4,821 passed, 0 failed, 52 ignored |
| Tests of GPUI with DSH's changes | 123 passed, 0 failed |
| Plugins | 283 compared with the original, see [Plugins](#plugins) |
| Looks | New screens are looked at in the running app, light and dark, wide and narrow |

GitHub's checks cover the original TypeScript app and run only on pull requests. They don't compile the Rust code, so the Rust results come from my Mac. Commits that go directly to the main branch are tested only there. Two of GitHub's checks have short time limits and sometimes fail on a slow machine.

## What is missing

- **A download.** The old ones were taken down on 28 December, and a new one isn't ready. `install.sh` needs one, so it doesn't work until then.
- **A signed and notarized app.** That needs a paid Apple developer account.
- **Fast starts of a freshly copied app.** macOS can check a copied app again whenever it wasn't used for a few minutes, which adds about a second. My own install script prevents that, but it isn't part of this repository.
- **Speed with thousands of subagents.** They finish, but each report costs more time the more subagents a chat has.
- **A real iPhone.** The certificate setup and WebGPU haven't been tried on one.
- **Real accounts.** Claude's usage bars, its limit message and the sign-in with a Console account were tried with made-up answers.
- **Anthropic's logo.** Claude Agent shows a letter until Anthropic gives written permission.
- **Python.** The original brings its own Python with office libraries. DSH uses the one on your Mac.
- **Hidden browser pages.** Three plugins use them to get past human checks. DSH doesn't offer them, on purpose.
- **Other systems.** Intel Macs, Windows and Linux are untested.

## Next

1. A new download.
2. A Windows version.

## History

| When | What happened |
|---|---|
| 27 November 2026 | The rewrite starts. The original's packages are divided into Rust crates |
| End of November | GPUI draws in a browser through WebAssembly |
| 1 to 9 December | The Mac app gets its sidebar, chat, settings and side panels. JavaScript plugins run |
| 10 to 13 December | Most of the backend that was still JavaScript moves to Rust. Codex and drawing on pictures arrive |
| 14 to 18 December | Computer use with live view, voice input, read-aloud and code review |
| 19 to 21 December | Git changes, worktrees, and an 83 MB chat that opens in 1 to 2 seconds instead of 10 to 16 |
| 22 to 26 December | Plugins are run beside the original and their faults fixed. The browser version catches up with the Mac app. Phones can connect |
| 26 December | The changes of 0.4.0-alpha.2 are taken over |
| 27 December | Claude Agent through your own Claude Code, and subagents for Claude Code in a terminal |
| 28 December | Thousands of subagents in one chat, ultracode, and sign-in with an Anthropic Console account |
| 29 December | The 106 plugins are compared again, also in Safari's engine. Plugins can start helpers that they share. After a search for bugs in the Rust code, 13 faults are fixed. 25 less serious reports are still open |
| 30 December | The original's 0.4.0-rc.2 is taken over, with the exceptions named above. Office files open in a live preview, and tabs can float. Long runs show up to 2,048 rows of steps instead of losing them early. All but two of the open reports are fixed |
| 31 December | The plugins area and the automation page follow the original's 0.4.0-rc.2. Background tasks can use a model of their own. Suggested follow-ups are written the way you type, with any model. The last two open reports are fixed. The bundled JavaScript packages and the model list are those of 0.4.0-rc.2. A long chat's Trajectory opens without a freeze. Computer use can draw with a pen, corrects the strokes while it draws, draws exact shapes, and can use Control Center. In a background window it replaces the text of a field instead of adding to it. Starting a second DSH from a chat can no longer delete attachments |
| 1 January 2027 | A line of thinking turns into the next one instead of being swapped. The model menu stays in place when you change the provider, and the effort slider moves and changes its colour without steps. The sidebar has a light tint in the light theme. The tooltips of the annotation toolbar glide from tool to tool. Computer use no longer refuses to draw because something beside the canvas changed. In the light theme the effort slider shows its whale and its sign clearly, and the controls of the model editor have the original's colours. The tooltip of the annotation toolbar stays on one line, every limit of a Claude plan shows without a refresh, light, dark and system are small drawings of the app, and the phone page explains what Tailscale is. Voice input has a second, much smaller model to choose, Telegram's Tiny ASR, which writes the words while you speak. Computer use clicks and draws in dialogs and in the menus of web pages |
| 2 January 2027 | Computer use needs fewer calls and less time. Steps can wait, decide, repeat and act on every match, and the agent can plan the next call while one runs. Windows are read faster. It chooses in Safari's drop-downs in the background and puts values into the right field of a web page. It reads the desktop, the Dock and, with its own permission, the whole screen. DSH asks before actions that cannot be taken back. Modelling in Blender is now a part of the one computer use skill |

## Build it yourself

You need a Mac with Apple Silicon and macOS 13.5 or later, Rust, Node.js and pnpm.

1. Follow [PACKAGING.md](rust/apps/dsh-gpui-web/tools/PACKAGING.md). It builds the parts and puts together `DSH.app`.
2. To work on the code, read [rust/AGENTS.md](rust/AGENTS.md) first. It lists the build and test commands and the rules for changes.
3. For the browser version alone, see [its README](rust/apps/dsh-gpui-web/README.md).

The `pnpm` commands in the root folder build the original app and not DSH.

## Privacy

- Chats are stored on your Mac. What you send goes to the model provider you chose.
- Product telemetry is off.
- Rating an answer sends that chat's log to DeepSeek, as in the original. If you don't want that, don't use the rating buttons, or set `DSH_TELEMETRY_DISABLED=1` before you start DSH.
- **Upload Session Log when using the official model API** is on in a new profile, as in the original. With DeepSeek's own API it sends the chat's log to DeepSeek. You can switch it off under Settings → General.

## Documentation

- [rust/README.md](rust/README.md): the folders of the Rust code
- [rust/AGENTS.md](rust/AGENTS.md): how to build, test and change it
- [PACKAGING.md](rust/apps/dsh-gpui-web/tools/PACKAGING.md): how to put the Mac app together
- [Computer use](rust/computer-use/README.md): the helper and its permissions
- [Architecture of the original](docs/architecture.md): how the TypeScript app and its plugins work

## License and credits

[MIT](LICENSE). Third-party parts and their licenses are listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

DeepSeek Harness is made by [DeepSeek](https://deepseek.com) and built on [Cordis](https://github.com/cordiverse/cordis). GPUI comes from [Zed](https://github.com/zed-industries/zed). DSH is an independent project. Neither DeepSeek nor Anthropic made or approved it.
