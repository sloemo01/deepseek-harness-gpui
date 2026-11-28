#!/usr/bin/env node
// Validation support probe: compute TypeScript compiler AST counts for files listed in a ts2rust bundle manifest.
// This is analysis tooling only; it does not modify oracle or rewrite sources.
import fs from 'node:fs'
import path from 'node:path'
import { createRequire } from 'node:module'

const [rootArg, manifestArg, outArg] = process.argv.slice(2)
if (!rootArg || !manifestArg || !outArg) {
  console.error('usage: node ast_probe.mjs <oracle-root> <bundle-manifest.json> <out.json>')
  process.exit(2)
}
const root = path.resolve(rootArg)
const ts = createRequire(path.join(root, 'package.json'))('typescript')
const manifest = JSON.parse(fs.readFileSync(manifestArg, 'utf8'))
const kindName = node => ts.SyntaxKind[node.kind] ?? String(node.kind)
const text = (node, sf) => {
  try { return node.getText(sf) } catch { return '' }
}
const hasModifier = (node, kind) => (ts.canHaveModifiers(node) ? ts.getModifiers(node) ?? [] : []).some(x => x.kind === kind)
const lineOf = (sf, node) => sf.getLineAndCharacterOfPosition(node.getStart(sf)).line + 1

function scriptKindFor(file, source) {
  // Match rust/tools/ts2rust-extract.mjs line 99 exactly.
  return file.endsWith('.tsx') || source.includes('</') || source.includes('/>') ? ts.ScriptKind.TSX : ts.ScriptKind.TS
}

