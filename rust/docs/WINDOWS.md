# DSH on Windows

The goal is a native GPUI desktop app for Windows 10 and 11 on x64, with the Mac app's behavior and appearance, the same Node plugins, and a per-user installer. Finish and verify each step in order. Deliver topic commits on `windows/port` as a local Git bundle based on `plugins/full`.

## Step 1 · Compile on Windows x64

The port starts at the supplied `plugins/full` snapshot (`2d190181`). The check target is `x86_64-pc-windows-msvc`. No dependency versions are changed.

Run the check from `rust/`.

```powershell
cargo check --locked -p dsh-native
```

The first offline check found `regex 1.11.2` in the index cache while the lockfile requires `1.13.2`. The first online check failed to resolve `index.crates.io` inside the sandbox. An approved online retry fetched the locked crates and reached compilation. The first Rust error was in native command cancellation. Tokio requires a mutable `Child` for `start_kill`. The Unix implementation still sends `SIGTERM`.

The JSONL store and session list index use one Win32 file identity implementation for reads, publication checks, migration verification and cache validation. Windows session write leases use the existing named semaphore, and new logs and migration successors use the existing write-through rename with exclusive destination creation. The Windows paths compile without nightly Rust metadata extensions.

### Verification

- The test machine used Windows build `26300`, Rust `1.99.0` and MSVC x64.
- `cargo check --locked -p dsh-native` passed with Cargo offline after the locked dependencies were cached. The final incremental check took 1 minute 53 seconds.
- `cargo test --locked --offline -p dsh-session-session-persistence-jsonl -p dsh-util-native-command --lib` passed 53 JSONL tests and 15 native-command tests. The fixtures used temporary data.
- `cargo test --locked --offline -p dsh-experimental-codex-subscription --lib subtasks::tests` passed 3 tests, including the Windows refusal before CLI preparation or installation.
- `cargo test --locked --offline -p dsh-host --lib control::tests` passed 5 control protocol tests.
- `cargo build --locked -p dsh-native` passed with Cargo offline in 16 minutes 41 seconds. Running the Windows executable printed `dsh-native: desktop startup is not available on Windows yet` and returned exit code `1`.
- The graphical startup, profile boot, chat, plugin and installer paths still require Windows integration and real application tests.

### Temporary Windows stubs at step 1

| Area | Behavior at the compile milestone | Where to replace it |
| --- | --- | --- |
| Native startup | `dsh-native` writes `desktop startup is not available on Windows yet` to stderr and exits with code 1 before opening a profile. | `apps/dsh-native/src/main.rs`. Wire the first window in step 2 and the normal desktop launch in step 3. |
| Desktop Host entry point | `dsh desktop-host` reports that the control channel is unavailable. The embedded Unix launcher is excluded from the Windows executable. | `apps/dsh/src/desktop_windows.rs`, `apps/dsh-gpui/src/launch.rs`. Add the same-user named-pipe transport in step 3. |
| Host supervision and instance ownership | Control-socket reading is Unix-only. The existing process backend returns a spawn error on Windows. Single-instance ownership is Unix-only. | `crates/host/src/supervisor.rs`, `crates/host/src/instance.rs`. Add Job Object cleanup, a named mutex, and activation forwarding in step 3. |
| Plugin pages | The mount entry point logs `plugin pages are not available on Windows yet` once. No page or bridge session is created. This also covers the original full-page client hosted in the native window. | `apps/dsh-gpui-web/src/platform/plugin_bridge.rs`, `plugin_frame_windows.rs`. Replace with a WebView2 carrier in step 5. |
| Codex subscription subtasks | Runtime installation and launch are unavailable. Preparation fails before a CLI probe or account lookup. | `crates/experimental/codex-subscription/src/subtasks.rs`. Restore when Windows process-tree supervision is available. |
| Agent terminal projection | The Windows Host skips the macOS terminal projection registration and reports it as unavailable. | `apps/web/src/backend.rs`. Wire the Windows terminal and verify shell behavior in step 4. |

### Existing platform gaps

These limitations were also present at the compile milestone.

