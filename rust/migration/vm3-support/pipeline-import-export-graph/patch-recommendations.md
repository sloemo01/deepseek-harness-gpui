# Patch recommendations for the ts2rust import/export graph

These are proposals only; no file under `rust/tools` was edited.

## Priority 0 — stop overclaiming and add a fixture gate

`rust/tools/TS2RUST.md:14` says the IR preserves imports and exports. Until schema v2 exists, narrow that claim or fail CI when unsupported export forms are encountered. Add a compact golden fixture equivalent to `fixture-import-export.ts` plus a real barrel fixture modeled on `packages/experimental/webworker-runtime/src/index.ts`.

Recommended assertions:

1. every import specifier preserves `imported`, `local`, `typeOnly`, module text, resolution kind and resolved target;
2. every export form emits a structured record;
3. a barrel's public API contains all named and namespace re-exports;
4. the graph reports SCCs and a deterministic topological condensation order;
5. lexicographic ordering is never used as dependency ordering.

## Priority 1 — make export extraction structured

Current defect locations: `rust/tools/ts2rust-extract.mjs:104-127`. The current `exports` array of strings cannot represent TypeScript export semantics and line 127 falls back to declaration kind text. Replace it with structured records in schema `dsh-ts2rust-ir-v2`.

```diff
--- a/rust/tools/ts2rust-extract.mjs
+++ b/rust/tools/ts2rust-extract.mjs
@@
-      ? clause.namedBindings.elements.map(x => ({ imported: x.propertyName?.text ?? x.name.text, local: x.name.text }))
+      ? clause.namedBindings.elements.map(x => ({
+          imported: x.propertyName?.text ?? x.name.text,
+          local: x.name.text,
+          typeOnly: Boolean(x.isTypeOnly),
+        }))
       : [],
   }
 }
+
+function exportClause(statement) {
+  if (!statement.exportClause) return { form: 'star' }
+  if (ts.isNamespaceExport(statement.exportClause)) {
+    return { form: 'namespace', exported: statement.exportClause.name.text }
+  }
+  if (ts.isNamedExports(statement.exportClause)) {
+    return {
+      form: 'named',
+      specifiers: statement.exportClause.elements.map(x => ({
+        imported: x.propertyName?.text ?? x.name.text,
+        exported: x.name.text,
+        typeOnly: Boolean(x.isTypeOnly),
+      })),
+    }
+  }
+  return { form: 'unknown' }
+}
@@
     if (ts.isImportDeclaration(statement)) {
       file.imports.push({ module: statement.moduleSpecifier.text, clause: importClause(statement, sf), typeOnly: Boolean(statement.importClause?.isTypeOnly) })
       continue
     }
+    if (ts.isExportDeclaration(statement)) {
+      file.exports.push({
+        kind: 'export-declaration',
+        module: statement.moduleSpecifier?.text ?? null,
+        typeOnly: Boolean(statement.isTypeOnly),
+        ...exportClause(statement),
+      })
+      file.declarations.push({ kind: kind(statement), exported: true, modifiers: [], text: text(statement, sf) })
+      continue
+    }
+    if (ts.isExportAssignment(statement)) {
+      file.exports.push({
+        kind: statement.isExportEquals ? 'export-equals' : 'export-default-expression',
+        expression: text(statement.expression, sf),
+      })
+      file.declarations.push({ kind: kind(statement), exported: true, modifiers: [], text: text(statement, sf) })
+      continue
+    }
@@
-    if (exported) file.exports.push(declaration.name ?? declaration.kind)
+    if (exported) {
+      const isDefault = modifiers(statement).includes('DefaultKeyword')
+      if (ts.isVariableStatement(statement)) {
+        for (const variable of declaration.variables ?? []) {
+          file.exports.push({ kind: 'declaration', declarationKind: 'VariableStatement', name: variable.name, default: isDefault })
+        }
+      } else {
+        file.exports.push({ kind: 'declaration', declarationKind: declaration.kind, name: declaration.name ?? null, default: isDefault })
+      }
+    }
```

Notes:

- `kind(statement)` can be `FirstStatement` for a `VariableStatement` because of TypeScript enum reverse-mapping aliasing. Do not use it as a symbol name; use each `VariableDeclaration` binding.
- Destructured exported variables need binding-name expansion, not `text(x.name)` alone, in a follow-up schema revision.

## Priority 2 — resolve and classify every module specifier

Current defect location: `rust/tools/ts2rust-extract.mjs:103-107` stores only raw module text; `rust/tools/ts2rust-extract.mjs:133-139` emits files with no graph. Use TypeScript's resolver rather than hand-written resolution:

```diff
+const compilerOptions = {
+  moduleResolution: ts.ModuleResolutionKind.Bundler,
+  module: ts.ModuleKind.ESNext,
+  target: ts.ScriptTarget.ES2022,
+  allowImportingTsExtensions: true,
+  noEmit: true,
+}
+
+function resolveModule(fromFile, specifier) {
+  const resolved = ts.resolveModuleName(specifier, path.resolve(root, fromFile), compilerOptions, ts.sys).resolvedModule
+  const classification = specifier.startsWith('.')
+    ? 'relative'
+    : specifier.startsWith('node:')
+      ? 'node-builtin'
+      : specifier.startsWith('@deepseek-ai/')
+        ? 'workspace-or-vendored-package'
+        : 'external-package'
+  return {
+    specifier,
+    classification,
+    resolvedPath: resolved?.resolvedFileName ? path.relative(root, resolved.resolvedFileName).replaceAll(path.sep, '/') : null,
+    extension: resolved?.extension ?? null,
+    unresolved: !resolved,
+  }
+}
```

