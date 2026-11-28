#!/usr/bin/env node
// Measure the extractor's extension-plus-string ScriptKind heuristic across all inventory files.
import fs from 'node:fs'
import path from 'node:path'

const oracle = '/Users/devin/repos/deepseek-harness'
const artifact = '/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/pipeline-ir-construct-coverage'
const inv = JSON.parse(fs.readFileSync(path.join(artifact, 'construct-inventory.compact.json'), 'utf8'))
const ts = (await import(path.join(oracle, 'node_modules/typescript/lib/typescript.js'))).default
const triggered = []
const diagnosticFiles = []
let parseDiagnosticCount = 0
for (const x of inv.files) {
  const source = fs.readFileSync(path.join(oracle, x.file), 'utf8')
  const heuristicTsx = x.file.endsWith('.tsx') || source.includes('</') || source.includes('/>')
  if (heuristicTsx && !x.file.endsWith('.tsx')) triggered.push(x.file)
  const sf = ts.createSourceFile(x.file, source, ts.ScriptTarget.ES2022, true, heuristicTsx ? ts.ScriptKind.TSX : ts.ScriptKind.TS)
  const diagnostics = sf.parseDiagnostics ?? []
  if (diagnostics.length) {
    parseDiagnosticCount += diagnostics.length
    diagnosticFiles.push({
      file: x.file,
      count: diagnostics.length,
      line: ts.getLineAndCharacterOfPosition(sf, diagnostics[0].start ?? 0).line + 1,
      firstMessage: ts.flattenDiagnosticMessageText(diagnostics[0].messageText, ' '),
    })
  }
}
const out = {
  schema: 'dsh-ts2rust-scriptkind-heuristic-scan-v1',
  denominatorTsTsxFiles: inv.denominatorFiles,
  tsFilesMisparsedAsTsxByHeuristic: triggered.length,
  filesWithParseDiagnostics: diagnosticFiles.length,
  parseDiagnosticCount,
  diagnosticFiles,
  triggeredFiles: triggered,
}
fs.writeFileSync(path.join(artifact, 'scriptkind-heuristic-scan.json'), JSON.stringify(out, null, 2) + '\n')
console.log(JSON.stringify({ ...out, triggeredFiles: triggered.slice(0, 5) }, null, 2))