| Area | Missing Windows behavior |
| --- | --- |
| Rendering and text | `gpui_platform::install` has no Windows factory. The vendored Win32 backend is compiled as a dependency and still has its DirectX 11 renderer. The first window needs the shared wgpu renderer on DirectX 12, system font enumeration and the DPI text comparison. |
| Embedded browser and HTML previews | The native WebKit carriers are macOS-only. Windows needs WebView2. |
| Voice and system images | Voice selects `voice_none.rs`. The system image decoder returns `None`. |
| Desktop integration | The native platform lacks Windows reduced-motion and forced-colors settings, macOS-style background window handling and system edit dispatch. The Windows desktop interactions in step 6 require runtime checks. |
| Shell startup and profile | The desktop login-shell code has no Windows account-shell lookup. Windows still needs registry-derived PATH handling, PowerShell and Git Bash selection, and a profile rooted at `%APPDATA%\DeepSeek Harness GPUI`. |
| Computer use and Live View | The Windows helper supports background input and stills. Foreground gestures, manual takeover, the global stop key, window parking and application icons are unavailable. |
| Runtime and installer | Windows Node add-ons, the per-user installer and WebView2 detection, Windows-protected credential storage, and the test-model launch flow still need Windows integration and validation. |

## Step 2 · Native first window

`dsh-native --window-preview` opens the shared DSH first-run screen in a native Win32 window. `--light` and `--dark` select the preview appearance for this process. Preview preferences go to `%APPDATA%\DeepSeek Harness GPUI\window-preview`.

The Windows backend in `vendor/gpui_platform/src/windows/` uses GPUI's Win32 window and input code and DSH's existing wgpu renderer with DirectX 12. Shared text uses the browser's Rust shaper and rasterizer with installed Windows fonts. `DSH_SHARED_TEXT=0` selects DirectWrite for comparison while the window continues to present through DX12. The lockfile ties `gpu-allocator 0.28.0` to the same `windows 0.62.2` bindings as wgpu; binding version `0.54.0` produced mismatched Direct3D 12 types.

### Windows evidence

- The locked Windows x64 check and build passed. Live preview runs reported `Dx12 Intel(R) UHD Graphics (Bgra8Unorm)` and window scale `1`.
- GPUI captured the first 1280 × 820 client frame in light and dark with shared text, and in light with DirectWrite. Shared text and DirectWrite had comparable layout and legibility at 100% in these captures. Shared text remains the preview default pending the 150% and 200% comparison.
- One light, one dark, and one DirectWrite preview run presented their first frame after 7,053 ms, 2,854 ms, and 3,668 ms respectively. These individual debug runs include shader initialization and do not establish launch-time parity.
- `cargo test --locked -p gpui_platform --lib` passed 13 tests, including DX12 readback of blur, glyphs, paths, and underlines. The system-font raster test exercised 100%, 150%, and 200% glyph scales. The Win32 clipboard smoke test requires an isolated desktop session and is ignored by default.
- The live app replay in `apps/dsh-gpui-web/tools/scenarios/windows-first-window.json` inserted a 24-line draft in an isolated preview profile. A scroll changed the first visible line from 11 to 01, and the presentation trace recorded the next frame 14 ms after dispatch. The rendered More menu produced a blurred level-3 backdrop in the DX12 log. These checks exercised GPUI's window-local event path.
- The archive's older Mac home capture is `apps/dsh-gpui-web/docs/architecture/visual-delta-audit/native-cs-home.png`. It shows the same sidebar, hero and composer regions. Its version, viewport and initialized workspace differ from the disconnected first-run preview.

Run the replay from `rust/` on a display large enough for a 1280 × 820 preview.

```powershell
$env:DSH_NATIVE_REPLAY = (Resolve-Path 'apps/dsh-gpui-web/tools/scenarios/windows-first-window.json').Path
$env:DSH_NATIVE_FRAME_DIR = Join-Path $env:TEMP 'dsh-windows-first-window'
$env:DSH_REPLAY_AT_ONCE = '1'
cargo run --locked -p dsh-native -- --window-preview --light
```

The archived Mac capture is the current comparison reference. Live 150% and 200% Windows typography comparisons and native mouse-wheel input are pending. The local desktop automation did not have access to Display Settings or the DSH test window.

## Step 3 · Host and profile

