# Static analysis at exact candidate 6839679c8d6163bd9a392e397c242a1b385b661f

Memory contract: exact candidate `rust/migration/validation/memory-rss-harness/src/lib.rs:17-18` defines the whole-process-tree RSS budget as 150 MiB and quiescent growth budget as 16 MiB. Exact candidate `rust/migration/validation/README.md:30-36` requires the real `dsh-gpui` shell and `dsh` Host in an isolated desktop profile, complete-process-tree `ps` RSS sampling, and base/light-use enforcement.

Mechanical source inspection shows the legacy Node compatibility payload path remains present at exact candidate, though it moved from `rust/apps/dsh/src/runtime_boot.rs` in stale fleet45/fleet52 evidence to `rust/apps/cli/src/profile_resolution.rs`:

- `rust/apps/cli/src/profile_resolution.rs:24-41` collects admitted legacy entries and materializes the payload before activation.
- `rust/apps/cli/src/profile_resolution.rs:275-316` writes `legacy-payload-materializer.mjs` and invokes `node` (`DSH_NODE_EXECUTABLE` or PATH `node`).
- `rust/apps/cli/src/profile_resolution.rs:65-73` creates a `NodeJsBridge` and registers `RuntimeLegacyResolver`; `:413-520` writes the immutable runtime resolution loader.
- `rust/apps/cli/src/legacy-payload-materializer.mjs:136-145` installs TypeScript through PATH `npm` when absent.
- `rust/apps/cli/src/legacy-payload-materializer.mjs:383-389` installs external runtime dependencies through PATH `npm`.

Mechanical oracle comparison: the TypeScript Desktop oracle does not provide an RSS benchmark, so there is no oracle performance number to copy. It does state packaging/runtime contracts relevant to attribution: `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:110` says Desktop carries independent Python, Node.js and pnpm distributions; line 125 says the application must run without a system Node.js or pnpm installation; lines 126-127 require complete production dependency tree and exclusive ownership of executable package state. The exact candidate Rust implementation's PATH `node`/`npm` fallback is mechanically divergent from that contract when source checkout materialization occurs.

fleet45 treatment: fleet45/fleet52 evidence is stale input only. The runtime result must come from exact 6839679c binaries and fresh measurements. Static memory-relevant legacy payload behavior remains present in exact candidate, but file/line ownership changed; older evidence must not be copied blindly.
