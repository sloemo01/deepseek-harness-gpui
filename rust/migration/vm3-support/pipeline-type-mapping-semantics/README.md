# Pipeline type-mapping semantics audit — `pipeline-type-mapping-semantics`

Baseline: `gpui-rust-rewrite` at `4e26708c6b` (`/Users/devin/repos/deepseek-harness-gpui`), oracle `/Users/devin/repos/deepseek-harness`, oracle TypeScript `6.0.3` (resolved by the extractor itself via `createRequire`, ts2rust-extract.mjs lines 14-15).

## Commands used

```sh
# corpus extraction (absolute corpus path passes through path.resolve with oracle --root)
node rust/tools/ts2rust-extract.mjs --root /Users/devin/repos/deepseek-harness \
  --out /tmp/ts2rust-lane/ir.json \
  /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/pipeline-type-mapping-semantics/corpus/tricky-types.ts
node rust/tools/ts2rust-skeleton.mjs --ir /tmp/ts2rust-lane/ir.json --out /tmp/ts2rust-lane/skeleton
# oracle impact measurement
grep -rE '^export const ' packages/*/*/src --include='*.ts' | wc -l   # 2606
grep -rlE 'Branded<|__brand' packages/*/*/src --include='*.ts' | wc -l # 76
grep -rE '^(export )?(interface|type) [A-Za-z]+<' packages/*/*/src --include='*.ts' | wc -l  # 373
grep -rlE "type: '[a-z]" packages/*/*/src --include='*.ts' | wc -l   # 346
```

## Headline metrics

- Corpus validation cases: **41** (row-per-case in `gap-matrix.csv`), covering branded types, unions, intersections, literals, tuples, arrays/readonly, Record/Map/Set, Promise, function types, generics/defaults/constraints, indexed access, mapped/conditional/template literal types, optional/null/undefined, enum-like unions.
- **Pass: 8/41 (19.5%)** — only `number|null`, plain/nested/readonly arrays of primitives, `Record<string,V>`, one accidental nested-`Map` case, `Set<T>`.
- **Fail: 27/41 (65.9%)**, **partial: 6/41 (14.6%)**; **20 cases critical**.
- **7 cases generate syntactically invalid Rust** (duplicate enum variants, `pub type ExitCode = 012;`, unbound generic `T`, cyclic `pub type BaseId = BaseId;`, unresolved `Value`, Rust keyword field names `pub type:` / `pub match:` / `pub loop:` / `pub ref:`).
- **9+ cases silently corrupt semantics** while looking plausible: multi-type unions, intersections, tuples, function types, discriminated unions, string enums, recursive types all render as concatenated-PascalCase identifiers (e.g. `TypeStartedAtNumberTypeEndedReasonString`).

## Most consequential findings

1. **All 2,606 `export const` statements in the oracle are invisible to the skeleton.** TypeScript 6.0.3 reverse-maps `SyntaxKind.VariableStatement` to the enum alias name `'FirstStatement'` (verified empirically), so the extractor emits `kind: "FirstStatement"` (ts2rust-extract.mjs line 23), while the skeleton matches `decl.kind === 'VariableStatement'` (ts2rust-skeleton.mjs line 100). Zero arrow-function or const exports render.
2. **Discriminated unions — the core harness event pattern, 346 oracle files — render as garbage.** `SessionEvent`-style unions become `pub type X = TypeStartedAtNumberTypeEndedReasonString;` instead of `#[serde(tag = "type")]` enums.
3. **Generics are unrecoverable:** the extractor never captures `typeParameters` (ts2rust-extract.mjs lines 111-124) for interfaces, aliases, functions or classes; 373 generic declarations in the oracle. Generated structs reference unbound `T` (invalid Rust) and collide with std names (`Box`).
4. **String enums produce wrong wire format:** `enum Color { Red = 'red' }` renders variants without `#[serde(rename)]` — the extractor does capture `value: "'red'"` in the IR but `renderEnum` (ts2rust-skeleton.mjs lines 70-74) discards it. Silent protocol corruption.
5. **Branded types (76 oracle files, mandated by AGENTS.md) produce garbage identifiers** instead of newtype structs.
6. **Interface methods and index signatures are silently dropped** — `renderInterface` keeps only `PropertySignature` (line 60); extractor `members()` checks `isMethodDeclaration` but not `isMethodSignature` (line 90), so even params of interface methods never reach the IR. Empty structs result.
7. **`rustType`'s fallthrough (`upperCamel(t.replace(/<.*$/, ''))`, line 52) is the single root cause of most corruption**: any unrecognized type becomes a plausible-looking concatenated identifier with no error marker. Nothing distinguishes "converted" from "transliterated trash".
8. **TSX-heuristic misparse risk**: `.ts` files containing `</` or `/>` in string literals are parsed as TSX (line 101) and no parse diagnostics are ever checked; 14 oracle `.ts` files match the trigger.
9. **Null-vs-undefined collapse**: `a?: string`, `b: string | undefined`, `c: string | null` all become `Option<String>` — the serde distinction between absent, explicit null, and both is lost; bare `undefined` maps to `Option<Value>` (unresolved identifier) because the empty string upper-Camels to `'Value'`.
10. **The pipeline ships zero self-test fixtures** (`rust/tools` has 5 files, no tests) despite the determinism mandate; nothing caught any of the above.

## Artifacts

- `coverage-report.json` — machine-readable counts, per-case verdicts, oracle impact measurements.
- `gap-matrix.csv` — 41 rows, one per validation case, with generated-vs-expected evidence.
- `patch-recommendations.md` — exact pipeline improvements with unified diff fragments.
- `corpus/tricky-types.ts` — the compact tricky-type corpus (reusable as pipeline regression fixture).
- `structured-output.json` — structured output copy.

Temporary pipeline output under `/tmp/ts2rust-lane` was removed after use. No production scopes edited; no files under `rust/tools` modified — all recommendations are proposals only.
