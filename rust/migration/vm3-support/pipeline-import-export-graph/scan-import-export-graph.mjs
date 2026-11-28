#!/usr/bin/env node
// Validation scanner for the ts2rust import/export graph lane. Reads-only oracle sources.
import fs from 'node:fs'
import path from 'node:path'
import { createRequire } from 'node:module'

const args = process.argv.slice(2)
const valueOf = (flag, fallback) => {
  const i = args.indexOf(flag)
  return i >= 0 ? args[i + 1] : fallback
}
const repo = path.resolve(valueOf('--repo', '/Users/devin/repos/deepseek-harness'))
const rewrite = path.resolve(valueOf('--rewrite', '/Users/devin/repos/deepseek-harness-gpui'))
const outDir = path.resolve(valueOf('--out', process.cwd()))
const fixtureIrPath = path.resolve(valueOf('--fixture-ir', '/tmp/ts2rust-import-fixture/ir.json'))
const requireOracle = createRequire(path.join(repo, 'package.json'))
const ts = requireOracle('typescript')

function walk(dir, files = []) {
  for (const ent of fs.readdirSync(dir, { withFileTypes: true })) {
    if (ent.name === 'node_modules' || ent.name === 'lib' || ent.name === 'dist') continue
    const p = path.join(dir, ent.name)
    if (ent.isDirectory()) walk(p, files)
    else if (/\.tsx?$/.test(ent.name) && !ent.name.endsWith('.d.ts') && p.includes('/src/')) files.push(p)
  }
  return files
}
const files = walk(path.join(repo, 'packages')).sort()
const rel = p => path.relative(repo, p).replaceAll(path.sep, '/')
const fileSet = new Set(files.map(rel))

function parseFile(abs) {
  const text = fs.readFileSync(abs, 'utf8')
  const scriptKind = abs.endsWith('.tsx') ? ts.ScriptKind.TSX : ts.ScriptKind.TS
  return ts.createSourceFile(rel(abs), text, ts.ScriptTarget.ES2022, true, scriptKind)
}
const hasModifier = (node, syntaxKind) => ts.canHaveModifiers(node) && (ts.getModifiers(node) ?? []).some(m => m.kind === syntaxKind)

const facts = []
const graph = new Map()
const specifiers = []
const syntax = {
  sourceFiles: files.length,
  imports: { declarations: 0, sideEffect: 0, default: 0, namespace: 0, namedDeclarations: 0, namedSpecifiers: 0, typeOnlyDeclarations: 0, inlineTypeSpecifiers: 0, defaultPlusNamespace: 0, relative: 0, packageLike: 0, tsExtension: 0 },
  exports: { directDeclarations: 0, variableStatements: 0, variableExportedBindings: 0, namedValueOrTypeDeclarations: 0, exportAssignments: 0, exportEquals: 0, exportDefaultExpressions: 0, exportDefaultDeclarations: 0, exportDeclarations: 0, exportListsLocal: 0, exportListSpecifiersLocal: 0, namedReexports: 0, namedReexportSpecifiers: 0, starReexports: 0, namespaceReexports: 0, typeOnlyExportDeclarations: 0, inlineTypeExportSpecifiers: 0 },
}
function resolveImport(fromAbs, spec) {
  if (!spec.startsWith('.')) return null
  const base = path.resolve(path.dirname(fromAbs), spec)
  const candidates = []
  if (/\.(ts|tsx|js|mjs|json)$/.test(spec)) {
    candidates.push(base)
    if (/\.(js|mjs)$/.test(spec)) candidates.push(base.replace(/\.(js|mjs)$/, '.ts'), base.replace(/\.(js|mjs)$/, '.tsx'))
  } else {
    candidates.push(`${base}.ts`, `${base}.tsx`, `${base}.d.ts`, path.join(base, 'index.ts'), path.join(base, 'index.tsx'))
  }
  for (const c of candidates) if (fs.existsSync(c) && fs.statSync(c).isFile()) return c
  return null
}

