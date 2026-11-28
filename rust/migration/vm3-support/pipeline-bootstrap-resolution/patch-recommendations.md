# Patch recommendations for `rust/tools` TS-to-Rust pipeline

Validated baseline: `/Users/devin/repos/deepseek-harness-gpui` at `4e26708c6bbcd74823115e1e50aa333a6556a00e` (`gpui-rust-rewrite`). The upstream bootstrap fix is present at `rust/tools/ts2rust-extract.mjs:13-15`:

```js
const root = path.resolve(valueOf('--root', process.cwd()))
const oracleRequire = createRequire(path.join(root, 'package.json'))
const ts = oracleRequire('typescript')
```

I validated that design from `/tmp` with no `/Users/devin/repos/deepseek-harness-gpui/node_modules/typescript` symlink: the bundle command exited 0 for the two-file smoke input. I am therefore **not** proposing to duplicate that fix. The remaining recommendations make the oracle dependency explicit, validate CLI input before dependency loading, and close deterministic-output and conversion-contract gaps.

## P0 — add strict CLI parsing and actionable dependency preflight

Evidence: `rust/tools/ts2rust-extract.mjs:8-17`. Current behavior: `--bogus` can exit 0, `--root` without a value throws a raw `path.validateString` TypeError, `--help` exits 2, and a missing oracle `typescript` produces a raw CJS stack. The no-file check should happen before loading `typescript`.

Precise direction:

```diff
--- a/rust/tools/ts2rust-extract.mjs
+++ b/rust/tools/ts2rust-extract.mjs
@@ -4,20 +4,49 @@
 import fs from 'node:fs'
 import path from 'node:path'
 import { createRequire } from 'node:module'
+import { parseArgs } from 'node:util'
 
-const args = process.argv.slice(2)
-function valueOf(flag, fallback) {
-  const index = args.indexOf(flag)
-  return index >= 0 ? args[index + 1] : fallback
-}
-const root = path.resolve(valueOf('--root', process.cwd()))
-const oracleRequire = createRequire(path.join(root, 'package.json'))
-const ts = oracleRequire('typescript')
-const out = path.resolve(valueOf('--out', '-'))
-const files = args.filter((x, i) => !x.startsWith('--') && args[i - 1] !== '--root' && args[i - 1] !== '--out')
+const usage = 'usage: node rust/tools/ts2rust-extract.mjs --root <repo> --out <ir.json> <source-file>...'
+let parsed
+try {
+  parsed = parseArgs({
+    args: process.argv.slice(2),
+    allowPositionals: true,
+    strict: true,
+    options: {
+      help: { type: 'boolean', short: 'h', default: false },
+      root: { type: 'string', default: process.cwd() },
+      out: { type: 'string', default: '-' },
+    },
+  })
+} catch (error) {
+  console.error(error instanceof Error ? error.message : String(error))
+  console.error(usage)
+  process.exit(2)
+}
+if (parsed.values.help) {
+  console.log(usage)
+  process.exit(0)
+}
+const root = path.resolve(parsed.values.root)
+const out = path.resolve(parsed.values.out)
+const files = parsed.positionals
 if (files.length === 0) {
   console.error('no source files provided')
+  console.error(usage)
   process.exit(2)
 }
+const oracleRequire = createRequire(path.join(root, 'package.json'))
+let ts
+try {
+  ts = oracleRequire('typescript')
+} catch (error) {
+  if (error?.code !== 'MODULE_NOT_FOUND') throw error
+  console.error(`cannot resolve package 'typescript' from oracle root ${root}`)
+  console.error('install oracle checkout dependencies first; the rewrite checkout itself does not provide this module')
+  process.exit(2)
+}
```

The exact dependency-message wording can change, but the ordering should not: parse/validate CLI first, then resolve the oracle dependency, then read source files.

## P0 — repair skeleton CLI validation

Evidence: `rust/tools/ts2rust-skeleton.mjs:13-19`. `path.resolve('')` returns the cwd, so absent `--ir`/`--out` never trigger the usage guard. In validation, both no arguments and `--help` attempted to read the cwd and failed with raw `EISDIR`.

Use the same `parseArgs` pattern as above. At minimum, preserve raw optional values before resolving:

```diff
--- a/rust/tools/ts2rust-skeleton.mjs
+++ b/rust/tools/ts2rust-skeleton.mjs
@@ -13,8 +13,10 @@
-const irPath = path.resolve(valueOf('--ir', ''))
-const outDir = path.resolve(valueOf('--out', ''))
-if (!irPath || !outDir) {
+const irArg = valueOf('--ir')
+const outArg = valueOf('--out')
+if (!irArg || !outArg) {
   console.error('usage: node rust/tools/ts2rust-skeleton.mjs --ir <ir.json> --out <dir>')
   process.exit(2)
 }
+const irPath = path.resolve(irArg)
+const outDir = path.resolve(outArg)
```

