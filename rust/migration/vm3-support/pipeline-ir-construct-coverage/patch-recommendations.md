# Patch recommendations for `rust/tools/ts2rust-extract.mjs` and consumers

Validation target: `/Users/devin/repos/deepseek-harness-gpui` at `57a22bc1c9747bb065bf72aa8a7435697f503641`.
These are proposals only; no repository pipeline file was edited. The most important changes are ordered first.

## Priority summary

1. **Correct parsing before extraction.** `rust/tools/ts2rust-extract.mjs:101-102` infers TSX from the bytes `</` or `/>` anywhere in a `.ts` file. Across 3,783 inventory files this misclassifies 41 `.ts` files; 2 files produce 116 parse diagnostics and lose real exports. Use extension-derived `ScriptKind` and fail loudly on parse diagnostics.
2. **Publish an IR v2 export model.** `rust/tools/ts2rust-extract.mjs:109-127` records every statement's raw text but does not structure `ExportDeclaration` or `ExportAssignment`; both are marked `exported: false`. This is incompatible with the authoritative-source claim in `rust/tools/TS2RUST.md:14` for barrel-heavy packages.
3. **Canonicalize `VariableStatement` and extract variable semantics.** The reverse `SyntaxKind` lookup at `ts2rust-extract.mjs:23` emits the alias `FirstStatement`; `file.exports` then uses that placeholder at line 127. Exported variable names are present under `variables`, but API export lists and skeletons miss them.
4. **Extract generic/type/decorator/signature metadata.** `params()` at lines 77-84 and `members()` at lines 87-95 omit type parameters, decorators, parameter modifiers, generator markers, method-signature parameters, and constructor parameter properties.
5. **Treat nested executable structures as first-class migration input.** Object literal methods, arrow/function expressions, namespace contents, static blocks, and JSX nested inside expressions are currently only opaque raw text. Raw text is useful evidence but is not a machine-readable conversion contract.
6. **Add oracle inputs to bundles.** `rust/tools/ts2rust_bundle.py:57-70` writes IR/skeletons/manifest only. Despite `TS2RUST.md:17`, 0/4,144 lane input references are tests/specs, so bundles carry no behavioral oracle mapping.

## Precise extractor patch fragments

The following fragments are intentionally scoped to the current extractor. They are not a complete rewrite; recursive object/type extraction and skeleton rendering require follow-on schema design.

### 1. Canonicalize kinds, select ScriptKind by extension, and fail on parse errors

```diff
--- a/rust/tools/ts2rust-extract.mjs
+++ b/rust/tools/ts2rust-extract.mjs
@@
-const kind = node => ts.SyntaxKind[node.kind] ?? String(node.kind)
+const kind = node => {
+  // SyntaxKind's reverse enum map exposes alias names such as FirstStatement.
+  if (ts.isVariableStatement(node)) return 'VariableStatement'
+  return ts.SyntaxKind[node.kind] ?? String(node.kind)
+}
@@
-  const isTsx = relative.endsWith('.tsx') || source.includes('</') || source.includes('/>')
-  const sf = ts.createSourceFile(relative, source, ts.ScriptTarget.ES2022, true, isTsx ? ts.ScriptKind.TSX : ts.ScriptKind.TS)
+  const scriptKind = relative.endsWith('.tsx') ? ts.ScriptKind.TSX
+    : relative.endsWith('.jsx') ? ts.ScriptKind.JSX
+    : /\.(mjs|cjs|js)$/.test(relative) ? ts.ScriptKind.JS
+    : ts.ScriptKind.TS
+  const sf = ts.createSourceFile(relative, source, ts.ScriptTarget.ES2022, true, scriptKind)
+  if (sf.parseDiagnostics?.length) {
+    const first = sf.parseDiagnostics[0]
+    const position = ts.getLineAndCharacterOfPosition(sf, first.start ?? 0)
+    throw new Error(`${relative}:${position.line + 1}:${position.character + 1}: ${ts.flattenDiagnosticMessageText(first.messageText, ' ')}`)
+  }
```

Rationale: correct-extension parsing of all 3,783 `.ts`/`.tsx` inventory files produced zero parse-diagnostic files in the audit; the current heuristic produced 116 diagnostics in two persistent-shell plugin files.

### 2. Add reusable type-parameter, decorator, and signature extraction

