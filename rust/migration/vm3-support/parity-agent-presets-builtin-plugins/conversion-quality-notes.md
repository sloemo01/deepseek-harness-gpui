# TS2RUST / IR conversion quality notes — agent presets and built-in plugins

Scope: integrated head `57a22bc1c9747bb065bf72aa8a7435697f503641`. These are conversion risks inferred by comparing oracle TypeScript semantics with the migrated Rust layout. They are not broad IR dumps.

## Compact conversion metrics

- 230 unique plugin registration surfaces were inventoried; **62 include TSX** and **71 are classified `high-ui-jsx`** in `parity-matrix` because they are client/UI surfaces. Another **159** are behavior-bearing TypeScript even when not UI.
- **70 `!!js` occurrences** appear in the inventoried bundle/preset patch files. **31 inventoried rows** use conditional `disabled` expressions; other expressions interpolate config values.
- **11 structural Cordis groups** carry `isolate` maps. They are semantic composition nodes, not removable wrappers.
- Rust still contains **206 files** matching `Replace this placeholder` across all crates. In this lane's inventoried plugin surfaces, **40 surfaces** have at least one placeholder target unit even though no inventoried surface remains wholly placeholder at the integrated head.
- **41 Rust files** advertise cross-lane/local facade patterns (`Cross-lane facades`, `narrow local facades`, or integration-pass language). Those are conversion seams requiring canonical-type integration review, not automatic parity failures by themselves.

## High-risk oracle constructs the conversion must preserve

1. **Cordis YAML `!!js` is executable behavior, not string data.** Expressions use `ctx.get('profileContext')`, `ctx.headlessStartup.*`, `ctx.webStartup.*`, `process.platform`, `process.env`, `process.cwd()`, `dshHomePath()`, ternaries, nullish coalescing, `Number(...)`, and `process.getBuiltinModule('node:path'/'node:module').createRequire(baseUrl).resolve(...)` for skill paths. Losing the tag and treating values as strings (as generic YAML parsers do) changes enablement and config semantics. Rust has a `NodeJsBridge`, but no production instantiation was found outside tests.
2. **Preset declarations intentionally defer child interpolation.** Oracle `packages/preset/agent-preset/src/index.ts:11-22` uses `EntryGroup.key` and `plugins: z.array(z.any()).required()` so child expressions survive until child plugins activate. Rust `AgentPreset` correctly declares `defers_config_interpolation`, but without a production mounter the semantic endpoint is absent.
3. **Cordis group isolation is part of the behavior.** Presets isolate `planMode`, `compaction`, `toolResultPruner`, `workflowEngine`, and terminal services. A flattened IR that keeps only package names loses service containment and cross-preset isolation.
4. **Revision retention is object-identity and asynchronous-disposal behavior.** The oracle uses opaque scope keys, parent binding, `WeakMap`, reference counts, retired generations, and async collection. This cannot be reduced to a preset id string or synchronous global registry. Rust has lease/revision scaffolding, but the scoped Loader mount/binding implementation is missing.
5. **`TypertRemoteService` + `@Remote` metadata is wire behavior.** TypeScript remote annotations produce `agentPresets/list`, `read`, and `select`. Rust method names alone do not expose the wire. The client expects camelCase payloads and exact `RemoteError` discriminants such as `agent-preset/not-found`, `agent-preset/invalid`, and `agent-preset/locked`.
6. **Schemastery config is not plain serde.** `z.string().required()`, defaults, and especially `z.string().volatile()` carry validation and settings persistence semantics. The Rust registry factory reading `selectedDefault` as a plain string/null does not reproduce the volatile settings document lifecycle by itself.
7. **Plugin lifecycles are effect/disposal driven.** Oracle service-class and function plugins use `Service.init`, `ctx.effect`, `ctx.on`, disposers returned by registries, and sometimes async generator lifecycle. A one-shot Rust `apply` is insufficient unless it registers equivalent cleanup. The preset registry's declarer-owned unregister and generation retirement are a canonical example.
8. **Settings exposure is revisioned and volatile.** The preset default is a settings-backed value with expected-revision writes and a config-form gate. It cannot be represented as a static dropdown write. `u154b` explicitly requires `SettingsRemote::update(ns, patch, expectedRevision)`.
9. **Locale conversion must preserve runtime registration and fallback.** `ui-agent-preset` carries 47 copy keys in en/zh/ja/es/fr/de/ru/pt. The Rust `u154b/README.md:27` notes that the shared `Catalog` has no runtime namespace registration yet. Copy exists, but registration/integration remains unresolved.
10. **GPUI conversion is not mechanical JSX transcription.** The oracle React-ish client splits into u154a presentation/model/copy and u154b foreground stores/plugin wiring. `u154b` uses `Rc`/`RefCell` and must run on the GPUI foreground executor. Converting these controllers into async `Send` infrastructure or shared mutable state would violate the design.
11. **Slots and reactive bindings are behavior.** Header label order `-10`, Settings section order `20`, hero/seat bindings per Provider generation, late slot injection, conversation-scope mount/dispose, `connection/reset`, and `settings/document-updated` refreshes are part of the UI contract. Rendering lookalike views without those bindings is not parity.
12. **Tool exposure is config-dependent per preset.** Examples: minimal sets `tool-fs` `read=false`, `write=false`, `edit=false`, `readImage=true`; standard/ptc/cordis set `applyPatch=false`; bash/pwsh rows are platform-gated; workflow rows differ by preset. A single global static tool catalog is incorrect. Dynamic tool names are configuration-owned (`subagent`, `subagent_fork`, `workflow`) and are represented in the matrix as `dynamic-default:*` where statically resolvable.
13. **Model-visible text must remain exact.** Persona prefixes, the long plan-mode section, persistent shell descriptions, tool descriptions, and system-prompt complete/supersession semantics affect model behavior and snapshots. They are not interchangeable UI copy.
14. **Model-visible ⟺ logged.** Preset selection is a durable session event (`agent-preset/selected`) and drives projections/cold transcript behavior. Rust currently has only a standalone fold helper; the session-projection registration and selection append path are missing.
15. **Local facade headers are conversion debt markers.** Example `rust/crates/compaction/command-compact/src/units/u037a/mod.rs:8-20` states the real commands/compaction/agent seams are not implemented and local facades mirror the contracts until integration. Similar facade language appears in 41 files. Each facade needs a canonical-owner substitution check before behavioral signoff.

