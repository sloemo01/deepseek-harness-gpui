# Goal 13 packaging verification

Verification date: 2026-12-09, on the agent1 macOS VM. No real signing identity, notarization credential, Apple submission, staple operation, publish step, or non-dry-run `package-dmg.sh` invocation was used.

## Verdict

The packaging scripts now run end to end up to the approved unsigned/ad-hoc boundary. Assembly, signer dry run, unsigned Finder-layout DMG creation, DMG verification and mounting, ad-hoc inside-out signing, direct launch from the read-only DMG in a clean home, host/worker startup, web asset serving, and LaunchServices `open` all passed.

The original launcher was not merely wedged: LaunchServices execution of the shell-script bundle executable was blocked by AppleSystemPolicy. The fixed bundle uses the Mach-O `launch-trampoline` as `CFBundleExecutable`; the trampoline invokes `Resources/launch.sh` as shell input. After that fix, `open` started `dsh-native` directly from the unsigned read-only DMG.

Real Developer ID signing and notarization remain unverified by nature of the credential boundary. The exact credentialed-Mac command sequence is below.

## Inputs

| Input | Result |
| --- | --- |
| Rust source | Binaries built from the branch tip used for the dist build. Runtime/bridge commits landed while packaging was being verified and are outside this binary evidence; the exact binary identities below are the release-input evidence. |
| dist build | Passed in 15m 13s with `CARGO_BUILD_JOBS=4`, `-p dsh -p dsh-gpui-web -p dsh-app-web`, and features `dsh-gpui-web/composer-e2e,dsh-gpui-web/agentation`. `dsh --version` is `0.2.3-alpha.2`. |
| Binary SHA-256 | `dsh` `fb1291b69e829172e5bea72bd4fedc6f5b9ef6732d1928e267328980e52382c3`; `dsh-native` `c0e8003f17625afacc7f18f4a1bf80c41d1cfc3ae489b5f49dc022dea4ecd378`; `dsh-web` `3377fbcdf29f55ee9015d5989566c98603f23a418d944a510766a3d1ccf00c3a`. |
| Node runtime | Approved download `https://nodejs.org/dist/v24.22.3/node-v24.22.3-darwin-arm64.tar.gz`; extracted `node` is v24.22.3, arm64 Mach-O, SHA-256 `ba7073582822078d8c90bca3facacc46690bc5366fab4b815aeef9148cd6e854`. |
| npm closure | Approved exact-version download `@deepseek-ai/dsh@0.2.3-alpha.2`; cache closure is 1.4 GiB and 112,620 entries. The packaged product package version is also `0.2.3-alpha.2`. |

## Per-step evidence

