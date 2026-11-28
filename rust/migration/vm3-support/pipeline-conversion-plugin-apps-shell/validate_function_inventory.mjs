#!/usr/bin/env node
// Validation-only recursive callable inventory mirroring ts2rust-extract.mjs parsing.
import fs from 'node:fs'
import path from 'node:path'
import { createRequire } from 'node:module'

const [root, manifestPath, outPath] = process.argv.slice(2)
if (!root || !manifestPath || !outPath) {
  console.error('usage: node validate_function_inventory.mjs <repo-root> <bundle-manifest.json> <out.json>')
  process.exit(2)
}
const oracleRequire = createRequire(path.join(path.resolve(root), 'package.json'))
const ts = oracleRequire('typescript')
const manifest = JSON.parse(fs.readFileSync(manifestPath, 'utf8'))
const kinds = new Map([
  [ts.SyntaxKind.FunctionDeclaration, 'FunctionDeclaration'],
  [ts.SyntaxKind.FunctionExpression, 'FunctionExpression'],
  [ts.SyntaxKind.ArrowFunction, 'ArrowFunction'],
  [ts.SyntaxKind.MethodDeclaration, 'MethodDeclaration'],
  [ts.SyntaxKind.Constructor, 'Constructor'],
  [ts.SyntaxKind.GetAccessor, 'GetAccessor'],
  [ts.SyntaxKind.SetAccessor, 'SetAccessor'],
])
const files = []
const totals = Object.fromEntries([...kinds.values()].map((kind) => [kind, 0]))
const implementationTotals = Object.fromEntries([...kinds.values()].map((kind) => [kind, 0]))
for (const relative of manifest.files) {
  const source = fs.readFileSync(path.join(path.resolve(root), relative), 'utf8')
  const isTsx = relative.endsWith('.tsx') || source.includes('</') || source.includes('/>')
  const sf = ts.createSourceFile(relative, source, ts.ScriptTarget.ES2022, true, isTsx ? ts.ScriptKind.TSX : ts.ScriptKind.TS)
  const counts = Object.fromEntries([...kinds.values()].map((kind) => [kind, 0]))
  const implementationCounts = Object.fromEntries([...kinds.values()].map((kind) => [kind, 0]))
  const visit = (node) => {
    const kind = kinds.get(node.kind)
    if (kind) {
      counts[kind] += 1
      if (node.body) implementationCounts[kind] += 1
    }
    ts.forEachChild(node, visit)
  }
  visit(sf)
  for (const [kind, count] of Object.entries(counts)) {
    totals[kind] += count
    implementationTotals[kind] += implementationCounts[kind]
  }
  files.push({ path: relative, counts, implementationCounts, total: Object.values(counts).reduce((a, b) => a + b, 0), implementationTotal: Object.values(implementationCounts).reduce((a, b) => a + b, 0) })
}
const output = {
  schema: 'dsh-vm3-ts2rust-recursive-callable-inventory-v1',
  filesChecked: files.length,
  totals,
  implementationTotals,
  totalFunctionLikeConstructs: Object.values(totals).reduce((a, b) => a + b, 0),
  totalImplementationBearingConstructs: Object.values(implementationTotals).reduce((a, b) => a + b, 0),
  files,
}
fs.writeFileSync(outPath, `${JSON.stringify(output, null, 2)}\n`)