This minimal diff fixes the unreachable guard but does **not** fix unknown flags or `--help`; strict `parseArgs` is still preferred.

## P0 — make the IR byte-for-byte deterministic

Evidence: `rust/tools/ts2rust-extract.mjs:136`; `rust/tools/TS2RUST.md:20`. Three identical extraction runs produced three different raw SHA-256 values solely because of `generatedAt`; canonical output with that field removed was identical in 3/3 runs.

Recommended schema-v2 change:

```diff
--- a/rust/tools/ts2rust-extract.mjs
+++ b/rust/tools/ts2rust-extract.mjs
@@ -133,9 +133,8 @@
 const ir = {
-  schema: 'dsh-ts2rust-ir-v1',
+  schema: 'dsh-ts2rust-ir-v2',
   root,
-  generatedAt: new Date().toISOString(),
   fileCount: files.length,
   files: files.map(extractFile),
 }
```

If provenance is required, put it in a separate sidecar or make it an explicit non-default `--generated-at` input. Do not mix wall-clock metadata into the deterministic payload.

## P1 — canonicalize variable statements and export names

Evidence: `rust/tools/ts2rust-extract.mjs:23,127`. TypeScript's `SyntaxKind.FirstStatement` aliases `VariableStatement`; the real backend smoke export `SHELL_ENV_ERROR_CODES` is reported as `FirstStatement`. The variable initializer is present in `variables`, so this is primarily a canonicalization/export-contract defect.

```diff
--- a/rust/tools/ts2rust-extract.mjs
+++ b/rust/tools/ts2rust-extract.mjs
@@ -20,7 +20,9 @@
-const kind = node => ts.SyntaxKind[node.kind] ?? String(node.kind)
+const kind = node => ts.isVariableStatement(node)
+  ? 'VariableStatement'
+  : ts.SyntaxKind[node.kind] ?? String(node.kind)
@@ -126,7 +128,11 @@
     file.declarations.push(declaration)
-    if (exported) file.exports.push(declaration.name ?? declaration.kind)
+    if (exported) {
+      if (declaration.variables) file.exports.push(...declaration.variables.map(x => x.name))
+      else file.exports.push(declaration.name ?? declaration.kind)
+    }
```

This is only a first step. `ExportDeclaration` nodes (`export { x as y }`, `export *`, `export default`) need an explicit structured schema rather than strings alone.

## P1 — extract interface method signatures and function-valued variables

Evidence: `rust/tools/ts2rust-extract.mjs:87-95,121-122`. `Widget.run(input: string)` loses `input` because `MethodSignature` is not included in method extraction. The async arrow function in `coverage-fixture.ts` is present only as an opaque initializer string.

Minimal interface-method correction:

```diff
@@ -87,7 +87,7 @@
-    if (ts.isMethodDeclaration(member) || ts.isFunctionDeclaration(member) || ts.isConstructorDeclaration(member) || ts.isGetAccessorDeclaration(member) || ts.isSetAccessorDeclaration(member)) {
+    if (ts.isMethodDeclaration(member) || ts.isMethodSignature(member) || ts.isFunctionDeclaration(member) || ts.isConstructorDeclaration(member) || ts.isGetAccessorDeclaration(member) || ts.isSetAccessorDeclaration(member)) {
```

For variable declarators, extend the object currently built at line 122. When `x.initializer` is `ts.isArrowFunction(x.initializer)` or `ts.isFunctionExpression(x.initializer)`, add a nested `function` object containing `params`, `returnType`, `body` and `async`. Do not attempt to reparse the initializer text later.

## P1 — stop dropping classes, constants and export surfaces in skeletons

Evidence: `rust/tools/ts2rust-skeleton.mjs:99-107,114-122`. Current mechanical top-level coverage was 2/4 (50%) on the real smoke inputs and 6/12 (50%) on the targeted fixture.

Required design, even if the implementation is larger than a precise fragment:

1. Add `classes`, `variables`/`constants` and `exports` arrays to `skeleton-index.json`.
2. Render class porting placeholders explicitly: fields, constructor params, methods, heritage and lifecycle/disposal members. The placeholder can be comments plus `todo!()` but must appear in the checklist.
3. Render constants as constants or static inventory entries with exact initializer source references.
4. Render arrow/function-expression variables as functions using structured extractor data.
5. Preserve export names, aliases, star exports and default-export metadata in a machine-readable export section.

## P1 — avoid incorrect semantic translations

### Enum initializers

Evidence: `rust/tools/ts2rust-skeleton.mjs:70-74`. `State.Ready = 'ready'` renders as `Ready` without serde rename. At minimum, string-valued members need exact renames:

```diff
@@ -70,9 +70,15 @@
 function renderEnum(decl) {
   const name = upperCamel(decl.name || 'Anonymous')
-  const variants = (decl.enumMembers ?? []).map(x => `    ${upperCamel(x.name)},`).join('\n')
+  const variants = (decl.enumMembers ?? []).map(x => {
+    const literal = x.value?.match(/^['"](.*)['"]$/)
+    const variant = upperCamel(x.name)
+    const rename = literal && literal[1] !== variant ? `    #[serde(rename = "${literal[1]}")]\n` : ''
+    return `${rename}    ${variant},`
+  }).join('\n')
   return `#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]\npub enum ${name} {\n${variants}\n}\n`
 }
