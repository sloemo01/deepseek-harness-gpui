// Generate N distinct session dirs from a template: decompress frames, rewrite
// session id in the header line (and cwd consistency), recompress as one frame per line batch.
// usage: node mass-sessions.mjs <template-dir> <target-sessions-root> <count>
import { readFileSync, mkdirSync, writeFileSync, rmSync } from 'node:fs'
import { join, basename } from 'node:path'
import { randomUUID } from 'node:crypto'
import { scanZstdFrames, decompressZstdFrame, compressZstdFrame } from '/Users/devin/repos/dsh-wk/.env/wt/packages/session/session-persistence-jsonl/lib/types/zstd.js'

const [template, targetRoot, countS] = process.argv.slice(2)
const count = Number(countS || 300)
const src = readFileSync(join(template, 'session.v4.jsonl.zstd'))
const scan = scanZstdFrames(src)
let text = ''
for (const f of scan.frames) {
  text += (await decompressZstdFrame(src.subarray(f.start, f.end))).toString('utf8')
}
const lines = text.split('\n').filter(Boolean)
const header = JSON.parse(lines[0])
console.log('template id', header.id, 'lines', lines.length)

mkdirSync(targetRoot, { recursive: true })
for (let i = 0; i < count; i += 1) {
  const id = 'session-' + randomUUID()
  const dir = join(targetRoot, id)
  mkdirSync(dir, { recursive: true })
  const rewritten = lines.map((l, idx) => {
    if (idx === 0) {
      const h = { ...header, id, createdAt: header.createdAt + i }
      return JSON.stringify(h)
    }
    return l
  }).join('\n') + '\n'
  const compressed = await compressZstdFrame(Buffer.from(rewritten, 'utf8'))
  writeFileSync(join(dir, 'session.v4.jsonl.zstd'), compressed)
  if ((i + 1) % 50 === 0) console.log('generated', i + 1)
}
console.log('done', count)
