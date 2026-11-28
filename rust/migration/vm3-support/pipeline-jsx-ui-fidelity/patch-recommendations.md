# Patch recommendations: TS-to-Rust JSX/UI fidelity

These are proposals only. I did not edit `rust/tools` or any production scope. Line references are against `gpui-rust-rewrite` `4e26708c6b`.

## P0 — stop parsing `.ts` files as TSX from string contents

`rust/tools/ts2rust-extract.mjs:101` currently infers TSX when source text contains `</` or `/>`. In the full UI lane runs this misclassified 15 non-TSX files and created two false JSX roots from generic arrow functions:

- `/Users/devin/repos/deepseek-harness/packages/shell/tool-bash-persistent/src/index.ts:405`
- `/Users/devin/repos/deepseek-harness/packages/shell/tool-pwsh-persistent/src/index.ts:415`

Precise minimal diff:

```diff
--- a/rust/tools/ts2rust-extract.mjs
+++ b/rust/tools/ts2rust-extract.mjs
@@ -98,7 +98,7 @@ function extractFile(relative) {
   const absolute = path.resolve(root, relative)
   const source = fs.readFileSync(absolute, 'utf8')
-  const isTsx = relative.endsWith('.tsx') || source.includes('</') || source.includes('/>')
+  const isTsx = relative.endsWith('.tsx') || relative.endsWith('.jsx')
   const sf = ts.createSourceFile(relative, source, ts.ScriptTarget.ES2022, true, isTsx ? ts.ScriptKind.TSX : ts.ScriptKind.TS)
```

If `.js`/`.mjs` inputs are intentionally supported, select `ScriptKind.JSX` only by extension or an explicit lane manifest field, never by scanning string contents.

## P0 — make the render tree recursive inside expressions and attributes

The largest measured gap is structural: 2,873 of 5,834 JSX syntax nodes (49.25%) are hidden inside expressions/attributes. The cause is `jsxTree` writing expressions as opaque strings at `rust/tools/ts2rust-extract.mjs:61` and stopping root traversal at the first JSX node at lines 69-73. Example source: `/Users/devin/repos/deepseek-harness/packages/client/ui-approval/src/client/ApprovalCard.tsx:68-77`.

Recommended IR shape: every expression becomes a structured expression node; conditional/logical/map expressions own branch/iteration edges; embedded JSX is recursive.

```diff
--- a/rust/tools/ts2rust-extract.mjs
+++ b/rust/tools/ts2rust-extract.mjs
@@ -50,6 +50,35 @@ function jsxAttributes(opening, sf) {
+function embeddedJsx(expression, sf) {
+  const found = []
+  if (expression) findJsx(expression, sf, found)
+  return found
+}
+
+function expressionTree(node, sf) {
+  if (!node) return null
+  if (ts.isConditionalExpression(node)) {
+    return {
+      type: 'conditional', test: text(node.condition, sf),
+      whenTrue: expressionTree(node.whenTrue, sf), whenFalse: expressionTree(node.whenFalse, sf),
+    }
+  }
+  if (ts.isBinaryExpression(node) && (node.operatorToken.kind === ts.SyntaxKind.AmpersandAmpersandToken || node.operatorToken.kind === ts.SyntaxKind.BarBarToken)) {
+    return { type: 'logical', operator: text(node.operatorToken, sf), left: expressionTree(node.left, sf), right: expressionTree(node.right, sf), embeddedJsx: embeddedJsx(node.right, sf) }
+  }
+  if (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression) && node.expression.name.text === 'map') {
+    const callback = node.arguments.find(x => ts.isArrowFunction(x) || ts.isFunctionExpression(x))
+    return { type: 'map', source: text(node.expression.expression, sf), itemParam: callback?.parameters?.[0] ? text(callback.parameters[0].name, sf) : null, body: callback ? expressionTree(callback.body, sf) : null, embeddedJsx: embeddedJsx(callback?.body, sf) }
+  }
+  return { type: 'typescript', text: text(node, sf), embeddedJsx: embeddedJsx(node, sf) }
+}
+
 function jsxTree(node, sf) {
```

