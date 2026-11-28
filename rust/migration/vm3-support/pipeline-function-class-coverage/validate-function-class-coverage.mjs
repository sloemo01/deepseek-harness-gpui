#!/usr/bin/env node
import fs from 'node:fs'
import path from 'node:path'
import { createRequire } from 'node:module'

const args = process.argv.slice(2)
function valueOf(flag, fallback = '') {
  const index = args.indexOf(flag)
  return index >= 0 ? args[index + 1] : fallback
}
const root = path.resolve(valueOf('--root'))
const irPath = path.resolve(valueOf('--ir'))
const bundleDir = path.resolve(valueOf('--bundle'))
const filesPath = path.resolve(valueOf('--files'))
const outDir = path.resolve(valueOf('--out'))
const oracleRequire = createRequire(path.join(root, 'package.json'))
const ts = oracleRequire('typescript')
const ir = JSON.parse(fs.readFileSync(irPath, 'utf8'))
const functionsRs = fs.readFileSync(path.join(bundleDir, 'functions.generated.rs'), 'utf8')
const typesRs = fs.readFileSync(path.join(bundleDir, 'types.generated.rs'), 'utf8')
const files = fs.readFileSync(filesPath, 'utf8').trim().split('\n').filter(Boolean)
const irFiles = new Map(ir.files.map(file => [file.path, file]))

const syntaxKind = node => ts.SyntaxKind[node.kind] ?? String(node.kind)
const nodeText = (node, sf) => {
  try { return node.getText(sf) } catch { return '' }
}
const modifiers = node => (ts.canHaveModifiers(node) ? ts.getModifiers(node) ?? [] : [])
const hasModifier = (node, wanted) => modifiers(node).some(x => x.kind === wanted)
const snake = value => value
  .replace(/([a-z0-9])([A-Z])/g, '$1_$2')
  .replace(/[^A-Za-z0-9]+/g, '_')
  .replace(/^_+|_+$/g, '')
  .toLowerCase() || 'value'
const lifecycleRe = /^(dispose|close|end|abort|cancel|cleanup|destroy|stop|teardown|release)$/i
const packageOf = file => {
  const parts = file.split('/')
  return parts[0] === 'packages' ? parts.slice(0, 3).join('/') : '(other)'
}
const lineOf = (sf, node) => sf.getLineAndCharacterOfPosition(node.getStart(sf)).line + 1
const norm = value => value.replace(/\s+/g, ' ').trim()

function paramFeatures(node, sf) {
  return (node.parameters ?? []).map(param => ({
    name: nodeText(param.name, sf),
    type: param.type ? nodeText(param.type, sf) : null,
    functionTyped: Boolean(param.type && (ts.isFunctionTypeNode(param.type) || nodeText(param.type, sf).includes('=>'))),
    optional: Boolean(param.questionToken),
    rest: Boolean(param.dotDotDotToken),
    default: Boolean(param.initializer),
    destructured: ts.isObjectBindingPattern(param.name) || ts.isArrayBindingPattern(param.name),
  }))
}
function featureSummary(params) {
  return {
    parameterCount: params.length,
    optionalParams: params.filter(x => x.optional).length,
    restParams: params.filter(x => x.rest).length,
    defaultParams: params.filter(x => x.default).length,
    destructuredParams: params.filter(x => x.destructured).length,
    functionTypedParams: params.filter(x => x.functionTyped).length,
  }
}
function topLevelStatement(node) {
    let current = node
    while (current.parent && !ts.isSourceFile(current.parent)) current = current.parent
    return current.parent && ts.isSourceFile(current.parent) ? current : null
}
function variableFacts(node) {
  const declaration = node.parent
  if (!declaration || !ts.isVariableDeclaration(declaration) || declaration.initializer !== node) return {}
  const statement = declaration.parent?.parent
  if (!statement || !ts.isVariableStatement(statement)) return {}
  return {
    variableName: nodeText(declaration.name, statement.getSourceFile()),
    variableStatement: statement,
    exported: hasModifier(statement, ts.SyntaxKind.ExportKeyword),
    const: Boolean(statement.declarationList.flags & ts.NodeFlags.Const),
    topLevel: ts.isSourceFile(statement.parent),
  }
}
function isClassMember(node) {
  return ts.isClassDeclaration(node.parent) || ts.isClassExpression(node.parent)
}
function ownerName(node) {
  const parent = node.parent
  return parent?.name ? nodeText(parent.name, parent.getSourceFile()) : null
}

