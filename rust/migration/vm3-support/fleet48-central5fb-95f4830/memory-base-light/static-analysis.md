# Static analysis — memory-base-light fleet48

Exact candidate commit: `95f4830e7a686e3877023d3e25579d64674e42f2`  
fleet45 complete baseline commit: `94dca89161d346718661593dcac0d0b06be36273` (treated as stale until revalidated; not copied as a verdict)

## Mechanical source comparison

| file | fleet45 sha256 prefix | candidate sha256 prefix | identical |
|---|---:|---:|---|
| `rust/apps/dsh/src/runtime_boot.rs` | `afdb5154c110` | `797fd975a238` | False |
| `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs` | `aeae031ee377` | `aeae031ee377` | True |
| `rust/migration/validation/memory-rss-harness/src/lib.rs` | `f6d490d24cd7` | `f6d490d24cd7` | True |
| `rust/migration/validation/README.md` | `dce873e2f5bb` | `dce873e2f5bb` | True |

`runtime_boot.rs` changed only in compatibility-record shape/test adaptation visible in the fleet45→candidate diff: `ActivationKind::Legacy` gained/pattern-matches an additional field and test call sites pass an extra `None`. The memory-relevant materialization, PATH-node selection, npm invocation, bridge construction, payload overlay, and retained-activation behavior are unchanged. `legacy-payload-materializer.mjs` and `memory-rss-harness/src/lib.rs` are textually identical.

## Exact candidate findings

- Exact candidate `rust/migration/validation/memory-rss-harness/src/lib.rs:17-18` preserves the product memory gate constants: total RSS budget 150 MiB and quiescent-growth budget 16 MiB.
- Exact candidate `rust/migration/validation/README.md:32-35` defines the enforcement surface as real `dsh-gpui`/`dsh`, complete process tree `ps` RSS, base/light-use enforcement.
- Exact candidate `rust/apps/dsh/src/runtime_boot.rs:447-455` still selects `DSH_NODE_EXECUTABLE` or bare PATH `node` to spawn the legacy payload materializer.
- Exact candidate `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:136-145` still invokes `npm install` for TypeScript when absent; lines 388-392 invoke `npm install` for external runtime dependencies.
- Exact candidate `rust/apps/dsh/src/runtime_boot.rs:1018-1027` still constructs/configures the Node compatibility bridge; lines 1085-1123 materialize and overlay the legacy payload before bridge construction; lines 1237-1244 retire only metadata worker state while retained activations remain.

## TypeScript oracle comparison

No TypeScript-oracle fresh-boot whole-process-tree RSS benchmark was found. The applicable oracle is contractual packaging/runtime behavior in `/Users/devin/repos/deepseek-harness/apps/desktop/README.md`:

- line 110: Desktop carries independent Python, Node.js and pnpm distributions;
- line 116: private `runtime/bin` is not added to Host PATH;
- line 125: application must run without a system Node.js or pnpm installation;
- line 127: Desktop owns executable package/profile state exclusively.

The exact candidate's bare PATH `node`/`npm` compatibility materialization is therefore a mechanical divergence relevant to the fleet45 MEM-BASE-2 defect. Runtime RSS evidence is authoritative for MEM-BASE-1 and is collected separately under the serialized runtime lock.
