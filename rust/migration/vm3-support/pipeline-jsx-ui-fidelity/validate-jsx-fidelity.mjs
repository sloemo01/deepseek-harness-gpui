#!/usr/bin/env node
// Validation harness for the ts2rust JSX oracle. Read-only: scans oracle TSX and generated bundles.
import fs from 'node:fs'
import path from 'node:path'
import { createRequire } from 'node:module'

const oracleRoot = '/Users/devin/repos/deepseek-harness'
const bundleRoot = '/tmp/dsh-jsx-ui-fidelity/bundles'
const outDir = '/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/pipeline-jsx-ui-fidelity'
const lanes = ['ui-conversation-tools', 'ui-foundation', 'ui-settings-workspace']
const ts = createRequire(path.join(oracleRoot, 'package.json'))('typescript')

const isJsx = node => ts.isJsxElement(node) || ts.isJsxSelfClosingElement(node) || ts.isJsxFragment(node)
const lineOf = (sf, node) => sf.getLineAndCharacterOfPosition(node.getStart(sf)).line + 1
const normText = value => value.replace(/\s+/g, ' ').trim()
const propName = (attr, sf) => {
  try { return attr.name.getText(sf) } catch { return '' }
}
const nodeText = (node, sf) => {
  try { return node.getText(sf) } catch { return '' }
}
function walk(node, fn) {
  fn(node)
  ts.forEachChild(node, child => walk(child, fn))
}
function collectOuterJsx(node, out) {
  if (isJsx(node)) {
    out.push(node)
    return
  }
  ts.forEachChild(node, child => collectOuterJsx(child, out))
}
function hasJsxDescendant(node) {
  if (isJsx(node)) return true
  let found = false
  ts.forEachChild(node, child => { if (!found && hasJsxDescendant(child)) found = true })
  return found
}
function embeddedInJsxExpression(node, memo = new Map()) {
  if (memo.has(node)) return memo.get(node)
  let parentJsx = null
  let crossedExpression = false
  let p = node.parent
  while (p) {
    if (ts.isJsxExpression(p) || ts.isJsxAttribute(p) || ts.isJsxSpreadAttribute(p)) crossedExpression = true
    if (isJsx(p)) {
      parentJsx = p
      break
    }
    p = p.parent
  }
  const hidden = parentJsx ? crossedExpression || embeddedInJsxExpression(parentJsx, memo) : false
  memo.set(node, hidden)
  return hidden
}
function jsxVisibilityOfNonJsx(node, memo) {
  let p = node.parent
  while (p && !isJsx(p)) p = p.parent
  return p ? !embeddedInJsxExpression(p, memo) : true
}

function countStructured(root) {
  let count = root.type === 'element' || root.type === 'fragment' ? 1 : 0
  for (const child of root.children ?? []) count += countStructured(child)
  return count
}
function visitStructured(root, fn) {
  fn(root)
  for (const child of root.children ?? []) visitStructured(child, fn)
}
function canonical(value) {
  if (Array.isArray(value)) return `[${value.map(canonical).join(',')}]`
  if (value && typeof value === 'object') {
    return `{${Object.keys(value).sort().map(k => `${JSON.stringify(k)}:${canonical(value[k])}`).join(',')}}`
  }
  return JSON.stringify(value)
}
function parseComponentMap(file) {
  const input = fs.readFileSync(file, 'utf8')
  const chunks = input.split('\n// source: ').slice(1)
  const roots = []
  let invalid = 0
  for (const chunk of chunks) {
    const newline = chunk.indexOf('\n')
    const jsonText = chunk.slice(newline + 1).trim()
    try { roots.push(JSON.parse(jsonText)) } catch { invalid += 1 }
  }
  return { roots, invalid, sourceComments: chunks.length }
}
function firstExample(list) {
  return list.slice(0, 5)
}
function pushExample(target, lane, file, sf, node, note) {
  if (target.length < 20) target.push({ lane, file, line: lineOf(sf, node), note })
}

const laneReports = []
const examples = {
  hiddenJsx: [], comments: [], whitespace: [], orderCriticalSpreads: [], duplicateRoots: [],
  dynamicTags: [], multipleRoots: [], arrowComponents: [], zeroRoots: [], localeExpressions: [],
  iconAssetNodes: [], eventHandlers: [], stylingAttributes: [],
}
const gapCases = []

