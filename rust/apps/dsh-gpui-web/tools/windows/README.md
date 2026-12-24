# Windows x64 packaging

Use the Windows SDK, NSIS 3.13 and a prepared, locked runtime. Build from
the repository root on Windows. Use the same package versions for the web
client, plugin bridge and Node runtime. See the web asset instructions in
[PACKAGING.md](../PACKAGING.md).

```powershell
$target = Join-Path (Get-Location) 'windows-build'
cargo build --release --locked --manifest-path rust/Cargo.toml --target-dir $target `
  -p dsh -p dsh-native -p dsh-sandbox-sandbox-windows-acl `
  --bin dsh-native --bin dsh --bin windows-acl-runner
cargo build --release --locked --manifest-path rust/computer-use/Cargo.toml `
  --target-dir $target -p dsh-computer-use
& ./rust/apps/dsh-gpui-web/tools/windows/package.ps1 `
  -Binaries "$target/release" -Runtime $runtime -Node $nodeExe `
  -WebDist $webDist -Output "$target/DSH-Setup-x64.exe"
```

The runtime root contains the installed Windows x64 packages under
`node_modules`. Supply the full path to `node.exe` and the assembled web
distribution containing `index.html` and `gpui/plugin-runtime.html`.
The SDK redistributable directory supplies DXC and DXIL. Use `-Redist` or
`-Compiler` for a different SDK or NSIS location. The build keeps a staging
directory alongside the generated setup program for inspection. Use a fresh
output path. Keep the stage free of test profiles and application credentials.

The installer checks both Evergreen registry locations and stops if the
runtime is missing. It installs for the current user under
`%LOCALAPPDATA%\Programs\DeepSeek Harness GPUI`. Use Quit before uninstalling.
The default and silent uninstall preserve the separate GPUI profile.
For an upgrade, uninstall the prior version while keeping that profile.
Use `-TestRoot` only to build a disposable setup without shortcuts or registry
registration. Set the test app's `APPDATA` separately when launching it.

Set `DSH_SIGN_THUMBPRINT` to a certificate in the current user's signing store
and optionally set `DSH_SIGN_TIMESTAMP` to the RFC 3161 service URL. The
script signs the DSH programs and setup with SHA-256 and verifies each
signature. An unsigned build can trigger a Windows SmartScreen warning.

For local measurements, `DSH_LAUNCH_TRACE` records timestamped launch events.
`DSH_WINDOWS_FRAME_TRACE` records the wall clock in microseconds and elapsed
CPU-side draw and submission time in microseconds for each window draw.
Use separate files for each run. The trace does not measure GPU completion.
