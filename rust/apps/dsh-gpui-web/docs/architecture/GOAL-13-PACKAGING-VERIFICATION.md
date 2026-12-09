# Goal 13 packaging verification

Verification date: 2026-12-09, on the agent3 macOS VM. No real signing identity, notarization credential, or publish step was used.

## Verdict

The packaging pipeline runs end to end up to the approved unsigned/ad-hoc boundary: assembly, DMG dry run, unsigned DMG creation, ad-hoc inside-out signing scan, mounting the DMG, copying the app into a clean writable directory, launching it, starting the host and legacy worker, and serving the web client all succeeded.

One launch caveat remains: macOS `open` once left the launcher shell stuck before any child process appeared. Directly executing the same `Contents/MacOS/launch` launcher worked immediately and is the smoke evidence below. This needs a focused LaunchServices/environment investigation before claiming double-click launch parity.

## Evidence

| Step | Result | Evidence |
| --- | --- | --- |
| Build input | passed | Existing release/dist binaries were reused after the packaging closure had been assembled; the Rust rebuild evidence is in the earlier parity work, not repeated here. |
| Assemble `build-dsh-app.sh` | passed with explicit closure pin | `/tmp/dsh-packaging-alpha2/DSH.app`; `DSH_NPM_CLOSURE_VERSION=0.2.3-alpha.2` matched the app version. |
| DMG dry run | passed | `package-dmg.sh --dry-run` completed without creating or signing a release DMG; the signer scan reported 20 bare Mach-O files and 2 preserved notarized Computer Use helper bundles. |
| Unsigned DMG | passed | `/tmp/dsh-packaging-alpha2/DSH.dmg`, 374 MiB, SHA-256 `3be65a51ad789cb4f0270a22a3eb9764cde9de8414772c549724769d3da9b2f1`; `hdiutil verify` passed. |
| Ad-hoc signing scan | passed | `sign-dsh-app.py --identity - --timestamp none` ended with `signed and verified /private/tmp/dsh-signing-check/DSH.app`; no Developer ID or notarization was used. |
| DMG mount/copy | passed | Mounted as `/Volumes/DeepSeek Harness`; copied to `/tmp/dsh-dmg-clean-home/DSH.app`. |
| Packaged launch smoke | passed by direct launcher execution | `/tmp/dsh-dmg-clean-home/profile` was created beside the copied app; `dsh-native` pid 58351 and child Node worker pid 58365 ran; `/tmp/packaged-smoke-processes.txt` records the process table and host log lines. |
| Host composition smoke | passed | Packaged log: `dsh host ready bind=127.0.0.1:39986`, `profile composition activation diff composed_rows=215 native=126 groups=0 intentional_legacy=60 unexpected_legacy=0 inactive=29`, `dsh web: http://127.0.0.1:39986/?token=…`, `desktop profile reloaded live added=[] removed=[]`. |
| Web-client serving smoke | passed | The packaged host returned HTTP 200 for `/` (2,426 bytes) and `/gpui/` (518 bytes) after launch-token cookie admission. |
| Native window smoke | incomplete | The process created a macOS application window, but the first captured pixels were not reliable enough to prove correct rendering after the earlier `open` launcher wedge. |

## Packaging traps found

1. **Default npm closure mismatch:** `build-dsh-app.sh` defaults `DSH_NPM_CLOSURE_VERSION=latest`. At verification time `latest`/`next` resolved to `@deepseek-ai/dsh@0.2.2-rc.5`, while the app was `0.2.3-alpha.2`. The passing proof used `DSH_NPM_CLOSURE_VERSION=0.2.3-alpha.2`. The default can therefore assemble a mismatched runtime closure.
2. **Install-script warnings:** npm reported install scripts outside allowScripts for `@deepseek-ai/dsh-subprocess-local`, `koffi`, `node-pty`, and `protobufjs`. Assembly still succeeded on darwin-arm64, consistent with the packaging notes' prebuilt-artifact assumption, but this remains a platform-sensitive packaging risk.
3. **`open` launcher wedge:** the first `open` of the DMG-copied app left `/bin/sh …/Contents/MacOS/launch` at process startup with no profile or child processes. Killing that shell and executing the same launcher directly started the app normally.
4. **Read-only DMG profile location:** the launcher writes `profile/` beside the parent directory that contains `DSH.app`; running directly from a read-only DMG cannot create it. The smoke therefore correctly copied the app to a clean writable directory first.
5. **Accidental dependency download disclosure:** before the explicit user approval for npm-closure downloads, one accidental oracle artifact command performed a dependency sync/download and one earlier `dsh-native --help` invocation launched enough runtime setup to trigger npm runtime dependency installation. These were not repeated deliberately and are disclosed here because packaging provenance matters.

## Boundary

Not performed: real signing, notarization, stapling, publishing, or release upload. Those remain blocked on credentials and explicit user approval, as required.
