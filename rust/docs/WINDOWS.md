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

### Temporary Windows stubs

| Area | Current Windows behavior | Where to replace it |
| --- | --- | --- |
| Native startup | `dsh-native` writes `desktop startup is not available on Windows yet` to stderr and exits with code 1 before opening a profile. | `apps/dsh-native/src/main.rs`. Wire the first window in step 2 and the normal desktop launch in step 3. |
| Desktop Host entry point | `dsh desktop-host` reports that the control channel is unavailable. The embedded Unix launcher is excluded from the Windows executable. | `apps/dsh/src/desktop_windows.rs`, `apps/dsh-gpui/src/launch.rs`. Add the same-user named-pipe transport in step 3. |
| Host supervision and instance ownership | Control-socket reading is Unix-only. The existing process backend returns a spawn error on Windows. Single-instance ownership is Unix-only. | `crates/host/src/supervisor.rs`, `crates/host/src/instance.rs`. Add Job Object cleanup, a named mutex, and activation forwarding in step 3. |
| Plugin pages | The mount entry point logs `plugin pages are not available on Windows yet` once. No page or bridge session is created. This also covers the original full-page client hosted in the native window. | `apps/dsh-gpui-web/src/platform/plugin_bridge.rs`, `plugin_frame_windows.rs`. Replace with a WebView2 carrier in step 5. |
| Codex subscription subtasks | Runtime installation and launch are unavailable. Preparation fails before a CLI probe or account lookup. | `crates/experimental/codex-subscription/src/subtasks.rs`. Restore when Windows process-tree supervision is available. |
| Agent terminal projection | The Windows Host skips the macOS terminal projection registration and reports it as unavailable. | `apps/web/src/backend.rs`. Wire the Windows terminal and verify shell behavior in step 4. |
| Computer-use access RPCs | After the existing ownership check, the native access endpoints return `Computer use is not available on Windows yet`. | `apps/web/src/backend/cua_access.rs`. Add the supported Windows provider in step 7. |

### Existing platform gaps

These limitations also apply to the Windows build. They are outside the temporary adapters above.

| Area | Missing Windows behavior |
| --- | --- |
| Rendering and text | `gpui_platform::install` has no Windows factory. The vendored Win32 backend is compiled as a dependency and still has its DirectX 11 renderer. The first window needs the shared wgpu renderer on DirectX 12, system font enumeration and the DPI text comparison. |
| Embedded browser and HTML previews | The native WebKit carriers are macOS-only. Windows needs WebView2. |
| Voice and system images | Voice selects `voice_none.rs`. The system image decoder returns `None`. |
| Desktop integration | The native platform lacks Windows reduced-motion and forced-colors settings, macOS-style background window handling and system edit dispatch. The Windows desktop interactions in step 6 require runtime checks. |
| Shell startup and profile | The desktop login-shell code has no Windows account-shell lookup. Windows still needs registry-derived PATH handling, PowerShell and Git Bash selection, and a profile rooted at `%APPDATA%\DeepSeek Harness GPUI`. |
| Computer use and Live View | The trycua helper workspace lacks `platform-windows`. The macOS capture bridge and stop key are unavailable. |
| Runtime and installer | Windows Node add-ons, the per-user installer and WebView2 detection, Windows-protected credential storage, and the test-model launch flow still need Windows integration and validation. |
