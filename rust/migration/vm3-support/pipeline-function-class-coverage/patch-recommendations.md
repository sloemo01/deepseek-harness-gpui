# Patch recommendations for the TypeScript-to-Rust pipeline

These recommendations are ordered by the severity measured in `coverage-report.json`. They are pipeline patches only; none is a manual migration of production implementation code.

## P0 — render class behavior that is already extracted

**Evidence.** 16/16 constructors, 166/166 methods, 23/23 getters, and 79/79 properties were structured in IR, but 205/205 constructors/methods/accessors were absent from `functions.generated.rs`. The renderer only handles free functions at `rust/tools/ts2rust-skeleton.mjs:99-107` and the dispatch loop at lines 114-122 has no class branch.

Recommended behavior:

1. Add a class renderer that emits one `struct` plus one `impl` migration skeleton per class.
2. Group overloads by owner/name and render only the implementation body-bearing overload once; retain other signatures as exact comments and structured `skeleton-index.json` entries.
3. Map constructors explicitly to `new` or a named constructor decision marker. TypeScript constructor parameter properties must become fields, not be silently dropped.
4. Carry `async`, `generator`, visibility, static, readonly, optional/rest/default parameter markers into the skeleton or index even when Rust cannot express the exact TypeScript construct directly.
5. Emit lifecycle methods (`dispose`, `close`, `cancel`, `stop`, `teardown`, `release`) into a required `lifecycle` checklist so ownership conversion cannot omit them.

Precise insertion point fragment:

```diff
--- a/rust/tools/ts2rust-skeleton.mjs
+++ b/rust/tools/ts2rust-skeleton.mjs
@@ function functionParts(decl) {
   ...
 }
+
+function renderClass(decl) {
+  const name = upperCamel(decl.name || 'Anonymous')
+  const members = decl.members ?? []
+  const fields = members.filter(x => x.kind === 'PropertyDeclaration')
+  const callableGroups = Map.groupBy(
+    members.filter(x => ['Constructor', 'MethodDeclaration', 'GetAccessor', 'SetAccessor'].includes(x.kind)),
+    x => `${x.kind}:${x.name ?? 'constructor'}`,
+  )
+  // Select the body-bearing overload where one exists; preserve all sibling
+  // signatures as comments/index entries rather than emitting duplicate Rust items.
+  ...
+  return { struct: `pub struct ${name} {\n...\n}\n`, impl: `impl ${name} {\n...\n}\n` }
+}
+
+function classStaticBlocks(decl) {
+  return (decl.members ?? []).filter(x => x.kind === 'ClassStaticBlockDeclaration')
+}
@@ for (const file of ir.files) {
   for (const decl of file.declarations) {
@@     const fun = functionParts(decl)
     if (fun) { functionsOut += `\n// source: ${file.path}\n${fun}\n`; index.functions.push(decl.name) }
+    if (decl.kind === 'ClassDeclaration') {
+      const rendered = renderClass(decl)
+      typesOut += `\n// source: ${file.path}\n${rendered.struct}\n`
+      functionsOut += `\n// source: ${file.path}\n${rendered.impl}\n`
+      index.classes ??= []
+      index.classes.push({ name: decl.name, source: file.path, members: (decl.members ?? []).length })
+    }
   }
 }
