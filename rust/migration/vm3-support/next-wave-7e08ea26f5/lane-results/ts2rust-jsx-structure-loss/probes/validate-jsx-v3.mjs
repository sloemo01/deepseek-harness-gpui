import fs from 'node:fs'
import path from 'node:path'
import { createRequire } from 'node:module'
const [oracle, irPath] = process.argv.slice(2)
const req = createRequire(path.join(oracle, 'package.json'))
const ts = req('typescript')
const ir = JSON.parse(fs.readFileSync(irPath, 'utf8'))
const ast = { elements:0, fragments:0, jsxExpressions:0, emptyJsxExpressions:0, attributes:0, spreads:0, eventAttributes:0, textNodes:0 }
const got = { elements:0, fragments:0, jsxExpressions:0, emptyJsxExpressions:0, attributes:0, spreads:0, eventAttributes:0, textNodes:0, rawTextNodes:0, controlExpressions:0, callableExpressions:0, controlTypes:{} }
function scanAst(node, sf) {
  if (ts.isJsxElement(node) || ts.isJsxSelfClosingElement(node)) {
    ast.elements++
    const attrs = ts.isJsxElement(node) ? node.openingElement.attributes.properties : node.attributes.properties
    for (const attr of attrs) {
      ast.attributes++
      if (ts.isJsxSpreadAttribute(attr)) ast.spreads++
      else if (/^on[A-Z]/.test(attr.name.getText(sf))) ast.eventAttributes++
    }
  }
  if (ts.isJsxFragment(node)) ast.fragments++
  if (ts.isJsxExpression(node)) {
    if (node.expression) ast.jsxExpressions++
    else ast.emptyJsxExpressions++
  }
  if (ts.isJsxText(node) && node.getText(sf).length > 0) ast.textNodes++
  ts.forEachChild(node, child => scanAst(child, sf))
}

function scanStatement(st) {
  if (!st || typeof st !== 'object') return
  const declList = st.declarationList ?? (st.initializer && Array.isArray(st.initializer.declarations) ? st.initializer : null)
  for (const decl of declList?.declarations ?? []) scanExpression(decl.initializer, false)
  if (st.initializer && !declList) scanExpression(st.initializer, false)
  for (const key of ['expression','condition','incrementor']) scanExpression(st[key], false)
  for (const key of ['thenStatement','elseStatement','statement','block','finallyBlock']) scanStatement(st[key])
  if (st.catchClause) scanStatement(st.catchClause.block)
  for (const child of st.statements ?? []) scanStatement(child)
  for (const clause of st.clauses ?? []) {
    scanExpression(clause.expression, false)
    for (const child of clause.statements ?? []) scanStatement(child)
  }
}

function scanExpression(e, countAsJsxExpression) {
  if (!e || typeof e !== 'object') return
  if (countAsJsxExpression) {
    if (e.text) got.jsxExpressions++
    else got.emptyJsxExpressions++
  }
  if (e.control) {
    got.controlExpressions++
    got.controlTypes[e.control.type] = (got.controlTypes[e.control.type] ?? 0) + 1
    for (const key of ['condition','whenTrue','whenFalse','left','right','expression','subject']) scanExpression(e.control[key], false)
    const cb = e.control.callback
    if (cb) {
      scanExpression(cb.expression, false)
      for (const st of cb.statements ?? []) scanStatement(st)
    }
  }
  if (e.callable) {
    got.callableExpressions++
    scanExpression(e.callable.expression, false)
    for (const st of e.callable.statements ?? []) scanStatement(st)
  }
  for (const child of e.jsx ?? []) scanTree(child)
}
function scanTree(n) {
  if (!n || typeof n !== 'object') return
  if (n.type === 'element') got.elements++
  if (n.type === 'fragment') got.fragments++
  if (n.type === 'text') {
    got.textNodes++
    if (Object.hasOwn(n, 'rawText')) got.rawTextNodes++
  }
  if (n.type === 'expression') scanExpression(n, true)
  for (const attr of n.orderedProps ?? []) {
    got.attributes++
    if (attr.type === 'spread') got.spreads++
    else if (/^on[A-Z]/.test(attr.name ?? '')) got.eventAttributes++
    if (attr.expression) scanExpression(attr.expression, attr.type !== 'spread')
  }
  for (const child of n.children ?? []) scanTree(child)
}
for (const file of ir.files) {
  const source = fs.readFileSync(path.join(oracle, file.path), 'utf8')
  const sf = ts.createSourceFile(file.path, source, ts.ScriptTarget.ES2022, true, file.path.endsWith('.tsx') ? ts.ScriptKind.TSX : ts.ScriptKind.TS)
  scanAst(sf, sf)
  for (const root of file.jsxRoots ?? []) scanTree(root)
}
const ratio = (a,b) => `${a}/${b}`
const result = {
  schema: ir.schema,
  coverage: {
    elements: ratio(got.elements, ast.elements),
    fragments: ratio(got.fragments, ast.fragments),
    jsxExpressions: ratio(got.jsxExpressions, ast.jsxExpressions),
    emptyJsxExpressions: ratio(got.emptyJsxExpressions, ast.emptyJsxExpressions),
    attributes: ratio(got.attributes, ast.attributes),
    spreads: ratio(got.spreads, ast.spreads),
    eventAttributes: ratio(got.eventAttributes, ast.eventAttributes),
    textNodes: ratio(got.textNodes, ast.textNodes),
    rawTextNodes: ratio(got.rawTextNodes, ast.textNodes),
  },
  controlExpressions: got.controlExpressions,
  callableExpressions: got.callableExpressions,
  controlTypes: got.controlTypes,
  exact: Object.fromEntries(Object.entries({
    elements: [got.elements, ast.elements], fragments: [got.fragments, ast.fragments], jsxExpressions: [got.jsxExpressions, ast.jsxExpressions],
    emptyJsxExpressions: [got.emptyJsxExpressions, ast.emptyJsxExpressions], attributes: [got.attributes, ast.attributes], spreads: [got.spreads, ast.spreads],
    eventAttributes: [got.eventAttributes, ast.eventAttributes], textNodes: [got.textNodes, ast.textNodes], rawTextNodes: [got.rawTextNodes, ast.textNodes],
  }).map(([k,[a,b]]) => [k, a === b]))
}
console.log(JSON.stringify(result, null, 2))
if (!Object.values(result.exact).every(Boolean)) process.exitCode = 1