```diff
--- a/rust/tools/ts2rust-extract.mjs
+++ b/rust/tools/ts2rust-extract.mjs
@@
 const modifiers = node => (ts.canHaveModifiers(node) ? ts.getModifiers(node) ?? [] : []).map(x => kind(x))
+const typeParameters = (node, sf) => node.typeParameters?.map(param => ({
+  name: text(param.name, sf),
+  constraint: param.constraint ? text(param.constraint, sf) : null,
+  default: param.default ? text(param.default, sf) : null,
+  modifiers: modifiers(param),
+})) ?? []
+const decorators = (node, sf) => (ts.getDecorators(node) ?? []).map(x => text(x, sf))
+
+function signatureFields(node, sf) {
+  return {
+    typeParameters: typeParameters(node, sf),
+    params: params(node, sf),
+    returnType: typeText(node, sf),
+    body: node.body ? text(node.body, sf) : null,
+    async: modifiers(node).includes('AsyncKeyword'),
+    generator: Boolean(node.asteriskToken),
+    signatureOnly: !node.body,
+  }
+}
@@
   return node.parameters.map(param => ({
     name: text(param.name, sf),
     type: typeText(param, sf),
     optional: Boolean(param.questionToken),
     variadic: Boolean(param.dotDotDotToken),
     default: param.initializer ? text(param.initializer, sf) : null,
+    modifiers: modifiers(param),
+    decorators: decorators(param, sf),
+    parameterProperty: modifiers(param).some(x => ['PublicKeyword', 'PrivateKeyword', 'ProtectedKeyword', 'ReadonlyKeyword'].includes(x)),
   }))
```

Then use `...signatureFields(member, sf)` for `MethodDeclaration`, `Constructor`, accessors, **`MethodSignature`**, `CallSignatureDeclaration`, and `ConstructSignatureDeclaration`, and use it for top-level `FunctionDeclaration`. Include `decorators: decorators(member, sf)` and `typeParameters` in member/base output.

Exact coverage motivation: validation IR contained 38 top-level interface `MethodSignature` members but 0 had `params`; globally 1,935 interface method signatures carry 2,495 parameters.

### 3. Represent exports structurally and version the schema

A string-only `exports` array cannot represent star re-exports, aliases, type-only exports, or unresolved module enumeration. Prefer `schema: 'dsh-ts2rust-ir-v2'` with structured export records while keeping a corrected flat compatibility list during migration.

```diff
@@
-  const file = { path: relative, bytes: Buffer.byteLength(source), lines: source.split('\n').length, imports: [], exports: [], declarations: [], jsxRoots: [] }
+  const file = { path: relative, bytes: Buffer.byteLength(source), lines: source.split('\n').length, imports: [], exports: [], exportDetails: [], declarations: [], jsxRoots: [] }
   for (const statement of sf.statements) {
@@
+    if (ts.isExportDeclaration(statement)) {
+      const clause = statement.exportClause
+      const detail = {
+        kind: 'ExportDeclaration',
+        module: statement.moduleSpecifier?.text ?? null,
+        typeOnly: statement.isTypeOnly,
+        form: !clause ? 'star' : ts.isNamespaceExport(clause) ? 'namespace' : 'named',
+        namespace: clause && ts.isNamespaceExport(clause) ? clause.name.text : null,
+        named: clause && ts.isNamedExports(clause) ? clause.elements.map(x => ({
+          exported: x.name.text,
+          local: x.propertyName?.text ?? x.name.text,
+          typeOnly: x.isTypeOnly,
+        })) : [],
+        text: text(statement, sf),
+      }
+      file.exportDetails.push(detail)
+      file.declarations.push({ ...detail, name: null, exported: true, modifiers: modifiers(statement) })
+      for (const x of detail.named) file.exports.push(x.exported)
+      continue
+    }
+    if (ts.isExportAssignment(statement)) {
+      const detail = {
+        kind: 'ExportAssignment',
+        exportKind: statement.isExportEquals ? 'equals' : 'default',
+        expression: text(statement.expression, sf),
+        text: text(statement, sf),
+      }
+      file.exportDetails.push(detail)
+      file.declarations.push({ ...detail, name: statement.isExportEquals ? null : 'default', exported: true, modifiers: modifiers(statement) })
+      if (!statement.isExportEquals) file.exports.push('default')
+      continue
+    }
```

For exported variable statements, push every declaration-list name rather than `declaration.name ?? declaration.kind`:

```diff
@@
-    if (exported) file.exports.push(declaration.name ?? declaration.kind)
+    if (exported && ts.isVariableStatement(statement)) {
+      for (const variable of statement.declarationList.declarations) file.exports.push(text(variable.name, sf))
+    } else if (exported) file.exports.push(declaration.name ?? declaration.kind)
```

Validation motivation: 124/124 export declarations and 9/9 export assignments in the representative set were marked `exported: false`; 264 validation re-exported symbols were absent from `exports[]`.

### 4. Extract arrow/function variable initializers

```diff
@@
 function extractFile(relative) {
@@
     } else if (ts.isVariableStatement(statement)) {
-      Object.assign(declaration, { variables: statement.declarationList.declarations.map(x => ({ name: text(x.name, sf), type: typeText(x, sf), initializer: x.initializer ? text(x.initializer, sf) : null })) })
+      Object.assign(declaration, { variables: statement.declarationList.declarations.map(x => {
+        const variable = { name: text(x.name, sf), type: typeText(x, sf), initializer: x.initializer ? text(x.initializer, sf) : null }
+        if (x.initializer && (ts.isArrowFunction(x.initializer) || ts.isFunctionExpression(x.initializer))) {
+          Object.assign(variable, { initializerKind: kind(x.initializer), ...signatureFields(x.initializer, sf) })
+        }
+        return variable
+      }) })
```

This does not solve every nested callback, nor should it: the priority is exported/top-level function values. Globally 2,879 arrows are variable initializers; 20 are directly exported arrow variables.

