# Goal 11 cold-start follow-up measurements

Measured: 2026-12-10 on the measurement VM (macOS 26.6.2, arm64, Apple M4 Pro, 16 GiB RAM).

Measured applications:

- DSH packaged app built at `b6a124fdb233aa033788a12d045509cb7503db18`; `dsh-native` SHA-256 `68e5e8f68489cf9701ceed20bb1f215f07a40879873dbcd04105fc2de0025a8f`.
- OpenCode Rune `0.0.0-dev-570`, bundle version `570`.

## Three-state comparison

Medians of 5 launches, one launch at a time, with the VM otherwise idle. `input` is DSH `input.ready`; `focus` is DSH `focus.ready`. Rune has no native launch marks, so its value is the first inspect-tree sample in which the prompt textbox exists and is focusable, polled at 50 ms. That proxy is closer to DSH `focus.ready` than to the earlier constructor mark, so the table includes both DSH values rather than hiding that difference.

| state | DSH input ms | DSH focus ms | Rune prompt ms | fastest app |
|---|---:|---:|---:|---|
| purge-cold | **1034** | **1165** | 1496 | DSH |
| app cold, framework warm; Rune service stopped | **828** | **952** | 1170 | DSH |
| app cold, framework warm; Rune service running | **828** | **952** | 1057 | DSH |
| warm | **107** | **219** | 334 | DSH |

Raw samples:

| state/app | input/prompt samples, ms |
|---|---|
| DSH purge-cold | 1009, 1025, 1034, 1054, 1107 |
| Rune purge-cold | 1443, 1446, 1496, 1569, 1611 |
| DSH app-cold | 818, 821, 828, 836, 913 |
| Rune app-cold, service stopped | 1039, 1137, 1170, 1226, 1332 |
| Rune app-cold, service running | 957, 1033, 1057, 1204, 1265 |
| DSH warm | 97, 106, 107, 124, 163 |
| Rune warm | 164, 172, 334, 363, 365 |

DSH wins every row even when its later `focus.ready` mark is compared with Rune's first-focusable-prompt proxy. On this evidence there is no remaining state-B gap to close with the scoped readahead-thread or thin-launcher work.

### State definitions and caveats

- **purge-cold:** Rune service stopped where applicable, `sudo purge`, then launch.
- **app cold, framework warm:** `sudo purge`, then run a small linker-only warmer binary linked against the same direct framework set as `dsh-native`, then launch the measured app. This is an approximation of first launch after login: OS frameworks are warm while application pages are cold. A literal first-after-login state cannot be recreated without re-login.
- **warm:** repeated launch without purging; for Rune the background service/daemon is already running.
- State B is an approximation, not a literal login measurement.
- Rune warm samples are bimodal (164/172 versus 334/363/365 ms). The median is reported exactly as measured; even the fastest Rune warm mode does not change the winner.
- DSH rows use direct executable launch with launch instrumentation. Rune rows use its packaged app and inspect-tree prompt detection. The comparison is therefore close but not bit-for-bit identical in launch mechanism.

A separate same-method exact Rune measurement produced consistent results: purge-cold median **1459 ms** (samples 1425, 1433, 1459, 1459, 2003) and warm median **179 ms** (169, 178, 179, 184, 399). The first cold sample after preflight was 2003 ms; the three-state purge-cold series above was measured later and is the cleaner comparison series.

## Fresh-copy harness artifact

The cold harness historically copied the binary before launch. This test compared launching the same copied file unchanged versus replacing that same path with a fresh copy before each launch. Both rows used the same bare copied binary path and the original packaged app resources; n=10 paired purge-cold launches.

| mark | same file median ms | fresh copy median ms | median paired delta ms |
|---|---:|---:|---:|
| `process.start` | 307.0 | 345.5 | +26.5 |
| `input.ready` | 905.5 | 962.5 | **+32.0** |
| `focus.ready` | 1300.5 | 1333.0 | — |
| `shell.live` | 3562.5 | 3622.0 | — |

Eight of ten paired `input.ready` deltas were positive. The paired post-`process.start` portion had median -7 ms, so the copy cost is concentrated before or around process start rather than in application initialization. Conclusion: the fresh-copy artifact is real but small on this VM, about **30 ms**, not hundreds of milliseconds. It does not explain the cold-start differences in the three-state table.

## Linked frameworks and dyld evidence

`dyld_info`/`otool` show these direct linked libraries in the measured `dsh-native`:

