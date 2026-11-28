#!/usr/bin/env node
// Compare representative source constructs with the unmodified extractor's IR.
import fs from 'node:fs'
import path from 'node:path'

const oracleRoot = '/Users/devin/repos/deepseek-harness'
const artifactDir = '/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/pipeline-ir-construct-coverage'
const ts = (await import(path.join(oracleRoot, 'node_modules/typescript/lib/typescript.js'))).default
const commandEvidence = JSON.parse(fs.readFileSync(path.join(artifactDir, 'validation-command-lines.json'), 'utf8'))
const ir = JSON.parse(fs.readFileSync('/tmp/ts2rust-validation-ir.json', 'utf8'))
const files = commandEvidence.files
const kind = node => ts.SyntaxKind[node.kind] ?? String(node.kind)
const textOf = (node, sf) => { try { return node.getText(sf) } catch { return '' } }
const mods = node => (ts.canHaveModifiers(node) ? ts.getModifiers(node) ?? [] : []).map(x => kind(x))
const hasMod = (node, m) => mods(node).includes(m)
const isAsync = node => hasMod(node, 'AsyncKeyword')

const source = {
  reexportNamed: 0, reexportStar: 0, reexportNamespace: 0, reexportedNamedSymbols: 0, exportLocalList: 0, exportLocalSymbols: 0, exportDeclarations: 0,
  exportAssignments: 0, exportEquals: 0, exportDefaultExpressions: 0,
  variableStatements: 0, exportedVariableStatements: 0, exportedVariableNames: 0, topLevelFunctionDeclarations: 0,
  moduleDeclarations: 0, moduleNestedStatements: 0, declareStatements: 0,
  genericDeclarations: 0, typeParameters: 0, decoratedNodes: 0, decoratorUsages: 0,
  overloadSignatures: 0, overloadSignaturesWithImplementation: 0, overloadSignaturesWithoutImplementation: 0, objectMethodsAccessors: 0, objectGetters: 0, objectSetters: 0,
  classMethodsAccessors: 0, classGetters: 0, classSetters: 0,
  arrowFunctions: 0, asyncArrowFunctions: 0, exportedArrowVariables: 0, functionExpressions: 0,
  generators: 0, asyncGenerators: 0, asyncIteratorTypeReferences: 0, forAwaitStatements: 0,
  methodSignatures: 0, interfaceMethodSignatures: 0, typeLiteralMethodSignatures: 0, interfaceMethodSignaturesInTopLevelInterfaces: 0, interfaceMethodSignatureParameters: 0, constructorParameterProperties: 0,
  classStaticBlocks: 0,
  jsxElements: 0, jsxSelfClosing: 0, jsxFragments: 0, jsxExpressions: 0, jsxEmbeddedInExpression: 0, jsxOutermost: 0,
  commentsTotal: 0, commentsExterior: 0, commentsInterior: 0,
  parseDiagnosticCount: 0,
  extractorParseDiagnosticCount: 0,
}
const parseDiagnosticFiles = new Map()
const extractorParseDiagnosticFiles = new Map()
const evidence = {}
function evid(key, file, sf, node, detail='') {
  if (evidence[key]) return
  const p = ts.getLineAndCharacterOfPosition(sf, node.getStart(sf))
  const line = fs.readFileSync(path.join(oracleRoot,file),'utf8').split('\n')[p.line]?.trim() ?? ''
  evidence[key] = { file, line: p.line+1, kind: kind(node), snippet: line.slice(0,180), detail }
}