for (const abs of files) {
  const sf = parseFile(abs)
  const r = rel(abs)
  const record = { file: r, imports: [], exportEdges: [] }
  const deps = []
  for (const st of sf.statements) {
    if (ts.isImportDeclaration(st)) {
      const spec = st.moduleSpecifier.text
      const c = st.importClause
      const named = c?.namedBindings && ts.isNamedImports(c.namedBindings) ? c.namedBindings.elements : []
      syntax.imports.declarations++
      if (!c) syntax.imports.sideEffect++
      if (c?.name) syntax.imports.default++
      if (c?.namedBindings && ts.isNamespaceImport(c.namedBindings)) syntax.imports.namespace++
      if (named.length) syntax.imports.namedDeclarations++
      syntax.imports.namedSpecifiers += named.length
      if (c?.isTypeOnly) syntax.imports.typeOnlyDeclarations++
      syntax.imports.inlineTypeSpecifiers += named.filter(x => x.isTypeOnly).length
      if (c?.name && c?.namedBindings && ts.isNamespaceImport(c.namedBindings)) syntax.imports.defaultPlusNamespace++
      if (spec.startsWith('.')) syntax.imports.relative++; else syntax.imports.packageLike++
      if (spec.endsWith('.ts') || spec.endsWith('.tsx')) syntax.imports.tsExtension++
      const target = resolveImport(abs, spec)
      if (target) deps.push(rel(target))
      record.imports.push({ module: spec, target: target ? rel(target) : null })
      specifiers.push({ file: r, kind: 'import', module: spec, target: target ? rel(target) : null, typeOnly: Boolean(c?.isTypeOnly) })
      continue
    }
    if (ts.isExportDeclaration(st)) {
      const spec = st.moduleSpecifier?.text ?? null
      syntax.exports.exportDeclarations++
      if (st.isTypeOnly) syntax.exports.typeOnlyExportDeclarations++
      if (!st.exportClause) {
        syntax.exports.starReexports++
      } else if (ts.isNamespaceExport(st.exportClause)) {
        syntax.exports.namespaceReexports++
      } else if (ts.isNamedExports(st.exportClause)) {
        const n = st.exportClause.elements.length
        syntax.exports.inlineTypeExportSpecifiers += st.exportClause.elements.filter(x => x.isTypeOnly).length
        if (spec) { syntax.exports.namedReexports++; syntax.exports.namedReexportSpecifiers += n }
        else { syntax.exports.exportListsLocal++; syntax.exports.exportListSpecifiersLocal += n }
      }
      if (spec?.startsWith('.')) {
        const target = resolveImport(abs, spec)
        if (target) deps.push(rel(target))
        specifiers.push({ file: r, kind: 'reexport', module: spec, target: target ? rel(target) : null, typeOnly: st.isTypeOnly })
      } else if (spec) {
        specifiers.push({ file: r, kind: 'reexport', module: spec, target: null, typeOnly: st.isTypeOnly })
      }
      continue
    }
    if (ts.isExportAssignment(st)) {
      syntax.exports.exportAssignments++
      if (st.isExportEquals) syntax.exports.exportEquals++
      else syntax.exports.exportDefaultExpressions++
      continue
    }
    if (hasModifier(st, ts.SyntaxKind.ExportKeyword)) {
      syntax.exports.directDeclarations++
      if (hasModifier(st, ts.SyntaxKind.DefaultKeyword)) syntax.exports.exportDefaultDeclarations++
      if (ts.isVariableStatement(st)) {
        syntax.exports.variableStatements++
        syntax.exports.variableExportedBindings += st.declarationList.declarations.length
      } else if (st.name) {
        syntax.exports.namedValueOrTypeDeclarations++
      }
    }
  }
  graph.set(r, [...new Set(deps)].filter(x => fileSet.has(x)))
  facts.push(record)
}

// Tarjan strongly connected components over relative dependency graph.
let index = 0
const stack = []
const indices = new Map(), low = new Map(), onStack = new Set()
const components = []
function strongconnect(v) {
  indices.set(v, index); low.set(v, index); index++
  stack.push(v); onStack.add(v)
  for (const w of graph.get(v) ?? []) {
    if (!indices.has(w)) { strongconnect(w); low.set(v, Math.min(low.get(v), low.get(w))) }
    else if (onStack.has(w)) low.set(v, Math.min(low.get(v), indices.get(w)))
  }
  if (low.get(v) === indices.get(v)) {
    const comp = []
    let w
    do { w = stack.pop(); onStack.delete(w); comp.push(w) } while (w !== v)
    if (comp.length > 1 || (graph.get(v) ?? []).includes(v)) components.push(comp.sort())
  }
}
for (const v of graph.keys()) if (!indices.has(v)) strongconnect(v)
const cyclicFiles = new Set(components.flat())