```diff
@@ -59,7 +88,13 @@ function jsxTree(node, sf) {
   if (ts.isJsxSelfClosingElement(node)) return { type: 'element', tag: text(node.tagName, sf), props: jsxAttributes(node, sf), children: [] }
   if (ts.isJsxFragment(node)) return { type: 'fragment', children: node.children.map(x => jsxTree(x, sf)).filter(Boolean) }
-  if (ts.isJsxExpression(node)) return { type: 'expression', text: node.expression ? text(node.expression, sf) : '' }
+  if (ts.isJsxExpression(node)) {
+    return {
+      type: 'expression', text: node.expression ? text(node.expression, sf) : '',
+      rawText: node.getText(sf), commentOnly: !node.expression,
+      expression: expressionTree(node.expression, sf),
+    }
+  }
   if (ts.isJsxText(node)) {
```

The generic fallback should still carry `embeddedJsx` so rarely-used expression forms do not silently lose nodes. Add a validation invariant: structured element/fragment count plus explicitly linked embedded count must equal the independent TypeScript AST JSX-node count.

## P0 — make `components.generated.jsxmap` a real machine-readable oracle

`rust/tools/ts2rust-skeleton.mjs:111` initializes a text file and lines 123-125 concatenate comment plus JSON object blocks. That is parseable only by a custom splitter, not as JSON, and it omits imports, positions, root ordinals and owning components. Emit a schema-versioned JSON document and optionally keep a human-readable rendering.

```diff
--- a/rust/tools/ts2rust-skeleton.mjs
+++ b/rust/tools/ts2rust-skeleton.mjs
@@ -109,6 +109,7 @@ let typesOut = '// GENERATED MIGRATION SKELETON — complete exact behavior from
 let functionsOut = '// GENERATED MIGRATION SKELETON — complete exact behavior from IR.\n#![allow(dead_code, unused_variables)]\n\n'
 let componentsOut = '// GENERATED UI MIGRATION MAP — exact JSX/component structure for GPUI porting.\n'
+const components = { schema: 'dsh-ts2rust-components-v1', files: [] }
 let index = { schema: 'dsh-ts2rust-skeleton-index-v1', sources: [], interfaces: [], enums: [], typeAliases: [], functions: [], jsxRoots: 0 }
@@ -123,6 +124,7 @@ for (const file of ir.files) {
   for (const root of file.jsxRoots ?? []) {
     index.jsxRoots += 1
     componentsOut += `\n// source: ${file.path}\n${JSON.stringify(root, null, 2)}\n`
   }
+  components.files.push({ path: file.path, imports: file.imports, jsxRoots: file.jsxRoots ?? [] })
 }
@@ -130,6 +132,7 @@ fs.writeFileSync(path.join(outDir, 'types.generated.rs'), typesOut)
 fs.writeFileSync(path.join(outDir, 'functions.generated.rs'), functionsOut)
 fs.writeFileSync(path.join(outDir, 'components.generated.jsxmap'), componentsOut)
+fs.writeFileSync(path.join(outDir, 'components.generated.json'), JSON.stringify(components, null, 2) + '\n')
 fs.writeFileSync(path.join(outDir, 'skeleton-index.json'), JSON.stringify(index, null, 2))
