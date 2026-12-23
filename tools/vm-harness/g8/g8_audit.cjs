#!/usr/bin/env node
// g8_audit.cjs <ts-module-dir> <package-dir> <stratum>
// Independent static auditor for goal 8. Parses (never requires) the package's
// host or client entry and its relative imports with the TypeScript compiler
// API, and CLEARS a verdict only on a syntactic proof:
//   module top level = imports, declarations, exports, pure initializers;
//   host_inert       = apply body empty;
//   lazy_candidate   = apply body only allowlisted registration calls;
//   deferred/inert client = factory top level pure + apply only slot
//                           registration (inert: apply empty).
// Everything else is FLAGGED with one evidence line per finding, for hand
// adjudication. Prints one JSON line.
'use strict'
const fs = require('fs')
const path = require('path')
const ts = require(require.resolve('typescript', { paths: [process.argv[2]] }))
const dir = path.resolve(process.argv[3])
const stratum = process.argv[4]
const client = stratum === 'deferred_candidate' || stratum === 'client_inert'

const out = { dir, stratum, entry: null, files: [], flags: [], unverifiable: null, cleared: false }
const flag = (file, node, sf, what) => {
  const line = node && sf ? sf.getLineAndCharacterOfPosition(node.getStart(sf)).line + 1 : 0
  let text = node && sf ? node.getText(sf).replace(/\s+/g, ' ') : ''
  if (text.length > 110) text = text.slice(0, 110) + '…'
  if (out.flags.length < 6) out.flags.push(`${path.relative(dir, file)}:${line} ${what}: ${text}`)
  else out.flags.length === 6 && out.flags.push('…more')
}

function readJson(p) { try { return JSON.parse(fs.readFileSync(p, 'utf8')) } catch { return undefined } }
const pkg = readJson(path.join(dir, 'package.json')) || {}
function exportTarget(value) {
  if (typeof value === 'string') return value
  if (value && typeof value === 'object') {
    for (const key of ['import', 'browser', 'default', 'require', 'node']) {
      const t = exportTarget(value[key]); if (t) return t
    }
  }
  return undefined
}
function entryFile() {
  let rel
  const ex = pkg.exports
  if (client) {
    rel = ex && typeof ex === 'object' ? exportTarget(ex['./client']) : undefined
  } else {
    rel = typeof ex === 'string' ? ex : ex && typeof ex === 'object' ? exportTarget(ex['.'] ?? (ex.import || ex.default ? ex : undefined)) : undefined
    rel = rel || pkg.main || 'index.js'
  }
  if (!rel) return undefined
  const base = path.resolve(dir, rel)
  for (const c of [base, base + '.js', base + '.mjs', base + '.cjs', path.join(base, 'index.js')]) {
    if (fs.existsSync(c) && fs.statSync(c).isFile()) return c
  }
  return undefined
}

