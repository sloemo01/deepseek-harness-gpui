# Patch recommendations — ts2rust type-mapping semantics

Proposals only; `rust/tools` was not edited. Ordered by impact. Each cites the exact location in baseline `4e26708c6b`.

## P0-1. Stop the silent garbage fallthrough in `rustType` (ts2rust-skeleton.mjs line 52)

Anything unrecognized must become a loud, greppable marker instead of a plausible concatenated identifier. This single change converts silent corruption into an explicit worklist.

```diff
-  else base = upperCamel(t.replace(/<.*$/, ''))
+  else if (/^[A-Za-z_$][A-Za-z0-9_$]*(\.[A-Za-z_$][A-Za-z0-9_$]*)*$/.test(t)) base = upperCamel(t.replace(/<.*$/, ''))
+  else base = `/* TS2RUST-UNSUPPORTED: ${t} */ serde_json::Value`
```

Also emit a per-file unsupported-construct count into `skeleton-index.json` so lanes can measure conversion coverage instead of eyeballing output.

## P0-2. Fix the `VariableStatement`/`FirstStatement` kind aliasing (ts2rust-extract.mjs line 23)

TypeScript's `SyntaxKind` enum reverse-maps `VariableStatement` to the alias string `'FirstStatement'` (verified on oracle typescript 6.0.3). Every one of the oracle's 2,606 `export const` statements is currently mislabeled and invisible to the skeleton.

```diff
-const kind = node => ts.SyntaxKind[node.kind] ?? String(node.kind)
+const kind = node => {
+  if (node.kind === ts.SyntaxKind.VariableStatement) return 'VariableStatement'
+  return ts.SyntaxKind[node.kind] ?? String(node.kind)
+}
```

(General alternative: compare numeric kinds with `ts.is*` guards everywhere and never round-trip kind names; other aliases such as `FirstStatement`/`FirstNode` collide the same way.)

Then extend `functionParts` in the skeleton to render exported arrow-function consts:

```diff
+  if (decl.kind === 'VariableStatement') {
+    for (const v of decl.variables ?? []) {
+      if (v.initializer?.includes('=>')) { /* extract params/body, render fn skeleton */ }
+    }
+  }
```

## P0-3. Capture `typeParameters` in the IR (ts2rust-extract.mjs lines 111-124)

373 generic declarations exist in the oracle; the IR currently drops all of them, making generated structs reference unbound `T` (invalid Rust).

```diff
+const typeParams = node => node.typeParameters?.map(p => ({
+  name: text(p.name, sf), constraint: p.constraint ? text(p.constraint, sf) : null,
+  default: p.default ? text(p.default, sf) : null,
+})) ?? []
```

Attach as `typeParameters` to interface, type-alias, function and class declarations, and render `pub struct Box<T>` / `pub fn name<T: Bound>(...)`. Where a default exists, record it in a comment — Rust has no type-parameter defaults in all positions.

## P0-4. Render discriminated unions as serde tagged enums

The dominant harness pattern (346 oracle files). In `renderTypeAlias`, detect unions whose members are object literals each containing a shared string-literal property (`type`/`kind`), and emit:

```rust
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
#[serde(tag = "type")]
pub enum SessionEvent {
    #[serde(rename = "started")]
    Started { at: f64 },
    #[serde(rename = "ended")]
    Ended { reason: String },
}
```

Also dedupe/collide-check literal-union variants: `'in-progress' | 'in_progress'` currently emits two identical `InProgress` variants (invalid Rust). Numeric literal unions (`0 | 1 | 2`, currently `pub type ExitCode = 012;` — invalid syntax) and template-literal unions need explicit markers per P0-1.

## P0-5. String enums need their values in serde representation (ts2rust-skeleton.mjs lines 70-74)

The IR already captures `value: "'red'"` per member; `renderEnum` discards it. Wire format silently changes from `"red"` to `"Red"`.

```diff
-  const variants = (decl.enumMembers ?? []).map(x => `    ${upperCamel(x.name)},`).join('\n')
+  const variants = (decl.enumMembers ?? []).map(x => {
+    const rename = x.value?.startsWith("'") ? `    #[serde(rename = ${JSON.stringify(x.value.slice(1, -1))})]\n` : ''
+    return `${rename}    ${upperCamel(x.name)},`
+  }).join('\n')
```

Numeric enums with explicit initializers need `#[serde(rename)]`-equivalent representation or `#[repr]` + explicit discriminants; at minimum emit a comment with the original values.