for (const file of files) {
  const sourceText = fs.readFileSync(path.join(oracleRoot, file), 'utf8')
  const isTsx = file.endsWith('.tsx')
  const sf = ts.createSourceFile(file, sourceText, ts.ScriptTarget.ES2022, true, isTsx ? ts.ScriptKind.TSX : ts.ScriptKind.TS)
  const diags = sf.parseDiagnostics ?? []
  source.parseDiagnosticCount += diags.length
  if (diags.length) parseDiagnosticFiles.set(file, diags.map(d => ({ line: ts.getLineAndCharacterOfPosition(sf, d.start ?? 0).line + 1, message: ts.flattenDiagnosticMessageText(d.messageText, ' ') })).slice(0,5))
  // Measure the extractor's extension-plus-string heuristic separately from the
  // correctly parsed source AST. This is the exact ScriptKind selection at
  // rust/tools/ts2rust-extract.mjs:101-102.
  const extractorIsTsx = file.endsWith('.tsx') || sourceText.includes('</') || sourceText.includes('/>')
  const extractorSf = ts.createSourceFile(file, sourceText, ts.ScriptTarget.ES2022, true, extractorIsTsx ? ts.ScriptKind.TSX : ts.ScriptKind.TS)
  const extractorDiags = extractorSf.parseDiagnostics ?? []
  source.extractorParseDiagnosticCount += extractorDiags.length
  if (extractorDiags.length) extractorParseDiagnosticFiles.set(file, {
    scriptKind: extractorIsTsx ? 'TSX' : 'TS',
    count: extractorDiags.length,
    examples: extractorDiags.map(d => ({ line: ts.getLineAndCharacterOfPosition(extractorSf, d.start ?? 0).line + 1, message: ts.flattenDiagnosticMessageText(d.messageText, ' ') })).slice(0,5),
  })

  const statementSpans = sf.statements.map(s => [s.getStart(sf), s.end])
  const scanner = ts.createScanner(ts.ScriptTarget.ES2022, false, isTsx ? ts.ScriptKind.TSX : ts.ScriptKind.TS, sourceText)
  for (;;) {
    const token = scanner.scan()
    if (token === ts.SyntaxKind.EndOfFileToken) break
    if (token === ts.SyntaxKind.SingleLineCommentTrivia || token === ts.SyntaxKind.MultiLineCommentTrivia) {
      const start = scanner.getTokenStart(); const end = scanner.getTokenEnd()
      source.commentsTotal++
      if (statementSpans.some(([s,e]) => start >= s && end <= e)) source.commentsInterior++
      else source.commentsExterior++
    }
  }

  const overloadGroups = new Map()
  const visit = node => {
    if (ts.isExportDeclaration(node)) {
      source.exportDeclarations++
      if (node.moduleSpecifier) {
        if (node.exportClause && ts.isNamespaceExport(node.exportClause)) source.reexportNamespace++
        else if (node.exportClause && ts.isNamedExports(node.exportClause)) {
          source.reexportNamed++
          source.reexportedNamedSymbols += node.exportClause.elements.length
        } else source.reexportStar++
      } else {
        source.exportLocalList++
        if (node.exportClause && ts.isNamedExports(node.exportClause)) source.exportLocalSymbols += node.exportClause.elements.length
      }
      evid('export_declaration', file, sf, node)
    }
    if (ts.isExportAssignment(node)) {
      source.exportAssignments++
      if (node.isExportEquals) source.exportEquals++
      else source.exportDefaultExpressions++
      evid('export_assignment', file, sf, node)
    }
    if (ts.isFunctionDeclaration(node) && node.parent === sf) source.topLevelFunctionDeclarations++
    if (ts.isVariableStatement(node) && node.parent === sf) {
      source.variableStatements++
      if (hasMod(node, 'ExportKeyword')) {
        source.exportedVariableStatements++
        source.exportedVariableNames += node.declarationList.declarations.length
        evid('exported_variable_statement', file, sf, node)
      }
    }
    if (ts.isModuleDeclaration(node) && node.parent === sf) {
      source.moduleDeclarations++
      if (node.body && ts.isModuleBlock(node.body)) source.moduleNestedStatements += node.body.statements.length
      evid('module_declaration', file, sf, node)
    }
    if (node.parent === sf && hasMod(node, 'DeclareKeyword')) source.declareStatements++
    if (node.typeParameters?.length) {
      source.genericDeclarations++
      source.typeParameters += node.typeParameters.length
      evid('generic_declaration', file, sf, node, `${node.typeParameters.length} type parameter(s)`)
    }
    const decorators = ts.getDecorators(node) ?? []
    if (decorators.length) {
      source.decoratedNodes++
      source.decoratorUsages += decorators.length
      evid('decorated_node', file, sf, node, `${decorators.length} decorator(s)`)
    }
    if (ts.isArrowFunction(node)) {
      source.arrowFunctions++
      if (isAsync(node)) source.asyncArrowFunctions++
      if (node.parent && ts.isVariableDeclaration(node.parent) && node.parent.initializer === node) {
        const stmt = node.parent.parent?.parent
        if (stmt && ts.isVariableStatement(stmt) && hasMod(stmt, 'ExportKeyword')) {
          source.exportedArrowVariables++
          evid('exported_arrow_variable', file, sf, node)
        }
      }
    }
    if (ts.isFunctionExpression(node)) source.functionExpressions++
    if ((ts.isFunctionDeclaration(node) || ts.isMethodDeclaration(node) || ts.isFunctionExpression(node) || ts.isArrowFunction(node)) && node.asteriskToken) {
      source.generators++
      if (isAsync(node)) {
        source.asyncGenerators++
        evid('async_generator', file, sf, node)
      }
    }
    if (ts.isTypeReferenceNode(node) && /^(AsyncIterable|AsyncIterableIterator|AsyncIterator|AsyncGenerator)$/.test(textOf(node.typeName, sf))) source.asyncIteratorTypeReferences++
    if (ts.isForOfStatement(node) && node.awaitModifier) source.forAwaitStatements++
    if ((ts.isMethodDeclaration(node) || ts.isGetAccessorDeclaration(node) || ts.isSetAccessorDeclaration(node)) && node.parent) {
      if (ts.isObjectLiteralExpression(node.parent)) {
        source.objectMethodsAccessors++
        if (ts.isGetAccessorDeclaration(node)) source.objectGetters++
        if (ts.isSetAccessorDeclaration(node)) source.objectSetters++
        evid('object_method_accessor', file, sf, node)
      }
      if (ts.isClassDeclaration(node.parent) || ts.isClassExpression(node.parent)) {
        source.classMethodsAccessors++
        if (ts.isGetAccessorDeclaration(node)) source.classGetters++
        if (ts.isSetAccessorDeclaration(node)) source.classSetters++
      }
    }
    if (ts.isMethodSignature(node)) {
      source.methodSignatures++
      if (node.parent && ts.isInterfaceDeclaration(node.parent)) {
        source.interfaceMethodSignatures++
        source.interfaceMethodSignatureParameters += node.parameters.length
        if (node.parent.parent === sf) source.interfaceMethodSignaturesInTopLevelInterfaces++
      } else if (node.parent && ts.isTypeLiteralNode(node.parent)) source.typeLiteralMethodSignatures++
      evid('interface_method_signature', file, sf, node)
    }
    if (ts.isConstructorDeclaration(node)) {
      for (const p of node.parameters) {
        const pm = mods(p)
        if (pm.some(x => ['PublicKeyword','PrivateKeyword','ProtectedKeyword','ReadonlyKeyword'].includes(x))) {
          source.constructorParameterProperties++
          evid('constructor_parameter_property', file, sf, p, pm.join(','))
        }
      }
    }
    if (ts.isClassStaticBlockDeclaration(node)) source.classStaticBlocks++
    if (ts.isJsxElement(node)) source.jsxElements++
    if (ts.isJsxSelfClosingElement(node)) source.jsxSelfClosing++
    if (ts.isJsxFragment(node)) source.jsxFragments++
    if (ts.isJsxExpression(node)) source.jsxExpressions++
    if (ts.isJsxElement(node) || ts.isJsxSelfClosingElement(node) || ts.isJsxFragment(node)) {
      let ancestor = node.parent
      let embedded = false
      let hasJsxAncestor = false
      while (ancestor) {
        if (ts.isJsxExpression(ancestor)) embedded = true
        if (ts.isJsxElement(ancestor) || ts.isJsxSelfClosingElement(ancestor) || ts.isJsxFragment(ancestor)) hasJsxAncestor = true
        ancestor = ancestor.parent
      }
      if (embedded) {
        source.jsxEmbeddedInExpression++
        evid('jsx_embedded', file, sf, node)
      }
      if (!hasJsxAncestor) source.jsxOutermost++
    }
    if ((ts.isFunctionDeclaration(node) || ts.isMethodDeclaration(node) || ts.isMethodSignature(node)) && node.name) {
      const parentKey = node.parent ? `${node.parent.pos}:${node.parent.end}:${kind(node.parent)}` : 'root'
      const key = `${parentKey}|${textOf(node.name, sf)}`
      if (!overloadGroups.has(key)) overloadGroups.set(key, [])
      overloadGroups.get(key).push(node)
    }
    ts.forEachChild(node, visit)
  }
  visit(sf)
  for (const group of overloadGroups.values()) {
    if (group.length > 1) {
      const sigs = group.filter(x => !x.body)
      source.overloadSignatures += sigs.length
      if (group.some(x => x.body)) source.overloadSignaturesWithImplementation += sigs.length
      else source.overloadSignaturesWithoutImplementation += sigs.length
      if (sigs[0]) evid('overload_signature', file, sf, sigs[0])
    }
  }
}