const records = []
for (const relative of files) {
  const absolute = path.join(root, relative)
  const source = fs.readFileSync(absolute, 'utf8')
  const sf = ts.createSourceFile(relative, source, ts.ScriptTarget.ES2022, true, relative.endsWith('.tsx') ? ts.ScriptKind.TSX : ts.ScriptKind.TS)
  const irFile = irFiles.get(relative)
  const declarationTexts = (irFile?.declarations ?? []).map(x => norm(x.text ?? ''))
  const rawTopLevel = node => {
    const top = topLevelStatement(node)
    if (!top) return false
    const topText = norm(nodeText(top, sf))
    return declarationTexts.some(text => text === topText)
  }
  const add = (node, category, extra = {}) => {
    const params = node.parameters ? paramFeatures(node, sf) : []
    const name = extra.name ?? (node.name ? nodeText(node.name, sf) : null)
    const parentKind = node.parent ? syntaxKind(node.parent) : null
    const top = topLevelStatement(node)
    const surface = extra.surface ?? (top === node)
    const record = {
      id: `${relative}:${lineOf(sf, node)}:${category}:${name ?? '(anonymous)'}`,
      package: packageOf(relative),
      file: relative,
      line: lineOf(sf, node),
      category,
      name,
      parentKind,
      owner: extra.owner ?? ownerName(node),
      migrationSurface: surface,
      exported: Boolean(extra.exported ?? hasModifier(node, ts.SyntaxKind.ExportKeyword)),
      async: Boolean(node.modifiers?.some(x => x.kind === ts.SyntaxKind.AsyncKeyword)),
      generator: Boolean(node.asteriskToken),
      hasBody: Boolean(node.body),
      signatureOnly: 'body' in node && !node.body,
      abstract: hasModifier(node, ts.SyntaxKind.AbstractKeyword),
      lifecycle: Boolean(name && lifecycleRe.test(name)),
      typeParameterCount: node.typeParameters?.length ?? 0,
      ...featureSummary(params),
      paramDetails: params,
      ...extra,
    }
    record.rawExtracted = rawTopLevel(node)
    records.push(record)
  }
  const visit = node => {
    if (ts.isFunctionDeclaration(node)) add(node, 'function_declaration', { surface: ts.isSourceFile(node.parent) })
    else if (ts.isArrowFunction(node)) {
      const facts = variableFacts(node)
      const objectProperty = ts.isPropertyAssignment(node.parent) && node.parent.initializer === node
      add(node, objectProperty ? 'object_literal_function_property' : 'arrow_function', {
        variableName: facts.variableName ?? null,
        topLevelVariable: Boolean(facts.topLevel),
        exportedConst: Boolean(facts.exported && facts.const && facts.topLevel),
        surface: Boolean(facts.topLevel),
        exported: Boolean(facts.exported),
        name: objectProperty ? nodeText(node.parent.name, sf) : (facts.variableName ?? null),
      })
    }
    else if (ts.isFunctionExpression(node)) {
      const objectProperty = ts.isPropertyAssignment(node.parent) && node.parent.initializer === node
      add(node, objectProperty ? 'object_literal_function_property' : 'function_expression', {
        surface: false,
        ...(objectProperty ? { name: nodeText(node.parent.name, sf) } : {}),
      })
    }
    else if (ts.isConstructorDeclaration(node)) add(node, 'class_constructor', { surface: true, name: 'constructor' })
    else if (ts.isMethodDeclaration(node)) {
      const inClass = isClassMember(node)
      add(node, inClass ? 'class_method' : 'object_literal_method', { surface: inClass })
    }
    else if (ts.isGetAccessorDeclaration(node)) {
      const inClass = isClassMember(node)
      add(node, inClass ? 'class_get_accessor' : 'object_literal_get_accessor', { surface: inClass })
    }
    else if (ts.isSetAccessorDeclaration(node)) {
      const inClass = isClassMember(node)
      add(node, inClass ? 'class_set_accessor' : 'object_literal_set_accessor', { surface: inClass })
    }
    else if (ts.isClassStaticBlockDeclaration(node)) add(node, 'class_static_block', { surface: true, name: '(static block)' })
    else if (ts.isPropertyDeclaration(node)) add(node, 'class_property', { surface: true, hasInitializer: Boolean(node.initializer) })
    else if (ts.isMethodSignature(node)) {
      const inInterface = ts.isInterfaceDeclaration(node.parent)
      add(node, inInterface ? 'interface_method' : 'type_literal_method', { surface: inInterface })
    }
    else if (ts.isCallSignatureDeclaration(node)) {
      const inInterface = ts.isInterfaceDeclaration(node.parent)
      add(node, inInterface ? 'interface_call_signature' : 'type_literal_call_signature', { surface: inInterface, name: '(call)' })
    }
    else if (ts.isConstructSignatureDeclaration(node)) {
      const inInterface = ts.isInterfaceDeclaration(node.parent)
      add(node, inInterface ? 'interface_construct_signature' : 'type_literal_construct_signature', { surface: inInterface, name: '(construct)' })
    }
    else if (ts.isPropertySignature(node) && node.type && (ts.isFunctionTypeNode(node.type) || ts.isConstructorTypeNode(node.type))) {
      add(node, ts.isInterfaceDeclaration(node.parent) ? 'interface_function_property' : 'type_literal_function_property', { surface: ts.isInterfaceDeclaration(node.parent) })
    }
    ts.forEachChild(node, visit)
  }
  visit(sf)
}

