#!/usr/bin/env node
/* Compact TypeScript AST inventory used by analyze_conversion_quality.py. */
import fs from 'node:fs'
import path from 'node:path'
import { createRequire } from 'node:module'

const [root, listPath, outPath] = process.argv.slice(2)
if (!root || !listPath || !outPath) {
  console.error('usage: node ast-inventory.mjs <oracle-root> <files.json> <out.json>')
  process.exit(2)
}
const req = createRequire(path.join(root, 'package.json'))
const ts = req('typescript')
const files = JSON.parse(fs.readFileSync(listPath, 'utf8'))

function empty() {
  return {
    function_declarations_implemented: 0,
    function_declarations_overload_or_ambient: 0,
    top_level_function_declarations_implemented: 0,
    function_expressions: 0,
    arrow_functions: 0,
    direct_function_valued_top_level_variables: 0,
    class_methods: 0,
    object_literal_methods: 0,
    constructors: 0,
    get_accessors: 0,
    set_accessors: 0,
    implementation_function_sites: 0,
    class_declarations: 0,
    class_expressions: 0,
    constructor_parameter_properties: 0,
    parse_diagnostic_count: 0,
  }
}

function isTopLevelVariableDeclaration(node) {
  let p = node.parent
  while (p && !ts.isVariableStatement(p) && !ts.isSourceFile(p)) p = p.parent
  return Boolean(p && ts.isVariableStatement(p) && ts.isSourceFile(p.parent))
}

const perFile = {}
const aggregate = empty()
for (const relative of files) {
  const absolute = path.join(root, relative)
  const source = fs.readFileSync(absolute, 'utf8')
  const isTsx = relative.endsWith('.tsx') || source.includes('</') || source.includes('/>')
  const sf = ts.createSourceFile(relative, source, ts.ScriptTarget.ES2022, true, isTsx ? ts.ScriptKind.TSX : ts.ScriptKind.TS)
  const c = empty()
  c.parse_diagnostic_count = (sf.parseDiagnostics ?? []).length
  function visit(node) {
    if (ts.isFunctionDeclaration(node)) {
      if (node.body) {
        c.function_declarations_implemented += 1
        if (ts.isSourceFile(node.parent)) c.top_level_function_declarations_implemented += 1
      } else c.function_declarations_overload_or_ambient += 1
    } else if (ts.isFunctionExpression(node)) {
      if (node.body) c.function_expressions += 1
    } else if (ts.isArrowFunction(node)) {
      c.arrow_functions += 1
    } else if (ts.isMethodDeclaration(node)) {
      if (node.body) {
        if (ts.isClassLike(node.parent)) c.class_methods += 1
        else c.object_literal_methods += 1
      }
    } else if (ts.isConstructorDeclaration(node)) {
      if (node.body) c.constructors += 1
      for (const param of node.parameters) {
        if ((param.modifiers ?? []).some(x => [ts.SyntaxKind.PrivateKeyword, ts.SyntaxKind.PublicKeyword, ts.SyntaxKind.ProtectedKeyword, ts.SyntaxKind.ReadonlyKeyword].includes(x.kind))) c.constructor_parameter_properties += 1
      }
    } else if (ts.isGetAccessorDeclaration(node)) {
      if (node.body) c.get_accessors += 1
    } else if (ts.isSetAccessorDeclaration(node)) {
      if (node.body) c.set_accessors += 1
    } else if (ts.isClassDeclaration(node)) {
      c.class_declarations += 1
    } else if (ts.isClassExpression(node)) {
      c.class_expressions += 1
    }
    if (ts.isVariableDeclaration(node) && node.initializer
        && (ts.isArrowFunction(node.initializer) || ts.isFunctionExpression(node.initializer))
        && isTopLevelVariableDeclaration(node)) {
      c.direct_function_valued_top_level_variables += 1
    }
    ts.forEachChild(node, visit)
  }
  visit(sf)
  c.implementation_function_sites = c.function_declarations_implemented + c.function_expressions
    + c.arrow_functions + c.class_methods + c.object_literal_methods + c.constructors + c.get_accessors + c.set_accessors
  perFile[relative] = c
  for (const [k, v] of Object.entries(c)) aggregate[k] += v
}
fs.writeFileSync(outPath, JSON.stringify({ schema: 'dsh-vm3-ts-ast-inventory-v1', aggregate, files: perFile }, null, 2) + '\n')
