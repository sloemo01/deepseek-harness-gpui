# Cold-start lazy plugin-bridge measurement

Measured: 2026-12-07 16:20–16:35 UTC  
Branch: `claude/inspiring-dirac-t3bb9n`  
Host: Apple M4 Pro (Virtual), macOS 26.6.2

This is a bridge-lane diagnostic record for the structural lazy-startup change in the same commit. It is **not** the canonical matrix-lane acceptance measurement: these rows use the local `dist` profile, four cold launches per block, and a pre-materialized copy of the baseline fixture because first-run payload materialization otherwise exceeds the VM's preflight budget. Treat exact magnitudes as comparative evidence under one machine state, not as final gate evidence.

Raw harness rows are committed beside this document in `cold-start-lazy-plugin-bridge/`.

## Structural invariant being measured

The measured change makes plugin startup strictly lazy:

- startup records only the tier-index path before `input.ready`; it does not read or validate `plugin-tier-index.rkyv` there;
- the rkyv index is read and validated on a background executor only after `content.followed` (or a Home-only fallback timer);
- no `/plugins-boot.json` HTTP probe runs during startup;
- slot surface construction records intent with an atomic flag, while paint never constructs WebKit objects;
- `WebKit.framework` is removed from the executable's eager dynamic-link closure and is `dlopen`ed only when a real browser/plugin surface is constructed.

`otool -L` on the measured `dsh-native` has no `WebKit.framework` entry. Before this change it did.

## Results

Milliseconds are `median/p90` from the harness. Positive deltas are slower.

| binary / cohort | process.start | input.ready | shell.live | content.live | content.followed |
|---|---:|---:|---:|---:|---:|
| BEFORE baseline, 0 plugins, n=3 | 592/984 | 1292/2187 | 1762/2841 | 1775/2869 | 2583/3877 |
| pre-fix tip, 0 plugins, n=3 | 660/749 | 1409/2808 | 2046/3321 | 2079/3341 | 3180/4059 |
| pre-fix tip, 50 invisible plugins, n=3 | 502/558 | 1246/1938 | 1654/2379 | 1643/2395 | 2463/3503 |
| lazy bridge, 0 plugins, n=4 | 444.5/555 | 1199/1788 | 1610/2404 | 1599/2461 | 2360/3336 |
| lazy bridge, 50 invisible plugins, n=4 | 585/828 | 1443/1476 | 1915/1990 | 1905/2004 | 2612/3170 |

The 0-vs-50 rows do not show a reproducible invisible-plugin startup cost in this small sample. The remaining spread is dominated by ordering and process-start noise: lazy-bridge post-`process.start` `input.ready` medians are 813 ms at 0 plugins and 776 ms at 50 plugins, while absolute `process.start` varies by hundreds of milliseconds across otherwise identical purged launches. This supports the matrix lane's warning that grouped ordering drift can masquerade as a plugin-count delta.

The lazy-WebKit change does show a direct process-start improvement in the 0-plugin comparison: median `process.start` fell from 660 ms before the change to 444.5 ms after it. This is evidence for the eager-framework component, not proof of the total regression fix; Host process startup still dominates the remaining cold path.

## Packaged verification

The packaged app was assembled with `apps/dsh-gpui-web/tools/build-dsh-app.sh` from the measured `dist` binaries and the freshly built `apps/web/dist-gpui-bridge` runtime. In the real packaged app:

- the multi-plugin overlay stack still rendered after the deferred mount: rotating status text, Chinese glyph/utility chrome, wheat-ring mascot layer, whale speech bubble, and whale sprite were simultaneously visible;
- native composer input passed through the window-sized overlay;
- a real Command Code turn using `deepseek/deepseek-v4.1-flash` completed exactly `LAZY-BRIDGE-OK` in 17 seconds with 10.9K tokens;
- exactly one `com.apple.WebKit.WebContent` process existed after the plugin runtime mounted.

Evidence captures retained locally: `/Users/devin/screenshots/ss_a90f9ddf.png` (pre-send overlay breadth) and `/Users/devin/screenshots/ss_eebddcb5.png` (completed turn with overlays).

## Remaining cold-path owners

This measurement does not claim the canonical gate. The remaining dominant leaks are the supervised second `dsh` binary cold fault, the host-ready wait/poll, Node/Cordis startup work, and other eagerly linked media frameworks. Those are the classifier/host-lane levers and must be measured with the canonical release+`agentation` matrix after their single-binary host work lands.