let edgeCount = 0, unresolvedRelative = 0, packageSpecifierCount = 0
for (const x of specifiers) {
  if (!x.module.startsWith('.')) packageSpecifierCount++
  else if (!x.target) unresolvedRelative++
  else edgeCount++
}

// Lane-order inversion analysis using exactly the same flatten/sort logic as ts2rust_bundle.py.
const lanesPath = path.join(rewrite, 'rust/migration/lanes.json')
const lanes = JSON.parse(fs.readFileSync(lanesPath, 'utf8')).lanes
const laneRows = []
for (const lane of lanes) {
  const raw = (lane.packages ?? []).flatMap(p => (p.files ?? []).map(f => typeof f === 'string' ? f : f.path)).filter(Boolean)
  const laneFiles = [...new Set(raw.filter(x => /\.(ts|tsx|js|mjs)$/.test(x)))].sort()
  const pos = new Map(laneFiles.map((x, i) => [x, i]))
  let internalEdges = 0, inversions = 0, cyclic = 0
  const examples = []
  for (const f of laneFiles) {
    if (cyclicFiles.has(f)) cyclic++
    for (const dep of graph.get(f) ?? []) {
      if (!pos.has(dep)) continue
      internalEdges++
      if (pos.get(f) < pos.get(dep)) {
        inversions++
        if (examples.length < 3) examples.push({ consumer: f, dependency: dep, consumerIndex: pos.get(f), dependencyIndex: pos.get(dep) })
      }
    }
  }
  laneRows.push({ lane: lane.lane, files: laneFiles.length, internalRelativeEdges: internalEdges, consumerBeforeDependencyEdges: inversions, inversionPct: internalEdges ? +(inversions * 100 / internalEdges).toFixed(2) : 0, filesInDependencyCycles: cyclic, examples })
}

const result = {
  baseline: { rewriteHead: '4e26708c6b', oracleRepo: repo, generatedAt: new Date().toISOString() },
  corpus: {
    root: 'packages/*/*/src',
    sourceFiles: files.length,
    syntax,
    graph: {
      nodesInSrc: graph.size,
      resolvedRelativeEdgesIncludingReexports: edgeCount,
      packageLikeSpecifiers: packageSpecifierCount,
      unresolvedRelativeSpecifiers: unresolvedRelative,
      stronglyConnectedComponents: components.length,
      filesInCycles: cyclicFiles.size,
      largestComponents: components.map(c => c.length).sort((a,b)=>b-a).slice(0,10),
      cycleExamples: components.slice(0,5).map(c => c.slice(0,8)),
    },
    laneOrdering: {
      lanes: laneRows.length,
      lanesWithInversions: laneRows.filter(x => x.consumerBeforeDependencyEdges > 0).length,
      files: laneRows.reduce((a,x)=>a+x.files,0),
      internalRelativeEdges: laneRows.reduce((a,x)=>a+x.internalRelativeEdges,0),
      consumerBeforeDependencyEdges: laneRows.reduce((a,x)=>a+x.consumerBeforeDependencyEdges,0),
      filesInDependencyCycles: laneRows.reduce((a,x)=>a+x.filesInDependencyCycles,0),
      worstLanes: [...laneRows].sort((a,b)=>b.consumerBeforeDependencyEdges-a.consumerBeforeDependencyEdges).slice(0,10),
    },
  },
}
fs.mkdirSync(outDir, { recursive: true })
fs.writeFileSync(path.join(outDir, 'corpus-graph-scan.json'), JSON.stringify(result, null, 2) + '\n')
console.log(JSON.stringify({ files: files.length, imports: syntax.imports.declarations, exports: syntax.exports.exportDeclarations + syntax.exports.directDeclarations + syntax.exports.exportAssignments, cycles: components.length, laneInversions: result.corpus.laneOrdering.consumerBeforeDependencyEdges }, null, 2))
