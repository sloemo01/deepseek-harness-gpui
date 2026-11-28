#!/usr/bin/env node
// Validation-only construct inventory for the ts2rust extractor audit.
// Writes compact counts/examples; it does not modify either repository.
import fs from 'node:fs'
import path from 'node:path'

const rewriteRoot = '/Users/devin/repos/deepseek-harness-gpui'
const oracleRoot = '/Users/devin/repos/deepseek-harness'
const artifactDir = '/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/pipeline-ir-construct-coverage'
const ts = (await import(path.join(oracleRoot, 'node_modules/typescript/lib/typescript.js'))).default

const lanes = JSON.parse(fs.readFileSync(path.join(rewriteRoot, 'rust/migration/lanes.json'), 'utf8')).lanes
const fileLane = new Map()
const packageByFile = new Map()
for (const lane of lanes) {
  for (const pkg of lane.packages ?? []) {
    for (const file of pkg.files ?? []) {
      if (!/\.tsx?$/.test(file)) continue
      if (!fileLane.has(file)) fileLane.set(file, lane.lane)
      if (!packageByFile.has(file)) packageByFile.set(file, { crate: pkg.crate, source: pkg.source, target_scope: pkg.target_scope })
    }
  }
}
const files = [...fileLane.keys()].sort()
const kind = node => ts.SyntaxKind[node.kind] ?? String(node.kind)
const textOf = (node, sf) => {
  try { return node.getText(sf) } catch { return '' }
}
const modifierKinds = node => (ts.canHaveModifiers(node) ? ts.getModifiers(node) ?? [] : []).map(x => kind(x))
const hasModifier = (node, keyword) => modifierKinds(node).includes(keyword)
const isAsync = node => hasModifier(node, 'AsyncKeyword')

function makeCounts() {
  return Object.create(null)
}
const counts = makeCounts()
function bucket(key) {
  if (!counts[key]) counts[key] = { occurrences: 0, files: new Set(), examples: [] }
  return counts[key]
}
function addExample(b, file, sf, node, detail = '') {
  if (b.examples.length >= 5) return
  const pos = ts.getLineAndCharacterOfPosition(sf, node.getStart(sf))
  const lineText = (fs.readFileSync(path.join(oracleRoot, file), 'utf8').split('\n')[pos.line] ?? '').trim()
  b.examples.push({ file, line: pos.line + 1, kind: kind(node), snippet: lineText.slice(0, 180), detail })
}
function record(key, file, sf, node, detail = '') {
  const b = bucket(key)
  b.occurrences += 1
  b.files.add(file)
  addExample(b, file, sf, node, detail)
}
function recordOccurrence(key, file, node) {
  const b = bucket(key)
  b.occurrences += 1
  b.files.add(file)
  if (node) b.lastNode = node
}
function addOccurrences(key, file, count) {
  if (!count) return
  const b = bucket(key)
  b.occurrences += count
  b.files.add(file)
}

function nodeSnippet(node, sf) {
  return textOf(node, sf).replace(/\s+/g, ' ').slice(0, 160)
}

