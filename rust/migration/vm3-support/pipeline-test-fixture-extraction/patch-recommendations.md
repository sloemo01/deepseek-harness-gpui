# Patch recommendations for the TypeScript-to-Rust pipeline

These are proposals only. Per lane constraints, no file under `rust/tools` was edited.

## 1. Add an actual fixture extraction stage

Current state: `rust/tools/TS2RUST.md:17` instructs lanes to extract fixtures, but there is no implementation. Add `rust/tools/ts2rust-fixture-extract.mjs` with a stable schema such as `dsh-ts2rust-fixtures-v1`.

Minimum extraction behavior:

- Parse `describe`, `it`, `test`, `it.each`, `test.each`, and `expect` AST nodes from oracle tests.
- Record oracle path plus 1-based line/column ranges.
- Capture compact table rows and literal input/output expressions where statically representable.
- Classify fixtures as `directly-executable`, `transliterated`, or `manual` using explicit evidence, not file location alone.
- Preserve invariant/property tests as invariant fixtures with deterministic seed/example instances.
- Emit counts and unextractable-test reasons; never silently drop tests.

Suggested manifest extension in `rust/tools/ts2rust_bundle.py`:

```diff
@@
     subprocess.run(cmd, check=True)
     subprocess.run(['node', str(tools / 'ts2rust-skeleton.mjs'), '--ir', str(ir_path), '--out', str(out)], check=True)
+    fixture_path = out / 'ts2rust-fixtures.json'
+    subprocess.run([
+        'node', str(tools / 'ts2rust-fixture-extract.mjs'),
+        '--root', args.repo_root,
+        '--out', str(fixture_path),
+        *files,
+    ], check=True)
     manifest = {
         'schema': 'dsh-ts2rust-bundle-v1',
@@
-        'skeletons': ['types.generated.rs', 'functions.generated.rs', 'components.generated.jsxmap', 'skeleton-index.json'],
+        'skeletons': ['types.generated.rs', 'functions.generated.rs', 'components.generated.jsxmap', 'skeleton-index.json'],
+        'fixtures': 'ts2rust-fixtures.json',
     }
```

The fixture extractor should resolve test files explicitly or through a `--tests` manifest; do not pretend implementation source files are test oracles.

## 2. Make the IR byte deterministic

`rust/tools/ts2rust-extract.mjs:136` inserts `new Date().toISOString()`. The repeated probe produced different SHA-256 hashes for identical inputs.

```diff
@@
 const ir = {
   schema: 'dsh-ts2rust-ir-v1',
   root,
-  generatedAt: new Date().toISOString(),
   fileCount: files.length,
   files: files.map(extractFile),
 }
```

If provenance is required, put it outside the canonical payload or supply an explicit `--provenance-json` sidecar. Do not include wall-clock data in content-addressed migration input.

## 3. Canonicalize TypeScript AST kind names before reverse lookup

The probe had 13 variable statements labeled `FirstStatement` and zero labeled `VariableStatement`. This follows from `ts.SyntaxKind[node.kind]` at `rust/tools/ts2rust-extract.mjs:23` returning the first enum alias.

```diff
@@
-const kind = node => ts.SyntaxKind[node.kind] ?? String(node.kind)
+const kind = node => {
+  if (ts.isVariableStatement(node)) return 'VariableStatement'
+  if (ts.isFunctionDeclaration(node)) return 'FunctionDeclaration'
+  if (ts.isClassDeclaration(node)) return 'ClassDeclaration'
+  if (ts.isInterfaceDeclaration(node)) return 'InterfaceDeclaration'
+  if (ts.isTypeAliasDeclaration(node)) return 'TypeAliasDeclaration'
+  if (ts.isEnumDeclaration(node)) return 'EnumDeclaration'
+  if (ts.isModuleDeclaration(node)) return 'ModuleDeclaration'
+  return ts.SyntaxKind[node.kind] ?? String(node.kind)
+}
```

Extend this predicate-first list for any other aliased kinds the pipeline consumes, and add a golden AST-kind test using variable, function, class, and export statements.

## 4. Render class skeletons and index their coverage

Probe evidence: 5 classes, 91 methods, 4 constructors, and 22 properties were present in IR, but the skeleton emitted no class artifacts. The loop at `rust/tools/ts2rust-skeleton.mjs:114-127` only handles interfaces, enums, aliases, and function declarations.

Add rendering along these lines:

```diff
@@
 function renderTypeAlias(decl) {
@@
 }
+
+function renderClass(decl) {
+  const name = upperCamel(decl.name || 'Anonymous')
+  const fields = (decl.members ?? [])
+    .filter(member => member.kind === 'PropertyDeclaration' && member.name)
+    .map(member => `    ${snake(member.name)}: ${rustType(member.type)},`)
+    .join('\n')
+  const methods = (decl.members ?? [])
+    .filter(member => ['Constructor', 'MethodDeclaration', 'GetAccessor', 'SetAccessor'].includes(member.kind))
+    .map(member => `    // TODO: port exact TypeScript ${member.kind} ${member.name ?? 'constructor'} from IR`)
+    .join('\n')
+  return `pub struct ${name} {\n${fields}\n}\n\nimpl ${name} {\n${methods}\n}\n`
+}
@@
-let index = { schema: 'dsh-ts2rust-skeleton-index-v1', sources: [], interfaces: [], enums: [], typeAliases: [], functions: [], jsxRoots: 0 }
+let index = { schema: 'dsh-ts2rust-skeleton-index-v1', sources: [], interfaces: [], enums: [], typeAliases: [], functions: [], classes: [], classMethods: 0, jsxRoots: 0 }
@@
+    if (decl.kind === 'ClassDeclaration') { typesOut += `\n// source: ${file.path}\n${renderClass(decl)}\n`; index.classes.push(decl.name); index.classMethods += (decl.members ?? []).filter(x => x.kind === 'MethodDeclaration').length }
```

The exact Rust ownership/lifecycle shape still requires human semantic conversion, but the skeleton should not omit the stateful API surface entirely.

## 5. Render variable-held functions and constants correctly

`functionParts` at `rust/tools/ts2rust-skeleton.mjs:99-107` admits `VariableStatement` structurally but returns `null` for it. After fixing kind naming, inspect arrow/function initializers:

```diff
@@
   if (decl.kind === 'FunctionDeclaration') {
@@
   }
+  if (decl.kind === 'VariableStatement') {
+    const rendered = []
+    for (const variable of decl.variables ?? []) {
+      const init = variable.initializer ?? ''
+      if (!init.includes('=>') && !init.startsWith('async function') && !init.startsWith('function')) continue
+      rendered.push(`pub fn ${snake(variable.name)}(/* TODO: params from initializer IR */) -> serde_json::Value {\n    todo!("port exact TypeScript body from migration IR")\n}\n`)
+    }
+    return rendered.length ? rendered.join('\n') : null
+  }
   return null
```

A stronger implementation should extract arrow-function parameters and bodies in the IR rather than reparsing initializer text in the renderer.

## 6. Stop lossy silent type mappings

At `rust/tools/ts2rust-skeleton.mjs:37`, every `number` becomes `f64`. This conflicts with exact sequence, time, turn, byte, token, and safe-integer contracts. Recommendations:

- Preserve numeric annotations and validation evidence in IR (`safeInteger`, `nonNegative`, `natural`, branded id, epoch milliseconds).
- Emit `i64`/`u64` only when supported by oracle evidence; otherwise mark `NUMERIC_REPRESENTATION_UNRESOLVED` in the skeleton index.
- Represent branded strings as newtypes rather than bare `String`.
- Never silently erase `undefined` versus `null` distinctions when session wire format depends on them.

## 7. Replace TSX content sniffing

`rust/tools/ts2rust-extract.mjs:101` treats `.ts` source as TSX when the text contains `</` or `/>`, including strings or comments.

```diff
@@
-  const isTsx = relative.endsWith('.tsx') || source.includes('</') || source.includes('/>')
+  const isTsx = relative.endsWith('.tsx')
```

If `.mts`/`.cts` or package-specific compiler faces matter, pass an explicit script-kind override derived from the package tsconfig rather than inspecting source text.

## 8. Close the validation loop

Fixture extraction is only useful if Rust results are compared mechanically. Add a validation contract, for example:

```json
{
  "schema": "dsh-ts2rust-validation-v1",
  "crate": "dsh-llm-llm",
  "unit": "rust/crates/llm/llm/src/units/u085a",
  "fixture": "model.assistant-stream.compact-expand-roundtrip",
  "mode": "directly-executable",
  "status": "pass|fail|manual|unimplemented",
  "evidence": "cargo test -p dsh-llm-llm stream_compact_expand_roundtrip --exact"
}
```

The bundler should emit fixture counts by domain/mode and a list of unextracted tests with reasons. Migration completion should require either a passing mechanical validation or an explicit manual oracle reference for every high-risk behavior.