Run the Windows build with the sibling `dsh.exe` and the Windows Node plugin runtime. Development can point `DSH_DESKTOP_RUNTIME_DIR` at a directory containing the installed Node packages and set `DSH_NODE_EXECUTABLE` to the intended Node binary. The normal Windows launch creates its profile, session state and preferences under `%APPDATA%\DeepSeek Harness GPUI`. Telemetry is disabled at launch. Managed credential documents use the current user's DPAPI keys and a separate `.dpapi` extension.

The native shell starts the console-free Host over a local named pipe restricted to the current user. Both ends check the peer PID before exchanging desktop credentials. The Host joins a kill-on-close Job Object before profile startup. A per-profile mutex keeps one owner, and a second launch asks that owner to show its window.

- An isolated launch with an empty runtime verified that `dsh-native.exe` started `dsh.exe`, completed the control authentication, received the loopback Host origin, and presented the GPUI window. The Host then exited during profile boot.
- A second isolated launch against the same profile exited with the first shell still running.
- The Windows DPAPI test encrypted and read back a fixture document and rejected plaintext as a protected document.
- The Windows Host tests confirmed activation delivery to the first owner and Job Object cleanup of a child and its descendant.
- The package runtime was installed locally from the locked dependency tree and exercised with Node 22.22.0. The worker started after its ESM loader argument was converted to a file URL. CommonJS resolution includes the packaged modules, and the Windows Host takes Agent presets from the installed web bundle.
- In the native Windows window, the stock Standard preset sent a message to a localhost DeepSeek Messages mock and rendered its streamed reply. The UI reported completion in 2 seconds. The first frame and the authenticated Host origin arrived after 4.47 seconds and 2.02 seconds in that debug run.
- The normal Quit action removed the observed app, Host and Node worker. Restarting with the same isolated profile reopened the persisted transcript without another model request.
- The Windows Host uses bundled IANA data for client time zones and recurrence. The machine's `Asia/Calcutta` passed prompt admission. The time suite passed 36 of 37 cases. The bundled database returned a different October 2026 Casablanca offset from the stored oracle fixture.
- The model test used a Git workspace. A non-Git test workspace reached session creation, then failed when the instructions plugin probed the missing `C:\.git` marker.

## Step 4 · Windows tools

Build `windows-acl-runner.exe` with `cargo build --locked -p dsh-sandbox-sandbox-windows-acl --bin windows-acl-runner` and keep it beside `dsh.exe`. The native desktop Host uses it for the restricted process. The Host owns the write grants for approved workspace and temporary directories.

The desktop Host adds the Windows machine and user PATH entries. The Windows terminal uses the existing PowerShell resolver, and requests for Bash prefer Git for Windows when installed. Plugin package commands can resolve executable and Windows command shims. Worker plugins cannot answer desktop approval requests or change the desktop approval policy.

- A standalone runner test used a PowerShell child in an isolated Git workspace. Its write inside the workspace succeeded, its write to a sibling directory failed, and the sibling file was absent.
- The first in-app shell attempt refused every command because the grant backend was missing from the Host. The next attempt found a bare `pwsh` in the restricted runner's command on a machine with Windows PowerShell 5.1. The Windows desktop now connects the native grant implementation and resolves PowerShell before wrapping the command.
- In the native window, the localhost model fixture called the file writer, searched the resulting file using the grep tool, and wrote a separate file through restricted PowerShell. Its PowerShell write to a sibling directory reported the expected permission refusal with exit code 4. The outside file was absent.
- The Windows x64 locked check and the Host and ACL runner builds passed. The interactive terminal and approval-card checks are separate from the agent tool results.

### Windows terminal and long paths

Ctrl+Backquote opened the PowerShell tab on an existing session. On
Windows build 26300 the child stayed idle and the tab was blank. A
standalone ConPTY fixture received just the four-byte cursor position
request. Answering it with row 1, column 1 let the fixture start. The
Windows reader now handles this initial request across split reads and
forwards ordinary output unchanged. The regression check covers ordinary
text, another escape sequence and an incomplete prefix.

In a new isolated profile, the test model wrote and searched a file
whose full path was 333 characters long. The file contained the expected
25 bytes. The restricted PowerShell process wrote a separate marker in
the default workspace. Its sibling write was refused with exit code 4.
The test verified the contents of the marker and the absence of the
outside file. An earlier attempt used the GPUI data root as the working
directory. The sandbox refused that write too.