const byFileCategory = new Map()
function extractionIndex() {
  for (const file of ir.files) {
    for (const decl of file.declarations ?? []) {
      const key = `${file.path}|${decl.kind}|${decl.name ?? '(anonymous)'}`
      if (!byFileCategory.has(key)) byFileCategory.set(key, [])
      byFileCategory.get(key).push(decl)
    }
  }
}
extractionIndex()
const used = new Map()
function takeIndexed(file, kind, name) {
  const key = `${file}|${kind}|${name ?? '(anonymous)'}`
  const list = byFileCategory.get(key) ?? []
  const index = used.get(key) ?? 0
  used.set(key, index + 1)
  return list[index] ?? null
}
function findVariable(file, variableName) {
  for (const decl of irFiles.get(file)?.declarations ?? []) {
    if (decl.kind !== 'VariableStatement' && decl.kind !== 'FirstStatement') continue
    const variable = (decl.variables ?? []).find(x => x.name === variableName)
    if (variable) return { decl, variable }
  }
  return null
}
function findClassMember(file, owner, kind, name, hasBody = null) {
  const classes = (irFiles.get(file)?.declarations ?? []).filter(x => x.kind === 'ClassDeclaration' && x.name === owner)
  for (const cls of classes) {
    const matches = (cls.members ?? []).filter(x => x.kind === kind && (x.name ?? (kind === 'Constructor' ? 'constructor' : null)) === name)
    if (matches.length) return matches.find(x => hasBody === null || Boolean(x.body) === hasBody) ?? matches[0]
    if (kind === 'Constructor') {
      const ctor = (cls.members ?? []).find(x => x.kind === 'Constructor' && (hasBody === null || Boolean(x.body) === hasBody))
      if (ctor) return ctor
    }
    if (kind === 'ClassStaticBlockDeclaration') {
      const block = (cls.members ?? []).find(x => x.kind === kind)
      if (block) return block
    }
  }
  return null
}
function findInterfaceMember(file, owner, kind, name) {
  const interfaces = (irFiles.get(file)?.declarations ?? []).filter(x => x.kind === 'InterfaceDeclaration' && x.name === owner)
  for (const iface of interfaces) {
    const matches = (iface.members ?? []).filter(x => x.kind === kind && (x.name ?? null) === name)
    if (matches.length) return matches[0]
  }
  return null
}