## P0-6. Extract interface method signatures (ts2rust-extract.mjs line 90)

`members()` checks `ts.isMethodDeclaration` (classes) but not `ts.isMethodSignature` (interfaces), so interface methods lose params and never reach the IR in usable form; `renderInterface` then drops them entirely (line 60), producing empty structs for method-only interfaces (`Repo`, `Methodical` in the corpus).

```diff
-    if (ts.isMethodDeclaration(member) || ...)
+    if (ts.isMethodDeclaration(member) || ts.isMethodSignature(member) || ...)
```

Skeleton should render interface methods as a `trait` with `fn` signatures and index signatures as a comment marker. At minimum, emit `// TS2RUST-DROPPED: method get(key: string): string | undefined` lines so nothing vanishes silently.

## P1-7. Rust keyword and std-name escaping (ts2rust-skeleton.mjs `snake`/`renderInterface`)

174 oracle members are named `type`/`match`/`loop`/`ref`/`box`/`move`/`mut`/…. Use raw identifiers (`pub r#type:`) with `#[serde(rename = "type")]`, and qualify or rename types colliding with the std prelude (`Box`, `String`-like collisions already fine, but `Box`/`Result`/`Option` as interface names collide).

## P1-8. Branded types → newtype structs (76 oracle files; AGENTS.md mandates branded ids)

Detect the intersection pattern `string & { readonly __brand: 'X' }` in `renderTypeAlias` and emit:

```rust
#[derive(Clone, Debug, Eq, PartialEq, Hash, serde::Deserialize, serde::Serialize)]
#[serde(transparent)]
pub struct SessionId(String);
```

## P1-9. Promise/async semantics markers

`Promise<T>` unwrap (line 49) erases async-ness for non-async contexts (type aliases, properties, non-async function returns). Render `Promise<T>` in non-async-fn positions as `impl Future<Output = T>` marker comment or `TS2RUST-ASYNC` annotation so lanes must consciously convert. Also discriminate integer numbers: harness timestamps/counts are ints — map by name heuristics or emit `f64 /* TS2RUST-INT? */` review markers.

## P1-10. Fix the TSX heuristic and check parse diagnostics (ts2rust-extract.mjs lines 99-102)

A `.ts` file whose only trigger is a string literal containing `"</div>"` gets parsed as TSX; 14 oracle `.ts` files match. Use extension only, or fall back: parse as TS, and if `parseDiagnostics` are non-empty and the source looks like JSX, reparse as TSX — but always surface diagnostics:

```diff
+  const errors = sf.parseDiagnostics?.filter(d => d.category === ts.DiagnosticCategory.Error) ?? []
+  if (errors.length) file.parseErrors = errors.map(d => ts.flattenDiagnosticMessageText(d.messageText, ' '))
```

## P1-11. Preserve null/undefined/optional distinctions for serde

`a?: string` (absent) vs `c: string | null` (explicit null) both become `Option<String>` but need different serde annotations (`#[serde(default)]`/`skip_serializing_if` vs plain `Option`). Record the distinction in the skeleton as serde attributes: `Option`+`#[serde(default)]` for `?`/`undefined`, plain `Option` for `| null`, double-Option or explicit marker for `| null | undefined`. Fix the bare-`undefined` case mapping to `Option<Value>` (empty-string upperCamel → `'Value'`): after stripping, if `t` is empty, the type is pure `undefined`/`null` and should render `()`.

## P1-12. Add builtin type mappings and tuple support

- `Uint8Array`/`ArrayBuffer` → `Vec<u8>` (or `bytes::Bytes` marker), `Date` → `chrono::DateTime<chrono::Utc>` marker, `bigint` → `i128` review marker, `RegExp`/`Error`/`symbol` → explicit unsupported markers.
- `[A, B]` tuples → `(A, B)`; labeled/readonly tuples strip labels/readonly with a comment.
- `Record` with non-string keys: `Record<number, V>` → `std::collections::HashMap<u64, V>` (5 oracle occurrences) with a JSON-key-stringification warning comment, since serde JSON maps require string keys.

## P2-13. Ship a regression corpus in the pipeline itself

`rust/tools` currently has no fixtures or tests; every gap above shipped silently. Land `corpus/tricky-types.ts` from this audit (or a copy) plus a golden-output test runner that fails when unsupported-marker counts regress. Also render class declarations (currently zero output — classes are the harness lifecycle/dispose idiom) as struct + impl skeletons or at minimum explicit `TS2RUST-DROPPED: class X` markers.
