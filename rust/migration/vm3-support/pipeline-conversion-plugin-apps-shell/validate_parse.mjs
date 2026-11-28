#!/usr/bin/env node
// Validation-only parse diagnostic probe mirroring ts2rust-extract.mjs source-kind heuristics.
import fs from 'node:fs'
import path from 'node:path'
import { createRequire } from 'node:module'

const [root, manifestPath, outPath] = process.argv.slice(2)
if (!root || !manifestPath || !outPath) {
  console.error('usage: node validate_parse.mjs <repo-root> <bundle-manifest.json> <out.json>')
  process.exit(2)
}
const oracleRequire = createRequire(path.join(path.resolve(root), 'package.json'))
const ts = oracleRequire('typescript')
const manifest = JSON.parse(fs.readFileSync(manifestPath, 'utf8'))
const results = []
for (const relative of manifest.files) {
  const source = fs.readFileSync(path.join(path.resolve(root), relative), 'utf8')
  const isTsx = relative.endsWith('.tsx') || source.includes('</') || source.includes('/>')
  const kind = isTsx ? ts.ScriptKind.TSX : ts.ScriptKind.TS
  const sf = ts.createSourceFile(relative, source, ts.ScriptTarget.ES2022, true, kind)
  const diagnostics = (sf.parseDiagnostics ?? []).map((diagnostic) => {
    const pos = sf.getLineAndCharacterOfPosition(diagnostic.start ?? 0)
    return {
      line: pos.line + 1,
      character: pos.character + 1,
      code: diagnostic.code,
      message: ts.flattenDiagnosticMessageText(diagnostic.messageText, ' '),
    }
  })
  if (diagnostics.length) results.push({ path: relative, scriptKind: isTsx ? 'TSX' : 'TS', diagnostics })
}
const output = {
  schema: 'dsh-vm3-ts2rust-parse-diagnostics-v1',
  filesChecked: manifest.files.length,
  filesWithParseDiagnostics: results.length,
  diagnosticCount: results.reduce((sum, file) => sum + file.diagnostics.length, 0),
  files: results,
}
fs.writeFileSync(outPath, `${JSON.stringify(output, null, 2)}\n`)