const generatedFnNames = [...functionsRs.matchAll(/\bfn\s+([A-Za-z_][A-Za-z0-9_]*)\s*\(/g)].map(x => x[1])
const generatedFnCounts = Object.fromEntries([...new Set(generatedFnNames)].map(name => [name, generatedFnNames.filter(x => x === name).length]))
const duplicateRustFunctions = Object.entries(generatedFnCounts).filter(([, count]) => count > 1).map(([name, count]) => ({ name, count }))
const functionBlocks = new Map()
for (const match of functionsRs.matchAll(/\/\/ source: (.+)\n([\s\S]*?)(?=\n\/\/ source: |\s*$)/g)) {
  const list = functionBlocks.get(match[1]) ?? []
  list.push(match[2])
  functionBlocks.set(match[1], list)
}
function renderedFunction(record) {
  if (record.category !== 'function_declaration' || !record.name) return false
  const needle = new RegExp(`\\bfn\\s+${snake(record.name)}\\s*\\(`)
  return (functionBlocks.get(record.file) ?? []).some(block => needle.test(block))
}
function renderedAsync(record) {
  if (!record.async || !record.name) return false
  const needle = new RegExp(`\\basync\\s+fn\\s+${snake(record.name)}\\s*\\(`)
  return (functionBlocks.get(record.file) ?? []).some(block => needle.test(block))
}

for (const record of records) {
  let extraction = { status: 'not_structured', matched: false, bodyPreserved: false, detail: 'outside modeled extraction surface' }
  if (record.category === 'function_declaration' && tsTopLevelRecord(record)) {
    const match = takeIndexed(record.file, 'FunctionDeclaration', record.name)
    extraction = {
      status: match?.params ? 'structured' : 'missing',
      matched: Boolean(match),
      bodyPreserved: Boolean(record.hasBody && match?.body),
      detail: match?.params ? 'top-level function declaration has structured params/return/body fields' : 'no matching top-level FunctionDeclaration in IR',
    }
  } else if (record.category === 'arrow_function' && record.topLevelVariable) {
    const match = findVariable(record.file, record.variableName)
    extraction = {
      status: match?.variable?.initializer ? 'raw_initializer_only' : 'missing',
      matched: Boolean(match),
      bodyPreserved: Boolean(match?.variable?.initializer),
      detail: match ? `${record.exportedConst ? 'exported const' : 'top-level'} arrow is an unparsed initializer string; no structured params/return/body` : 'no matching top-level variable in IR',
    }
  } else if (['class_constructor', 'class_method', 'class_get_accessor', 'class_set_accessor'].includes(record.category)) {
    const kindMap = { class_constructor: 'Constructor', class_method: 'MethodDeclaration', class_get_accessor: 'GetAccessor', class_set_accessor: 'SetAccessor' }
    const match = findClassMember(record.file, record.owner, kindMap[record.category], record.category === 'class_constructor' ? 'constructor' : record.name, record.hasBody)
    extraction = {
      status: match?.params ? 'structured' : (match ? 'partial_no_signature' : 'missing'),
      matched: Boolean(match),
      bodyPreserved: Boolean(record.hasBody && match?.body),
      detail: match?.params ? 'class member has structured params/return/body fields' : 'class member lacks structured signature in IR',
    }
  } else if (record.category === 'class_static_block') {
    const match = findClassMember(record.file, record.owner, 'ClassStaticBlockDeclaration', '(static block)')
    extraction = {
      status: match ? 'partial_no_signature' : 'missing',
      matched: Boolean(match),
      bodyPreserved: false,
      detail: match ? 'static block kind exists but extractor does not emit its body' : 'no matching class static block in IR',
    }
  } else if (record.category === 'class_property') {
    const match = findClassMember(record.file, record.owner, 'PropertyDeclaration', record.name)
    extraction = {
      status: match ? 'structured' : 'missing',
      matched: Boolean(match),
      bodyPreserved: Boolean(match?.initializer),
      detail: match ? 'class property has name/modifiers/type and initializer when present' : 'no matching class property in IR',
    }
  } else if (['interface_method', 'interface_call_signature', 'interface_construct_signature', 'interface_function_property'].includes(record.category)) {
    const kindMap = { interface_method: 'MethodSignature', interface_call_signature: 'CallSignature', interface_construct_signature: 'ConstructSignature', interface_function_property: 'PropertySignature' }
    const match = findInterfaceMember(record.file, record.owner, kindMap[record.category], record.category === 'interface_call_signature' || record.category === 'interface_construct_signature' ? null : record.name)
    extraction = {
      status: match?.params ? 'structured' : (match ? 'partial_no_signature' : (record.rawExtracted ? 'raw_statement_only' : 'missing')),
      matched: Boolean(match),
      bodyPreserved: false,
      detail: match ? 'member name/kind exists but extractor does not emit params/returnType for interface signatures' : 'no structured member match; only surrounding declaration text may preserve it',
    }
  } else if (record.rawExtracted) {
    extraction = { status: 'raw_statement_only', matched: false, bodyPreserved: true, detail: 'construct survives only inside an enclosing declaration/initializer string' }
  }
  record.extraction = extraction
  record.skeleton = {
    rendered: renderedFunction(record),
    asyncRendered: record.async ? renderedAsync(record) : null,
    detail: record.category === 'function_declaration'
      ? (renderedFunction(record) ? 'rendered as a Rust free function shell' : 'not rendered in functions.generated.rs')
      : 'not renderable by current functions.generated.rs generator',
  }
}
function tsTopLevelRecord(record) {
  return record.parentKind === 'SourceFile'
}

const categories = [...new Set(records.map(x => x.category))].sort()
const summarize = subset => {
  const total = subset.length
  const structured = subset.filter(x => x.extraction.status === 'structured').length
  const partial = subset.filter(x => x.extraction.status === 'partial_no_signature').length
  const raw = subset.filter(x => x.extraction.status === 'raw_initializer_only' || x.extraction.status === 'raw_statement_only').length
  const missing = subset.filter(x => x.extraction.status === 'missing' || x.extraction.status === 'not_structured').length
  const bodies = subset.filter(x => x.hasBody).length
  const bodiesPreserved = subset.filter(x => x.hasBody && x.extraction.bodyPreserved).length
  const skeletonEligible = subset.filter(x => x.category === 'function_declaration' && x.parentKind === 'SourceFile').length
  const skeletonRendered = subset.filter(x => x.skeleton.rendered).length
  return {
    total,
    extraction: {
      structured, partial_no_signature: partial, raw_text_only: raw, missing_or_unmodeled: missing,
      structured_percent: pct(structured, total), raw_text_only_percent: pct(raw, total),
      source_bodies: bodies, source_bodies_preserved: bodiesPreserved, body_preservation_percent: pct(bodiesPreserved, bodies),
    },
    skeleton: {
      eligible_free_function_declarations: skeletonEligible,
      rendered_free_function_declarations: skeletonRendered,
      rendered_percent_of_total_category: pct(skeletonRendered, total),
      rendered_percent_of_eligible: pct(skeletonRendered, skeletonEligible),
    },
    features: {
      async: subset.filter(x => x.async).length,
      generator: subset.filter(x => x.generator).length,
      signature_only: subset.filter(x => x.signatureOnly).length,
      lifecycle: subset.filter(x => x.lifecycle).length,
      optional_params: sum(subset, 'optionalParams'),
      rest_params: sum(subset, 'restParams'),
      default_params: sum(subset, 'defaultParams'),
      destructured_params: sum(subset, 'destructuredParams'),
      initialized_class_properties: subset.filter(x => x.category === 'class_property' && x.hasInitializer).length,
      function_typed_params: sum(subset, 'functionTypedParams'),
      generic_type_parameters: subset.reduce((n, row) => n + (row.typeParameterCount ?? 0), 0),
    },
  }
}
function pct(n, d) { return d ? Number((100 * n / d).toFixed(2)) : null }
function sum(rows, key) { return rows.reduce((n, row) => n + (row[key] ?? 0), 0) }

const byCategory = {}
for (const category of categories) byCategory[category] = summarize(records.filter(x => x.category === category))
const byPackage = {}
for (const pkg of [...new Set(records.map(x => x.package))].sort()) {
  const rows = records.filter(x => x.package === pkg)
  byPackage[pkg] = summarize(rows)
  byPackage[pkg].categories = Object.fromEntries(categories.map(category => [category, rows.filter(x => x.category === category).length]).filter(([, n]) => n))
}

const evidenceFor = predicate => records.filter(predicate).slice(0, 8).map(x => ({ file: x.file, line: x.line, category: x.category, name: x.name, owner: x.owner }))
const gaps = []
function addGap(id, severity, area, title, denominator, affected, percent, evidence, impact) {
  gaps.push({ id, severity, area, title, affected, denominator, percent, evidence, impact })
}
const surfaceRows = records.filter(x => x.migrationSurface)
const arrows = records.filter(x => x.category === 'arrow_function' && x.exportedConst)
const arrowsStructured = arrows.filter(x => x.extraction.status === 'structured')
addGap('G001', 'critical', 'skeleton/rendering', 'exported const arrow functions are never rendered as Rust functions', arrows.length, arrows.filter(x => !x.skeleton.rendered).length, pct(arrows.filter(x => !x.skeleton.rendered).length, arrows.length), evidenceFor(x => x.category === 'arrow_function' && x.exportedConst), 'Public or module-level behavior initialized as arrow functions disappears from functions.generated.rs even when its initializer text remains in IR.')
const classBehavior = records.filter(x => ['class_constructor', 'class_method', 'class_get_accessor', 'class_set_accessor'].includes(x.category))
addGap('G002', 'critical', 'skeleton/rendering', 'class constructors, methods and accessors are never rendered', classBehavior.length, classBehavior.filter(x => !x.skeleton.rendered).length, pct(classBehavior.filter(x => !x.skeleton.rendered).length, classBehavior.length), evidenceFor(x => ['class_constructor', 'class_method', 'class_get_accessor', 'class_set_accessor'].includes(x.category)), 'Object lifecycle, state transitions and service behavior have no mechanical Rust impl skeleton.')
const interfaceSigs = records.filter(x => ['interface_method', 'interface_call_signature', 'interface_construct_signature'].includes(x.category))
addGap('G003', 'high', 'extractor coverage', 'interface methods and call/construct signatures lack structured parameters and returns', interfaceSigs.length, interfaceSigs.filter(x => x.extraction.status !== 'structured').length, pct(interfaceSigs.filter(x => x.extraction.status !== 'structured').length, interfaceSigs.length), evidenceFor(x => ['interface_method', 'interface_call_signature', 'interface_construct_signature'].includes(x.category)), 'The IR retains names at best but not callable contracts; types.generated.rs also drops non-property members.')
const objectMethods = records.filter(x => ['object_literal_method', 'object_literal_function_property', 'object_literal_get_accessor', 'object_literal_set_accessor'].includes(x.category))
addGap('G004', 'high', 'extractor coverage', 'object literal behavior is only raw text, not structured callables', objectMethods.length, objectMethods.filter(x => x.extraction.status !== 'structured').length, pct(objectMethods.filter(x => x.extraction.status !== 'structured').length, objectMethods.length), evidenceFor(x => ['object_literal_method', 'object_literal_function_property', 'object_literal_get_accessor', 'object_literal_set_accessor'].includes(x.category)), 'Plugin object methods and exported object behavior cannot be mechanically enumerated or rendered.')
const nestedFns = records.filter(x => ['function_expression', 'arrow_function'].includes(x.category) && !(x.category === 'arrow_function' && x.exportedConst))
addGap('G005', 'medium', 'extractor coverage', 'nested function expressions and non-exported arrows lack structured IR nodes', nestedFns.length, nestedFns.filter(x => x.extraction.status !== 'structured').length, pct(nestedFns.filter(x => x.extraction.status !== 'structured').length, nestedFns.length), evidenceFor(x => ['function_expression', 'arrow_function'].includes(x.category) && !(x.category === 'arrow_function' && x.exportedConst)), 'Behavior exists in enclosing raw bodies, but deterministic conversion cannot query signatures, captures or callbacks as first-class nodes.')
const paramRows = []
for (const r of records) {
  for (const p of r.paramDetails ?? []) {
    if (p.optional || p.rest || p.default || p.destructured) paramRows.push({ ...p, ownerRecord: r })
  }
}
addGap('G006', 'high', 'semantic conversion risk', 'optional/default/rest/destructured parameters lack faithful Rust representation', paramRows.length, paramRows.length, 100, paramRows.slice(0, 8).map(x => ({ file: x.ownerRecord.file, line: x.ownerRecord.line, category: x.ownerRecord.category, name: x.ownerRecord.name, parameter: x.name, flags: { optional: x.optional, rest: x.rest, default: x.default, destructured: x.destructured } })), 'The skeleton emits ordinary required parameters and drops defaults, optionality, variadic calling semantics and binding structure.')
gaps.find(x => x.id === 'G006').breakdown = {
  in_structured_extraction: paramRows.filter(x => x.ownerRecord.extraction.status === 'structured').length,
  in_rendered_free_functions: paramRows.filter(x => x.ownerRecord.skeleton.rendered).length,
  in_unrendered_constructs: paramRows.filter(x => !x.ownerRecord.skeleton.rendered).length,
}
const generators = records.filter(x => x.generator)
addGap('G007', 'high', 'semantic conversion risk', 'generator functions have no extraction flag or Rust rendering model', generators.length, generators.length, generators.length ? 100 : 0, evidenceFor(x => x.generator), 'TypeScript yield semantics require an explicit Rust stream/iterator design, but neither IR nor skeleton marks generator-ness.')
const overloads = records.filter(x => x.signatureOnly && ['function_declaration', 'class_method', 'class_constructor'].includes(x.category))
addGap('G008', 'medium', 'semantic conversion risk', 'overload/signature-only declarations are ungrouped and can render duplicate Rust functions', overloads.length, overloads.length, overloads.length ? 100 : 0, evidenceFor(x => x.signatureOnly && ['function_declaration', 'class_method', 'class_constructor'].includes(x.category)), 'TypeScript overload sets need one Rust API or explicit enum/builder dispatch; current rendering can emit duplicate impl-free functions and loses overload grouping.')
gaps.find(x => x.id === 'G008').breakdown = {
  top_level_function_overload_signatures: overloads.filter(x => x.category === 'function_declaration').length,
  class_or_constructor_signature_only: overloads.filter(x => x.category !== 'function_declaration').length,
  abstract_signature_only: overloads.filter(x => x.abstract).length,
}
const lifecycle = records.filter(x => x.lifecycle)
const lifecycleMethods = lifecycle.filter(x => ['class_method', 'class_get_accessor', 'class_set_accessor', 'interface_method', 'object_literal_method'].includes(x.category))
const lifecycleMissingSkeleton = lifecycleMethods.filter(x => !x.skeleton.rendered)
addGap('G009', 'critical', 'skeleton/rendering', 'disposal/lifecycle methods are absent from skeleton output', lifecycleMethods.length, lifecycleMissingSkeleton.length, pct(lifecycleMissingSkeleton.length, lifecycleMethods.length), evidenceFor(x => x.lifecycle && ['class_method', 'class_get_accessor', 'class_set_accessor', 'interface_method', 'object_literal_method'].includes(x.category)), 'Missing dispose/close/stop methods directly threaten Rust ownership and resource cleanup correctness.')
addGap('G010', 'medium', 'extractor coverage', 'IR records no source spans or stable node ids', records.length, records.length, 100, evidenceFor(() => true), 'Validation must match by name/kind/order, which is ambiguous for overloads, anonymous call signatures and duplicate member names.')
const staticBlocks = records.filter(x => x.category === 'class_static_block')
addGap('G011', 'high', 'extractor coverage', 'class static blocks lose their executable bodies', staticBlocks.length, staticBlocks.filter(x => !x.extraction.bodyPreserved).length, pct(staticBlocks.filter(x => !x.extraction.bodyPreserved).length, staticBlocks.length), evidenceFor(x => x.category === 'class_static_block'), 'Static initialization behavior is reduced to a bare member kind and cannot be ported deterministically.')
const typeLiteralContracts = records.filter(x => x.category.startsWith('type_literal_'))
addGap('G012', 'high', 'extractor coverage', 'type-literal methods and function properties are raw alias text only', typeLiteralContracts.length, typeLiteralContracts.filter(x => x.extraction.status !== 'structured').length, pct(typeLiteralContracts.filter(x => x.extraction.status !== 'structured').length, typeLiteralContracts.length), evidenceFor(x => x.category.startsWith('type_literal_')), 'Callable contracts embedded in object type literals are invisible to structured conversion and trait generation.')
const functionTypedParams = []
for (const r of records) for (const p of r.paramDetails ?? []) if (p.functionTyped) functionTypedParams.push({ r, p })
const functionProperties = records.filter(x => ['interface_function_property', 'type_literal_function_property'].includes(x.category))
addGap('G013', 'high', 'semantic conversion risk', 'function-valued parameters and properties are rendered as data types or omitted', functionTypedParams.length + functionProperties.length, functionTypedParams.length + functionProperties.length, (functionTypedParams.length + functionProperties.length) ? 100 : 0, functionTypedParams.slice(0, 5).map(x => ({ file: x.r.file, line: x.r.line, category: x.r.category, name: x.r.name, parameter: x.p.name, type: x.p.type })).concat(evidenceFor(x => ['interface_function_property', 'type_literal_function_property'].includes(x.category)).slice(0, 3)), 'Rust needs explicit fn/impl trait/closure ownership decisions; the current type mapper erases arrow syntax into nominal or serde values.')
const genericRows = records.filter(x => x.typeParameterCount > 0)
addGap('G014', 'medium', 'semantic conversion risk', 'generic type parameters are omitted from IR callable metadata and rendered Rust', genericRows.length, genericRows.length, genericRows.length ? 100 : 0, evidenceFor(x => x.typeParameterCount > 0), 'Type parameters and constraints are not extracted as structured fields or rendered, leaving references such as T unresolved or incorrectly monomorphic.')
const nestedModuleContracts = records.filter(x => ['interface_method', 'interface_call_signature', 'interface_construct_signature'].includes(x.category) && x.extraction.status === 'raw_statement_only')
addGap('G015', 'high', 'extractor coverage', 'interfaces nested in module declarations are not structurally extracted', nestedModuleContracts.length, nestedModuleContracts.length, nestedModuleContracts.length ? 100 : 0, evidenceFor(x => ['interface_method', 'interface_call_signature', 'interface_construct_signature'].includes(x.category) && x.extraction.status === 'raw_statement_only'), 'Declaration-merged event/callback contracts inside declare module blocks survive only as moduleBody text.')
const firstStatementDecls = ir.files.flatMap(file => (file.declarations ?? []).filter(decl => decl.kind === 'FirstStatement').map(decl => ({ file: file.path, line: null, category: 'variable_statement', name: decl.variables?.[0]?.name ?? decl.name ?? null, owner: null })))
addGap('G016', 'medium', 'skeleton/rendering', 'TypeScript enum aliasing serializes variable statements as FirstStatement, bypassing VariableStatement consumers', firstStatementDecls.length, firstStatementDecls.length, firstStatementDecls.length ? 100 : 0, firstStatementDecls.slice(0, 8), 'ts2rust-skeleton.mjs checks the canonical VariableStatement string, so even a future variable-rendering branch would not fire for the observed IR.')

const featureTotals = {
  async_constructs: records.filter(x => x.async).length,
  async_rendered_correctly: records.filter(x => x.async && x.skeleton.asyncRendered).length,
  generator_constructs: generators.length,
  signature_only_constructs: records.filter(x => x.signatureOnly).length,
  optional_parameter_occurrences: sum(records, 'optionalParams'),
  rest_parameter_occurrences: sum(records, 'restParams'),
  default_parameter_occurrences: sum(records, 'defaultParams'),
  destructured_parameter_occurrences: sum(records, 'destructuredParams'),
  lifecycle_constructs: lifecycle.length,
}

const oracleTests = {}
for (const pkg of Object.keys(byPackage)) {
  const testDir = path.join(root, pkg, 'tests')
  let count = 0
  let specCount = 0
  if (fs.existsSync(testDir)) {
    const walk = dir => {
      for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
        const full = path.join(dir, entry.name)
        if (entry.isDirectory()) walk(full)
        else if (entry.name.endsWith('.ts')) {
          count += 1
          if (/\.(test|spec)\.ts$/.test(entry.name)) specCount += 1
        }
      }
    }
    walk(testDir)
  }
  oracleTests[pkg] = { test_or_fixture_files: count, spec_files: specCount, pipeline_consumes_tests: false }
}