- Frameworks: AudioUnit, CoreAudio, CoreGraphics, CoreServices, ApplicationServices, CoreFoundation, CoreVideo, CoreText, Carbon, Security, AppKit, QuartzCore, Metal, Foundation, OpenGL, SystemConfiguration, ColorSync
- Other libraries: `libSystem.B.dylib`, `libobjc.A.dylib`, `libbz2.1.0.dylib`, `libiconv.2.dylib`

Direct symbol-import counts in the measured binary include:

| library | direct imports |
|---|---:|
| libSystem | 289 |
| CoreFoundation | 59 |
| CoreText | 56 |
| Security | 43 |
| CoreGraphics | 30 |
| libobjc | 28 |
| AudioUnit | 10 |
| CoreServices | 10 |
| AppKit | 9 |
| SystemConfiguration | 9 |
| CoreVideo | 7 |
| Carbon | 6 |
| CoreAudio | 5 |
| libbz2 | 3 |
| ColorSync | 1 |
| Metal | 1 |
| Foundation | 1 |

Objective-C and umbrella-framework use is not fully represented by direct symbol-import counts, so a zero or low count is not proof that a framework is unused.

`DYLD_PRINT_STATISTICS` produced no output on this macOS 26.6.2 VM even for `/usr/bin/true`, so it was not usable. `dyld_usage` was used instead. One JSON cold capture gave a 233.574 ms app-launch event; one JSON warm capture gave 8.256 ms. A separate text-format cold capture reported 450.811 ms. These are single traced runs with materially different overhead/state, so they establish only that cold dynamic initialization is hundreds of milliseconds in this environment, not a precise independent total. The untraced launch-trace `process.start` medians in the copy-artifact measurement (307.0 ms same file, 345.5 ms fresh copy) corroborate that order of magnitude.

### Lazy-loading candidates, report only

No product change was made.

1. **AudioUnit/CoreAudio:** present because `cpal` is a direct dependency of `dsh-gpui-web` for microphone recording/settings. Voice input is not needed for composer construction, making this the clearest feature-level lazy-loading candidate, but cpal's static linkage means this is an engineering redesign rather than removal of a linker flag.
2. **`libbz2`:** reaches the app through the experimental SenseVoice speech-to-text crate. It is not needed for ordinary input startup and is a strong candidate for feature isolation or deferred loading.
3. **Security/SystemConfiguration:** reached through TLS/network/proxy/keychain dependency chains. These may be deferrable until backend/network startup, but the embedded backend starts early, so this would not necessarily improve `shell.live` even if it improved `input.ready`.
4. **OpenGL/ApplicationServices:** the direct-import evidence is weak, but both are legacy/umbrella candidates worth auditing. ApplicationServices is explicitly linked by GPUI display code; OpenGL may be a legacy transitive link. Any removal needs packaged startup and rendering controls because Objective-C/umbrella use can hide real dependencies.
5. **Already lazy:** WebKit is not in the direct linked-library list. The sidebar browser explicitly `dlopen`s WebKit in `rust/crates/client/ui-sidebar-browser/src/units/u169b/webkit.rs`, which is the desired pattern for optional browser UI.

Core rendering/input frameworks (AppKit, CoreGraphics, QuartzCore, Metal, CoreText, CoreVideo, Carbon) are not candidates for startup lazy loading because the application cannot present or focus the composer without that stack.

## Evidence

Raw evidence is committed under `goal-11-measurements/cold-start-followup/`:

- `three-state-v4-bench.py`, `three-state-v4-results.jsonl`, `three-state-v4.out`
- `cold-copy-artifact-v3-bench.py`, `cold-copy-artifact-v3-results.jsonl`, `cold-copy-artifact-v3.out`, `analyze-copy-artifact.py`
- `rune-exact-cold-warm-20261210.jsonl`, `rune-exact-bench.out`
- `dsh-native-otool-L.txt`, `dsh-native-dyld-info-*.txt`
- `dyld-usage-json/`, `dyld-usage-text/`, `run-dyld-usage-*.sh`
- `framework-warmer.c`, `framework-references.txt`, `framework-cargo-tree-evidence.txt`

Earlier v1/v2 three-state runs and copy-artifact variants were discarded because the login-state approximation, Rune observation window, or copy-location comparison was methodologically invalid. A v3 full-window run was also discarded because fixture generation overlapped the timing runs; the v4 table above was rerun with the VM otherwise idle.