```

Also update `rust/tools/ts2rust_bundle.py:68` to include `components.generated.json` in `skeletons`.

## P0 — attach root provenance and ownership

There are 1,154 outer roots, 187/399 TSX files with multiple roots, and 73 duplicate root instances across 30 identical shapes. Current roots have no line/column/root ordinal/owning declaration, so duplicates cannot be traced. Add provenance in `findJsx` (`rust/tools/ts2rust-extract.mjs:69-75`):

```diff
--- a/rust/tools/ts2rust-extract.mjs
+++ b/rust/tools/ts2rust-extract.mjs
@@ -67,9 +67,21 @@ function jsxTree(node, sf) {
+function positionOf(sf, node) {
+  const start = sf.getLineAndCharacterOfPosition(node.getStart(sf))
+  const end = sf.getLineAndCharacterOfPosition(node.getEnd())
+  return { line: start.line + 1, column: start.character + 1, endLine: end.line + 1, endColumn: end.character + 1, pos: node.getStart(sf), end: node.getEnd() }
+}
+
 function findJsx(node, sf, found) {
   if (ts.isJsxElement(node) || ts.isJsxSelfClosingElement(node) || ts.isJsxFragment(node)) {
-    found.push(jsxTree(node, sf))
+    found.push({ ...jsxTree(node, sf), rootOrdinal: found.length, position: positionOf(sf, node) })
     return
   }
```

Add `ownerDeclaration` and `controlFlowPath` by walking `node.parent` to the nearest function/variable/class declaration and recording enclosing `if`/ternary/logical/map frames.

## P1 — represent props as ordered attributes, not object keys

`jsxAttributes` at `rust/tools/ts2rust-extract.mjs:43-49` encodes spreads as object keys such as `...props`. JSX ordering is semantically important: 115 elements have a spread followed by a normal attribute; 16 elements have multiple spreads. Use an ordered array:

```diff
--- a/rust/tools/ts2rust-extract.mjs
+++ b/rust/tools/ts2rust-extract.mjs
@@ -43,11 +43,21 @@ function importClause(node, sf) {
 function jsxAttributes(opening, sf) {
-  const result = {}
-  for (const attr of opening.attributes.properties) {
-    if (ts.isJsxAttribute(attr)) result[text(attr.name, sf)] = attr.initializer ? text(attr.initializer, sf) : 'true'
-    else if (ts.isJsxSpreadAttribute(attr)) result[`...${text(attr.expression, sf)}`] = 'spread'
-  }
-  return result
+  return opening.attributes.properties.map((attr, ordinal) => {
+    if (ts.isJsxAttribute(attr)) {
+      return {
+        ordinal, kind: 'attribute', name: text(attr.name, sf),
+        value: attr.initializer ? text(attr.initializer, sf) : 'true',
+        initializerKind: attr.initializer ? kind(attr.initializer) : null,
+        embeddedJsx: attr.initializer ? embeddedJsx(attr.initializer, sf) : [],
+      }
+    }
+    return { ordinal, kind: 'spread', expression: text(attr.expression, sf), value: expressionTree(attr.expression, sf), embeddedJsx: embeddedJsx(attr.expression, sf) }
+  })
 }
```

For compatibility, a derived `propsByName` map may be added, but the ordered array must be authoritative.

## P1 — preserve raw text, comments and whitespace significance

`rust/tools/ts2rust-extract.mjs:61-64` drops comment payload and normalizes text with `.replace(/\s+/g, ' ').trim()`. In visible text nodes, 6 of 14 had whitespace altered; examples include `/Users/devin/repos/deepseek-harness/packages/client/ui-user-questions/src/client/QuestionComposer.tsx:694` where source text `"/ "` becomes `"/"`.

```diff
@@ -61,8 +61,12 @@ function jsxTree(node, sf) {
   if (ts.isJsxExpression(node)) return { type: 'expression', text: node.expression ? text(node.expression, sf) : '' }
   if (ts.isJsxText(node)) {
-    const value = node.getText(sf).replace(/\s+/g, ' ').trim()
-    return value ? { type: 'text', text: value } : null
+    const rawText = node.getText(sf)
+    const value = rawText.replace(/\s+/g, ' ').trim()
+    return {
+      type: 'text', text: value, rawText,
+      whitespaceOnly: !value, whitespaceAltered: rawText !== value,
+      containsNewline: /[\r\n]/.test(rawText),
+    }
   }
```

Do not filter out whitespace-only nodes; mark React whitespace semantics explicitly so GPUI conversion can make an evidenced choice. For comment-only expressions, `rawText: node.getText(sf)` preserves the comment.

## P1 — enrich UI semantics instead of treating every expression as equivalent

Measured source inventory in the 399-TSX denominator:

- 2,356 locale-looking `t(...)` expression occurrences; only 1,177 are in visible JSX.
- 1,421 event-handler attributes; only 712 visible.
- 3,400 styling attributes (`className`, `class`, `style`); only 1,730 visible.
- 666 icon/asset-ish element nodes plus 15 literal asset references; only 300 icon/asset-ish nodes visible.
- 12 property-access/dynamic tags; only 10 visible.

Recommended extractor additions:

1. classify locale calls as `{ kind: 'locale', key, args, rawText }` and link package/dictionary ownership;
2. classify event handler expressions by callee/arrow body/captured identifiers;
3. resolve CSS-module imports and emit class/token references with stylesheet provenance;
4. resolve tag symbols through imports and distinguish intrinsic/component/member/dynamic tags;
5. emit an icon/asset inventory with import path, asset file, dimensions/variants and accessibility props.

These are semantic conversion risks even where the raw expression text is visible.

## P1 — include function-valued variable components in skeletons

`rust/tools/ts2rust-skeleton.mjs:99-106` accepts `VariableStatement` in the outer guard but immediately returns `null` for it. In the audited TSX set there are 27 top-level arrow/function variable declarators and 15 capitalized JSX components of that form; none can appear in `functions.generated.rs` under the current renderer. Examples: `/Users/devin/repos/deepseek-harness/packages/client/ui-attachment/src/DropOverlay.tsx:43` and `:65`.

First enrich extraction at `rust/tools/ts2rust-extract.mjs:121-122`:

```diff
-      Object.assign(declaration, { variables: statement.declarationList.declarations.map(x => ({ name: text(x.name, sf), type: typeText(x, sf), initializer: x.initializer ? text(x.initializer, sf) : null })) })
+      Object.assign(declaration, { variables: statement.declarationList.declarations.map(x => ({
+        name: text(x.name, sf), type: typeText(x, sf), initializer: x.initializer ? text(x.initializer, sf) : null,
+        initializerKind: x.initializer ? kind(x.initializer) : null,
+        ...(x.initializer && (ts.isArrowFunction(x.initializer) || ts.isFunctionExpression(x.initializer)) ? {
+          params: params(x.initializer, sf), returnType: typeText(x.initializer, sf),
+          body: x.initializer.body ? text(x.initializer.body, sf) : null,
+          async: modifiers(x.initializer).includes('AsyncKeyword'),
+        } : {}),
+      })) })
```

Then render one skeleton entry per function-valued variable, with `component: true` when the capitalized body contains JSX.

## P1 — correct the documentation contract now

`rust/tools/TS2RUST.md:14` says the IR preserves JSX trees and line 16 calls `components.generated.jsxmap` the required render-tree/props oracle. Those statements are currently too strong. Until the P0 items land, document the limitation:

```diff
--- a/rust/tools/TS2RUST.md
+++ b/rust/tools/TS2RUST.md
@@ -11,7 +11,7 @@
-2. Treat `ts2rust-ir.json` as the authoritative machine-readable source contract. It preserves imports, exports, interfaces, type aliases, enums, classes, function signatures and bodies, variable initializers, and JSX trees.
+2. Treat `ts2rust-ir.json` as the authoritative machine-readable source inventory. It preserves imports, exports, interfaces, type aliases, enums, classes, function signatures and bodies, variable initializers, and outer JSX roots; JSX nested inside expressions currently remains opaque and must be recovered from the source expression text.
@@ -16,4 +16,4 @@
-4. For UI, use `components.generated.jsxmap` as the required render-tree/props oracle. Translate JSX structure into GPUI view composition one node at a time, then apply exact CSS/locale/assets from the source package.
+4. For UI, use `components.generated.jsxmap` as a partial render-tree/props inventory. Validate conditional branches, map callbacks, attribute-contained JSX, whitespace, comments, CSS/locale/assets, event handlers and control-flow ownership against the TypeScript source until the structured UI oracle is implemented.
```

## P0 — add regression fixtures and oracle gates

No `ts2rust` tests/spec fixtures were found under `rust/` (`grep -R "ts2rust" rust/` finds only implementation/docs). Use the small fixtures in this artifact directory as initial regression inputs:

- `fixtures/jsx-oracle-fixture.tsx`
- `fixtures/generic-arrow.ts`
- `fixture-observations.json` records current failure behavior for reference, not as the desired end state.

Minimum gate invariants:

1. source outer JSX root count equals IR root count;
2. structured plus explicitly embedded JSX node count equals independent TypeScript AST JSX node count;
3. no `.ts` file produces a JSX root unless the lane manifest explicitly marks it JSX;
4. ordered attribute count and spread count match AST counts;
5. every root has path/line/column/root ordinal/owner;
6. `components.generated.json` parses as one JSON document and round-trips schema/version/files/roots;
7. fixture expectations cover nested expressions, fragments, comments, whitespace, spreads, dynamic tags, locale calls, event handlers, map callbacks, multiple roots and generic arrows.