```

`Map.groupBy` is illustrative; use a local deterministic grouping helper if the pipeline must support a Node version without it.

## P0 — parse variable arrow functions and canonicalize `VariableStatement`

**Evidence.** 197/197 arrow functions had zero structured representation. The one direct exported const arrow in the corpus, `runNativeCommand` at `packages/util/native-command/src/runner.ts:25`, survived only as a raw initializer and was not rendered. `rust/tools/ts2rust-extract.mjs:121-122` stores variable initializers as strings. `rust/tools/ts2rust-skeleton.mjs:100` checks `VariableStatement`, but with the oracle's TypeScript 6.0.3 the serialized kind observed in IR is `FirstStatement`; even if the name matched, line 106 returns `null`.

Extractor fragment:

```diff
--- a/rust/tools/ts2rust-extract.mjs
+++ b/rust/tools/ts2rust-extract.mjs
@@
-const kind = node => ts.SyntaxKind[node.kind] ?? String(node.kind)
+const kind = node => {
+  const value = ts.SyntaxKind[node.kind] ?? String(node.kind)
+  return value === 'FirstStatement' ? 'VariableStatement' : value
+}
+
+function callableExpression(node, sf) {
+  if (!node || !(ts.isArrowFunction(node) || ts.isFunctionExpression(node))) return null
+  return {
+    expressionKind: kind(node),
+    params: params(node, sf),
+    returnType: typeText(node, sf),
+    body: node.body ? text(node.body, sf) : null,
+    async: modifiers(node).includes('AsyncKeyword'),
+    generator: Boolean(node.asteriskToken),
+    typeParameters: node.typeParameters?.map(x => text(x, sf)) ?? [],
+  }
+}
@@
-      Object.assign(declaration, { variables: statement.declarationList.declarations.map(x => ({ name: text(x.name, sf), type: typeText(x, sf), initializer: x.initializer ? text(x.initializer, sf) : null })) })
+      Object.assign(declaration, { variables: statement.declarationList.declarations.map(x => ({
+        name: text(x.name, sf),
+        type: typeText(x, sf),
+        initializer: x.initializer ? text(x.initializer, sf) : null,
+        callable: callableExpression(x.initializer, sf),
+      })) })
```

Skeleton fragment:

```diff
@@ function functionParts(decl) {
-  if (!decl.name || !(decl.kind === 'FunctionDeclaration' || decl.kind === 'VariableStatement')) return null
+  if (!(decl.kind === 'FunctionDeclaration' || decl.kind === 'VariableStatement')) return null
   if (decl.kind === 'FunctionDeclaration') {
     ...
   }
-  return null
+  return (decl.variables ?? [])
+    .filter(x => x.callable)
+    .map(x => renderCallableShell({
+      name: x.name,
+      params: x.callable.params,
+      returnType: x.callable.returnType,
+      async: x.callable.async,
+      generator: x.callable.generator,
+      sourceKind: 'variable arrow/function expression',
+    }))
+    .join('\n')
 }
