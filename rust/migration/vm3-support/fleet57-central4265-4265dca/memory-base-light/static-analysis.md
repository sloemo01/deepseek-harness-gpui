# Static analysis: memory-base-light exact candidate

Exact candidate `4265dcaee0524760e053106a80a1dab890e3831f` retains the legacy JavaScript compatibility runtime path measured in the fleet56 immediate baseline. `rust/apps/cli/src/profile_resolution.rs` lines 24-41 collect admitted legacy entries and call `materialize_legacy_payload` during profile boot; lines 65-73 construct/register `NodeJsBridge` and `RuntimeLegacyResolver`; lines 275-316 write the embedded materializer and configuration under the Harness home, default to `node` from PATH when `DSH_NODE_EXECUTABLE` is unset, and execute it synchronously. `rust/apps/cli/src/legacy-payload-materializer.mjs` lines 136-147 and 383-389 default npm to PATH and perform npm installs.

The memory contract is exact-candidate `rust/migration/validation/memory-rss-harness/src/lib.rs` lines 1-7 and 17-18 plus `rust/migration/validation/README.md` lines 30-37: whole externally visible process-tree RSS, real shell and Host, isolated profile, 150 MiB base/light-use budget, and 16 MiB quiescent-growth budget.

Immediate-baseline mechanical comparison:

```text
exact candidate: 4265dcaee0524760e053106a80a1dab890e3831f
fleet56 immediate baseline: 71192adb8480ad4c6102f808a241edc620829e61
rust/apps/cli/src/profile_resolution.rs candidate_blob=61f8b864969381e47c06bd78be6a495dc0ad942c fleet56_blob=61f8b864969381e47c06bd78be6a495dc0ad942c identical=yes
rust/apps/cli/src/legacy-payload-materializer.mjs candidate_blob=f5721f23a18f07deecc7f910b9819703fcb93413 fleet56_blob=f5721f23a18f07deecc7f910b9819703fcb93413 identical=yes
rust/migration/validation/memory-rss-harness/src/lib.rs candidate_blob=c9581b527466c7cb596bafee4e25ac74dfdd5b40 fleet56_blob=c9581b527466c7cb596bafee4e25ac74dfdd5b40 identical=yes
rust/migration/validation/README.md candidate_blob=99a8741a20256aa492dd94fb091312201403348f fleet56_blob=99a8741a20256aa492dd94fb091312201403348f identical=yes
diff names relevant runtime/memory:

```

The TypeScript oracle does not define an equivalent measured RSS benchmark (oracle-search.txt), but `apps/desktop/README.md` lines 110, 125, 126 and 127 require bundled/independent runtimes, no system Node/pnpm dependency, complete production dependency tree, and exclusive executable package-state ownership. The Rust candidate's PATH-node/PATH-npm fresh-profile materialization is mechanically contrary to the runtime-independence oracle packaging contract and is independently visible in runtime process evidence.