## Step 5 · Plugin surfaces and Browser

The native window hosts WebView2 child surfaces. The original client runs through the existing plugin-runtime and surface pages. The authenticated plugin client, Browser pane, and HTML preview use separate WebView2 data directories below the GPUI profile. The plugin channel accepts messages from the exact Host origin and runtime document. The browser profile has no desktop credential. A preview authenticates its specific Host route and uses that route's sandboxed document.

The web build and GPUI plugin build produce distinct assets. Build `apps/web` and its `vite.gpui-bridge.config.ts` target using the existing workspace packaging instructions. Copy the web distribution to `web-dist` beside `dsh.exe`, then copy the contents of `dist-gpui-bridge` to `web-dist/gpui`. `DSH_WEB_DIST` can point a development run at the assembled directory. Serving the published web distribution alone leaves the plugin runtime document absent.

- The Windows x64 locked check and native build passed with the WebView2 COM bindings. The live app used the installed Evergreen runtime. The unauthenticated route check returned HTTP 401 for the plugin and static-preview documents, and HTTP 200 for the compiled plugin JavaScript.
- An isolated Windows run received HTTP 200 in WebView2 for the authenticated plugin document. The genuine full client reported usable after 12,902 ms on screen, then took over the native window. The mode was selected using `DSH_NATIVE_PLUGIN_CLIENT=full`.
- Ctrl+T opened the native Browser tab. Its localhost fixture requested an image referenced in the served HTML, confirming that the embedded page loaded and parsed the document. Replay shots export a separate capture of visible WebView2 content.
- I opened the fixture workspace's HTML file from the Files panel and captured its rendered text through WebView2. The original full page capture shows its first-run Preview Notice inside the WebView2 surface.

### Bundled plugin comparison

On Windows, I ran the published `@deepseek-ai/dsh-web-frontend` 0.2.3-alpha.2 entry page and the full client in the GPUI plugin runtime against two isolated desktop profiles with the same local test provider. A test script in disposable copies of the distributions operated the original client controls and collected the resulting labels and checks on loopback. Both runs completed all 13 checks. The Windows Host and original client were live in both cases. The reference was the published frontend, without a separate Electron process.

Each row below covers an installed `@deepseek-ai/dsh-client-ui-` plugin. The same result appeared in both runs.

| Package suffix | Observed behavior |
| --- | --- |
| `session` | New Session returned to the composer with the preset control. |
| `sidebar` | Collapse sidebar changed to Open sidebar. Reopening restored the original control. |
| `model-selection` | The model menu showed DeepSeek-V4.1-Flash and High effort. |
| `permission-presets` | The access menu listed Read Only, Workspace Write and Full access. The test left the policy at Workspace Write. |
| `commands` | The composer actions offered File, Goal and Plan. |
| `settings-general` | The account menu opened Settings. General offered Light, Dark and System. |
| `settings-models` | Models exposed Add model provider. The first-run Preview Notice could be dismissed in the test profile. |
| `agent-preset` | Agent presets opened with the stock presets available. |
| `shortcuts` | Edit shortcuts exposed the New Session binding. |
| `plugin-manager` | Plugins opened the page containing About plugins. |
| `schedule` | Automation tasks showed the Paused filter and New automation task. |

These are checks of the bundled client plugins. The third-party marketplace matrix, Electron-specific integration and background overlays remain unverified. The native Browser and HTML preview were tested separately. The Windows Browser carrier currently suppresses popup windows and lacks the macOS annotator.

## Step 6 · Desktop behavior

The Windows window uses a system caption. The transparent frame left all three caption controls absent in the initial GPUI window. The ordinary Windows frame lets the system handle the buttons, hit testing and maximize hover. The macOS and browser frames keep their existing settings.

The main window registers the supplied Windows tray icon. Closing it hides the window while the tray is available. Open, a second launch, and notification clicks use the same activation path. Quit and Ctrl+Q end the desktop session. If the tray cannot be registered the window can close normally. The app refreshes its windows after a power resume and reads the system animation and contrast settings. The new native file dialogs select filesystem paths and release the Shell's allocated strings. Maximized DPI changes now use the client rectangle for drawing.

