# build-runtime-freshness evidence

## Verdict

**fail** — the exact central commit built cleanly and the fresh runtime/manifest are installed, but the built Rust `dsh` launcher fails the TypeScript oracle's `--version` contract. The runtime boot smokes themselves pass.

- Lane: `build-runtime-freshness`
- Central commit: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`
- Origin ref checked: `origin/gpui-rust-rewrite` = same commit
- Isolated worktree: `/Users/devin/dsh40-central-build`, detached at the exact commit, clean before and after build
- Runtime root: `/Users/devin/dsh-fleet40-runtime`
- Manifest: `/Users/devin/dsh-fleet40-runtime/build-manifest.json`
- Defect count: 1

## Exact build and freshness timestamps

| Event | Timestamp |
|---|---|
| Source committer date | `2026-11-28T19:33:28-08:00` |
| Build started | `2026-11-29T03:38:30Z` |
| Build finished | `2026-11-29T03:47:29Z` |
| `dsh` binary mtime | `2026-11-29T03:47:08.329670Z` |
| `dsh-gpui` binary mtime | `2026-11-29T03:47:29.457166Z` |
| Manifest written | `2026-11-29T03:47:59.272607Z` |
| `/tmp/dsh40-target` deleted | `2026-11-29T03:48:06Z` |
| CLI smoke | `2026-11-29T03:48:15Z` |
| Fleet GPUI launch | `2026-11-29T03:50:12Z` |
| Fleet web Host launch | `2026-11-29T03:52:42Z` |
| Web Host ready | `2026-11-29T03:53:36Z` |
| Web `/health` probe | `2026-11-29T03:54:39Z` |
| Validation completed | `2026-11-29T03:55:10Z` |

No old binary was used as evidence: both runtime binary mtimes are after the build start and match the single controlled build; both consuming launches are after manifest publication.

## Exact commands

```sh
git -C /Users/devin/repos/deepseek-harness-gpui worktree add --detach /Users/devin/dsh40-central-build b94d86436aaa20a324f00ddacd43788c1bc2ffb0
CARGO_TARGET_DIR=/tmp/dsh40-target cargo build --manifest-path /Users/devin/dsh40-central-build/rust/Cargo.toml --locked --release -p dsh -p dsh-gpui -j 4
mkdir -p /Users/devin/dsh-fleet40-runtime/bin
cp -p /tmp/dsh40-target/release/dsh /tmp/dsh40-target/release/dsh-gpui /Users/devin/dsh-fleet40-runtime/bin/
rm -rf /tmp/dsh40-target
/Users/devin/dsh-fleet40-runtime/bin/dsh --help
/Users/devin/dsh-fleet40-runtime/bin/dsh --version
```

The build exited `0` in 8m55s. Full compiler output is `cargo-build.log`; command/environment details are `commands-and-environment.txt`.

## Installed runtime facts

From `/Users/devin/dsh-fleet40-runtime/build-manifest.json` (copy: `build-manifest-copy.json`):

| Binary | SHA-256 | Size | mtime |
|---|---:|---:|---|
| `/Users/devin/dsh-fleet40-runtime/bin/dsh` | `88e21c83a448a8bb338eefc3829670fc96866879481caa1d96ed1119c78821a0` | 58,088,320 bytes | `2026-11-29T03:47:08.329670Z` |
| `/Users/devin/dsh-fleet40-runtime/bin/dsh-gpui` | `c6f6ed43f97e300dc4816310c1804ae33245baafcd71d496192b7663b425509a` | 52,269,216 bytes | `2026-11-29T03:47:29.457166Z` |

Toolchain:

- `rustc 1.99.0 (b940084d7 2026-09-28)`
- `cargo 1.99.0 (5f94df478 2026-08-27)`

`/tmp/dsh40-target` is absent after cleanup. This artifact directory contains only small logs/JSON/text excerpts; no binaries, target dirs, node_modules, isolated homes, or payload caches were copied here.

## Boot smoke evidence

### Web Host

A fleet consumer launched the exact fresh runtime binary after manifest publication:

```text
/Users/devin/dsh-fleet40-runtime/bin/dsh web --host 127.0.0.1 --port 39177
```

Small extracted evidence is in `fleet-consumer-web-boot-evidence.txt`:

- launch/boot compose: `2026-11-29T03:52:42.260728Z`
- Host ready: `2026-11-29T03:53:36.228219Z`, bound `127.0.0.1:39177`
- mechanical probe at `2026-11-29T03:54:39Z`: `{"ok":true,"booted":true}`

This lane's independent cold-home probe (`smoke-web-boot.log`, `web-boot.stderr`) did not reach readiness within its 60-second bound because first boot was still materializing legacy payload; it was cleaned up. The later fleet consumer evidence above is the passing boot smoke for the exact installed binary.

### GPUI shell

Small extracted evidence is in `fleet-consumer-gpui-boot-evidence.txt`:

- `dsh-gpui` process started at `2026-11-29T03:50:12Z`
- sibling `dsh desktop-host` started at `2026-11-29T03:50:13Z`
- first backend states: `Starting`, then `Ready`

Later lifecycle or UI errors in consumer logs are owned by their respective validation lanes, not duplicated here.

## Oracle comparison and defect

Oracle repository: `/Users/devin/repos/deepseek-harness`, commit `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`, clean at inspection.

### BRF-001 — Rust `dsh` lacks oracle `--version` behavior

**Reproduction**

```sh
/Users/devin/dsh-fleet40-runtime/bin/dsh --version
```

**Expected, mechanically derived from oracle**

- `apps/cli/src/bin.ts:27-29` obtains the runtime version and passes it to `parseDshArgs`.
- `apps/cli/src/args.ts:146-155` registers `.version(version, '-V, --version', 'output the version number')`.
- `packages/boot/app-boot/src/plugin-compatibility.ts:44-48` reads the runtime semantic version from package metadata.
- `packages/boot/app-boot/package.json:4` is `0.2.3-alpha.2`.

Therefore `dsh --version` should exit successfully and print the runtime version, mechanically expected here as `0.2.3-alpha.2`.

**Actual**

- exit code: `1`
- stdout: empty
- stderr: `Error: --profile <name> is required` plus usage
- evidence files: `dsh-version.stdout`, `dsh-version.stderr`, `smoke-cli.log`

**Rust cause location**

`/Users/devin/dsh40-central-build/rust/apps/dsh/src/config.rs:71-103` has no `-V`/`--version` arm; unknown options break out of launcher parsing, no profile is selected, and line 103 raises `--profile <name> is required`.

Small oracle/Rust excerpts used for this comparison are in `oracle-cli-args-excerpt.txt`, `oracle-cli-bin-excerpt.txt`, `oracle-runtime-version-excerpt.txt`, `oracle-app-boot-version.txt`, and `rust-config-excerpt.txt`.

## Residual launch observations (not separately counted as oracle-proven defects)

- Profile boot still materializes a large legacy JavaScript payload: `legacy_entries=172`, `packages=614`.
- In a cold isolated home this exceeded this lane's 60-second probe. In the passing web boot evidence, activation required about 50 seconds (`03:52:46` activation start to `03:53:35` activation settled) and completed with `warnings=17`.
- These are important runtime performance/composition facts for follow-up lanes; this lane did not mechanically compare them against a timing oracle and therefore does not count them as additional defects.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Machine-readable lane result: `result.json`.