const executableCategories = new Set(['function_declaration', 'arrow_function', 'function_expression', 'class_constructor', 'class_method', 'class_get_accessor', 'class_set_accessor', 'class_static_block', 'object_literal_method', 'object_literal_function_property', 'object_literal_get_accessor', 'object_literal_set_accessor'])
const executableRows = records.filter(x => executableCategories.has(x.category))
const executableStructured = executableRows.filter(x => x.extraction.status === 'structured').length
const executableRendered = executableRows.filter(x => x.skeleton.rendered).length

const report = {
  schema: 'vm3-pipeline-function-class-coverage-v1',
  generatedAt: new Date().toISOString(),
  baseline: { rewrite_revision: '4e26708c6b', oracle_root: root },
  inputs: { file_count: files.length, files },
  totals: {
    behavior_constructs: records.length,
    executable_behavior_constructs: executableRows.length,
    executable_structured_extraction: executableStructured,
    executable_structured_extraction_percent: pct(executableStructured, executableRows.length),
    executable_skeleton_rendered: executableRendered,
    executable_skeleton_rendered_percent: pct(executableRendered, executableRows.length),
    migration_surface_constructs: surfaceRows.length,
    structured_extraction: records.filter(x => x.extraction.status === 'structured').length,
    structured_extraction_percent: pct(records.filter(x => x.extraction.status === 'structured').length, records.length),
    raw_text_only_extraction: records.filter(x => x.extraction.status === 'raw_initializer_only' || x.extraction.status === 'raw_statement_only').length,
    skeleton_rendered_constructs: records.filter(x => x.skeleton.rendered).length,
    skeleton_rendered_percent: pct(records.filter(x => x.skeleton.rendered).length, records.length),
    generated_function_shell_count: generatedFnNames.length,
    unique_generated_rust_function_names: new Set(generatedFnNames).size,
    duplicate_generated_rust_function_names: duplicateRustFunctions,
  },
  byCategory,
  byPackage,
  featureTotals: { ...featureTotals, generic_constructs: genericRows.length, generic_type_parameter_occurrences: records.reduce((n, row) => n + (row.typeParameterCount ?? 0), 0), function_typed_parameter_occurrences: records.reduce((n, row) => n + (row.functionTypedParams ?? 0), 0), exported_const_arrow_functions: arrows.length, class_property_initializer_occurrences: records.filter(x => x.category === 'class_property' && x.hasInitializer).length },
  gaps,
  oracleTests,
  evidencePolicy: 'Counts are AST node counts. extraction.structured means parsed params/return/body or property fields exist as IR fields; raw_text_only means source survives only inside declaration.text or an initializer string. skeleton.rendered is measured in functions.generated.rs and is only possible for top-level function declarations in the current renderer.',
}
fs.mkdirSync(outDir, { recursive: true })
fs.writeFileSync(path.join(outDir, 'coverage-report.json'), JSON.stringify(report, null, 2) + '\n')
const gapRows = gaps.map(g => ({
  id: g.id, severity: g.severity, area: g.area, title: g.title, affected: g.affected, denominator: g.denominator, percent: g.percent,
  first_evidence: g.evidence[0] ? (g.evidence[0].line ? `${g.evidence[0].file}:${g.evidence[0].line}` : g.evidence[0].file) : '',
}))
const csvEscape = value => `"${String(value ?? '').replace(/"/g, '""')}"`
fs.writeFileSync(path.join(outDir, 'gap-matrix.csv'), ['id,severity,area,title,affected,denominator,percent,first_evidence', ...gapRows.map(row => Object.values(row).map(csvEscape).join(','))].join('\n') + '\n')
// Row-level evidence is intentionally limited to the compact evidence arrays embedded in coverage-report.json.
console.log(JSON.stringify({ records: records.length, categories: byCategory, gaps: gaps.map(g => [g.id, g.affected, g.denominator, g.percent]) }, null, 2))