const irStats = {
  files: ir.files.length,
  declarations: 0,
  declarationKinds: {},
  exportEntries: 0,
  exportPlaceholdersFirstStatement: 0,
  exportDeclarationsMarkedExported: 0,
  exportAssignmentsMarkedExported: 0,
  memberKinds: {},
  methodSignaturesWithParams: 0,
  methodSignatures: 0,
  objectsWithTypeParametersKey: 0,
  objectsWithDecoratorsKey: 0,
  objectsWithGeneratorKey: 0,
  objectsWithCommentsKey: 0,
  jsxStructuredNodes: 0,
  jsxStructuredElements: 0,
  jsxStructuredFragments: 0,
  jsxRoots: 0,
}
function scanKeys(value) {
  if (!value || typeof value !== 'object') return
  if (!Array.isArray(value)) {
    if ('typeParameters' in value) irStats.objectsWithTypeParametersKey++
    if ('decorators' in value) irStats.objectsWithDecoratorsKey++
    if ('generator' in value || 'asterisk' in value || 'asteriskToken' in value) irStats.objectsWithGeneratorKey++
    if ('comments' in value || 'leadingComments' in value || 'jsDoc' in value) irStats.objectsWithCommentsKey++
  }
  for (const child of Object.values(value)) scanKeys(child)
}
scanKeys(ir)
function countJsxTree(node) {
  if (!node || typeof node !== 'object') return
  irStats.jsxStructuredNodes++
  if (node.type === 'element') irStats.jsxStructuredElements++
  if (node.type === 'fragment') irStats.jsxStructuredFragments++
  for (const child of node.children ?? []) countJsxTree(child)
}
for (const f of ir.files) {
  irStats.exportEntries += f.exports.length
  irStats.exportPlaceholdersFirstStatement += f.exports.filter(x => x === 'FirstStatement').length
  irStats.jsxRoots += (f.jsxRoots ?? []).length
  for (const root of f.jsxRoots ?? []) countJsxTree(root)
  for (const d of f.declarations) {
    irStats.declarations++
    irStats.declarationKinds[d.kind] = (irStats.declarationKinds[d.kind] ?? 0) + 1
    if (d.kind === 'ExportDeclaration' && d.exported) irStats.exportDeclarationsMarkedExported++
    if (d.kind === 'ExportAssignment' && d.exported) irStats.exportAssignmentsMarkedExported++
    for (const m of d.members ?? []) {
      irStats.memberKinds[m.kind] = (irStats.memberKinds[m.kind] ?? 0) + 1
      if (m.kind === 'MethodSignature') {
        irStats.methodSignatures++
        if ('params' in m) irStats.methodSignaturesWithParams++
      }
    }
  }
}