- In an isolated Windows launch, the Shell accepted the tray icon. Ctrl+Alt+Comma opened General settings, Ctrl+T opened Browser, Ctrl+Alt+P opened Files, and Ctrl+Q ended the app and Host. The native clipboard was not used in these checks.
- The window-local replay inserted Chinese and Japanese text into the composer and dropped a file named `测试 日本語.txt`. The native frame showed the text and the file reference together. This exercised the GPUI input and drop handlers. Live IME candidates and drag from Explorer need an interactive desktop check.
- The locked Windows x64 check passed. The system's snap flyout, tray menu, notification delivery, picker dialogs, sleep and wake, and a mixed-scale monitor transition still need live verification. The current display reported scale 1. The 150% and 200% comparisons and hardware mouse wheel remain deferred.

The installed app registered its tray icon. A second launch against its
isolated profile returned 0 while the first process retained its window
handle. Ctrl+Q closed the owner. One active monitor was available. This
check covered ownership and activation delivery. Foreground restoration
and the snap flyout require observation on an interactive desktop.

## Step 7 · Computer use

The separate helper workspace now includes trycua's Windows platform at
`cua-driver-rs-v0.81.1` (`feb50f0db82006a4253d083696acafbe4ed3af5b`).
The native Host registers the Windows provider under the existing bundle
name. The Windows Web composition selects its own provider rows. The
profile loader migrates the old optional bundle to the `ui-cua` setting.
Existing profiles retain their choices. The Host checks the
interactive desktop and asks for application access before the first read.
Windows input is restricted to background delivery with a process and
window ID. DSH's own windows are excluded. Live View uses the owner-only
follow stream and a separate, capture-only request for the selected window.

- Built the Windows helper and desktop with the locked dependency sets.
  A disposable Windows Forms fixture returned seven accessibility elements
  and a 10,226-byte PNG. The fixture confirmed that it was in the background
  and received the test text. The independent preview request returned a
  440 × 220 PNG without walking the accessibility tree. The saved tree omits
  transient element and capture identifiers.
- The Windows driver returns PNGs and rejects a JPEG format argument.
  The helper now translates the shared capture request accordingly.
  The approval panel reads the actual Windows session and capture status.
- The native provider suite passed 137 tests with one ignored. It checks
  that manual control belongs to the viewer who took over, excludes
  agent actions while paused and requires a fresh read after Resume.
- The optimized desktop registered eight computer-use tools with the
  test model. The application approval card named the isolated test
  executable. A session-only grant through the desktop UI returned both
  the fixture's accessibility text and an image to the test model. The
  eye button opened the same fixture inside the native chat. These checks
  used the optimized desktop and the development build of the helper.

The optimized Windows helper also passed the native chat test using the
background Windows Forms fixture. The desktop showed the application
approval card. The session-only grant returned the fixture's accessibility
text and an image to the test model. Live View displayed the fixture.

### Windows Computer Use controls

The desktop uses its embedded `ui-cua` row for the Computer Use switch.
Switching it off disables the Windows provider and the registry. A new
session in the reopened test profile offered zero computer-use tools
with the switch off and all eight after switching it back on.

The toolbar follows the Host's manual-control capability. Take Over
pauses the agent at an action boundary. The Windows helper checks the
process, window and preview dimensions and uses the preview session to
map the click to bitmap pixels. Resume returns control to the agent.
The release helper delivered a click and text to a disposable background
window and rejected a different window ID and an ordinary tool request
using reserved Live View arguments. Foreground gestures, raw input
streaming, window parking and the global stop key remain unavailable.

The first replay timed out during concurrent builds. The Host finished
plugin activation after the replay deadline. Running the release checks
separately from compilation completed the startup and replay using the
existing deadline.

In the optimized desktop, the test model opened the background fixture
in Live View. Take Over displayed Resume, and a click followed by typing
changed the fixture's text from `Sample only` to `Sample onlyXY`.
Resume restored Take Over. The fixture recorded the change independently
of the preview. The installed desktop, Host and helper were then updated
from the verified binaries and DSH restarted from its Start menu shortcut.

## Step 8 · Per-user setup