function probeFile(relative) {
  const absolute = path.resolve(root, relative)
  const source = fs.readFileSync(absolute, 'utf8')
  const scriptKind = scriptKindFor(relative, source)
  const sf = ts.createSourceFile(relative, source, ts.ScriptTarget.ES2022, true, scriptKind)
  const counts = {
    interfaces: 0, typeAliases: 0, enums: 0, classes: 0,
    functionDeclarations: 0, arrowFunctions: 0, functionExpressions: 0,
    methodDeclarations: 0, constructors: 0, getAccessors: 0, setAccessors: 0,
    asyncFunctions: 0, generatorFunctions: 0, asyncGeneratorFunctions: 0,
    jsxElements: 0, jsxSelfClosing: 0, jsxFragments: 0, jsxExpressions: 0,
    awaitExpressions: 0, yieldExpressions: 0, decorators: 0,
    objectLiteralMethods: 0, indexSignatures: 0, callSignatures: 0, constructSignatures: 0,
    interfaceTypeParameters: 0, typeAliasTypeParameters: 0, classTypeParameters: 0,
    functionTypeParameters: 0, methodTypeParameters: 0, staticClassMembers: 0,
    nonPublicClassMembers: 0, abstractClassMembers: 0,
  }
  const nested = { interfaces: 0, typeAliases: 0, enums: 0, classes: 0, functionDeclarations: 0 }
  const interfaceMemberKinds = {}
  const top = {
    interfaces: 0, typeAliases: 0, enums: 0, classes: 0, functionDeclarations: 0,
    variableStatements: 0, variableFunctionInitializers: 0, exportedVariableFunctionInitializers: 0,
    moduleDeclarations: 0, exportDeclarations: 0, exportAssignments: 0, imports: 0,
    anonymousFunctionDeclarations: 0,
  }
  const topVariableFunctionNames = []
  const exportedVariableFunctionNames = []
  const classDetails = []
  const jsxRootCount = (() => {
    let count = 0
    function find(node) {
      if (ts.isJsxElement(node) || ts.isJsxSelfClosingElement(node) || ts.isJsxFragment(node)) { count++; return }
      ts.forEachChild(node, find)
    }
    find(sf)
    return count
  })()

  function markNested(node, depth, key) {
    counts[key]++
    if (depth > 1) nested[key]++
  }
  function visit(node, depth = 0) {
    if (ts.isInterfaceDeclaration(node)) {
      markNested(node, depth, 'interfaces')
      if (node.typeParameters?.length) counts.interfaceTypeParameters++
      for (const member of node.members) interfaceMemberKinds[kindName(member)] = (interfaceMemberKinds[kindName(member)] ?? 0) + 1
    }
    if (ts.isTypeAliasDeclaration(node)) {
      markNested(node, depth, 'typeAliases')
      if (node.typeParameters?.length) counts.typeAliasTypeParameters++
    }
    if (ts.isEnumDeclaration(node)) markNested(node, depth, 'enums')
    if (ts.isClassDeclaration(node)) {
      markNested(node, depth, 'classes')
      if (node.typeParameters?.length) counts.classTypeParameters++
      classDetails.push({ line: lineOf(sf, node), name: node.name?.text ?? null, members: node.members.length, methods: node.members.filter(ts.isMethodDeclaration).length, constructors: node.members.filter(ts.isConstructorDeclaration).length })
    }
    if (ts.isFunctionDeclaration(node)) {
      markNested(node, depth, 'functionDeclarations')
      if (node.typeParameters?.length) counts.functionTypeParameters++
      if (hasModifier(node, ts.SyntaxKind.AsyncKeyword)) counts.asyncFunctions++
      if (node.asteriskToken) counts.generatorFunctions++
      if (node.asteriskToken && hasModifier(node, ts.SyntaxKind.AsyncKeyword)) counts.asyncGeneratorFunctions++
    }
    if (ts.isArrowFunction(node)) {
      counts.arrowFunctions++
      if (hasModifier(node, ts.SyntaxKind.AsyncKeyword)) counts.asyncFunctions++
    }
    if (ts.isFunctionExpression(node)) {
      counts.functionExpressions++
      if (hasModifier(node, ts.SyntaxKind.AsyncKeyword)) counts.asyncFunctions++
      if (node.asteriskToken) counts.generatorFunctions++
      if (node.asteriskToken && hasModifier(node, ts.SyntaxKind.AsyncKeyword)) counts.asyncGeneratorFunctions++
    }
    if (ts.isMethodDeclaration(node)) {
      counts.methodDeclarations++
      if (node.typeParameters?.length) counts.methodTypeParameters++
      if (hasModifier(node, ts.SyntaxKind.StaticKeyword)) counts.staticClassMembers++
      if (hasModifier(node, ts.SyntaxKind.PrivateKeyword) || hasModifier(node, ts.SyntaxKind.ProtectedKeyword)) counts.nonPublicClassMembers++
      if (hasModifier(node, ts.SyntaxKind.AbstractKeyword)) counts.abstractClassMembers++
      if (hasModifier(node, ts.SyntaxKind.AsyncKeyword)) counts.asyncFunctions++
      if (node.asteriskToken) counts.generatorFunctions++
      if (node.asteriskToken && hasModifier(node, ts.SyntaxKind.AsyncKeyword)) counts.asyncGeneratorFunctions++
      if (node.parent && ts.isObjectLiteralExpression(node.parent)) counts.objectLiteralMethods++
    }
    if (ts.isConstructorDeclaration(node)) counts.constructors++
    if (ts.isGetAccessorDeclaration(node)) counts.getAccessors++
    if (ts.isSetAccessorDeclaration(node)) counts.setAccessors++
    if (ts.isJsxElement(node)) counts.jsxElements++
    if (ts.isJsxSelfClosingElement(node)) counts.jsxSelfClosing++
    if (ts.isJsxFragment(node)) counts.jsxFragments++
    if (ts.isJsxExpression(node)) counts.jsxExpressions++
    if (ts.isAwaitExpression(node)) counts.awaitExpressions++
    if (node.kind === ts.SyntaxKind.YieldExpression) counts.yieldExpressions++
    if (ts.isIndexSignatureDeclaration?.(node)) counts.indexSignatures++
    if (ts.isCallSignatureDeclaration?.(node)) counts.callSignatures++
    if (ts.isConstructSignatureDeclaration?.(node)) counts.constructSignatures++
    if (ts.canHaveDecorators?.(node)) counts.decorators += (ts.getDecorators(node) ?? []).length
    ts.forEachChild(node, child => visit(child, depth + 1))
  }
  visit(sf)

  for (const statement of sf.statements) {
    if (ts.isImportDeclaration(statement)) top.imports++
    if (ts.isInterfaceDeclaration(statement)) top.interfaces++
    if (ts.isTypeAliasDeclaration(statement)) top.typeAliases++
    if (ts.isEnumDeclaration(statement)) top.enums++
    if (ts.isClassDeclaration(statement)) top.classes++
    if (ts.isFunctionDeclaration(statement)) {
      top.functionDeclarations++
      if (!statement.name) top.anonymousFunctionDeclarations++
    }
    if (ts.isVariableStatement(statement)) {
      top.variableStatements++
      const exported = hasModifier(statement, ts.SyntaxKind.ExportKeyword)
      for (const decl of statement.declarationList.declarations) {
        if (decl.initializer && (ts.isArrowFunction(decl.initializer) || ts.isFunctionExpression(decl.initializer))) {
          top.variableFunctionInitializers++
          const name = text(decl.name, sf)
          topVariableFunctionNames.push(name)
          if (exported) {
            top.exportedVariableFunctionInitializers++
            exportedVariableFunctionNames.push(name)
          }
        }
      }
    }
    if (ts.isModuleDeclaration(statement)) top.moduleDeclarations++
    if (ts.isExportDeclaration(statement)) top.exportDeclarations++
    if (ts.isExportAssignment(statement)) top.exportAssignments++
  }
  const parseDiagnostics = (sf.parseDiagnostics ?? []).map(d => ({
    line: sf.getLineAndCharacterOfPosition(d.start ?? 0).line + 1,
    code: d.code,
    message: ts.flattenDiagnosticMessageText(d.messageText, ' '),
  }))
  return {
    path: relative,
    bytes: Buffer.byteLength(source),
    lines: source.split('\n').length,
    scriptKind: scriptKind === ts.ScriptKind.TSX ? 'TSX' : scriptKind === ts.ScriptKind.TS ? 'TS' : String(scriptKind),
    counts, nested, interfaceMemberKinds, top, classDetails,
    jsxRootCount,
    topVariableFunctionNames, exportedVariableFunctionNames,
    parseDiagnosticCount: parseDiagnostics.length,
    parseDiagnostics: parseDiagnostics.slice(0, 5),
  }
}

const files = manifest.files.map(probeFile)
const sum = key => files.reduce((n, f) => n + (f.counts[key] ?? 0), 0)
const aggregate = { typescriptVersion: ts.version, fileCount: files.length }
for (const key of Object.keys(files[0]?.counts ?? {})) aggregate[key] = sum(key)
aggregate.topFunctionDeclarations = files.reduce((n, f) => n + f.top.functionDeclarations, 0)
aggregate.topVariableFunctionInitializers = files.reduce((n, f) => n + f.top.variableFunctionInitializers, 0)
aggregate.exportedVariableFunctionInitializers = files.reduce((n, f) => n + f.top.exportedVariableFunctionInitializers, 0)
aggregate.jsxRootCount = files.reduce((n, f) => n + f.jsxRootCount, 0)
aggregate.filesWithParseDiagnostics = files.filter(f => f.parseDiagnosticCount > 0).length
fs.writeFileSync(outArg, JSON.stringify({ schema: 'vm3-ts2rust-ast-probe-v1', root, aggregate, files }, null, 2) + '\n')
console.log(`wrote ${outArg}: ${files.length} files, TypeScript ${ts.version}`)