Attach this object to both imports and re-exports. Keep unresolved specifiers explicit; do not silently omit them. Separate runtime, type-only and side-effect edge kinds. Inline-type-only specifiers in a mixed import must not make the whole edge type-only.

## Priority 3 — emit a deterministic dependency graph

Add a top-level graph to schema v2:

```diff
+const extractedFiles = files.map(extractFile)
 const ir = {
-  schema: 'dsh-ts2rust-ir-v1',
+  schema: 'dsh-ts2rust-ir-v2',
   root,
   generatedAt: new Date().toISOString(),
   fileCount: files.length,
-  files: files.map(extractFile),
+  files: extractedFiles,
+  graph: buildDependencyGraph(extractedFiles),
 }
```

`buildDependencyGraph` should emit:

```json
{
  "nodes": ["a.ts"],
  "edges": [{"from":"a.ts","to":"b.ts","kind":"import","typeOnly":false,"sideEffect":false}],
  "stronglyConnectedComponents": [["a.ts","b.ts"]],
  "topologicalLayers": [["c.ts"],["a.ts","b.ts"]],
  "topologicalFileOrder": ["c.ts","a.ts","b.ts"],
  "unresolved": [{"from":"a.ts","specifier":"x","reason":"not-in-input-or-unresolvable"}]
}
```

Topological order must be over the SCC condensation graph. Files in one SCC remain grouped, sorted lexicographically inside the group, and marked cyclic. Lexicographic order is only a deterministic tie-breaker between independent groups. Type-only edges must be marked so Rust module dependency ordering and runtime initialization ordering are not conflated. Side-effect edges require stable sequencing even when no symbols are imported.

## Priority 4 — replace lexicographic ordering in the bundler

Current defect: `rust/tools/ts2rust_bundle.py:50-51` does only:

```python
files = sorted(dict.fromkeys(files))
```

That is deterministic but not dependency-correct. It produced 3,290 consumer-before-dependency inversions out of 5,753 internal lane edges (57.19%). After schema v2 exists, use a two-pass extraction: first build the graph, then re-extract in graph order so `ir.files` and skeleton emission share the same order.

```diff
     cmd = ['node', str(tools / 'ts2rust-extract.mjs'), '--root', args.repo_root, '--out', str(ir_path), *files]
     subprocess.run(cmd, check=True)
+    lexicographic_files = list(files)
+    first_ir = json.loads(ir_path.read_text())
+    ordered = first_ir.get('graph', {}).get('topologicalFileOrder')
+    if ordered:
+        ordered = [x for x in ordered if x in files]
+        ordered.extend(x for x in files if x not in ordered)
+        files = ordered
+        cmd = ['node', str(tools / 'ts2rust-extract.mjs'), '--root', args.repo_root, '--out', str(ir_path), *files]
+        subprocess.run(cmd, check=True)
     subprocess.run(['node', str(tools / 'ts2rust-skeleton.mjs'), '--ir', str(ir_path), '--out', str(out)], check=True)
@@
         'files': files,
+        'input_files_lexicographic': lexicographic_files,
+        'dependency_ordered': bool(ordered),
```

A lighter-weight pre-pass using the TypeScript parser is also acceptable, but the emitted graph—not alphabetical order—must drive skeleton order. Cyclic groups need explicit warnings in `bundle-manifest.json`.

## Priority 5 — render module topology in skeletons

Current defect location: `rust/tools/ts2rust-skeleton.mjs:114-127`. The renderer iterates all files into shared flat outputs and never reads `file.imports` or `file.exports`.

At minimum:

- add `modules` to `skeleton-index.json` with source path, exports, dependencies, cycle id and topological layer;
- emit one skeleton module per source module or a manifest mapping source modules to intended Rust modules;
- emit `// uses:` / `// re-exports:` deterministic comments if Rust `use` generation is not yet safe;
- never silently merge two same-named types/functions from different source modules without qualification.

Example index addition:

```json
{
  "modules": [
    {
      "source": "packages/experimental/webworker-runtime/src/index.ts",
      "role": "barrel",
      "dependencies": ["packages/experimental/webworker-runtime/src/module-system/posix-path.ts"],
      "exports": [{"kind":"namespace-reexport","exported":"posixPath","module":"./module-system/posix-path.ts"}],
      "topologicalLayer": 0,
      "cycle": null
    }
  ]
}
```

## Validation acceptance criteria

Before migration lanes treat the pipeline as deterministic and authoritative:

1. controlled fixture: 8/8 import forms and 7/7 non-star explicit export entries represented, plus the star edge represented as a star edge;
2. real oracle probe: webworker barrel exports 92/92 explicit entries;
3. corpus scanner and extractor agree on counts for imports, export declarations and `.ts` specifiers for the input file set;
4. lane ordering has zero avoidable consumer-before-dependency inversions outside explicitly marked SCCs;
5. every cycle is reported with stable member ordering and a lane-visible warning;
6. schema v2 output is stable under repeated runs except for an explicit timestamp field.