| Step | Result | Evidence |
| --- | --- | --- |
| 1. Initial dry run | not applicable before assembly | No already-assembled `DSH.app` existed on this VM. The dry run was executed immediately after assembly instead. |
| 2. dist build | passed | Final cargo log ended `Finished \`dist\` profile [optimized] target(s) in 15m 13s` and exit 0. The documented command now includes required `-p dsh`; omitting it builds no `target/dist/dsh` host binary. |
| 3. Assembly | passed | `build-dsh-app.sh` assembled `/Users/devin/g13-app/DSH.app`. The unsigned copy captured in the DMG is 1.7 GiB and 115,430 entries. It contains `Contents/MacOS/dsh-native`, Mach-O `Contents/MacOS/launch-trampoline`, `Contents/Resources/launch.sh`, `Resources/dsh`, `runtime`, `node_modules`, `web-dist`, `web-dist/gpui`, icons, and bundle metadata. |
| 4. DMG dry run | passed | `package-dmg.sh --dry-run` found 21 bare Mach-O files and 2 preserved notarized Computer Use helper bundles. The twenty-first bare file is the intentional new launcher trampoline. It printed the inside-out sign sequence and stopped before creating or signing a DMG. |
| 4. Unsigned DMG | passed | `make-dmg.sh` created `/Users/devin/g13-dmg/DSH.dmg`: 308 MiB, SHA-256 `c273904b24d7cb9ab9bdae6ba0bea9a53fe8feb1e64ad7d8e0c7d9ca81cc92ef`. `hdiutil verify` reported `checksum ... is VALID`; `codesign -dv` reported `code object is not signed at all`, confirming this artifact stayed unsigned. It mounted at `/Volumes/DeepSeek Harness` with `DSH.app` and an `/Applications` symlink. |
| 5. Ad-hoc signing scan | passed | `python3 sign-dsh-app.py /Users/devin/g13-app/DSH.app --identity - --timestamp none` ended `signed and verified /Users/devin/g13-app/DSH.app`. It signed all 21 bare Mach-O files, verified the app on disk and against its designated requirement, and preserved both Computer Use helper bundles; `spctl` still accepted those helpers as `Notarized Developer ID`. |
| 6. Read-only DMG smoke | passed | Directly executing `Contents/MacOS/launch-trampoline` from `/Volumes/DeepSeek Harness/DSH.app` with a clean `HOME=/Users/devin/g13-clean-home-full` produced launch trace marks through `input.ready`, `window.opened`, `frame.first.presented`, and `focus.ready`; `dsh-native` pid 48873 listened on `127.0.0.1:28845`; packaged Node worker pid 48918 ran from `Contents/Resources/runtime/bin/node`; the log reached `profile composition activation diff composed_rows=215 native=126 groups=0 intentional_legacy=60 unexpected_legacy=0 inactive=29`, emitted the local web URL, and reloaded the desktop profile live. Clean-home state appeared only under `.dsh`, `Library/Application Support/dsh-gpui`, `Library/Application Support/dsh-native`, and `Library/Logs/DeepSeek Harness`. A write probe inside the DMG app failed `Read-only file system`. |
| 6. Web smoke | passed with exact asset paths | After launch-token admission, `/` returned HTTP 200 and 2,426 bytes; `/index.html` returned the same; `/gpui/plugin-runtime.html` returned HTTP 200 and 2,052 bytes. `/gpui/` itself returns 404 because the bridge dist contains `plugin-runtime.html`, not a directory index. |
| 6. LaunchServices smoke | passed | `open /Volumes/DeepSeek\ Harness/DSH.app` exited 0 and process 45779 appeared as `/Volumes/DeepSeek Harness/DSH.app/Contents/Resources/../MacOS/dsh-native`; the log grew during that launch. This was a LaunchServices smoke in the VM home, separate from the clean-home direct-launch smoke. |

## Script defects found and fixed

1. **Mutable closure default:** `latest` resolved to `@deepseek-ai/dsh@0.2.2-rc.5` while the app was `0.2.3-alpha.2`. `build-dsh-app.sh` now defaults the closure to `DSH_APP_VERSION`; `DSH_NPM_CLOSURE_VERSION` remains an explicit non-production override.
2. **Incomplete documented build input:** the plan command omitted `-p dsh`, so no host binary existed for assembly. `PACKAGING.md` now includes `-p dsh` in the single feature-unified cargo invocation.
3. **Missing bridge validation:** assembly now fails early if `apps/web/dist-gpui-bridge/plugin-runtime.html` is absent and names the exact Vite command.
4. **Minimum system mismatch:** bundled Node requires macOS 13.5, so `LSMinimumSystemVersion` is now 13.5 rather than 13.0.
5. **Read-only DMG state writes and dropped arguments:** the old launcher tried to create profile state beside the app and did not forward arguments. The launcher now uses normal user state/log locations and execs `dsh-native` with `"$@"`; argument forwarding was proven by the presence of launch-trace output.
6. **Shell-script bundle executable blocked:** macOS logged `ASP: Security policy would not allow process: .../Contents/MacOS/launch` for both the DMG app and an ad-hoc-signed copy. The new compiled `launch-trampoline` is the bundle executable and re-enters the shell script as input; this is a packaging-script fix, not a Rust runtime change.
7. **Stale output contents:** assembly now removes a prior `<out-dir>/DSH.app` before copying, preventing deleted bundle files from surviving into a later artifact.
8. **Clone-copy portability:** `make-dmg.sh` falls back to `ditto` if APFS clone copy is unavailable, while preserving the fast clone path.