const skeletonIndex = JSON.parse(fs.readFileSync('/tmp/ts2rust-validation-skeleton/skeleton-index.json', 'utf8'))
const out = {
  schema: 'dsh-ts2rust-validation-ir-analysis-v1',
  fileCount: files.length,
  sourceConstructs: source,
  parseDiagnostics: { files: parseDiagnosticFiles.size, count: source.parseDiagnosticCount, byFile: Object.fromEntries(parseDiagnosticFiles) },
  extractorParseDiagnostics: { files: extractorParseDiagnosticFiles.size, count: source.extractorParseDiagnosticCount, byFile: Object.fromEntries(extractorParseDiagnosticFiles) },
  irStats,
  skeletonIndexCounts: {
    interfaces: skeletonIndex.interfaces.length,
    enums: skeletonIndex.enums.length,
    typeAliases: skeletonIndex.typeAliases.length,
    functions: skeletonIndex.functions.length,
    jsxRoots: skeletonIndex.jsxRoots,
  },
  evidence,
}
fs.writeFileSync(path.join(artifactDir, 'validation-ir-analysis.json'), JSON.stringify(out, null, 2) + '\n')
console.log(JSON.stringify({ fileCount: out.fileCount, parseDiagnosticFiles: out.parseDiagnostics.files, irDeclarations: irStats.declarations, skeletonFunctions: out.skeletonIndexCounts.functions }, null, 2))