The Windows setup script is in `apps/dsh-gpui-web/tools/windows`. It uses
NSIS 3.13, Windows SDK redistributables, the x64 Node runtime, packaged
plugins and the two web builds. The desktop looks for its packaged Node
executable beside the Host. The Windows native application uses the GUI
subsystem. New native profiles use the GPUI data directory for the default
workspace, keeping the default path separate from the original application.
Existing workspace records are retained.

Setup checks the Evergreen WebView2 version in the documented machine and
user registry locations. The default directory is
`%LOCALAPPDATA%\Programs\DeepSeek Harness GPUI`. Setup requests no elevation.
The Start menu shortcut and uninstall registration are per-user. Setup
refuses to overwrite an existing installation. Uninstall asks before
deleting profile data and keeps it by default, including in silent mode.

The isolated installer test used a disposable payload and skipped shortcut
and registry registration. Setup and silent removal both exited with code 0.
The program directory was removed and the fixture data survived. The build
supports signing via a certificate store thumbprint. Without a certificate
Windows may show a SmartScreen warning.

The full isolated test installer used the development binaries and the
production package tree. Its 290,215,862-byte setup program exited with
code 0. The installed application opened the test project using its
sibling Node runtime and web assets without a development runtime override.
The test quit the desktop and ran silent uninstall. Removal returned 0,
the application directory disappeared and the profile survived. This
test used a disposable installation root and skipped real user registration.
The production package uses the optimized binaries. The installer includes
Node 22.22.0, the published 0.2.3-alpha.2 runtime and the GPUI bridge
compiled from the archive. The Windows package tree includes native
bindings for node-pty, sharp, koffi, sherpa-onnx, LibreOffice and
node-addon-require-builtin. The published node-addon-system 0.1.2 offers
POSIX flock and Linux Landlock. Windows uses its native mutex and ACL runner.

The original optimized setup was tested at its normal per-user location
with no previous installation or GPUI profile present. Setup returned 0.
The four installed executables matched the staged SHA-256 hashes. The
Start menu shortcut targeted the installed native executable, and the
uninstall entry pointed at its directory. The installed app started its
sibling Host, Node and plugins, streamed a localhost reply, and reopened
the saved chat. The test used a separate APPDATA directory. Silent
uninstall returned 0 and removed the installation directory, shortcut
and registry entry. The isolated test data survived.

## Step 9 · Performance

These Windows x64 measurements used the release profile, a 1280 × 820
native window at 100% scaling, the same local Git fixture, and a loopback
test model. The first run in the table used an existing test profile.
The next run reopened it. Each row represents a single run. The setup
compiler and the disposable installation were active during some samples.
These are warm-cache diagnostics, with no cold-machine or antivirus reset.

| Run | First presented frame | Reconciled sidebar | Working set | CPU at rest |
| --- | ---: | ---: | ---: | ---: |
| Before repaint change | 5.386 s | 46.276 s | 678.62 MiB | 3.86% |
| Reopen before change | 3.771 s | 16.936 s | 684.62 MiB | 10.26% |
| Reopen with quiet windows | 3.522 s | 12.888 s | 686.05 MiB | 0.25% |

The idle measurement starts 72 seconds after the ready screenshot and
covers about 25 seconds. It adds the native desktop, Host and Node working
sets and divides their CPU time by elapsed time, with 100% meaning one
logical CPU. Shared pages can count more than once. The initial 12-second
sample taken during background startup showed 145% and was excluded.

The Win32 display thread previously invalidated every window every refresh
even when GPUI was quiet. It now skips resting windows. GPUI wakes the
window on new work and requests a paint immediately. The improved sample
had one idle draw. Streaming and scrolling still woke the window.

| Replay | Before | Quiet windows |
| --- | ---: | ---: |
| Streaming draw and submission p50 / p95 | 1.40 / 1.88 ms | 0.97 / 1.42 ms |
| Streaming draw interval p50 / p95 | 14.85 / 21.72 ms | 13.95 / 21.07 ms |
| Scroll draw and submission p50 / p95 | 1.83 / 2.52 ms | 1.35 / 1.99 ms |
| Scroll input to presentation p50 / p95 | 13 / 19 ms | 8 / 14 ms |

The replay streamed 140 paragraphs, then dispatched 60 scroll events
with 35 ms waits. All 60 were presented. The scroll interval includes
the scripted wait. Timing covers CPU-side submission, not GPU completion.
Streaming intervals include quiet gaps and diagnostic screenshot captures.
The updated run recorded 1,083 draws in the streaming interval. Its
longest inter-draw gap was 1.54 seconds.

