# Pipeline function/class coverage validation

Validated rewrite baseline `gpui-rust-rewrite` at `4e26708c6bbcd74823115e1e50aa333a6556a00e` against TypeScript oracle `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`. The updated extractor resolved the oracle's own `typescript` package through `createRequire`; no `node_modules/typescript` symlink was recreated or used.

## Scope and method

Representative production corpus: 45 `.ts` files across six packages, listed in `validation-files.txt`:

- `packages/core/agent-loop`
- `packages/core/session`
- `packages/llm/llm`
- `packages/session/session-projection`
- `packages/shell/shell`
- `packages/util/native-command`

The oracle AST inventory counts unique behavior-bearing nodes. `structured` means the IR has parsed callable/property fields such as `params`, `returnType`, `body`, `type`, or `initializer`; `raw_text_only` means the source survives only inside `declaration.text`, `moduleBody`, or an unparsed initializer string. Skeleton presence means a same-named shell exists in `functions.generated.rs`; it does not mean the Rust signature is valid or semantically faithful.

## Headline metrics

- 750 total behavior/contract constructs; 634 executable behavior constructs.
- Structured extraction: 488/750 total constructs (65.07%); 409/634 executable constructs (64.51%).
- Raw-text-only extraction: 238/750 (31.73%); partial/no-signature extraction accounts for the remaining 24/750 (3.20%). No inventoried construct was wholly absent from the bundle because enclosing raw text remains.
- Skeleton coverage: 204/750 total constructs (27.20%) and 204/634 executable constructs (32.18%) have a shell.
- Those 204 shells are only 198 unique Rust function names: three overload families are emitted three times each (`project_files_to_text`, `project_offloaded_images`, `project_images_for_text_model`), so the generated file is not compilable as Rust even before missing types are considered.
- Async: 54 async constructs in source; only 17/54 (31.48%) survive as `async fn` shells. The 17/17 async top-level function declarations are rendered correctly as `async`; the loss is from classes, arrows, and object methods.
- Generators: 8/8 (100%) lack a generator marker/conversion model. One top-level generator is rendered as ordinary `pub fn retained_image_blocks(...) -> Generator`.
- Special parameters: 81 occurrences of optional/default/rest/destructured parameters; 78/81 are in structured IR nodes, but 0/81 have faithful Rust parameter semantics. 31/81 occur in rendered free functions and are misrepresented there; 50/81 are in constructs not rendered at all.
- Lifecycle methods: 4/4 disposal/lifecycle methods are absent from skeleton output. Nine broader lifecycle-named constructs exist when lifecycle properties/closures are included.
- Test/oracle evidence: the six packages contain 83 TypeScript test/fixture files, including 75 spec files. The bundle consumes 0 of them and emits no oracle fixture manifest.

## Per-package results

| package | constructs | structured extraction | raw-text-only | partial/no signature | shells in `functions.generated.rs` |
|---|---:|---:|---:|---:|---:|
| `packages/core/agent-loop` | 186 | 108 (58.06%) | 76 | 2 | 11 (5.91%) |
| `packages/core/session` | 207 | 157 (75.85%) | 46 | 4 | 66 (31.88%) |
| `packages/llm/llm` | 243 | 157 (64.61%) | 78 | 8 | 93 (38.27%) |
| `packages/session/session-projection` | 66 | 30 (45.45%) | 29 | 7 | 2 (3.03%) |
| `packages/shell/shell` | 8 | 5 (62.50%) | 0 | 3 | 1 (12.50%) |
| `packages/util/native-command` | 40 | 31 (77.50%) | 9 | 0 | 31 (77.50%) |

The high `util/native-command` percentage is mostly free-function coverage; it still omits the exported const arrow at `packages/util/native-command/src/runner.ts:25`.

## Construct-level survival

| construct | source count | structured IR | partial IR | raw only | rendered shell |
|---|---:|---:|---:|---:|---:|
| function declarations | 204 | 204 | 0 | 0 | 204 |
| arrow functions | 197 | 0 | 0 | 197 | 0 |
| function expressions | 6 | 0 | 0 | 6 | 0 |
| class constructors | 16 | 16 | 0 | 0 | 0 |
| class methods | 166 | 166 | 0 | 0 | 0 |
| class get accessors | 23 | 23 | 0 | 0 | 0 |
| class properties | 79 | 79 | 0 | 0 | 0 |
| class static blocks | 1 | 0 | 1 | 0 | 0 |
| interface methods | 25 | 0 | 17 | 8 | 0 |
| interface call signatures | 2 | 0 | 2 | 0 | 0 |
| interface function properties | 4 | 0 | 4 | 0 | 0 |
| object literal methods | 5 | 0 | 0 | 5 | 0 |
| object literal function properties | 14 | 0 | 0 | 14 | 0 |
| object literal get accessors | 2 | 0 | 0 | 2 | 0 |
| type-literal methods | 6 | 0 | 0 | 6 | 0 |