const perFile = []
const allParseDiagnostics = []
bucket('generic_type_parameters_total')
bucket('decorator_usages_total')
for (const file of files) {
  const absolute = path.join(oracleRoot, file)
  const source = fs.readFileSync(absolute, 'utf8')
  const isTsx = file.endsWith('.tsx')
  const sf = ts.createSourceFile(file, source, ts.ScriptTarget.ES2022, true, isTsx ? ts.ScriptKind.TSX : ts.ScriptKind.TS)
  const meta = packageByFile.get(file) ?? {}
  const info = {
    file,
    lane: fileLane.get(file),
    crate: meta.crate,
    target_scope: meta.target_scope,
    lines: source.split('\n').length,
    bytes: Buffer.byteLength(source),
    parseDiagnostics: (sf.parseDiagnostics ?? []).length,
    topLevelKinds: Object.create(null),
  }
  if (info.parseDiagnostics) {
    for (const d of sf.parseDiagnostics.slice(0, 3)) {
      allParseDiagnostics.push({ file, line: ts.getLineAndCharacterOfPosition(sf, d.start ?? 0).line + 1, message: ts.flattenDiagnosticMessageText(d.messageText, ' ') })
    }
  }

  // Comment inventory using TypeScript's scanner. Exterior comments are outside every
  // top-level statement text span and therefore cannot appear in declaration.text.
  const scanner = ts.createScanner(ts.ScriptTarget.ES2022, false, isTsx ? ts.ScriptKind.TSX : ts.ScriptKind.TS, source)
  const statementSpans = sf.statements.map(s => [s.getStart(sf), s.end])
  let commentTotal = 0
  let commentExterior = 0
  let commentInterior = 0
  for (;;) {
    const token = scanner.scan()
    if (token === ts.SyntaxKind.EndOfFileToken) break
    if (token === ts.SyntaxKind.SingleLineCommentTrivia || token === ts.SyntaxKind.MultiLineCommentTrivia) {
      const start = scanner.getTokenStart()
      const end = scanner.getTokenEnd()
      commentTotal += 1
      const inside = statementSpans.some(([s, e]) => start >= s && end <= e)
      if (inside) commentInterior += 1
      else commentExterior += 1
    }
  }
  if (commentTotal) {
    recordOccurrence('comments_total_files', file)
    counts.comments_total_files.occurrences += commentTotal - 1
  }
  if (commentExterior) {
    recordOccurrence('comments_exterior_to_top_level_text', file)
    counts.comments_exterior_to_top_level_text.occurrences += commentExterior - 1
    const b = counts.comments_exterior_to_top_level_text
    if (b.examples.length < 5) {
      const line = source.split('\n').findIndex(x => x.trim().startsWith('//') || x.trim().startsWith('/*'))
      b.examples.push({ file, line: line + 1, kind: 'CommentTrivia', snippet: (source.split('\n')[line] ?? '').trim().slice(0, 180), detail: `${commentExterior} exterior / ${commentTotal} total comments in file` })
    }
  }
  info.comments = { total: commentTotal, exterior: commentExterior, interior: commentInterior }

  const recordTop = (statement) => {
    const k = kind(statement)
    info.topLevelKinds[k] = (info.topLevelKinds[k] ?? 0) + 1
    record(`top_level_${k}`, file, sf, statement)
  }
  for (const statement of sf.statements) {
    recordTop(statement)
    if (ts.isExportDeclaration(statement)) {
      record('export_declaration_all', file, sf, statement, statement.moduleSpecifier ? 'has module specifier' : 'local export list')
      if (statement.moduleSpecifier) {
        record('reexport_from_or_star', file, sf, statement)
        if (statement.exportClause && ts.isNamespaceExport(statement.exportClause)) record('reexport_namespace', file, sf, statement)
        else if (statement.exportClause && ts.isNamedExports(statement.exportClause)) {
          record('reexport_named', file, sf, statement)
          addOccurrences('reexport_named_specifiers', file, statement.exportClause.elements.length)
        } else record('reexport_star', file, sf, statement)
      } else {
        record('export_local_list', file, sf, statement)
        if (statement.exportClause && ts.isNamedExports(statement.exportClause)) addOccurrences('export_local_specifiers', file, statement.exportClause.elements.length)
      }
      if (statement.isTypeOnly) record('export_type_only', file, sf, statement)
    }
    if (ts.isExportAssignment(statement)) {
      record('export_assignment_all', file, sf, statement, statement.isExportEquals ? 'export =' : 'export default expression')
      record(statement.isExportEquals ? 'export_equals' : 'export_default_expression', file, sf, statement)
    }
    if (ts.isModuleDeclaration(statement)) {
      record('namespace_or_module_declaration', file, sf, statement)
      if (statement.body && ts.isModuleBlock(statement.body)) {
        record('namespace_with_module_block', file, sf, statement, `${statement.body.statements.length} nested top-level statements`)
        for (const nested of statement.body.statements) record('namespace_nested_statement', file, sf, nested, kind(nested))
      }
    }
    if (hasModifier(statement, 'DeclareKeyword')) record('declare_statement_top_level', file, sf, statement)
    if (ts.isVariableStatement(statement)) {
      record('variable_statement_top_level', file, sf, statement)
      if (hasModifier(statement, 'ExportKeyword')) {
        record('exported_variable_statement', file, sf, statement)
        addOccurrences('exported_variable_declaration_names', file, statement.declarationList.declarations.length)
      }
    }
    if (hasModifier(statement, 'DefaultKeyword')) record('default_modifier_top_level_declaration', file, sf, statement)
  }

  const overloadGroups = new Map()
  const noteOverloadCandidate = (node) => {
    if (!(ts.isFunctionDeclaration(node) || ts.isMethodDeclaration(node) || ts.isMethodSignature(node))) return
    const parentKey = node.parent ? `${node.parent.pos}:${node.parent.end}:${kind(node.parent)}` : 'root'
    const name = node.name ? textOf(node.name, sf) : '<anonymous>'
    const key = `${parentKey}|${name}`
    if (!overloadGroups.has(key)) overloadGroups.set(key, [])
    overloadGroups.get(key).push({ node, file })
  }

  const visit = (node) => {
    const k = kind(node)
    // Generics/type parameters on any declaration-like node.
    if (node.typeParameters && node.typeParameters.length) {
      record('generic_type_parametered_declaration', file, sf, node, `${node.typeParameters.length} type parameter(s)`)
      counts.generic_type_parameters_total.occurrences += node.typeParameters.length
      counts.generic_type_parameters_total.files.add(file)
    }

    const decorators = ts.getDecorators(node) ?? []
    if (decorators.length) {
      record('decorated_node', file, sf, node, `${decorators.length} decorator(s)`)
      counts.decorator_usages_total.occurrences += decorators.length
      counts.decorator_usages_total.files.add(file)
      if (ts.isClassDeclaration(node)) record('decorated_class', file, sf, node)
      else if (ts.isMethodDeclaration(node) || ts.isGetAccessorDeclaration(node) || ts.isSetAccessorDeclaration(node)) record('decorated_method_or_accessor', file, sf, node)
      else if (ts.isPropertyDeclaration(node)) record('decorated_property', file, sf, node)
    }

    if (ts.isArrowFunction(node)) {
      record('arrow_function_expression', file, sf, node)
      if (isAsync(node)) record('async_arrow_function_expression', file, sf, node)
      if (node.parent && ts.isVariableDeclaration(node.parent) && node.parent.initializer === node) {
        record('arrow_function_variable_initializer', file, sf, node)
        let stmt = node.parent.parent?.parent
        if (stmt && ts.isVariableStatement(stmt) && hasModifier(stmt, 'ExportKeyword')) record('exported_arrow_function_variable', file, sf, node, nodeSnippet(node, sf))
      }
    }
    if (ts.isFunctionExpression(node)) {
      record('function_expression', file, sf, node)
      if (isAsync(node)) record('async_function_expression', file, sf, node)
    }
    if (ts.isFunctionDeclaration(node) || ts.isMethodDeclaration(node) || ts.isFunctionExpression(node) || ts.isArrowFunction(node)) {
      if (node.asteriskToken) {
        record('generator_function_like', file, sf, node)
        if (isAsync(node)) record('async_generator_function_like', file, sf, node)
      }
    }
    if (ts.isTypeReferenceNode(node)) {
      const name = textOf(node.typeName, sf)
      if (/^(AsyncIterable|AsyncIterableIterator|AsyncIterator|AsyncGenerator)$/.test(name)) record('async_iterator_type_reference', file, sf, node, name)
    }
    if (ts.isForOfStatement(node) && node.awaitModifier) record('for_await_statement', file, sf, node)

    if ((ts.isMethodDeclaration(node) || ts.isGetAccessorDeclaration(node) || ts.isSetAccessorDeclaration(node)) && node.parent) {
      if (ts.isClassDeclaration(node.parent) || ts.isClassExpression(node.parent)) {
        record('class_method_or_accessor', file, sf, node)
        if (ts.isGetAccessorDeclaration(node)) record('class_getter', file, sf, node)
        if (ts.isSetAccessorDeclaration(node)) record('class_setter', file, sf, node)
      }
      if (ts.isObjectLiteralExpression(node.parent)) {
        record('object_literal_method_or_accessor', file, sf, node)
        if (ts.isGetAccessorDeclaration(node)) record('object_literal_getter', file, sf, node)
        if (ts.isSetAccessorDeclaration(node)) record('object_literal_setter', file, sf, node)
      }
    }
    if (ts.isMethodSignature(node)) {
      record('method_signature_all', file, sf, node)
      addOccurrences('method_signature_parameters', file, node.parameters.length)
      if (node.parent && ts.isInterfaceDeclaration(node.parent)) {
        record('interface_method_signature', file, sf, node)
        addOccurrences('interface_method_signature_parameters', file, node.parameters.length)
      } else if (node.parent && ts.isTypeLiteralNode(node.parent)) {
        record('type_literal_method_signature', file, sf, node)
        addOccurrences('type_literal_method_signature_parameters', file, node.parameters.length)
      }
    }
    if (ts.isPropertySignature(node)) record('interface_property_signature', file, sf, node)
    if (ts.isIndexSignatureDeclaration(node)) record('index_signature', file, sf, node)
    if (ts.isCallSignatureDeclaration(node)) record('call_signature', file, sf, node)
    if (ts.isConstructSignatureDeclaration(node)) record('construct_signature', file, sf, node)
    if (ts.isClassStaticBlockDeclaration(node)) record('class_static_block', file, sf, node)
    if (ts.isIndexSignatureDeclaration(node) || ts.isCallSignatureDeclaration(node) || ts.isConstructSignatureDeclaration(node) || ts.isClassStaticBlockDeclaration(node)) {
      record('static_block_or_advanced_signature', file, sf, node)
    }
    if (ts.isConstructorDeclaration(node)) {
      for (const param of node.parameters) {
        const mods = modifierKinds(param)
        if (mods.some(x => ['PublicKeyword', 'PrivateKeyword', 'ProtectedKeyword', 'ReadonlyKeyword'].includes(x))) {
          record('constructor_parameter_property', file, sf, param, mods.join(','))
        }
        const pdec = ts.getDecorators(param) ?? []
        if (pdec.length) record('decorated_parameter', file, sf, param, `${pdec.length} decorator(s)`)
      }
    }

    if (ts.isJsxElement(node)) record('jsx_element', file, sf, node)
    if (ts.isJsxSelfClosingElement(node)) record('jsx_self_closing_element', file, sf, node)
    if (ts.isJsxFragment(node)) record('jsx_fragment', file, sf, node)
    if (ts.isJsxExpression(node)) record('jsx_expression_container', file, sf, node)
    if ((ts.isJsxElement(node) || ts.isJsxSelfClosingElement(node) || ts.isJsxFragment(node))) {
      let ancestor = node.parent
      let embedded = false
      while (ancestor) {
        if (ts.isJsxExpression(ancestor)) { embedded = true; break }
        ancestor = ancestor.parent
      }
      if (embedded) record('jsx_nested_inside_expression', file, sf, node)
      let hasJsxAncestor = false
      ancestor = node.parent
      while (ancestor) {
        if (ts.isJsxElement(ancestor) || ts.isJsxSelfClosingElement(ancestor) || ts.isJsxFragment(ancestor)) { hasJsxAncestor = true; break }
        ancestor = ancestor.parent
      }
      if (!hasJsxAncestor) record('jsx_outermost_root', file, sf, node)
    }

    noteOverloadCandidate(node)
    ts.forEachChild(node, visit)
  }
  visit(sf)

  for (const group of overloadGroups.values()) {
    if (group.length < 2) continue
    const hasImplementation = group.some(x => Boolean(x.node.body))
    const signatures = group.filter(x => !x.node.body)
    for (const x of signatures) record('overload_signature_all', file, sf, x.node)
    if (hasImplementation && signatures.length) {
      for (const x of signatures) record('overload_signature_with_implementation', file, sf, x.node)
    } else if (signatures.length) {
      for (const x of signatures) record('overload_signature_without_implementation', file, sf, x.node)
    }
  }

  perFile.push(info)
}

