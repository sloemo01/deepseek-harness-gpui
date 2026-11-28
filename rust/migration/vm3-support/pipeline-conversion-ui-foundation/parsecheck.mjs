// Parse diagnostics check: for each file, compare diagnostics under the
// extractor's script-kind heuristic vs the correct kind for the extension.
import fs from 'node:fs'
import path from 'node:path'
import { createRequire } from 'node:module'
const oracleRequire = createRequire('/Users/devin/repos/deepseek-harness/package.json')
const ts = oracleRequire('typescript')
const ir = JSON.parse(fs.readFileSync('/tmp/ts2rust-validation-ui-foundation/ts2rust-ir.json', 'utf8'))
const root = ir.root
const out = []
for (const file of ir.files) {
  const abs = path.resolve(root, file.path)
  const source = fs.readFileSync(abs, 'utf8')
  const isTsxHeuristic = file.path.endsWith('.tsx') || source.includes('</') || source.includes('/>')
  const extTsx = file.path.endsWith('.tsx')
  const diags = kind => {
    const sf = ts.createSourceFile(file.path, source, ts.ScriptTarget.ES2022, true, kind)
    return (sf.parseDiagnostics ?? []).map(d => ({ code: d.code, start: d.start, msg: ts.flattenDiagnosticMessageText(d.messageText, ' ').slice(0, 120) }))
  }
  const heuristicKind = isTsxHeuristic ? ts.ScriptKind.TSX : ts.ScriptKind.TS
  const correctKind = extTsx ? ts.ScriptKind.TSX : ts.ScriptKind.TS
  const hd = diags(heuristicKind)
  const cd = diags(correctKind)
  out.push({
    path: file.path,
    ext: path.extname(file.path),
    heuristicTsx: isTsxHeuristic && !extTsx,
    heuristicDiagCount: hd.length,
    correctDiagCount: cd.length,
    heuristicDiags: hd.slice(0, 5),
    correctDiags: cd.slice(0, 3),
  })
}
fs.writeFileSync('/tmp/ts2rust-parsecheck/parsecheck.json', JSON.stringify(out, null, 2))
const flipped = out.filter(x => x.heuristicTsx)
const worse = out.filter(x => x.heuristicDiagCount > x.correctDiagCount)
console.log(`files: ${out.length}, .ts parsed as TSX by heuristic: ${flipped.length}, files with MORE diagnostics under heuristic: ${worse.length}`)
for (const w of worse.slice(0, 20)) console.log(' WORSE:', w.path, w.heuristicDiagCount, 'vs', w.correctDiagCount, '|', w.heuristicDiags[0]?.msg)
const anyd = out.filter(x => x.heuristicDiagCount > 0)
console.log(`files with any parse diagnostics under heuristic: ${anyd.length}`)
for (const w of anyd.slice(0, 25)) console.log(' DIAG:', w.path, w.heuristicDiags[0]?.code, w.heuristicDiags[0]?.msg)
