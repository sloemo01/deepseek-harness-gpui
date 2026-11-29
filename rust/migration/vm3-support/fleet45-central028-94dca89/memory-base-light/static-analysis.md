# Static analysis before runtime measurement

Exact candidate commit `94dca89161d346718661593dcac0d0b06be36273` was inspected through `git show` from `/Users/devin/repos/deepseek-harness-gpui`; no mutable checkout source was used.

Mechanical diff of memory-relevant exact-source files from fleet44 candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` to fleet45 candidate produced **no output** for:

- `rust/apps/dsh/src/runtime_boot.rs`
- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs`
- `rust/migration/validation/memory-rss-harness/src/lib.rs`

Therefore the implementation responsible for fleet44 MEM-BASE-2 is textually unchanged at the exact fleet45 candidate: fresh profile boot still materializes legacy JavaScript payload by spawning PATH `node` (`runtime_boot.rs:447-455`), and the materializer spawns PATH npm both for TypeScript when absent (`legacy-payload-materializer.mjs:136-145`) and for external runtime dependencies (`legacy-payload-materializer.mjs:388-392`).

The TypeScript/Electron oracle has no matching whole-process-tree RSS benchmark. The nearest mechanical oracle contract is packaging/runtime self-containment: `apps/desktop/README.md:110,116,125,127` requires bundled runtimes and no system Node/pnpm dependency. Using PATH node/npm for mandatory boot work is a mechanical divergence from that contract and remains relevant to MEM-BASE-2, independent of the numeric RSS result.

Memory target authority is exact candidate `rust/migration/validation/memory-rss-harness/src/lib.rs:17-18`: 150 MiB total RSS and 16 MiB quiescent growth. Validation README lines 32-35 define base/light-use whole-app process-tree measurement.
