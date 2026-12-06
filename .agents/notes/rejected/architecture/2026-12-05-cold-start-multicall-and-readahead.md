# Agent Note: Single multi-call Mach-O and read-ahead for cold start (measured negatives)

Status: rejected — both mechanisms measured on purge-cold methodology and shown to be worth less than their cost; do not re-propose without new evidence

English | [中文](2026-12-05-cold-start-multicall-and-readahead.zh.md)

## Problem

Memo step 10 proposed attacking purge-cold start of the native app (`dsh-native` + `dsh` host) with (a) one multi-call Mach-O merging shell and host so cold page-in is paid once and text pages are shared, and (b) a linker order file plus `F_RDADVISE`/`madvise(WILLNEED)` read-ahead on the startup range. Both were evaluated with measurements on 2026-12-05 before any refactor, and both came out negative.

## Measurement: multi-call binary win is ~8-16ms, not the page-in half of cold start

Probe: after `sudo purge`, launch one cold binary, then immediately launch a *different* cold binary. If per-binary page-in dominated, the second binary would pay full cold cost again. Measured: the second binary cold-started in ~16ms vs ~296ms for the first. The purge-cold cost is dominated by **system-wide state paid once** — dyld shared-cache revalidation and framework page-in shared by all processes — not by per-binary text pages. Since the shell and host co-spawn at t≈0 anyway, they already share that cost; merging them into one Mach-O saves only the small per-binary residue (~8-16ms) against a day-scale refactor of entry points, symbols, and packaging. Verdict: skip permanently.

## Measurement: order file + read-ahead ceiling is ~16ms of 296ms

Decomposition of the purge-cold `dsh --version` start (~296ms cold vs ~9ms warm): prefetching the binary's own file pages saves only ~16ms; warming the frameworks it links saves ~157ms. The binary's own text pages — the only thing an order file and `F_RDADVISE` can affect — are a small slice; the dominant cost is framework and dyld-cache validation that read-ahead on the executable cannot touch. Verdict: skip permanently; the surviving mechanism in this space is lazy framework loading (moving WebKit/audio/GL validation off the critical path), evaluated separately.

## Methodology notes for future cold-start work

- `sudo purge` cold is an OS floor, not the user state: an empty 52KB AppKit binary takes 148-178ms cold vs 3.8ms warm on the same machine.
- Control for every measurement: a minimal AppKit binary establishes how much of the number is the floor versus the app.
- Per-binary probes must distinguish first-cold-after-purge (pays system-wide revalidation) from second-cold (does not).