### 5. Recurse into namespace blocks and important object literals

`moduleBody` at lines 121-124 is currently one opaque string. Refactor the statement loop into `extractStatements(statements, sf)` and use it recursively for `ModuleBlock`:

```diff
@@
     } else if (ts.isModuleDeclaration(statement)) {
-      Object.assign(declaration, { moduleBody: statement.body ? text(statement.body, sf) : null })
+      Object.assign(declaration, {
+        moduleKind: statement.name && ts.isStringLiteral(statement.name) ? 'module' : 'namespaceOrGlobal',
+        moduleBody: statement.body ? text(statement.body, sf) : null,
+        moduleDeclarations: statement.body && ts.isModuleBlock(statement.body) ? extractStatements(statement.body.statements, sf) : [],
+      })
     }
```

For object literals, do not copy the entire TypeScript AST indiscriminately. Add a bounded `objectLiteralMembers()` extractor for object literals directly assigned to exported variables or passed as tool/service definitions, capturing `MethodDeclaration`/`GetAccessor`/`SetAccessor` name, params, return type, body, async/generator flags, and property initializers. Validation found 39 such methods/accessors in only 60 files; globally there are 700 in 277 files.

### 6. Preserve nested JSX in expression containers and exact text

```diff
@@
-  if (ts.isJsxExpression(node)) return { type: 'expression', text: node.expression ? text(node.expression, sf) : '' }
+  if (ts.isJsxExpression(node)) {
+    const nested = []
+    if (node.expression) findJsx(node.expression, sf, nested)
+    return { type: 'expression', text: node.expression ? text(node.expression, sf) : '', jsx: nested }
+  }
   if (ts.isJsxText(node)) {
-    const value = node.getText(sf).replace(/\s+/g, ' ').trim()
-    return value ? { type: 'text', text: value } : null
+    const raw = node.getText(sf)
+    const value = raw.replace(/\s+/g, ' ').trim()
+    return value ? { type: 'text', text: value, rawText: raw } : null
   }
```

`findJsx` is a hoisted function declaration, so this mutual recursion is valid. It records the outermost nested JSX inside conditional/map expressions without treating every descendant twice. Globally 4,134 JSX nodes occur inside expression containers.

### 7. Preserve comments as trivia evidence

Add leading/trailing comment ranges to files and declarations. At minimum:

```diff
@@
 function extractFile(relative) {
@@
-    const declaration = { kind: kind(statement), name: nameText(statement, sf), exported, modifiers: modifiers(statement), text: text(statement, sf) }
+    const leading = ts.getLeadingCommentRanges(source, statement.pos) ?? []
+    const declaration = {
+      kind: kind(statement), name: nameText(statement, sf), exported, modifiers: modifiers(statement), text: text(statement, sf),
+      leadingComments: leading.map(x => ({ text: source.slice(x.pos, x.end), pos: x.pos, end: x.end, kind: x.hasTrailingNewLine ? 'lineOrBlockBeforeStatement' : 'attached' })),
+    }
```

A complete implementation should also collect trailing file trivia and avoid duplicating comments shared between adjacent statements. The audit found 19,241/38,646 comments (49.79%) outside every top-level statement text span.

## Skeleton/renderer recommendations

These are pipeline-consumer changes rather than extractor-only patches:

1. `rust/tools/ts2rust-skeleton.mjs:117-121` handles only interfaces, enums, aliases, and function declarations. Add explicit class rendering/indexing (`classes`, `methods`, `constructors`) even if output is a checklist rather than Rust code. Validation IR had 40 classes; the skeleton index has no class collection.
2. `renderInterface()` at `ts2rust-skeleton.mjs:59-66` emits only `PropertySignature`; 38 validation interface methods were dropped. The generated evidence during validation was a `ProcessShutdown` Rust struct with an empty body (lines 73-77 of the temporary skeleton; temporary output was removed after metrics extraction). Render method signatures into a trait or an explicit non-compiling contract section.
3. `functionParts()` at `ts2rust-skeleton.mjs:99-107` nominally accepts `VariableStatement` but returns `null` for it; with the current alias it would not even match. Emit exported arrow/function values after extractor support lands.
4. Do not silence `Promise<T>` erasure, `AsyncIterable`, generators, or branded/opaque types in `rustType()` (lines 30-54). Add explicit `semanticReview` markers in skeleton-index.json instead of producing plausible but wrong Rust types.

## Bundle/oracle recommendations

1. Extend `bundle-manifest.json` with `oracles`: owning TypeScript tests, snapshot names, commands, extraction status, and CSS/locale/static asset references. The current manifest at `rust/tools/ts2rust_bundle.py:62-70` has only source files and generated artifact names.
2. Fail the bundle when extractor diagnostics, unsupported input extensions, or unversioned IR schema are encountered. Silent recovery is incompatible with deterministic migration.
3. Include a compact `construct-coverage` summary in every lane bundle so owners can see counts of re-exports, generics, decorators, object methods, arrows, async generators, overloads, JSX expression nesting, and comments before starting implementation.
