import fs from 'node:fs'
import path from 'node:path'
import { createRequire } from 'node:module'
const oracle = process.argv[2]
const irPath = process.argv[3]
const req = createRequire(path.join(oracle, 'package.json'))
const ts = req('typescript')
const ir = JSON.parse(fs.readFileSync(irPath, 'utf8'))
const kind = node => ts.SyntaxKind[node.kind] ?? String(node.kind)
const files = ir.files.map(f => f.path)
const totals = {
  files: files.length,
  ast: { elements:0, fragments:0, expressions:0, attributes:0, spreads:0, eventAttributes:0, conditionalExpressions:0, logicalAndOrJsx:0, mapCallJsx:0, whitespaceSensitiveText:0, textNodes:0 },
  extracted: { elements:0, fragments:0, expressions:0, attributes:0, spreads:0, eventAttributes:0, nestedJsx:0 },
  expressionKinds: {},
  examples: { whitespaceSensitiveText: [], conditionalExpressions: [], logicalAndOrJsx: [], mapCallJsx: [] },
}
function containsJsx(node) {
  let found = false
  const visit = n => {
    if (found) return
    if (ts.isJsxElement(n) || ts.isJsxSelfClosingElement(n) || ts.isJsxFragment(n)) { found = true; return }
    ts.forEachChild(n, visit)
  }
  visit(node)
  return found
}
function pos(sf,node){ const p=sf.getLineAndCharacterOfPosition(node.getStart(sf)); return `${p.line+1}:${p.character+1}` }
function scanTree(n) {
  if (!n || typeof n !== 'object') return
  if (n.type === 'element') totals.extracted.elements++
  if (n.type === 'fragment') totals.extracted.fragments++
  if (n.type === 'expression') totals.extracted.expressions++
  for (const a of n.orderedProps ?? []) {
    totals.extracted.attributes++
    if (a.type === 'spread') totals.extracted.spreads++
    if (/^on[A-Z]/.test(a.name ?? '')) totals.extracted.eventAttributes++
    if (a.expression) for (const j of a.expression.jsx ?? []) scanTree(j)
  }
  if (n.type === 'element' || n.type === 'fragment') for (const c of n.children ?? []) scanTree(c)
  for (const j of n.jsx ?? []) scanTree(j)
}
for (const rel of files) {
  const source = fs.readFileSync(path.join(oracle, rel), 'utf8')
  const sf = ts.createSourceFile(rel, source, ts.ScriptTarget.ES2022, true, rel.endsWith('.tsx') ? ts.ScriptKind.TSX : ts.ScriptKind.TS)
  const visit = node => {
    if (ts.isJsxElement(node) || ts.isJsxSelfClosingElement(node)) {
      totals.ast.elements++
      const attrs = ts.isJsxElement(node) ? node.openingElement.attributes.properties : node.attributes.properties
      for (const attr of attrs) {
        totals.ast.attributes++
        if (ts.isJsxSpreadAttribute(attr)) totals.ast.spreads++
        else if (/^on[A-Z]/.test(attr.name.getText(sf))) totals.ast.eventAttributes++
      }
    }
    if (ts.isJsxFragment(node)) totals.ast.fragments++
    if (ts.isJsxExpression(node) && node.expression) {
      totals.ast.expressions++
      const k = kind(node.expression)
      totals.expressionKinds[k] = (totals.expressionKinds[k] ?? 0) + 1
      if (ts.isConditionalExpression(node.expression)) {
        totals.ast.conditionalExpressions++
        if (totals.examples.conditionalExpressions.length < 8) totals.examples.conditionalExpressions.push({ file: rel, at: pos(sf,node), text: node.expression.getText(sf).slice(0,180) })
      }
      if (ts.isBinaryExpression(node.expression) && ['AmpersandAmpersandToken','BarBarToken','QuestionQuestionToken'].includes(kind(node.expression.operatorToken)) && containsJsx(node.expression)) {
        totals.ast.logicalAndOrJsx++
        if (totals.examples.logicalAndOrJsx.length < 8) totals.examples.logicalAndOrJsx.push({ file: rel, at: pos(sf,node), operator: kind(node.expression.operatorToken), text: node.expression.getText(sf).slice(0,180) })
      }
      if (ts.isCallExpression(node.expression) && node.expression.expression.getText(sf).endsWith('.map') && containsJsx(node.expression)) {
        totals.ast.mapCallJsx++
        if (totals.examples.mapCallJsx.length < 8) totals.examples.mapCallJsx.push({ file: rel, at: pos(sf,node), text: node.expression.getText(sf).slice(0,180) })
      }
    }
    if (ts.isJsxText(node)) {
      const raw = node.getText(sf)
      if (raw.trim()) {
        totals.ast.textNodes++
        const normalized = raw.replace(/\s+/g, ' ').trim()
        if (normalized !== raw) {
          // Only report leading/trailing space loss when the non-newline output text abuts markup or text.
          if (raw !== normalized && (raw.startsWith(' ') || raw.endsWith(' ') || raw.startsWith('\n') || raw.endsWith('\n'))) {
            totals.ast.whitespaceSensitiveText++
            if (totals.examples.whitespaceSensitiveText.length < 8) totals.examples.whitespaceSensitiveText.push({ file: rel, at: pos(sf,node), raw, extracted: normalized })
          }
        }
      }
    }
    ts.forEachChild(node, visit)
  }
  visit(sf)
}
for (const f of ir.files) for (const root of f.jsxRoots ?? []) scanTree(root)
totals.coverage = {
  elements: `${totals.extracted.elements}/${totals.ast.elements}`,
  fragments: `${totals.extracted.fragments}/${totals.ast.fragments}`,
  expressions: `${totals.extracted.expressions}/${totals.ast.expressions}`,
  attributes: `${totals.extracted.attributes}/${totals.ast.attributes}`,
  spreads: `${totals.extracted.spreads}/${totals.ast.spreads}`,
  eventAttributes: `${totals.extracted.eventAttributes}/${totals.ast.eventAttributes}`,
}
console.log(JSON.stringify(totals, null, 2))
