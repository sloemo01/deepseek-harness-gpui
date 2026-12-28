# DSH.dmg packaging pipeline

The shipping artifact is `DSH.dmg`: a drag-install disk image holding
`DSH.app`, a self-contained native GPUI app (UI, host, Node runtime and
plugin payload — no source checkout, no first-run download).

## Build and assemble

1. Build the web assets and release binaries:

   ```sh
   pnpm run build:artifacts
   (cd apps/web && pnpm exec vite build)
   (cd apps/web && pnpm exec vite build -c vite.gpui-bridge.config.ts)
   cargo build --profile dist --locked --manifest-path rust/Cargo.toml \
     -p dsh -p dsh-native -p dsh-gpui-web -p dsh-app-web \
     --features dsh-gpui-web/composer-e2e,dsh-gpui-web/agentation \
     --target-dir <target-dir>
   cargo build --release --locked --manifest-path rust/computer-use/Cargo.toml
   ```

   The last command builds the [computer use helper](../../../computer-use/README.md),
   which is packaged as `Contents/Helpers/dsh-computer-use`.

2. Assemble the app bundle:

   ```sh
   sh rust/apps/dsh-gpui-web/tools/build-dsh-app.sh <target-dir> <out-dir>
   ```

   The `dist` profile (fat LTO, one codegen unit, stripped symbols) shortens
   the first launch after an install or update; `DSH_CARGO_PROFILE=release`
   packages a release build instead. The result is `<out-dir>/DSH.app`.

## One-time signing and notarization setup

Run the final pipeline on a Mac whose keychain contains a **Developer ID
Application** certificate for the same team as the preserved Computer Use
helpers (team `NAN929V4UM`). Apple does not notarize apps signed with Apple
Development, ad hoc, self-signed, or Mac App Distribution certificates. The
pipeline enables the hardened runtime and uses Apple's secure timestamp
authority, as required by
[Apple's notarization documentation](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution).

Find the exact identity name:

```sh
security find-identity -v -p codesigning
```

Store notary credentials once in the keychain. Do not put an app-specific
password or API private key in the shell environment, scripts, or git:

```sh
xcrun notarytool store-credentials "dsh-notary"
```

`store-credentials` prompts for the credential material. See Apple's
[notarytool workflow](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow)
for Apple-ID and App Store Connect API-key variants.

## Package in one command

```sh
DSH_SIGN_IDENTITY="Developer ID Application: <name> (<team>)" \
DSH_NOTARY_KEYCHAIN_PROFILE="dsh-notary" \
sh rust/apps/dsh-gpui-web/tools/package-dmg.sh <out-dir>/DSH.app DSH.dmg
```

The command:

1. scans `DSH.app` for Mach-O files, including helpers in `node_modules`;
2. verifies the already notarized Computer Use helper bundles without
   re-signing them (re-signing would break their seals and permission
   identity), then signs the remaining bare Mach-O files with stable
   reverse-DNS identifiers and the runtime entitlements used by the oracle
   desktop package;
3. signs `dsh-native` and the outer app with the hardened runtime,
   microphone/JIT/library entitlements and secure timestamp, then verifies
   the signed code with `codesign`. `dsh-native` is the bundle executable, so
   the running process is the one the bundle names (computer-use clients match
   them by path). Started without `DSH_LAUNCH_SCRIPT_DONE`, it runs
   `Resources/launch.sh` as shell input in the same process, so
   AppleSystemPolicy never sees a script as the bundle executable; the script
   sets the runtime paths and execs `dsh-native` again;
4. creates a compressed drag-install disk image with `DSH.app` beside an
   `/Applications` symlink in a deterministic Finder icon layout;
5. signs the disk image;
6. submits it with `xcrun notarytool --wait`;
7. staples and validates the notarization ticket with `xcrun stapler`;
8. verifies the app and disk image signatures and runs `spctl` on both.

Optional environment:

- `DSH_SIGN_ENTITLEMENTS`: replacement entitlements plist applied to the
  outer `DSH.app` and its real `dsh-native` process executable; the default
  is the oracle-aligned `tools/macos-entitlements.plist`.
- `DSH_DMG_VOLUME_NAME`: volume name, default `DeepSeek Harness`.
- `DSH_NOTARY_TIMEOUT`: notary wait timeout, default `1h`.

Inspect the scan without modifying the app or creating a dmg:

```sh
sh rust/apps/dsh-gpui-web/tools/package-dmg.sh --dry-run <out-dir>/DSH.app DSH.dmg
```

## Closure notes

- node-pty and koffi ship prebuilt darwin-arm64 binaries inside their npm
  tarballs; install scripts are no-ops for this platform, so npm's
  install-script approval gating does not affect the closure.
- `spawn-helper` keeps its executable bit through the tarball.
- `build-dsh-app.sh` must generate a minimal `package.json` in the closure
  staging dir before `npm install`; without it npm walks up and installs
  into the enclosing repo workspace.
- The signer deliberately does not use `codesign --deep`: it is deprecated
  for signing and does not cover Mach-O files in arbitrary `node_modules`
  locations. `sign-dsh-app.py` scans Mach-O magic directly and signs inside
  out instead.
- `build-dsh-app.sh` writes the oracle-aligned bundle metadata
  (`com.deepseek.dsh`, product name/version, localizations, microphone usage
  description, developer-tools category) and generates `AppIcon.icns` from
  the oracle desktop artwork. Override `DSH_BUNDLE_ID`, `DSH_APP_VERSION` or
  `DSH_APP_ICON` only for a deliberate non-production variant.
- The npm closure defaults to `DSH_APP_VERSION` because the mutable npm
  `latest` tag can resolve to an older stable release than the bundle. Set
  `DSH_NPM_CLOSURE_VERSION` only for a deliberate non-production variant.
- Node receives the oracle desktop runtime's JIT entitlement and may load
  libraries from other signers: plugins bring their own native add-ons, such
  as `node-pty` (`node-x64-entitlements.plist` additionally allows unsigned
  executable memory on x64); LibreOffice's `dsoffice` receives the JIT entitlement.