```

Numeric and heterogeneous enums need an explicit representation decision, not silent unit variants.

### Unsupported indexed-access/`typeof` types

Evidence: `rust/tools/ts2rust-skeleton.mjs:52`; smoke output invents `TypeofSHELLENVERRORCODESNumber`, and fixture output invents `TypeofFLAGSNumber`.

Do not invent identifiers. Either implement indexed-access resolution through a checker-backed IR or emit an explicit placeholder and record it as unsupported in the index:

```diff
@@ -49,6 +49,8 @@
   else if (/^Promise<(.+)>$/.test(t)) base = rustType(t.match(/^Promise<(.+)>$/)[1])
+  else if (/^typeof\s+/.test(t) || /\[[^\]]+\]$/.test(t)) base = 'serde_json::Value'
   else if (/^'[^']*'(\s*\|\s*'[^']*')*$/.test(t) || /^"[^"]*"(\s*\|\s*"[^"]*")*$/.test(t)) base = 'String'
```

`serde_json::Value` is still lossy, so the index should carry `unsupportedTypes: [{ name, aliasType, reason }]`; silent substitution is not enough.

### Destructured props

Evidence: `ExitCodeBadge.tsx:10` becomes `pub fn exit_code_badge(label: serde_json::Value)`. Do not flatten object binding patterns into a single field name. At minimum use a `props` parameter and preserve the exact binding text in a comment; preferably generate a props struct from `{ label: string }` and destructure inside the body during manual completion.

## P1 — make the UI map machine-readable

Evidence: `rust/tools/ts2rust-skeleton.mjs:111,123-126`; smoke `components.generated.jsxmap` is not parseable as one JSON document (`JSONDecodeError` at line 1 column 1). Write a single `components.generated.json`:

```json
{
  "schema": "dsh-ts2rust-components-v1",
  "roots": [
    { "source": "packages/.../ExitCodeBadge.tsx", "tree": { "type": "element" } }
  ]
}
```

A human-readable `.jsxmap` can remain as a derived view, but the authoritative oracle should be machine-readable.

## P2 — correct line metadata

Evidence: `rust/tools/ts2rust-extract.mjs:103`; newline-terminated files are overcounted by one (28→29, 17→18, fixture 21→22).

```diff
@@ -100,7 +100,7 @@
-  const file = { path: relative, bytes: Buffer.byteLength(source), lines: source.split('\n').length, imports: [], exports: [], declarations: [], jsxRoots: [] }
+  const file = { path: relative, bytes: Buffer.byteLength(source), lines: source.length === 0 ? 0 : source.split('\n').length - (source.endsWith('\n') ? 1 : 0), imports: [], exports: [], declarations: [], jsxRoots: [] }
```

## P2 — make bundle output hermetic and failures actionable

Evidence: `rust/tools/ts2rust_bundle.py:55-61`. The script reuses a nonempty output directory; a preexisting `stale.txt` survived a successful bundle. `subprocess.run(..., check=True)` also exposes raw `CalledProcessError` if extraction or rendering fails.

Recommended behavior:

1. Refuse a nonempty `--out` unless `--clean` is explicitly passed.
2. Generate into a temporary sibling directory, then publish/rename only after extractor and skeleton both succeed.
3. Validate `--repo-root`, `--tools-root`, assignment JSON shape and source-file existence before spawning Node.
4. Catch `CalledProcessError` and exit with a concise message naming the failed stage and stderr path or content.

## P2 — update documentation and add permanent oracle tests

`rust/tools/TS2RUST.md` should state:

- The extractor intentionally resolves `typescript` through `--repo-root` (`createRequire(<oracle>/package.json)`), so the oracle checkout must have installed dependencies; the rewrite checkout does not need `node_modules/typescript`.
- Whether IR is syntax-only or checker-backed. Today it is syntax-only (`createSourceFile` at `ts2rust-extract.mjs:102`).
- The exact determinism contract after removing or externalizing `generatedAt`.
- The machine-readable schemas and ownership of expected-output tests.

No checked-in pipeline tests or expected-output fixtures were found under `rust/tools`/nearby validation paths. Add a permanent two-file fixture (one small backend file, one TSX file), a canonical IR snapshot, skeleton-content snapshots, CLI failure tests and a dependency-preflight test. Adjacent behavior oracles already exist in the TypeScript tree, for example `/Users/devin/repos/deepseek-harness/packages/shell/shell-env/tests/shell-env.spec.ts:196,208` and `/Users/devin/repos/deepseek-harness/packages/client/ui-tool/tests/terminal-card.client.spec.tsx:70-73`, but the pipeline currently neither discovers nor records them.