Key interpretation: extraction is strong for top-level function declarations and ordinary class members, but skeleton generation discards all class behavior. Extraction is weak for arrows, nested callables, object literals, interface callables, type literals, and module-nested interfaces. This is not one uniform failure; it is a split between extractor coverage gaps and renderer coverage gaps. All 198 body-bearing free functions have a shell, but six additional overload-signature shells make the generated Rust namespace invalid. Within the 79 class properties, 45 have initializer expressions; those initializers are preserved as raw strings, not parsed expression/callable nodes, and function-valued initializers are additionally represented in the arrow/function counts above.

## Severity-ranked findings

Critical:

1. **G002 — 205/205 class constructors, methods, and accessors (100%) are not rendered.** Example: `ReactLoopAgent` constructor and methods at `packages/core/agent-loop/src/agent.ts:135-201` are structured in IR but no `impl` exists. Root cause: `rust/tools/ts2rust-skeleton.mjs:99-107` only renders free `FunctionDeclaration`s and lines 114-122 never dispatch classes.
2. **G001 — the representative exported const arrow function is not rendered.** `runNativeCommand` at `packages/util/native-command/src/runner.ts:25` survives only as an initializer string. Root cause: `rust/tools/ts2rust-extract.mjs:121-122` stores unparsed variable initializers; `rust/tools/ts2rust-skeleton.mjs:99-106` nominally mentions `VariableStatement` but returns `null` for it, and TypeScript 6 stringifies the kind as `FirstStatement` anyway.
3. **G009 — 4/4 disposal/lifecycle methods (100%) are absent.** Evidence: `ReactLoopAgent.cancel` (`packages/core/agent-loop/src/agent.ts:189`), `FactoryOwnership.dispose` (`packages/core/agent-loop/src/index.ts:95`), `ProjectionHandle.dispose` (`packages/session/session-projection/src/index.ts:72`), and an object-literal `dispose` (`packages/session/session-projection/src/index.ts:435`).

High:

4. **G003 — 27/27 interface methods/call signatures (100%) lack structured callable parameters/returns.** `AdapterRegistrationHandle` at `packages/llm/llm/src/index.ts:291-309` becomes only bare `{kind, name, type}` member entries. Root cause: `rust/tools/ts2rust-extract.mjs:90` omits `ts.isMethodSignature`, `ts.isCallSignatureDeclaration`, and `ts.isConstructSignatureDeclaration`.
5. **G004 — 21/21 object-literal behavior constructs (100%) are raw text only.** Example: `inboxProjectionDefinition.init/apply/view` at `packages/core/agent-loop/src/inbox.ts:26-64`.
6. **G006 — 81/81 special parameter occurrences (100%) are not faithfully represented in Rust.** Extractor metadata exists for structured nodes (`optional`, `variadic`, `default` at `rust/tools/ts2rust-extract.mjs:77-84`), but the renderer ignores it at `rust/tools/ts2rust-skeleton.mjs:102`. Examples: `cancel(cause, options = {})` at `packages/core/agent-loop/src/agent.ts:189`; `releaseAbandoned?` at `packages/core/agent-loop/src/index.ts:128`; rest/conditional `opts` at `packages/core/session/src/index.ts:552-560`.
7. **G007 — 8/8 generators (100%) lack explicit stream/iterator semantics.** Evidence: generator function expressions at `packages/core/agent-loop/src/index.ts:573` and `packages/core/agent-loop/src/index.ts:583`, class generator `LlmRuntime.adapterStream` at `packages/llm/llm/src/index.ts:1050`, and top-level `retainedImageBlocks` at `packages/llm/llm/src/request-images.ts:13`.
8. **G011 — the sole class static block loses its executable body.** `Session` static initialization at `packages/core/session/src/index.ts:618-620` becomes only `{kind: "ClassStaticBlockDeclaration", name: null, type: null}` in IR.
9. **G012/G015 — type-literal contracts and module-nested interfaces are not structured.** Six type-literal methods are raw alias text; eight interface methods inside module declarations are raw `moduleBody` text, including `Events` at `packages/core/agent-loop/src/index.ts:188-199`.
10. **G013 — 29/29 function-valued parameters/properties are collapsed or omitted.** Example: `runMaintenance<T>(job: (signal: AbortSignal) => Promise<T>)` at `packages/core/agent-loop/src/agent.ts:201`; interface function properties at `packages/core/agent-loop/src/agent.ts:45-50` are struct fields rather than callable traits/closures.

