#!/usr/bin/env node
// Independent AST census used only to validate ts2rust extraction; not part of the pipeline.
import fs from 'node:fs'
import path from 'node:path'
import { createRequire } from 'node:module'
const root = process.argv[2]
const files = process.argv.slice(3)
const ts = createRequire(path.join(root, 'package.json'))('typescript')
const hooks = Object.create(null)
const totals = { timers: 0, subscriptions: 0, focusScroll: 0, jsxEventProps: 0, jsxNestedEventHandlers: 0, jsxRefProps: 0, controlledProps: 0 }
const perFile = {}
function operation(expression) {
  if (ts.isIdentifier(expression)) return expression.text
  if (ts.isPropertyAccessExpression(expression)) return expression.name.text
  return expression.getText()
}
function countHook(name) { hooks[name] = (hooks[name] ?? 0) + 1 }
for (const relative of files) {
  const source = fs.readFileSync(path.join(root, relative), 'utf8')
  const sf = ts.createSourceFile(relative, source, ts.ScriptTarget.ES2022, true, relative.endsWith('.tsx') ? ts.ScriptKind.TSX : ts.ScriptKind.TS)
  const local = { subscriptions: 0 }
  const countSubscription = () => { totals.subscriptions++; local.subscriptions++ }
  const visit = node => {
    if (ts.isCallExpression(node)) {
      const op = operation(node.expression)
      if (op === 'use' || /^use[A-Z0-9]/.test(op)) countHook(op)
      if (['setTimeout','clearTimeout','setInterval','clearInterval','requestAnimationFrame','cancelAnimationFrame'].includes(op)) totals.timers++
      if (['addEventListener','removeEventListener','subscribe','unsubscribe','observe','unobserve','disconnect'].includes(op)) countSubscription()
      if (['focus','blur','scrollTo','scrollBy','scrollIntoView'].includes(op)) totals.focusScroll++
    }
    if (ts.isNewExpression(node) && ['ResizeObserver','MutationObserver','IntersectionObserver','PerformanceObserver'].includes(operation(node.expression))) countSubscription()
    if (ts.isBinaryExpression(node) && node.operatorToken.kind === ts.SyntaxKind.EqualsToken && ts.isPropertyAccessExpression(node.left) && ['scrollLeft','scrollTop'].includes(node.left.name.text)) totals.focusScroll++
    if (ts.isJsxAttribute(node)) {
      const name = node.name.getText(sf)
      if (/^on[A-Z]/.test(name)) totals.jsxEventProps++
      if (name === 'ref') totals.jsxRefProps++
      if (['value','checked','selected','defaultValue','defaultChecked'].includes(name)) totals.controlledProps++
    }
    if ((ts.isPropertyAssignment(node) || ts.isShorthandPropertyAssignment(node) || ts.isMethodDeclaration(node)) && node.name && /^on[A-Z]/.test(node.name.getText(sf))) totals.jsxNestedEventHandlers++
    ts.forEachChild(node, visit)
  }
  visit(sf)
  perFile[relative] = local
}
console.log(JSON.stringify({ schema: 'oracle-independent-ast-census-v1', fileCount: files.length, hooks, totals, perFile }, null, 2))
