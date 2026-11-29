# Static analysis at exact candidate c9ff5b7565c004d124b2c523119c712b01256938

Memory contract: exact candidate `rust/migration/validation/memory-rss-harness/src/lib.rs:17-18` defines the whole-process-tree RSS budget as 150 MiB and quiescent growth budget as 16 MiB. Exact candidate `rust/migration/validation/README.md:30-36` requires the real `dsh-gpui` shell and `dsh` Host in an isolated desktop profile, complete-process-tree `ps` RSS sampling, and base/light-use enforcement.

Mechanical source inspection shows the legacy Node compatibility path remains present at exact candidate:

- `rust/apps/dsh/src/runtime_boot.rs:390-431` writes `legacy-payload-materializer.mjs` and invokes `node` (`DSH_NODE_EXECUTABLE` or PATH `node`).
- `rust/apps/dsh/src/runtime_boot.rs:1067-1079` collects admitted legacy entries and materializes the payload before activation.
- `rust/apps/dsh/src/runtime_boot.rs:1108-1119` writes a legacy runtime resolution loader, constructs `NodeJsBridge`, and registers `RuntimeLegacyResolver`.
- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:136-145` installs TypeScript through PATH `npm` when absent.
- `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:383-389` installs external runtime dependencies through PATH `npm`.

Mechanical oracle comparison: the TypeScript Desktop oracle does not provide an RSS benchmark, so there is no oracle performance number to copy. It does state packaging/runtime contracts relevant to attribution: `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:110` says Desktop carries independent Python, Node.js and pnpm distributions; line 125 says the application must run without a system Node.js or pnpm installation; lines 126-127 require complete production dependency tree and exclusive ownership of executable package state. The exact candidate Rust implementation's PATH `node`/`npm` fallback is mechanically divergent from that contract when source checkout materialization occurs.

fleet45 treatment: fleet45 evidence is stale input only. The runtime result below must come from exact c9ff5b75 binaries and fresh measurements. Static memory-relevant legacy payload behavior is still present, though surrounding backend/runtime code changed since fleet45.