```

`renderCallableShell` should be extracted from the existing function-rendering path rather than duplicating signature logic.

## P0 — add lifecycle/disposal parity checks

**Evidence.** Four lifecycle methods were present and none rendered: `packages/core/agent-loop/src/agent.ts:189`, `packages/core/agent-loop/src/index.ts:95`, `packages/session/session-projection/src/index.ts:72`, and `packages/session/session-projection/src/index.ts:435`.

Add a deterministic checklist to `skeleton-index.json`:

```json
{
  "lifecycle": [
    {
      "source": "packages/core/agent-loop/src/agent.ts",
      "line": 189,
      "owner": "ReactLoopAgent",
      "name": "cancel",
      "extraction": "structured",
      "rustSkeleton": "missing"
    }
  ]
}
```

Fail or at least report nonzero coverage when a source class/object with `dispose`, `close`, `cancel`, `stop`, `teardown`, or `release` has no corresponding Rust ownership plan. Do not silently map these to Drop without checking asynchronous cancellation and error ordering.

## P1 — extract interface/type-literal callable signatures

**Evidence.** 25 interface methods and 2 interface call signatures had zero structured signatures. For example, `AdapterRegistrationHandle` at `packages/llm/llm/src/index.ts:291-309` produced member entries with `kind`, `name`, and `type` only. The cause is `rust/tools/ts2rust-extract.mjs:90`, which includes method declarations but not method/call/construct signatures.

Precise extractor fragment:

```diff
@@ function members(node, sf) {
   return node.members.map(member => {
     const base = { kind: kind(member), name: nameText(member, sf), modifiers: modifiers(member), type: typeText(member, sf), optional: Boolean(member.questionToken), readonly: modifiers(member).includes('ReadonlyKeyword') }
-    if (ts.isMethodDeclaration(member) || ts.isFunctionDeclaration(member) || ts.isConstructorDeclaration(member) || ts.isGetAccessorDeclaration(member) || ts.isSetAccessorDeclaration(member)) {
-      return { ...base, params: params(member, sf), returnType: typeText(member, sf), body: member.body ? text(member.body, sf) : null, async: modifiers(member).includes('AsyncKeyword') }
+    if (ts.isMethodDeclaration(member) || ts.isMethodSignature(member) || ts.isCallSignatureDeclaration(member) || ts.isConstructSignatureDeclaration(member)
+      || ts.isFunctionDeclaration(member) || ts.isConstructorDeclaration(member) || ts.isGetAccessorDeclaration(member) || ts.isSetAccessorDeclaration(member)) {
+      return {
+        ...base,
+        params: params(member, sf),
+        returnType: typeText(member, sf),
+        body: member.body ? text(member.body, sf) : null,
+        async: modifiers(member).includes('AsyncKeyword'),
+        generator: Boolean(member.asteriskToken),
+        signatureOnly: !member.body,
+        typeParameters: member.typeParameters?.map(x => text(x, sf)) ?? [],
+      }
     }
+    if (ts.isClassStaticBlockDeclaration(member)) return { ...base, body: text(member.body, sf) }
```

For interfaces with callable members, render a Rust trait or a clearly marked trait-decision skeleton instead of only a serde struct. `rust/tools/ts2rust-skeleton.mjs:60` currently discards every non-`PropertySignature` member. A minimal structural improvement:

```diff
@@ function renderInterface(decl) {
   ...
 }
+
+function renderInterfaceTrait(decl) {
+  const callable = (decl.members ?? []).filter(x => ['MethodSignature', 'CallSignature', 'ConstructSignature'].includes(x.kind))
+  if (callable.length === 0) return ''
+  return `pub trait ${upperCamel(decl.name || 'Anonymous')}Behavior {\n${callable.map(renderTraitMethod).join('\n')}\n}\n`
+}
@@
-    if (decl.kind === 'InterfaceDeclaration') { typesOut += `\n// source: ${file.path}\n${renderInterface(decl)}\n`; index.interfaces.push(decl.name) }
+    if (decl.kind === 'InterfaceDeclaration') {
+      typesOut += `\n// source: ${file.path}\n${renderInterface(decl)}\n${renderInterfaceTrait(decl)}\n`
+      index.interfaces.push(decl.name)
+    }
```

A call signature `(): void` has no member name. Give it an explicit role such as `call` in the trait/index rather than dropping it or colliding with `constructor`.

## P1 — recursively extract object literals, nested functions, and module declarations

**Evidence.** 21/21 object-literal behavior constructs, 202/202 nested/non-exported function-expression/arrow constructs, 6/6 type-literal methods, and 8/8 module-nested interface methods lacked structured IR nodes. Examples: `inboxProjectionDefinition` at `packages/core/agent-loop/src/inbox.ts:26-64` and `Events` at `packages/core/agent-loop/src/index.ts:188-199`.

Recommended schema change: add a top-level per-file `callables` array independent of `declarations`. Every function-like AST node gets one stable record:

```json
{
  "id": "packages/core/agent-loop/src/inbox.ts:30:object_literal_method:apply",
  "kind": "object_literal_method",
  "name": "apply",
  "ownerPath": "inboxProjectionDefinition",
  "line": 30,
  "endLine": 55,
  "exported": true,
  "migrationSurface": true,
  "params": [],
  "returnType": null,
  "body": "{ ... exact source ... }",
  "async": false,
  "generator": false,
  "typeParameters": []
}
```

Implementation direction:

```diff
@@ function extractFile(relative) {
   ...
-  const file = { path: relative, bytes: Buffer.byteLength(source), lines: source.split('\n').length, imports: [], exports: [], declarations: [], jsxRoots: [] }
+  const file = { path: relative, bytes: Buffer.byteLength(source), lines: source.split('\n').length, imports: [], exports: [], declarations: [], callables: [], jsxRoots: [] }
+  const visitCallable = (node, ownerPath = []) => {
+    // Record FunctionDeclaration, ArrowFunction, FunctionExpression,
+    // MethodDeclaration, MethodSignature, accessors, object literal members,
+    // and type literal callables exactly once, with positions and ownerPath.
+    ts.forEachChild(node, child => visitCallable(child, ownerPath))
+  }
+  visitCallable(sf)
```

Do not rely on enclosing `declaration.text` as the only preservation mechanism. Raw text prevents total loss but makes downstream conversion non-deterministic because every consumer must reparse TypeScript ad hoc.

For `ModuleDeclaration`, recurse into nested statements instead of storing only `moduleBody` at `rust/tools/ts2rust-extract.mjs:123-124`; declaration merging is part of the oracle API surface.

## P1 — preserve exact parameter semantics instead of flattening them

**Evidence.** 81 special parameter occurrences: 48 optional, 2 rest, 28 default, and 3 destructured. 78/81 were in structured extraction, but the renderer ignores the metadata at `rust/tools/ts2rust-skeleton.mjs:102`.

The extractor already captures `optional`, `variadic`, and `default` at `rust/tools/ts2rust-extract.mjs:77-84`. Keep that and add binding kind:

```diff
@@ function params(node, sf) {
   return node.parameters.map(param => ({
     name: text(param.name, sf),
     type: typeText(param, sf),
     optional: Boolean(param.questionToken),
     variadic: Boolean(param.dotDotDotToken),
     default: param.initializer ? text(param.initializer, sf) : null,
+    binding: ts.isObjectBindingPattern(param.name) ? 'object' : ts.isArrayBindingPattern(param.name) ? 'array' : 'identifier',
   }))
 }
```

Renderer requirements:

- Optional positional parameters are not ordinary required Rust parameters. Emit `Option<T>` only after an explicit arity/call-site decision is encoded in the index.
- Defaults require a builder, options struct, or generated overload helper; never drop the default silently.
- Rest parameters require a slice/vec plus call-site conversion; mark the original variadic arity in the index.
- Destructuring requires a Rust struct or positional replacement decision; do not run the binding pattern through `snake()` as if it were an identifier.

At minimum add `parameterSemantics` to `skeleton-index.json` so every one of these cases is a checkbox rather than hidden text.

## P1 — represent generators and async streams explicitly

**Evidence.** 8/8 generators lacked a generator flag or conversion model. `retainedImageBlocks` at `packages/llm/llm/src/request-images.ts:13` was rendered as `pub fn retained_image_blocks(...) -> Generator`, which is not a valid semantic conversion.

Extractor: add `generator: Boolean(node.asteriskToken)` to every callable record. Renderer/index:

```diff
@@
-    return `pub ${decl.async ? 'async ' : ''}fn ${snake(decl.name)}(${params}) -> ${ret} {\n    todo!("port exact TypeScript body from migration IR")\n}\n`
+    const generatorNote = decl.generator ? '    // TS-GENERATOR: choose Iterator/Stream and preserve yield ordering/backpressure.\n' : ''
+    return `pub ${decl.async ? 'async ' : ''}fn ${snake(decl.name)}(${params}) -> ${ret} {\n${generatorNote}    todo!("port exact TypeScript body from migration IR")\n}\n`
```

Better: do not use the bare TypeScript type name `Generator` as a Rust type. Record `yieldType`, `returnType`, and `nextParameterType` structurally where inferable, and require a lane-level `Iterator` versus `Stream` decision.

## P1 — group overloads and validate generated Rust uniqueness

**Evidence.** 13 signature-only declarations exist. The three top-level overload families in `packages/llm/llm/src/content.ts` each emitted three same-named Rust functions; `functions.generated.rs` has 204 shells but only 198 unique names.

Implementation requirements:

1. Group by `(file, owner, name)` before rendering.
2. Use the body-bearing implementation as the single shell.
3. Retain overload signatures in comments and `skeleton-index.json`.
4. Add a post-render validator that fails on duplicate `fn` names in one generated namespace unless intentional Rust overload-equivalent names are produced.

The validator can be a simple deterministic text pass initially; a Rust parser is not required for this specific duplicate detection.

## P1 — stop erasing function-typed values and generics

**Evidence.** 25 direct function-typed parameter occurrences plus 4 interface function properties were affected. 18 generic constructs and 22 type-parameter occurrences lacked structured generic metadata. Example: `runMaintenance<T>(job: (signal: AbortSignal) => Promise<T>)` at `packages/core/agent-loop/src/agent.ts:201`.

Recommendations:

- Add `typeParameters` and constraint/default text to all callable IR records.
- Add a function-type node representation rather than flattening arrow types through `upperCamel` in `rust/tools/ts2rust-skeleton.mjs:52`.
- Do not choose `fn`, `impl Fn`, `Box<dyn Fn>`, `Send`, `Sync`, or ownership mutability implicitly. Emit an explicit `TYPE_DECISION` index row with the exact TypeScript type and a conservative placeholder.
- Render Rust generics where the type parameter is already explicit: `fn run_maintenance<T>(...)` rather than an unresolved free `T`.

## P2 — add stable IDs and source spans

**Evidence.** 750/750 records lacked source positions. This audit had to match by file/name/kind/order; overloads and anonymous call signatures make that fragile.

Add these fields to every declaration/member/callable:

```diff
+pos: node.getStart(sf),
+end: node.end,
+line: sf.getLineAndCharacterOfPosition(node.getStart(sf)).line + 1,
+endLine: sf.getLineAndCharacterOfPosition(node.end).line + 1,
+id: `${relative}:${line}:${kind(node)}:${nameText(node, sf) ?? '(anonymous)'}`,
```

IDs need only be stable for the same input revision; they do not need to survive source edits.

## P2 — make oracle tests part of the deterministic bundle

**Evidence.** `rust/tools/TS2RUST.md:17` requires behavior fixtures from TypeScript tests, but `rust/tools/ts2rust_bundle.py:62-69` emits no test/oracle artifact. In this corpus there are 75 spec files and 83 test/fixture TypeScript files, none consumed.

Minimal deterministic addition to `ts2rust_bundle.py`:

```diff
--- a/rust/tools/ts2rust_bundle.py
+++ b/rust/tools/ts2rust_bundle.py
@@ import json
 import os
 import subprocess
 import sys
+import hashlib
 from pathlib import Path
+
+def package_test_inventory(repo_root, files):
+    rows = []
+    for source in files:
+        parts = Path(source).parts
+        if len(parts) >= 4 and parts[0] == 'packages' and parts[3] == 'src':
+            test_dir = Path(repo_root, *parts[:3], 'tests')
+            if test_dir.is_dir():
+                for test in sorted(test_dir.rglob('*.ts')):
+                    rows.append({
+                        'package': '/'.join(parts[:3]),
+                        'path': test.relative_to(repo_root).as_posix(),
+                        'sha256': hashlib.sha256(test.read_bytes()).hexdigest(),
+                        'spec': '.spec.' in test.name or '.test.' in test.name,
+                    })
+    return rows
@@
     manifest = {
         'schema': 'dsh-ts2rust-bundle-v1',
         'lane': args.lane,
         'file_count': len(files),
         'files': files,
         'ir': 'ts2rust-ir.json',
         'skeletons': ['types.generated.rs', 'functions.generated.rs', 'components.generated.jsxmap', 'skeleton-index.json'],
+        'oracleTests': 'oracle-tests.json',
     }
+    (out / 'oracle-tests.json').write_text(json.dumps({'schema': 'dsh-ts2rust-oracle-tests-v1', 'tests': package_test_inventory(args.repo_root, files)}, indent=2) + '\n')
```

This is only an inventory. The next step is a fixture runner that extracts pure-function expectations or snapshot-relevant cases and compares Rust behavior without requiring a broad workspace build.

## P2 — add a repeatable pipeline self-validation gate

Use `validate-function-class-coverage.mjs` in this artifact directory as the starting point for a production-owned validator. It already computes per-category source/IR/skeleton counts without cargo. A gate should fail when:

- structured executable extraction coverage decreases;
- class members are extracted but absent from skeletons;
- lifecycle methods have no conversion checklist entry;
- overload groups produce duplicate generated Rust names;
- generator/optional/default/rest/destructured metadata is present in source but absent from `skeleton-index.json`;
- oracle test inventory is empty for packages that have tests.

This converts the pipeline from a one-way generator into a measurable migration oracle while still leaving semantic Rust design explicit.