## Specific unhandled or risky conversions observed

- **No production `PresetMounter`:** trait scaffolding exists, but the scoped Loader tree, row audit, parent scope binding, retention and collection implementation is absent outside tests.
- **No remote bridge for presets:** client-side Rust types/controllers exist, but the Host-side remote endpoint surface does not.
- **No production `PromptRegistry` adapter:** persona defines a local abstraction but nothing connects it to core system-prompt admission/projection.
- **Config schema/profile-resolution units remain placeholders:** `app-boot` u093b/u093c/u093d are still literal placeholder files even though u093a gained substantial integrated code. Their assigned oracle files cover plugin enablement, config schema projection, and profile resolution.
- **Patch execution semantics remain a placeholder in `tool-fs`:** u107b owns `patch/execute.ts`, `patch/index.ts`, `patch/plan.ts`, `patch/preflight.ts`, and `patch/types.ts`; this is especially relevant because presets currently set `applyPatch=false` but users/config edits can enable it.
- **Plugin manager operations/tools remain placeholder units:** u094b/u094c cover installation, operations, patch, registry, run tree, tools, types, and versions. This directly affects built-in plugin management and the `tool-plugin-manager` rows in standard/cordis/ptc.
- **No GPUI app integration:** u154a/u154b are substantial, but `dsh-gpui` does not depend on or reference them. Conversion output exists as libraries, not user-visible product behavior.

## Recommended TS2RUST validation oracle

For each preset, validate as a composition rather than crate-by-crate presence:

1. Parse the exact oracle YAML including `!!js` tags and evaluate the matrix of profileContext/platform/env inputs.
2. Activate `standard`, `ptc`, `minimal`, and `cordis`; diff active row ids, disabled rows, group isolation, interpolated config, and activation diagnostics against the TypeScript Loader.
3. Inspect model-visible output: system prompt sections/order/complete flags, runtime-context suppression, tool names/schemas/descriptions, and plan-mode text.
4. Select each preset in a blank session through the remote API; verify durable `agent-preset/selected`, exact error payloads after first turn, tool refresh, restart projection, and child-agent revision inheritance.
5. Exercise Settings and GPUI interactions: roster load failure, broken preset, standard unavailable correction, locked refusal, guide document rendering, expected-revision conflict, locale switching, analytics, and slot disposal.
6. For every built-in row, compare service/tool registration and disposal in oracle tests versus native activation. Static `present-static` rows still require this behavioral pass.