## Feature recommendation

`agentation` compiles in the native client's own UI annotation tool: a floating toolbar drives the GPUI inspector, lets a developer pick elements and write notes, and inserts those notes into the composer as Markdown naming the Rust call site. It is available through the macOS shortcut path when the feature is compiled. Cargo describes it as a developer tool that is off in releases; `HANDOVER-startup.md` instead says it remains in release builds and warns not to ship a feature-off build. The measured memory cost recorded there is about +256.1 KiB, with startup impact inconclusive.

Recommendation: omit `agentation` from the public shipping build by default and use it only in explicit internal diagnostic builds, unless the owner intentionally treats in-app UI annotation as a supported end-user feature. The evidence does not justify silently resolving the contradiction in either direction, so this remains a user/product decision rather than a packaging-script decision.

`composer-e2e` only adds the test-support LLM mock dependency and the separate `dsh-gpui-web-llm-mock` binary. That binary is not copied into `DSH.app`; no in-app `cfg(feature = "composer-e2e")` use was found. It appears unnecessary for a shipping package input, but removing it was not part of this verification.

## Credentialed Mac command list

Run these on the credentialed Mac, from the desired commit of this branch. The first `security`/`notarytool` steps are one-time setup; do not put credential material in the environment, scripts, or git.

```sh
security find-identity -v -p codesigning
xcrun notarytool store-credentials "dsh-notary"

pnpm run build:artifacts
(cd apps/web && pnpm exec vite build)
(cd apps/web && pnpm exec vite build -c vite.gpui-bridge.config.ts)
CARGO_BUILD_JOBS=4 cargo build --profile dist --locked \
  --manifest-path rust/Cargo.toml \
  -p dsh -p dsh-gpui-web -p dsh-app-web \
  --features dsh-gpui-web/composer-e2e,dsh-gpui-web/agentation \
  --target-dir rust/target

sh rust/apps/dsh-gpui-web/tools/build-dsh-app.sh rust/target release-output

DSH_SIGN_IDENTITY="Developer ID Application: <name> (NAN929V4UM)" \
DSH_NOTARY_KEYCHAIN_PROFILE="dsh-notary" \
sh rust/apps/dsh-gpui-web/tools/package-dmg.sh release-output/DSH.app DSH.dmg
```

Use the exact identity printed by `security find-identity`; it must be a Developer ID Application certificate for the same team as the preserved Computer Use helpers. The final command is the only step that performs real signing, notarization, stapling, and validation.

## Remaining boundary and risks

- Real Developer ID signing, notarization, stapling, Gatekeeper assessment of a quarantined download, publishing, and release upload were not performed.
- The smoke proved process startup, host readiness, worker startup, rendering log activity, and HTTP asset serving. It did not capture a reliable screenshot or prove pixels/end-user interaction.
- npm install scripts were blocked by the install-script gate, but the required darwin-arm64 prebuilt artifacts (`spawn-helper`, `pty.node`, `koffi.node`, sharp, sherpa-onnx, and related binaries) were present and executable. This remains platform-sensitive if a future dependency stops shipping prebuilts.
- The npm closure contains `node_modules/.package-lock.json`, but the temporary install root lockfile is not preserved as a separate release input. Exact closure reproducibility therefore still depends on npm resolution at assembly time unless that lockfile is deliberately captured.
- The artifact is large: about 1.7 GiB uncompressed in the DMG and 308 MiB compressed. This verification did not assess size acceptance.
- The signer scan takes about a minute because it scans more than 100,000 files; that is expected with the current npm closure.
- The tested DMG creation used the APFS clone-copy fast path. The new `ditto` fallback is a portability guard and was not exercised on this APFS VM.