// JSX roots exactly as findJsx would discover them: outermost JSX nodes only,
// counting embedded JSX inside expression containers as not independently structured.
const finalize = {}
for (const [key, b] of Object.entries(counts)) {
  finalize[key] = {
    occurrences: b.occurrences,
    files: b.files.size,
    file_percent: +(100 * b.files.size / files.length).toFixed(2),
    examples: b.examples,
  }
}
// Ensure initialized empty buckets that are incremented outside record().
for (const key of ['generic_type_parameters_total', 'decorator_usages_total']) {
  if (!finalize[key]) finalize[key] = { occurrences: 0, files: 0, file_percent: 0, examples: [] }
}

const priorityKeys = [
  'reexport_named', 'reexport_star', 'reexport_namespace', 'export_default_expression', 'export_equals',
  'namespace_with_module_block', 'declare_statement_top_level', 'decorated_node', 'generic_type_parametered_declaration',
  'overload_signature_with_implementation', 'object_literal_method_or_accessor', 'object_literal_getter', 'object_literal_setter',
  'class_getter', 'class_setter', 'arrow_function_expression', 'exported_arrow_function_variable', 'async_generator_function_like',
  'async_iterator_type_reference', 'jsx_nested_inside_expression', 'comments_exterior_to_top_level_text',
  'interface_method_signature', 'constructor_parameter_property', 'class_static_block'
]
const chosen = new Map()
for (const key of priorityKeys) {
  for (const ex of finalize[key]?.examples ?? []) {
    if (!chosen.has(ex.file)) chosen.set(ex.file, { file: ex.file, reasons: [] })
    chosen.get(ex.file).reasons.push(key)
  }
}
const validationFiles = [...chosen.values()].sort((a, b) => a.file.localeCompare(b.file))