The archived Mac startup handover reports 179.09 / 184.41 ms median/p90
to first frame and 1,295.91 / 1,404.66 ms to shell in the instrumented
warm cohort. The Mac frame median/p95 was 16.58 / 19.66 ms. Windows
startup remains substantially slower. On the updated Windows run,
3.13 seconds elapsed between requesting the window and entering the
root view. The archived Mac marketplace report's 352.9 MiB figure
measures Settings with an embedded Host and a missing plugin runtime.
The Windows run uses a separate Host and a working plugin runtime.
The two memory readings cover different workloads. The archived reference
does not provide a matching idle CPU sample.

### First-use workspace

The test model initially failed in a new workspace without a Git marker.
Node 22.22.0 returned EISDIR for the verbatim drive root during a plugin's
upward search. The Node session mirror now uses ordinary drive paths for
normal Windows directories, preserving special names and UNC paths. A
test of the updated worker in an isolated cache streamed the expected reply.
The rebuilt release also passed with a new, empty profile. Its default
workspace was inside the GPUI data folder and had no Git marker. The test
model streamed its reply in two seconds. After Quit and a second launch,
opening the saved session showed the same reply. The desktop and Host
processes exited after the second Quit.

### Windows launch follow-up

The first per-user test used the original optimized installer. A fresh
profile took 3.020 seconds to present the first frame and 61.264 seconds
to reconcile the sidebar with the backend. Two warm starts took 2.893
and 2.864 seconds for the first frame, and 10.587 and 9.540 seconds for
the sidebar. Those measurements include the actual plugin runtime.

Windows DX12 now creates the fourteen render pipelines concurrently.
The new launch trace marks adapter selection, device creation, surface
configuration, scene setup and Host activation. The Windows renderer
suite passed 13 tests with one ignored. Both light and dark previews
rendered on the revised application.

Three alternating runs used the same profile, Host executable, runtime
and DXC libraries. The Host rebuild was running in the background.
Times in milliseconds are measured from process start except for the
scene interval, which covers scene construction through renderer readiness.

| Renderer | First frame | Scene interval | Live sidebar |
| --- | ---: | ---: | ---: |
| Sequential, median | 2,991 | 732 | 12,689 |
| Concurrent, median | 2,284 | 348 | 11,199 |

The median first frame arrived 707 ms sooner. The three individual
pairs were 3,663 / 2,304 ms, 2,991 / 2,284 ms and 2,846 / 2,273 ms.
Adapter selection still takes a substantial part of startup.

The control channel previously changed the cache key each time the shell
created a new named pipe or had a new process ID. The Windows profile
fingerprint now excludes those two process-specific variables. It still
includes the runtime directory, profile configuration and plugin inputs.
This allows the early session list to reuse a verified index while the
Host starts the plugins.

The Host regression test passed. The first run of the new binary
rebuilt its index and showed the sidebar at 11.788 seconds. Three
reopens kept the same fingerprint and showed the reconciled sidebar
within 1 ms of the first frame. Their first-frame times were 9.906,
4.918 and 2.510 seconds during compilation. Plugin activation finished
at 31.214, 21.366 and 9.394 seconds respectively. A subsequent terminal
launch after compilation presented the first frame at 2.088 seconds and
the sidebar at 2.089 seconds. Plugins finished at 9.510 seconds.
Opening the PowerShell pane displayed the prompt for the isolated
default workspace. The prompt included the Windows extended path prefix.

The earlier sidebar allows a user to inspect saved chats while the
worker starts. A new model request still needs the active runtime.
The initial profile launch includes plugin discovery and cache creation.

### Revised installer

The release binaries were built with locked, offline Cargo dependencies.
The Windows test build exposed three Unix-only symlink calls in the
desktop-file tests. The tests now use the Windows file and directory
link APIs and a platform-native absolute path. The locked offline check
for the native app, Host and web backend, including test targets, passed.
The symlink cases require permission to create symbolic links to run.

The rebuilt x64 installer is 270,566,275 bytes. All four staged
executables matched the release binaries. The unsigned setup has SHA-256
`7110EC402365B095A1364B272C2B164C9031266C9F411085B3E911A6146B394B`.
Windows may display a SmartScreen warning.