const PURE_CALLEES = new Set(['Symbol', 'Object.freeze', 'Object.create', 'Object.defineProperty', 'require', 'Schema.object', 'Schema.string', 'Schema.number', 'Schema.boolean', 'Schema.union', 'Schema.array', 'Schema.const', 'Schema.dict', 'Schema.intersect', 'Schema.natural', 'Schema.percent', 'Schema.any', 'Schema.never', 'Schema.tuple', 'Schema.transform', 'Schema.computed', 'Schema.path', 'Schema.is', 'z.object', 'z.string', 'z.number', 'z.boolean', 'z.enum', 'z.array', 'z.union', 'z.literal', 'z.optional', 'path.join', 'path.resolve', 'path.dirname', 'fileURLToPath', 'createRequire', 'new Map', 'new Set', 'new WeakMap', 'new WeakSet', 'new RegExp', 'String', 'Number'])
function calleeName(expr, sf) {
  let e = expr
  while (ts.isCallExpression(e) || ts.isPropertyAccessExpression(e) && ts.isCallExpression(e.expression)) {
    // Schema.string().default('x') chains: name the root call.
    if (ts.isPropertyAccessExpression(e) && ts.isCallExpression(e.expression)) { e = e.expression; continue }
    if (ts.isCallExpression(e) && ts.isPropertyAccessExpression(e.expression) && ts.isCallExpression(e.expression.expression)) { e = e.expression.expression; continue }
    break
  }
  const callee = ts.isCallExpression(e) ? e.expression : e
  return callee.getText(sf).replace(/\s+/g, '')
}
function pureExpr(node, sf) {
  if (!node) return true
  if (ts.isLiteralExpression(node) || ts.isNoSubstitutionTemplateLiteral(node) || node.kind === ts.SyntaxKind.TrueKeyword || node.kind === ts.SyntaxKind.FalseKeyword || node.kind === ts.SyntaxKind.NullKeyword || node.kind === ts.SyntaxKind.UndefinedKeyword || ts.isIdentifier(node) || ts.isRegularExpressionLiteral(node)) return true
  if (ts.isArrowFunction(node) || ts.isFunctionExpression(node) || ts.isClassExpression(node)) return true
  if (ts.isParenthesizedExpression(node) || ts.isAsExpression(node) || ts.isSatisfiesExpression?.(node) || ts.isTypeAssertionExpression(node) || ts.isNonNullExpression(node)) return pureExpr(node.expression, sf)
  if (ts.isPropertyAccessExpression(node)) return pureExpr(node.expression, sf)
  if (ts.isElementAccessExpression(node)) return pureExpr(node.expression, sf) && pureExpr(node.argumentExpression, sf)
  if (ts.isTemplateExpression(node)) return node.templateSpans.every(s => pureExpr(s.expression, sf))
  if (ts.isArrayLiteralExpression(node)) return node.elements.every(e => pureExpr(ts.isSpreadElement(e) ? e.expression : e, sf))
  if (ts.isObjectLiteralExpression(node)) return node.properties.every(p => ts.isPropertyAssignment(p) ? pureExpr(p.initializer, sf) && (!ts.isComputedPropertyName(p.name) || pureExpr(p.name.expression, sf)) : ts.isShorthandPropertyAssignment(p) || ts.isMethodDeclaration(p) || ts.isGetAccessor(p) || ts.isSetAccessor(p) || ts.isSpreadAssignment(p) && pureExpr(p.expression, sf))
  if (ts.isBinaryExpression(node) && node.operatorToken.kind !== ts.SyntaxKind.EqualsToken) return pureExpr(node.left, sf) && pureExpr(node.right, sf)
  if (ts.isConditionalExpression(node)) return pureExpr(node.condition, sf) && pureExpr(node.whenTrue, sf) && pureExpr(node.whenFalse, sf)
  if (ts.isPrefixUnaryExpression(node) && node.operator !== ts.SyntaxKind.PlusPlusToken && node.operator !== ts.SyntaxKind.MinusMinusToken) return pureExpr(node.operand, sf)
  if (ts.isTypeOfExpression(node) || ts.isVoidExpression(node)) return pureExpr(node.expression, sf)
  if (ts.isCallExpression(node) || ts.isNewExpression(node)) {
    const name = (ts.isNewExpression(node) ? 'new ' : '') + calleeName(node, sf)
    const root = name.replace(/\(.*$/, '')
    if (!PURE_CALLEES.has(root) && !/^Schema\./.test(root) && !/^z\./.test(root)) return false
    if (root === 'require') {
      const arg = node.arguments?.[0]
      return !!arg && ts.isStringLiteral(arg)
    }
    return (node.arguments ?? []).every(a => pureExpr(a, sf))
  }
  return false
}

const visited = new Set()
let applyNode
function auditModule(file, depth) {
  if (visited.has(file) || visited.size > 40) return
  visited.add(file)
  out.files.push(path.relative(dir, file))
  const text = fs.readFileSync(file, 'utf8')
  const lines = text.split('\n')
  const longest = Math.max(...lines.map(l => l.length))
  if (text.length > 400_000 || longest > 3000 && lines.length < 60) {
    out.unverifiable = out.unverifiable || `minified or bundled (${text.length} bytes, longest line ${longest})`
  }
  const sf = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true, file.endsWith('.ts') ? ts.ScriptKind.TS : ts.ScriptKind.JS)
  let statements = sf.statements
  // Unwrap a client registration bundle: window.__ModuleLoader__.load({ id, factory: (require) => { body } })
  if (client && statements.length >= 1) {
    for (const st of statements) {
      if (ts.isExpressionStatement(st) && ts.isCallExpression(st.expression) && /__ModuleLoader__\.load$/.test(st.expression.expression.getText(sf))) {
        const obj = st.expression.arguments[0]
        const factory = obj && ts.isObjectLiteralExpression(obj) && obj.properties.find(p => p.name && p.name.getText(sf) === 'factory')
        const fn = factory && (ts.isPropertyAssignment(factory) ? factory.initializer : factory)
        if (fn && (ts.isArrowFunction(fn) || ts.isFunctionExpression(fn) || ts.isMethodDeclaration(fn)) && fn.body && ts.isBlock(fn.body)) {
          statements = fn.body.statements
        }
      } else if (!(ts.isExpressionStatement(st) && ts.isStringLiteral(st.expression))) {
        if (statements === sf.statements) continue
      }
    }
  }
  for (const st of statements) topLevel(st, sf, file, depth)
}
function resolveRelative(from, spec) {
  if (!spec.startsWith('.')) return undefined
  const base = path.resolve(path.dirname(from), spec)
  for (const c of [base, base + '.js', base + '.mjs', base + '.cjs', base + '.ts', path.join(base, 'index.js'), base.replace(/\.js$/, '.ts')]) {
    if (fs.existsSync(c) && fs.statSync(c).isFile()) return c
  }
  return undefined
}
function topLevel(st, sf, file, depth) {
  if (ts.isImportDeclaration(st)) {
    const spec = st.moduleSpecifier.text
    if (!st.importClause) flag(file, st, sf, spec.startsWith('.') ? 'bare relative import' : 'bare side-effect import')
    const next = resolveRelative(file, spec)
    if (next && !st.importClause?.isTypeOnly) auditModule(next, depth + 1)
    return
  }
  if (ts.isExportDeclaration(st)) {
    if (st.moduleSpecifier) { const next = resolveRelative(file, st.moduleSpecifier.text); if (next) auditModule(next, depth + 1) }
    return
  }
  if (ts.isFunctionDeclaration(st)) { if (st.name?.text === 'apply') applyNode = applyNode || st; return }
  if (ts.isInterfaceDeclaration(st) || ts.isTypeAliasDeclaration(st) || ts.isModuleDeclaration(st) && st.flags & ts.NodeFlags.Namespace && false || ts.isEmptyStatement(st)) return
  if (ts.isClassDeclaration(st)) {
    if (st.members.some(m => ts.isClassStaticBlockDeclaration?.(m)) || ts.getDecorators?.(st)?.length) flag(file, st, sf, 'class static block or decorator')
    if (st.members.some(m => ts.isPropertyDeclaration(m) && m.modifiers?.some(x => x.kind === ts.SyntaxKind.StaticKeyword) && !pureExpr(m.initializer, sf))) flag(file, st, sf, 'class static initializer')
    const applyMember = st.members.find(m => m.name?.getText?.(sf) === 'apply' || ts.isConstructorDeclaration(m))
    if (st.name && applyMember && !applyNode) applyNode = applyMember
    return
  }
  if (ts.isEnumDeclaration(st)) return
  if (ts.isVariableStatement(st)) {
    for (const d of st.declarationList.declarations) {
      if (!pureExpr(d.initializer, sf)) flag(file, d, sf, 'top-level initializer')
      if (d.name.getText(sf) === 'apply' && d.initializer) applyNode = applyNode || d.initializer
    }
    return
  }
  if (ts.isExportAssignment(st)) {
    if (!pureExpr(st.expression, sf)) flag(file, st, sf, 'export default expression')
    findApplyIn(st.expression, sf)
    return
  }
  if (ts.isExpressionStatement(st)) {
    const e = st.expression
    if (ts.isStringLiteral(e)) return // directive
    if (ts.isBinaryExpression(e) && e.operatorToken.kind === ts.SyntaxKind.EqualsToken) {
      const target = e.left.getText(sf).replace(/\s+/g, '')
      if (/^(module\.)?exports(\.[A-Za-z_$][\w$]*)?$|^module\.exports$/.test(target) || /^var module|^module$/.test(target)) {
        if (!pureExpr(e.right, sf)) flag(file, st, sf, 'export assignment with effect')
        if (/\.apply$/.test(target)) applyNode = applyNode || e.right
        findApplyIn(e.right, sf)
        return
      }
      if (/^Object\.defineProperty\(exports/.test(target)) return
    }
    if (ts.isCallExpression(e) && /^Object\.defineProperty\(exports,"__esModule"/.test(e.getText(sf).replace(/\s+/g, ''))) return
    flag(file, st, sf, 'top-level statement')
    return
  }
  if (ts.isReturnStatement(st)) return // factory `return module.exports`
  flag(file, st, sf, `top-level ${ts.SyntaxKind[st.kind]}`)
}
function findApplyIn(expr, sf) {
  if (expr && ts.isObjectLiteralExpression(expr)) {
    const p = expr.properties.find(p => p.name && p.name.getText(sf) === 'apply')
    if (p) applyNode = applyNode || (ts.isPropertyAssignment(p) ? p.initializer : p)
  } else if (expr && (ts.isFunctionExpression(expr) || ts.isArrowFunction(expr))) {
    applyNode = applyNode || expr
  }
}

const HOST_REGISTER = /^(ctx|context|c)\.([A-Za-z_$][\w$]*\.)?(register|define|command|tool|registerTool|addTool|add|set|middleware|extend)\b|^(ctx|context|c)\.(tools|commands|skills|prompts|agents|presets|routes|router|server|i18n|schema|config|settings|model|models|llm|webui|web|console)\.(register|define|add|set|extend|provide|route|get|post)\b/
const CLIENT_REGISTER = /^(ctx|context|c)\.slots\.(inject|register|registerFactory)\b|^(ctx|context|c)\.(settings|i18n|locale)\.(register|define|add|extend)\b/
function auditApply(sf) {
  if (!applyNode) { flag(out.entry, null, null, 'no apply found'); return }
  const fn = applyNode
  const body = fn.body
  if (!body) { flag(out.entry, fn, fn.getSourceFile(), 'apply without body'); return }
  const asf = fn.getSourceFile()
  const stmts = ts.isBlock(body) ? body.statements : [ts.factory.createExpressionStatement(body)]
  const emptyOk = stratum === 'host_inert' || stratum === 'client_inert'
  for (const st of stmts) {
    if (emptyOk) { if (!ts.isReturnStatement(st) || st.expression) flag(out.entry, st.pos >= 0 ? st : fn, asf, 'apply not empty'); continue }
    applyStatement(st, asf, 0)
  }
}
function applyStatement(st, sf, depth) {
  if (ts.isVariableStatement(st)) {
    for (const d of st.declarationList.declarations) if (!pureExpr(d.initializer, sf) && !registrationCall(d.initializer, sf, depth)) flag(out.entry, d, sf, 'apply initializer')
    return
  }
  if (ts.isReturnStatement(st) && (!st.expression || pureExpr(st.expression, sf))) return
  if (ts.isFunctionDeclaration(st) || ts.isEmptyStatement(st)) return
  if (ts.isExpressionStatement(st) && registrationCall(st.expression, sf, depth)) return
  flag(out.entry, st, sf, 'apply statement')
}
function registrationCall(e, sf, depth) {
  if (!e || !ts.isCallExpression(e)) return false
  const callee = e.expression.getText(sf).replace(/\s+/g, '')
  const allowed = client ? CLIENT_REGISTER.test(callee) : HOST_REGISTER.test(callee)
  if (!allowed) return false
  // Arguments must be pure, or callbacks; slot inject callbacks must themselves only register.
  for (const a of e.arguments) {
    if (ts.isArrowFunction(a) || ts.isFunctionExpression(a)) {
      if (client && /slots\.inject$/.test(callee)) {
        const b = a.body
        const inner = ts.isBlock(b) ? b.statements : [ts.factory.createReturnStatement(b)]
        for (const s of inner) {
          const ex = ts.isReturnStatement(s) ? s.expression : ts.isExpressionStatement(s) ? s.expression : undefined
          if (!ex || !registrationCall(ex, sf, depth + 1)) { flag(out.entry, s.pos >= 0 ? s : a, sf, 'slot inject callback'); }
        }
      }
      continue
    }
    if (!pureExpr(a, sf)) return false
  }
  return true
}

const entry = entryFile()
if (!entry) {
  out.unverifiable = 'entry not found'
} else {
  out.entry = entry
  try {
    auditModule(entry, 0)
    if (!out.unverifiable) auditApply()
  } catch (error) {
    out.unverifiable = 'parse error: ' + String(error).slice(0, 120)
  }
}
out.cleared = !out.unverifiable && out.flags.length === 0
out.entry = out.entry && path.relative(dir, out.entry)
out.dir = path.basename(dir)
console.log(JSON.stringify(out))