Medium:

11. **G008 — 13 overload/signature-only declarations are ungrouped.** Six top-level function overload signatures produce duplicate Rust shells; seven class/abstract signatures are not rendered at all. Concrete duplicate output is visible for `projectFilesToText` at `packages/llm/llm/src/content.ts:188-205` and two sibling families at lines 238-255 and 281-288.
12. **G010 — 750/750 IR records lack source spans/stable node ids.** Validation had to match by file/name/kind/order, which is ambiguous for overloads and anonymous call signatures.
13. **G014 — 18 generic constructs (22 type-parameter occurrences) lose generic metadata.** `runMaintenance<T>` at `packages/core/agent-loop/src/agent.ts:201` and `raceAbortCall<T>` at `packages/core/agent-loop/src/index.ts:128` have no structured type-parameter list in IR or rendered Rust generics.
14. **G016 — 52/52 variable statements serialize as `FirstStatement` rather than canonical `VariableStatement`.** This TypeScript enum alias means the existing `VariableStatement` branch in `rust/tools/ts2rust-skeleton.mjs:100` cannot match the observed IR even before its unconditional `null` return is fixed.

## Missing test/oracle evidence

`rust/tools/TS2RUST.md:17` requires extracting behavior fixtures from existing TypeScript tests, but the implemented bundle manifest at `rust/tools/ts2rust_bundle.py:62-69` records only IR and generated skeletons. No test file inventory, hashes, expected-output fixture, or comparison command is produced. The representative packages have 75 spec files (83 test/fixture TypeScript files total), so oracle material exists but is currently outside the deterministic pipeline.

## Commands used

Final full-pipeline bundle command:

```sh
cd /Users/devin/repos/deepseek-harness-gpui && \
python3 rust/tools/ts2rust_bundle.py \
  --assignments /tmp/ts2rust-function-class-validation/assignments.json \
  --lane function-class-validation \
  --repo-root /Users/devin/repos/deepseek-harness \
  --tools-root /Users/devin/repos/deepseek-harness-gpui \
  --out /tmp/ts2rust-function-class-validation/lane-bundle
```

Observed output:

```text
wrote /tmp/ts2rust-function-class-validation/lane-bundle/ts2rust-ir.json: 45 files
wrote /tmp/ts2rust-function-class-validation/lane-bundle: 116 interfaces, 0 enums, 78 aliases, 204 functions, 0 jsx roots
wrote /tmp/ts2rust-function-class-validation/lane-bundle: 45 source files
```

Validation command:

```sh
node /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/pipeline-function-class-coverage/validate-function-class-coverage.mjs \
  --root /Users/devin/repos/deepseek-harness \
  --ir /tmp/ts2rust-function-class-validation/lane-bundle/ts2rust-ir.json \
  --bundle /tmp/ts2rust-function-class-validation/lane-bundle \
  --files /tmp/ts2rust-function-class-validation/files.txt \
  --out /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/pipeline-function-class-coverage
```

A direct extractor/skeleton invocation was also run during validation:

```sh
cd /Users/devin/repos/deepseek-harness-gpui && \
node rust/tools/ts2rust-extract.mjs --root /Users/devin/repos/deepseek-harness \
  --out /tmp/ts2rust-function-class-validation/ts2rust-ir.json \
  $(cat /tmp/ts2rust-function-class-validation/files.txt) && \
node rust/tools/ts2rust-skeleton.mjs \
  --ir /tmp/ts2rust-function-class-validation/ts2rust-ir.json \
  --out /tmp/ts2rust-function-class-validation/bundle
```

No cargo build, `cargo check`, production implementation edit, manifest edit, or git mutation was performed. Temporary pipeline output under `/tmp/ts2rust-function-class-validation` was removed after validation; `validation-files.txt` and `validation-assignments.json` are the durable copies needed to recreate the input inventory.