const output = {
  schema: 'dsh-ts2rust-construct-inventory-v1',
  generatedAt: new Date().toISOString(),
  rewriteRoot,
  oracleRoot,
  baseline: 'gpui-rust-rewrite@57a22bc1c9747bb065bf72aa8a7435697f503641',
  denominatorFiles: files.length,
  laneCount: lanes.length,
  counts: finalize,
  parseDiagnostics: { files: new Set(allParseDiagnostics.map(x => x.file)).size, examples: allParseDiagnostics.slice(0, 20) },
  validationFiles,
  files: perFile,
}
fs.writeFileSync(path.join(artifactDir, 'construct-inventory.full.json'), JSON.stringify(output, null, 2))
const compact = { ...output, files: perFile.map(({ file, lane, crate, target_scope, lines, bytes, parseDiagnostics, comments }) => ({ file, lane, crate, target_scope, lines, bytes, parseDiagnostics, comments })) }
fs.writeFileSync(path.join(artifactDir, 'construct-inventory.compact.json'), JSON.stringify(compact, null, 2))
fs.writeFileSync(path.join(artifactDir, 'validation-files.json'), JSON.stringify(validationFiles, null, 2))
console.log(JSON.stringify({ files: files.length, validationFiles: validationFiles.length, constructKinds: Object.keys(finalize).length, parseDiagnosticFiles: compact.parseDiagnostics.files }, null, 2))