for (const lane of lanes) {
  const dir = path.join(bundleRoot, lane)
  const ir = JSON.parse(fs.readFileSync(path.join(dir, 'ts2rust-ir.json'), 'utf8'))
  const index = JSON.parse(fs.readFileSync(path.join(dir, 'skeleton-index.json'), 'utf8'))
  const componentMap = parseComponentMap(path.join(dir, 'components.generated.jsxmap'))
  const lr = {
    lane,
    files: ir.fileCount,
    lines: ir.files.reduce((a, f) => a + f.lines, 0),
    bytes: ir.files.reduce((a, f) => a + f.bytes, 0),
    source: {}, ir: {}, comparison: {}, features: {}, functionCoverage: {}, componentMap: {
      sourceComments: componentMap.sourceComments,
      parsedRoots: componentMap.roots.length,
      invalidJsonBlocks: componentMap.invalid,
    },
    filesDetail: [],
  }
  const duplicateMap = new Map()
  let allIrStructuredNodes = 0
  let irExpressionContainers = 0
  let irEmptyExpressions = 0
  let irTextNodes = 0
  let irSpreadProps = 0
  let irFragmentNodes = 0

  const s = {
    jsxSyntaxNodes: 0, outerJsxRoots: 0, hiddenJsxNodes: 0, fragments: 0, visibleFragments: 0,
    jsxParentsWithDirectJsxChildren: 0, visibleJsxParentsWithDirectJsxChildren: 0, jsxNodesWithAnyChildren: 0, visibleJsxNodesWithAnyChildren: 0, jsxExpressions: 0,
    jsxChildExpressions: 0, visibleNonemptyJsxChildExpressions: 0, emptyJsxExpressions: 0, visibleEmptyJsxExpressions: 0, conditionalExpressionsWithJsx: 0, logicalExpressionsWithJsx: 0,
    mapCallbacksWithJsx: 0, spreadAttributes: 0, visibleSpreadAttributes: 0, elementsWithMultipleSpreads: 0,
    orderCriticalSpreadElements: 0, visibleOrderCriticalSpreadElements: 0, dynamicPropertyAccessTags: 0, visibleDynamicPropertyAccessTags: 0,
    significantJsxTextNodes: 0, whitespaceAlteredSignificantTextNodes: 0,
    meaningfulWhitespaceOnlyTextNodes: 0, visibleSignificantJsxTextNodes: 0, visibleWhitespaceAlteredSignificantTextNodes: 0, localeCallExpressionsInJsx: 0,
    localeCallExpressionsInJsxChildren: 0, localeCallExpressionsInAttributes: 0, visibleLocaleCallExpressionsInJsx: 0,
    iconOrAssetElementNodes: 0, visibleIconOrAssetElementNodes: 0, assetReferencesInSource: 0, eventHandlerAttributes: 0,
    visibleEventHandlerAttributes: 0, stylingAttributes: 0, visibleStylingAttributes: 0, classNameAttributes: 0, visibleClassNameAttributes: 0, filesWithMultipleRoots: 0, filesWithZeroRoots: 0,
    functionDeclarations: 0, topLevelFunctionDeclarations: 0, arrowOrFunctionVariableDeclarators: 0, topLevelArrowOrFunctionVariableDeclarators: 0,
    capitalizedJsxFunctionComponents: 0, capitalizedJsxArrowComponents: 0,
    capitalizedJsxFunctionDeclarationComponents: 0,
    attributeExpressionInitializers: 0, stringAttributes: 0,
  }

  for (const f of ir.files) {
    const abs = path.join(oracleRoot, f.path)
    const source = fs.readFileSync(abs, 'utf8')
    const sf = ts.createSourceFile(f.path, source, ts.ScriptTarget.ES2022, true, ts.ScriptKind.TSX)
    const outer = []
    collectOuterJsx(sf, outer)
    const fd = { path: f.path, outerRoots: outer.length, irRoots: f.jsxRoots.length, jsxSyntaxNodes: 0, hiddenJsxNodes: 0, structuredIrNodes: 0 }
    s.outerJsxRoots += outer.length
    if (outer.length > 1) {
      s.filesWithMultipleRoots += 1
      if (examples.multipleRoots.length < 5) examples.multipleRoots.push({ lane, file: f.path, line: 1, note: `${outer.length} outer JSX roots` })
    }
    if (outer.length === 0) {
      s.filesWithZeroRoots += 1
      if (examples.zeroRoots.length < 5) examples.zeroRoots.push({ lane, file: f.path, line: 1, note: 'TSX file has no JSX root' })
    }

    const elementStack = []
    const visibilityMemo = new Map()
    walk(sf, node => {
      if (isJsx(node)) {
        const visibleJsx = !embeddedInJsxExpression(node, visibilityMemo)
        s.jsxSyntaxNodes += 1
        fd.jsxSyntaxNodes += 1
        if (!visibleJsx) {
          s.hiddenJsxNodes += 1
          fd.hiddenJsxNodes += 1
          pushExample(examples.hiddenJsx, lane, f.path, sf, node, `${nodeText(node, sf).slice(0, 80).replace(/\s+/g, ' ')}`)
        }
        if (ts.isJsxFragment(node)) {
          s.fragments += 1
          if (visibleJsx) s.visibleFragments += 1
        }
        const children = ts.isJsxElement(node) || ts.isJsxFragment(node) ? node.children : []
        if (children.length > 0) {
          s.jsxNodesWithAnyChildren += 1
          if (visibleJsx) s.visibleJsxNodesWithAnyChildren += 1
        }
        if (children.some(isJsx)) {
          s.jsxParentsWithDirectJsxChildren += 1
          if (visibleJsx) s.visibleJsxParentsWithDirectJsxChildren += 1
        }
        const tag = ts.isJsxElement(node) ? node.openingElement.tagName : ts.isJsxSelfClosingElement(node) ? node.tagName : null
        if (tag && ts.isPropertyAccessExpression(tag)) {
          s.dynamicPropertyAccessTags += 1
          if (visibleJsx) s.visibleDynamicPropertyAccessTags += 1
          pushExample(examples.dynamicTags, lane, f.path, sf, node, nodeText(tag, sf))
        }
        if (tag && /^(img|svg|image)$|Icon|Illustration|Artwork|Logo|Avatar/.test(nodeText(tag, sf))) {
          s.iconOrAssetElementNodes += 1
          if (visibleJsx) s.visibleIconOrAssetElementNodes += 1
          pushExample(examples.iconAssetNodes, lane, f.path, sf, node, nodeText(tag, sf))
        }
        const opening = ts.isJsxElement(node) ? node.openingElement : ts.isJsxSelfClosingElement(node) ? node : null
        if (opening) {
          let spreads = 0
          let seenSpread = false
          let normalAfterSpread = false
          for (const attr of opening.attributes.properties) {
            if (ts.isJsxSpreadAttribute(attr)) {
              spreads += 1
              s.spreadAttributes += 1
              if (visibleJsx) s.visibleSpreadAttributes += 1
              seenSpread = true
            } else if (ts.isJsxAttribute(attr)) {
              if (seenSpread) normalAfterSpread = true
              const name = propName(attr, sf)
              if (/^on[A-Z]/.test(name)) {
                s.eventHandlerAttributes += 1
                if (visibleJsx) s.visibleEventHandlerAttributes += 1
                pushExample(examples.eventHandlers, lane, f.path, sf, attr, name)
              }
              if (name === 'className' || name === 'class' || name === 'style') {
                s.stylingAttributes += 1
                if (visibleJsx) s.visibleStylingAttributes += 1
                if (name === 'className') {
                  s.classNameAttributes += 1
                  if (visibleJsx) s.visibleClassNameAttributes += 1
                }
                pushExample(examples.stylingAttributes, lane, f.path, sf, attr, name)
              }
              if (attr.initializer && ts.isJsxExpression(attr.initializer)) s.attributeExpressionInitializers += 1
              if (attr.initializer && ts.isStringLiteral(attr.initializer)) s.stringAttributes += 1
            }
          }
          if (spreads > 1) s.elementsWithMultipleSpreads += 1
          if (seenSpread && normalAfterSpread) {
            s.orderCriticalSpreadElements += 1
            if (visibleJsx) s.visibleOrderCriticalSpreadElements += 1
            pushExample(examples.orderCriticalSpreads, lane, f.path, sf, opening, `${spreads} spread(s), later normal attribute present`)
          }
        }
      }
      if (ts.isJsxExpression(node)) {
        if (node.expression) {
          s.jsxExpressions += 1
          const isChildExpression = node.parent && (ts.isJsxElement(node.parent) || ts.isJsxFragment(node.parent))
          if (isChildExpression) {
            s.jsxChildExpressions += 1
            if (jsxVisibilityOfNonJsx(node, visibilityMemo)) s.visibleNonemptyJsxChildExpressions += 1
          }
          const txt = nodeText(node.expression, sf)
          if (/(^|[^\w$])t\s*\(/.test(txt)) {
            s.localeCallExpressionsInJsx += 1
            if (jsxVisibilityOfNonJsx(node, visibilityMemo)) s.visibleLocaleCallExpressionsInJsx += 1
            if (isChildExpression) s.localeCallExpressionsInJsxChildren += 1
            else s.localeCallExpressionsInAttributes += 1
            pushExample(examples.localeExpressions, lane, f.path, sf, node, `${isChildExpression ? 'child' : 'attribute'}: ${txt.slice(0, 80).replace(/\s+/g, ' ')}`)
          }
        } else {
          s.emptyJsxExpressions += 1
          if (jsxVisibilityOfNonJsx(node, visibilityMemo)) s.visibleEmptyJsxExpressions += 1
          pushExample(examples.comments, lane, f.path, sf, node, node.getFullText(sf).slice(0, 100).replace(/\s+/g, ' '))
        }
      }
      if (ts.isJsxText(node)) {
        const raw = node.getText(sf)
        const normalized = normText(raw)
        if (normalized) {
          s.significantJsxTextNodes += 1
          const visibleText = jsxVisibilityOfNonJsx(node, visibilityMemo)
          if (visibleText) s.visibleSignificantJsxTextNodes += 1
          if (raw !== normalized) {
            s.whitespaceAlteredSignificantTextNodes += 1
            if (visibleText) s.visibleWhitespaceAlteredSignificantTextNodes += 1
            pushExample(examples.whitespace, lane, f.path, sf, node, `raw ${JSON.stringify(raw.slice(0, 70))} -> ${JSON.stringify(normalized.slice(0, 70))}`)
          }
        } else if (raw.length > 0 && !raw.includes('\n') && !raw.includes('\r')) {
          s.meaningfulWhitespaceOnlyTextNodes += 1
          pushExample(examples.whitespace, lane, f.path, sf, node, `whitespace-only inline text ${JSON.stringify(raw)} is dropped`)
        }
      }
      if (ts.isConditionalExpression(node) && (hasJsxDescendant(node.whenTrue) || hasJsxDescendant(node.whenFalse))) s.conditionalExpressionsWithJsx += 1
      if (ts.isBinaryExpression(node) && (node.operatorToken.kind === ts.SyntaxKind.AmpersandAmpersandToken || node.operatorToken.kind === ts.SyntaxKind.BarBarToken) && hasJsxDescendant(node.right)) s.logicalExpressionsWithJsx += 1
      if (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression) && node.expression.name.text === 'map' && node.arguments.some(arg => (ts.isArrowFunction(arg) || ts.isFunctionExpression(arg)) && hasJsxDescendant(arg.body))) s.mapCallbacksWithJsx += 1
      if (ts.isFunctionDeclaration(node)) {
        s.functionDeclarations += 1
        if (node.parent === sf) s.topLevelFunctionDeclarations += 1
        if (node.name && /^[A-Z]/.test(node.name.text) && node.body && hasJsxDescendant(node.body)) {
          s.capitalizedJsxFunctionComponents += 1
          s.capitalizedJsxFunctionDeclarationComponents += 1
        }
      }
      if (ts.isVariableDeclaration(node) && node.initializer && (ts.isArrowFunction(node.initializer) || ts.isFunctionExpression(node.initializer))) {
        s.arrowOrFunctionVariableDeclarators += 1
        const topLevelVariable = node.parent?.parent?.parent === sf
        if (topLevelVariable) s.topLevelArrowOrFunctionVariableDeclarators += 1
        if (topLevelVariable && ts.isIdentifier(node.name) && /^[A-Z]/.test(node.name.text) && hasJsxDescendant(node.initializer.body)) {
          s.capitalizedJsxFunctionComponents += 1
          s.capitalizedJsxArrowComponents += 1
          pushExample(examples.arrowComponents, lane, f.path, sf, node, `${node.name.text} is a function-valued variable, not a FunctionDeclaration`)
        }
      }
    })

    s.assetReferencesInSource += (source.match(/\.(?:svg|png|webp|gif|jpe?g|woff2?)(?:\?|['"`])/g) ?? []).length

    for (const root of f.jsxRoots) {
      const n = countStructured(root)
      allIrStructuredNodes += n
      fd.structuredIrNodes += n
      visitStructured(root, r => {
        if (r.type === 'expression') {
          if (r.text) irExpressionContainers += 1
          else irEmptyExpressions += 1
        }
        if (r.type === 'text') irTextNodes += 1
        if (r.type === 'fragment') irFragmentNodes += 1
        if (r.props) irSpreadProps += Object.keys(r.props).filter(k => k.startsWith('...')).length
      })
      const key = canonical(root)
      if (!duplicateMap.has(key)) duplicateMap.set(key, [])
      duplicateMap.get(key).push(f.path)
    }
    lr.filesDetail.push(fd)
  }

  let duplicateRootInstances = 0
  let duplicateRootShapes = 0
  const duplicateExamples = []
  for (const [key, files] of duplicateMap) {
    if (files.length > 1) {
      duplicateRootShapes += 1
      duplicateRootInstances += files.length
      if (duplicateExamples.length < 5) duplicateExamples.push({ lane, occurrences: files.length, files: [...new Set(files)].slice(0, 5), shapePreview: key.slice(0, 140) })
    }
  }
  for (const ex of duplicateExamples.slice(0, 2)) examples.duplicateRoots.push({ lane, file: ex.files[0], line: 1, note: `${ex.occurrences} identical root occurrence(s); shape ${ex.shapePreview}` })

  lr.source = s
  lr.ir = {
    jsxRoots: ir.files.reduce((a, f) => a + f.jsxRoots.length, 0),
    structuredElementOrFragmentNodes: allIrStructuredNodes,
    expressionNodes: irExpressionContainers,
    emptyExpressionNodes: irEmptyExpressions,
    textNodes: irTextNodes,
    spreadProps: irSpreadProps,
    fragmentNodes: irFragmentNodes,
    indexJsxRoots: index.jsxRoots,
    functionsInSkeletonIndex: index.functions.length,
  }
  lr.comparison = {
    outerRootCapturePct: s.outerJsxRoots ? +(100 * lr.ir.jsxRoots / s.outerJsxRoots).toFixed(2) : 100,
    missedOuterRoots: s.outerJsxRoots - lr.ir.jsxRoots,
    extraOuterRoots: lr.ir.jsxRoots - s.outerJsxRoots,
    structuredNodeCoveragePct: s.jsxSyntaxNodes ? +(100 * allIrStructuredNodes / s.jsxSyntaxNodes).toFixed(2) : 100,
    hiddenOrDroppedJsxNodes: s.jsxSyntaxNodes - allIrStructuredNodes,
    hiddenNodePctOfSyntaxNodes: s.jsxSyntaxNodes ? +(100 * (s.jsxSyntaxNodes - allIrStructuredNodes) / s.jsxSyntaxNodes).toFixed(2) : 0,
    duplicateRootShapes,
    duplicateRootInstances,
  }
  lr.functionCoverage = {
    capitalizedJsxFunctionComponents: s.capitalizedJsxFunctionComponents,
    functionDeclarationComponents: s.capitalizedJsxFunctionDeclarationComponents,
    arrowOrFunctionVariableComponents: s.capitalizedJsxArrowComponents,
    arrowComponentSharePct: s.capitalizedJsxFunctionComponents ? +(100 * s.capitalizedJsxArrowComponents / s.capitalizedJsxFunctionComponents).toFixed(2) : 0,
    functionDeclarationsTotal: s.functionDeclarations,
    topLevelFunctionDeclarations: s.topLevelFunctionDeclarations,
    arrowOrFunctionVariableDeclaratorsTotal: s.arrowOrFunctionVariableDeclarators,
    topLevelArrowOrFunctionVariableDeclarators: s.topLevelArrowOrFunctionVariableDeclarators,
    skeletonFunctionEntries: index.functions.length,
  }
  laneReports.push(lr)
}

const total = { lane: 'ALL', files: 0, lines: 0, bytes: 0, source: {}, ir: {}, comparison: {}, functionCoverage: {}, componentMap: { sourceComments: 0, parsedRoots: 0, invalidJsonBlocks: 0 }, filesDetail: undefined }
for (const key of ['files','lines','bytes']) total[key] = laneReports.reduce((a, x) => a + x[key], 0)
for (const section of ['source']) {
  for (const k of Object.keys(laneReports[0][section])) total[section][k] = laneReports.reduce((a, x) => a + x[section][k], 0)
}
for (const k of Object.keys(laneReports[0].ir)) total.ir[k] = laneReports.reduce((a, x) => a + x.ir[k], 0)
for (const k of ['sourceComments','parsedRoots','invalidJsonBlocks']) total.componentMap[k] = laneReports.reduce((a, x) => a + x.componentMap[k], 0)
total.comparison = {
  outerRootCapturePct: +(100 * total.ir.jsxRoots / total.source.outerJsxRoots).toFixed(2),
  missedOuterRoots: total.source.outerJsxRoots - total.ir.jsxRoots,
  extraOuterRoots: total.ir.jsxRoots - total.source.outerJsxRoots,
  structuredNodeCoveragePct: +(100 * total.ir.structuredElementOrFragmentNodes / total.source.jsxSyntaxNodes).toFixed(2),
  hiddenOrDroppedJsxNodes: total.source.jsxSyntaxNodes - total.ir.structuredElementOrFragmentNodes,
  hiddenNodePctOfSyntaxNodes: +(100 * (total.source.jsxSyntaxNodes - total.ir.structuredElementOrFragmentNodes) / total.source.jsxSyntaxNodes).toFixed(2),
  duplicateRootShapes: laneReports.reduce((a, x) => a + x.comparison.duplicateRootShapes, 0),
  duplicateRootInstances: laneReports.reduce((a, x) => a + x.comparison.duplicateRootInstances, 0),
}
total.functionCoverage = {
  capitalizedJsxFunctionComponents: laneReports.reduce((a,x)=>a+x.functionCoverage.capitalizedJsxFunctionComponents,0),
  functionDeclarationComponents: laneReports.reduce((a,x)=>a+x.functionCoverage.functionDeclarationComponents,0),
  arrowOrFunctionVariableComponents: laneReports.reduce((a,x)=>a+x.functionCoverage.arrowOrFunctionVariableComponents,0),
  get arrowComponentSharePct() { return +(100*this.arrowOrFunctionVariableComponents/this.capitalizedJsxFunctionComponents).toFixed(2) },
  functionDeclarationsTotal: laneReports.reduce((a,x)=>a+x.functionCoverage.functionDeclarationsTotal,0),
  topLevelFunctionDeclarations: laneReports.reduce((a,x)=>a+x.functionCoverage.topLevelFunctionDeclarations,0),
  arrowOrFunctionVariableDeclaratorsTotal: laneReports.reduce((a,x)=>a+x.functionCoverage.arrowOrFunctionVariableDeclaratorsTotal,0),
  topLevelArrowOrFunctionVariableDeclarators: laneReports.reduce((a,x)=>a+x.functionCoverage.topLevelArrowOrFunctionVariableDeclarators,0),
  skeletonFunctionEntries: laneReports.reduce((a,x)=>a+x.functionCoverage.skeletonFunctionEntries,0),
}

// Full original lane runs catch non-TSX parser-selection artifacts outside the TSX-only fidelity denominator.
const fullLaneRuns = []
for (const lane of lanes) {
  const fullIr = JSON.parse(fs.readFileSync(path.join(bundleRoot.replace('/bundles', '/full-bundles'), lane, 'ts2rust-ir.json'), 'utf8'))
  const tsxOnlyIr = JSON.parse(fs.readFileSync(path.join(bundleRoot, lane, 'ts2rust-ir.json'), 'utf8'))
  const tsxRootByPath = new Map(tsxOnlyIr.files.map(f => [f.path, f.jsxRoots.length]))
  const nonTsxHeuristicFiles = []
  const nonTsxFalseRootFiles = []
  for (const f of fullIr.files) {
    if (f.path.endsWith('.tsx')) continue
    const source = fs.readFileSync(path.join(oracleRoot, f.path), 'utf8')
    if (source.includes('</') || source.includes('/>')) nonTsxHeuristicFiles.push(f.path)
    const extraRoots = f.jsxRoots.length - (tsxRootByPath.get(f.path) ?? 0)
    if (extraRoots > 0) {
      const lines = source.split('\n')
      const genericLine = lines.findIndex(line => line.includes('async <T>')) + 1
      nonTsxFalseRootFiles.push({ file: f.path, extraRoots, evidenceLine: genericLine || 1, evidence: genericLine ? lines[genericLine - 1].trim() : 'non-TSX JSX root' })
    }
  }
  fullLaneRuns.push({
    lane,
    fileCount: fullIr.fileCount,
    jsxRoots: fullIr.files.reduce((a, f) => a + f.jsxRoots.length, 0),
    tsxOnlyFileCount: tsxOnlyIr.fileCount,
    tsxOnlyJsxRoots: tsxOnlyIr.files.reduce((a, f) => a + f.jsxRoots.length, 0),
    nonTsxHeuristicFileCount: nonTsxHeuristicFiles.length,
    nonTsxHeuristicFiles,
    nonTsxFalseRootFiles,
  })
}
const fullTotals = {
  fileCount: fullLaneRuns.reduce((a, x) => a + x.fileCount, 0),
  jsxRoots: fullLaneRuns.reduce((a, x) => a + x.jsxRoots, 0),
  tsxOnlyFileCount: fullLaneRuns.reduce((a, x) => a + x.tsxOnlyFileCount, 0),
  tsxOnlyJsxRoots: fullLaneRuns.reduce((a, x) => a + x.tsxOnlyJsxRoots, 0),
  nonTsxHeuristicFileCount: fullLaneRuns.reduce((a, x) => a + x.nonTsxHeuristicFileCount, 0),
  nonTsxFalseRootFileCount: fullLaneRuns.reduce((a, x) => a + x.nonTsxFalseRootFiles.length, 0),
  nonTsxFalseRootInstances: fullLaneRuns.reduce((a, x) => a + x.nonTsxFalseRootFiles.reduce((b, f) => b + f.extraRoots, 0), 0),
}
const nonTsxFalseRootEvidence = fullLaneRuns.flatMap(x => x.nonTsxFalseRootFiles.map(f => ({ lane: x.lane, file: f.file, line: f.evidenceLine, note: f.evidence })))

// Machine-readable validation cases. Severity is oracle impact, not implementation quality.
const rows = []
function addGap(id, category, severity, feature, denominator, affected, pct, evidence, recommendation) {
  rows.push({ id, category, severity, feature, denominator, affected, pct: +pct.toFixed(2), evidence, recommendation })
}
addGap('JSX-001','extractor coverage gap','critical','JSX embedded inside JSX expressions/attributes is text-only or absent, not a structured render tree',total.source.jsxSyntaxNodes,total.comparison.hiddenOrDroppedJsxNodes,100*total.comparison.hiddenOrDroppedJsxNodes/total.source.jsxSyntaxNodes,firstExample(examples.hiddenJsx),'Recursively parse JSX inside child expressions, attribute initializers and spread expressions into tagged branches instead of opaque expression text.')
addGap('JSX-002','extractor coverage gap','high','JSX comments/empty expressions lose comment payload or disappear inside hidden branches',total.source.emptyJsxExpressions,total.source.emptyJsxExpressions,total.source.emptyJsxExpressions ? 100 : 0,firstExample(examples.comments),'Preserve raw JSX expression/comment text and source positions; distinguish comment-only expressions from empty expressions.')
addGap('JSX-003','extractor coverage gap','high','Visible JSX text whitespace is normalized before exact GPUI spacing can be assessed',total.source.visibleSignificantJsxTextNodes,total.source.visibleWhitespaceAlteredSignificantTextNodes,100*total.source.visibleWhitespaceAlteredSignificantTextNodes/Math.max(1,total.source.visibleSignificantJsxTextNodes),firstExample(examples.whitespace),'Retain raw text plus normalized React-semantics text and explicit whitespace significance flags.')
addGap('JSX-004','extractor coverage gap','high','Spread/attribute ordering is semantic but represented only as JSON object keys; order-critical elements lack an explicit ordered model',total.source.orderCriticalSpreadElements,total.source.orderCriticalSpreadElements,total.source.orderCriticalSpreadElements ? 100 : 0,firstExample(examples.orderCriticalSpreads),'Represent attributes as an ordered array with kind/name/value/spread position and never use spread text as an object key.')
addGap('JSX-005','semantic conversion risk','high','Locale copy is either hidden with its branch or remains an opaque expression without dictionary resolution',total.source.localeCallExpressionsInJsx,total.source.localeCallExpressionsInJsx,total.source.localeCallExpressionsInJsx ? 100 : 0,firstExample(examples.localeExpressions),'Extract locale call keys/arguments and link dictionary entries as first-class oracle data.')
addGap('JSX-006','semantic conversion risk','high','Event handlers are hidden or opaque TypeScript expressions with no callback semantics',total.source.eventHandlerAttributes,total.source.eventHandlerAttributes,total.source.eventHandlerAttributes ? 100 : 0,firstExample(examples.eventHandlers),'Classify handler expressions and capture dependencies/calls for GPUI callback conversion.')
addGap('JSX-007','semantic conversion risk','high','Styling/className values are hidden or raw expressions without CSS-module/theme-token resolution',total.source.stylingAttributes,total.source.stylingAttributes,total.source.stylingAttributes ? 100 : 0,firstExample(examples.stylingAttributes),'Emit structured styling records and connect CSS-module/theme token sources.')
addGap('JSX-008','semantic conversion risk','medium','Dynamic/property-access tags require component resolution beyond a tag string',total.source.dynamicPropertyAccessTags,total.source.dynamicPropertyAccessTags,total.source.dynamicPropertyAccessTags ? 100 : 0,firstExample(examples.dynamicTags),'Resolve tag symbols/imports and distinguish intrinsic, component, member and dynamic tags.')
addGap('JSX-013','semantic conversion risk','critical','Conditional/logical JSX branches lack structured branch edges even when branch roots are captured',total.source.conditionalExpressionsWithJsx+total.source.logicalExpressionsWithJsx,total.source.conditionalExpressionsWithJsx+total.source.logicalExpressionsWithJsx,(total.source.conditionalExpressionsWithJsx+total.source.logicalExpressionsWithJsx) ? 100 : 0,firstExample(examples.hiddenJsx),'Represent conditional and logical expressions as explicit branch nodes with guard text and structured JSX children.')
addGap('JSX-014','semantic conversion risk','critical','Map callbacks returning JSX lack iteration/item structure',total.source.mapCallbacksWithJsx,total.source.mapCallbacksWithJsx,total.source.mapCallbacksWithJsx ? 100 : 0,firstExample(examples.hiddenJsx),'Represent map callbacks as iteration nodes with source collection, item parameter, key expression and structured item JSX.')
addGap('JSX-015','semantic conversion risk','medium','Icon/asset-ish tags and asset references are lexical only; imports and assets are not resolved into GPUI resources',total.source.iconOrAssetElementNodes,total.source.iconOrAssetElementNodes,total.source.iconOrAssetElementNodes ? 100 : 0,firstExample(examples.iconAssetNodes),'Resolve element symbols to imports and asset modules; emit an asset/icon inventory with dimensions, variants and accessibility props.')
addGap('JSX-009','skeleton/rendering gap','high','Capitalized JSX components declared as arrow/function variables are absent from functions.generated.rs',total.functionCoverage.capitalizedJsxFunctionComponents,total.functionCoverage.arrowOrFunctionVariableComponents,100*total.functionCoverage.arrowOrFunctionVariableComponents/Math.max(1,total.functionCoverage.capitalizedJsxFunctionComponents),firstExample(examples.arrowComponents),'Render top-level function-valued variable declarators as function skeleton entries with component metadata.')
addGap('JSX-016','extractor correctness gap','critical','Non-TSX files are parsed as TSX when strings contain </ or />, causing false JSX roots and potentially corrupting declarations',fullTotals.nonTsxHeuristicFileCount,fullTotals.nonTsxFalseRootFileCount,100*fullTotals.nonTsxFalseRootFileCount/Math.max(1,fullTotals.nonTsxHeuristicFileCount),firstExample(nonTsxFalseRootEvidence),'Select ScriptKind from the file extension/compiler options only; never infer TSX from source text.')
addGap('JSX-017','skeleton/rendering gap','high','components.generated.jsxmap is not one machine-readable JSON document and carries no schema/root metadata',lanes.length,lanes.length,100,lanes.map(lane => ({ lane, file: 'rust/tools/ts2rust-skeleton.mjs', line: 125, note: `components.generated.jsxmap for ${lane} is emitted as concatenated comment-plus-JSON-object blocks` })),'Emit components.generated.json as one schema-versioned document with per-file imports and root arrays; keep any human rendering separate.')
addGap('JSX-018','missing test/oracle evidence','high','No ts2rust regression fixture or oracle test exists under rust/tools or rust/',1,1,100,[{ lane: 'ALL', file: 'rust/tools/ts2rust-extract.mjs', line: 1, note: 'grep -R ts2rust rust/ finds only tool implementation/docs; no test/spec fixture' }],'Add keyless fixture tests covering nested expressions, fragments, comments, whitespace, spreads, dynamic tags, multiple roots and non-TSX generic arrows.')
addGap('JSX-010','oracle evidence gap','medium','Exact duplicate root shapes are indistinguishable without position/component context',total.source.outerJsxRoots,total.comparison.duplicateRootInstances,100*total.comparison.duplicateRootInstances/Math.max(1,total.source.outerJsxRoots),firstExample(examples.duplicateRoots),'Attach file, line, column, owning declaration and root ordinal to every root.')
addGap('JSX-011','oracle evidence gap','medium','Files with multiple JSX roots lack owning control-flow context for each root',total.files,total.source.filesWithMultipleRoots,100*total.source.filesWithMultipleRoots/total.files,firstExample(examples.multipleRoots),'Record enclosing statement/declaration and branch path for each root.')
addGap('JSX-012','extractor coverage gap','low','TSX files with zero JSX roots are included without classification',total.files,total.source.filesWithZeroRoots,100*total.source.filesWithZeroRoots/total.files,firstExample(examples.zeroRoots),'Classify zero-root TSX files as hooks/types/helpers or non-JSX component factories.')

rows.sort((a, b) => a.id.localeCompare(b.id))

const report = {
  schema: 'dsh-jsx-ui-fidelity-validation-v1',
  baseline: 'gpui-rust-rewrite 4e26708c6b',
  generatedAt: new Date().toISOString(),
  oracleRoot,
  rewriteRoot: '/Users/devin/repos/deepseek-harness-gpui',
  commands: [
    'python3 rust/tools/ts2rust_bundle.py --assignments rust/migration/lanes.json --lane <lane> --repo-root /Users/devin/repos/deepseek-harness --tools-root /Users/devin/repos/deepseek-harness-gpui --out /tmp/dsh-jsx-ui-fidelity/full-bundles/<lane>',
    'python3 rust/tools/ts2rust_bundle.py --assignments /tmp/dsh-jsx-ui-fidelity/ui-tsx-assignments.json --lane <lane> --repo-root /Users/devin/repos/deepseek-harness --tools-root /Users/devin/repos/deepseek-harness-gpui --out /tmp/dsh-jsx-ui-fidelity/bundles/<lane>',
    'node validate-jsx-fidelity.mjs'
  ],
  lanes,
  exactCrossChecks: {
    outerRootsSourceVsIr: [total.source.outerJsxRoots, total.ir.jsxRoots],
    visibleNonemptyChildExpressionsVsIrExpressions: [total.source.visibleNonemptyJsxChildExpressions, total.ir.expressionNodes],
    visibleEmptyChildExpressionsVsIrEmptyExpressions: [total.source.visibleEmptyJsxExpressions, total.ir.emptyExpressionNodes],
    visibleSignificantTextNodesVsIrTextNodes: [total.source.visibleSignificantJsxTextNodes, total.ir.textNodes],
    visibleSpreadAttributesVsIrSpreadProps: [total.source.visibleSpreadAttributes, total.ir.spreadProps],
    visibleFragmentsVsIrFragments: [total.source.visibleFragments, total.ir.fragmentNodes],
    independentHiddenNodeCountVsStructuredDifference: [total.source.hiddenJsxNodes, total.comparison.hiddenOrDroppedJsxNodes]
  },
  totals: total,
  fullLaneRuns,
  fullTotals,
  laneReports,
  examples,
  gaps: rows,
}
fs.mkdirSync(outDir, { recursive: true })
fs.writeFileSync(path.join(outDir, 'coverage-report.json'), JSON.stringify(report, null, 2) + '\n')
const csvEscape = v => JSON.stringify(typeof v === 'string' ? v : JSON.stringify(v))
const header = ['id','category','severity','feature','denominator','affected','pct','evidence','recommendation']
const csv = [header.join(',')].concat(rows.map(r => header.map(k => csvEscape(r[k])).join(','))).join('\n') + '\n'
fs.writeFileSync(path.join(outDir, 'gap-matrix.csv'), csv)
console.log(JSON.stringify({ files: total.files, outerRoots: total.source.outerJsxRoots, irRoots: total.ir.jsxRoots, syntaxNodes: total.source.jsxSyntaxNodes, structuredNodes: total.ir.structuredElementOrFragmentNodes, hidden: total.comparison.hiddenOrDroppedJsxNodes, coveragePct: total.comparison.structuredNodeCoveragePct }, null, 2))