The revised setup returned 0 at its normal per-user location. The
shortcut and uninstall entry pointed to the correct installation.
Installed SHA-256 values matched the staged executables, Node, DXC,
DXIL, the web entry page and the DSH package manifest. The application
used its installed runtime and an isolated APPDATA directory. The
localhost test model streamed a reply, and Quit followed by reopening
restored the transcript. The PowerShell pane displayed its prompt.

The following times are milliseconds after process start. The backend
column records the authenticated Host listener. The sidebar column
records a presented frame containing a reconciled session list. Plugin
activation is a separate milestone.

| Installed launch | First frame | Backend | Sidebar | Plugins ready |
| --- | ---: | ---: | ---: | ---: |
| Fresh profile | 2,917 | 789 | 61,538 | 59,326 |
| First reopen after chat | 1,851 | 209 | 9,011 | 8,924 |
| Warm 1 | 1,927 | 219 | 1,928 | 8,654 |
| Warm 2 | 2,002 | 222 | 2,003 | 8,664 |
| Warm 3 | 1,659 | 203 | 1,659 | 8,346 |

The warm median was 1.927 seconds to the first frame and 1.928 seconds
to the sidebar. The first reopen still waited for plugin startup. On
the three subsequent launches, the verified list appeared with the
first frame. First-use startup remains slow. On the fresh profile,
13.811 seconds elapsed before plugin activation began and another
45.515 seconds elapsed before it finished. This machine still takes
longer than the archived Mac reference.

The installed computer-use helper returned both accessibility text and
the image of the background test window after a session-only grant.
Live View showed that window. The installed GPUI input and drop handlers
displayed Chinese and Japanese text and a file with a multilingual
name. Light and dark previews matched the pre-install PNGs byte for
byte. Each of the eight application runs exited with code 0.

The archived Mac reference remains the comparison point. The 150% and
200% display comparisons and physical mouse wheel are deferred. The
machine had one active display and desktop automation lacked access to
the test window. Live IME composition, dragging from Explorer, native
picker interactions, the snap flyout, tray menu, notification delivery,
mixed-scale monitor moves and a system sleep/wake cycle remain unverified.

The revised uninstaller returned 0. The per-user application directory,
shortcut and uninstall registry entry were gone. Both isolated session
logs retained their pre-uninstall hashes. The test installation was
removed and the isolated profile remains in the local test workspace.

### Per-user installation

The same verified setup was subsequently installed for the current Windows
user and left installed. Setup returned 0. The Start menu shortcut
**DeepSeek Harness GPUI** points to the installed native executable.
The per-user uninstall entry reports version 0.3.0-rc.4.

The full SHA-256 comparison matched all 115,402 packaged files against
the local build. This includes 9 top-level files, 115,067 runtime files
and 326 web assets. The two Windows Host tests for single-instance
activation and process cleanup passed again.

The desktop automation service timed out during application discovery
on three attempts, including one after restarting its session. The live
desktop checks listed above remain open. The machine reported one
active display. The earlier chat tests used isolated profiles.

### Live desktop checks on the installed app

The Start menu shortcut opened the installed app on the default workspace.
Window discovery succeeded on this run. The system caption buttons
maximized, restored and minimized the window. Reactivating it restored
the original size. The File action opened the Windows Open dialog.
Escape dismissed it and returned to an empty composer.

Closing the window hid it while the app, Host and Node continued
running. Opening the shortcut again restored the same process and
window. The app was left open on the new-session screen.

The desktop tool rejected a drag beyond the window boundary and does
not provide a hover action. The snap layout flyout and drag from
Explorer remain unverified. The notification area was unavailable as
a target, so the tray menu and notification delivery remain open.
Windows reported one active monitor and English (India) and English
(United States) input layouts. Live Chinese and Japanese IME composition,
a mixed-scale monitor move and a system sleep/wake cycle remain open.

The environment blocked the separate test-profile launch. The native
filename field showed a caret while accessibility reported focus in
Search. The dialog was cancelled without entering text or selecting a
file. The earlier mixed-language and file-drop results used the GPUI
replay. The 150% and 200% comparisons and physical mouse wheel remain
deferred.
