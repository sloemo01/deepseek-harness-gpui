// usage: node read-session.mjs <session.v4.jsonl.zstd path> [grep-pattern]
import { readFileSync } from 'node:fs'
import { scanZstdFrames, decompressZstdFrame } from '/Users/devin/repos/dsh-wk/.env/wt/packages/session/session-persistence-jsonl/lib/types/zstd.js'
const buf = readFileSync(process.argv[2])
const pat = process.argv[3]
const scan = scanZstdFrames(buf)
console.error('frames:', scan.frames.length, 'torn:', scan.tornStart !== undefined)
let out = ''
for (const f of scan.frames) {
  try { out += (await decompressZstdFrame(buf.subarray(f.start, f.end))).toString('utf8') } catch (e) { console.error('frame fail', String(e).slice(0, 60)) }
}
const lines = out.split('\n').filter(Boolean)
console.error('lines:', lines.length)
for (const l of lines) {
  if (!pat || l.includes(pat)) console.log(l.slice(0, 600))
}
