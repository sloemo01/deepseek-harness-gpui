#!/usr/bin/env node
// Validation-only probe: reproduce ts2rust-extract.mjs parsing and report syntax diagnostics it drops.
import fs from 'node:fs'
import path from 'node:path'
import { createRequire } from 'node:module'

const [root, irPath, outPath] = process.argv.slice(2)
const ts = createRequire(path.join(root, 'package.json'))('typescript')
const ir = JSON.parse(fs.readFileSync(irPath, 'utf8'))
const files = []
for (const file of ir.files) {
  const source = fs.readFileSync(path.resolve(root, file.path), 'utf8')
  const isTsx = file.path.endsWith('.tsx') || source.includes('</') || source.includes('/>')
  const sf = ts.createSourceFile(file.path, source, ts.ScriptTarget.ES2022, true, isTsx ? ts.ScriptKind.TSX : ts.ScriptKind.TS)
  const diagnostics = (sf.parseDiagnostics ?? []).map(d => ({
    code: d.code,
    category: ts.DiagnosticCategory[d.category],
    message: ts.flattenDiagnosticMessageText(d.messageText, ' '),
    start: d.start,
    line: d.start === undefined ? null : sf.getLineAndCharacterOfPosition(d.start).line + 1,
    character: d.start === undefined ? null : sf.getLineAndCharacterOfPosition(d.start).character + 1,
  }))
  if (diagnostics.length) files.push({ path: file.path, diagnostics })
}
fs.writeFileSync(outPath, JSON.stringify({ schema: 'ts2rust-parse-probe-v1', fileCount: ir.files.length, filesWithDiagnostics: files.length, diagnosticCount: files.reduce((n, f) => n + f.diagnostics.length, 0), files }, null, 2) + '\n')
