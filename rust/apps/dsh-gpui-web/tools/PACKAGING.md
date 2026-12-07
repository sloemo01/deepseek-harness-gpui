# DSH.dmg packaging pipeline

The shipping artifact is `DSH.dmg`: a drag-install disk image holding
`DSH.app`, a self-contained native GPUI app (UI, host, Node runtime and
plugin payload — no source checkout, no first-run download).

## Steps

1. Build the release binaries:

   ```sh
   cargo build --profile dist --manifest-path rust/Cargo.toml \
     -p dsh-gpui-web -p dsh-app-web \
     --features dsh-gpui-web/composer-e2e,dsh-gpui-web/agentation \
     --target-dir <target-dir>
   ```

2. Assemble the app bundle:

   ```sh
   sh rust/apps/dsh-gpui-web/tools/build-dsh-app.sh <target-dir> <out-dir>
   ```

   The `dist` profile (fat LTO, one codegen unit, stripped symbols) shortens the first launch after an install or update, when macOS reads the whole executable; `DSH_CARGO_PROFILE=release` packages a release build instead.

   Produces `<out-dir>/DSH.app`. Node and the npm plugin closure cache under
   `tools/.cache/` across builds.

3. Wrap the disk image:

   ```sh
   sh rust/apps/dsh-gpui-web/tools/make-dmg.sh <out-dir>/DSH.app DSH.dmg
   ```

4. Sign on a machine holding the Apple Development certificate (Nehal's
   Mac). Fleet VMs carry no codesigning identities; the final step runs
   through a local-machine connection: copy the dmg over, then

   ```sh
   # inside the mounted or extracted app, before or after dmg wrap —
   # sign the app, then re-wrap. Simplest: copy DSH.app, sign, wrap there.
   codesign -f --deep -s "Apple Development: ..." DSH.app
   codesign --verify --deep --strict DSH.app
   spctl -a -vv DSH.app
   ```

   Prerequisite: the operator approves the local-machine connection.

## Closure notes

- node-pty and koffi ship prebuilt darwin-arm64 binaries inside their npm
  tarballs; install scripts are no-ops for this platform, so npm's
  install-script approval gating does not affect the closure.
- `spawn-helper` keeps its executable bit through the tarball.
- `build-dsh-app.sh` must generate a minimal `package.json` in the closure
  staging dir before `npm install`; without it npm walks up and installs
  into the enclosing repo workspace.
