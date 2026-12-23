#!/usr/bin/env node
// Decompress complete concatenated Zstandard frames used by session.v4.jsonl.zstd.
// A torn final frame is not fatal: complete earlier frames are still proof.
// This helper is a proof-extraction primitive only; it starts no app or host.
import { readFileSync, writeFileSync } from 'node:fs'
import { zstdDecompressSync } from 'node:zlib'

const ZSTD_MAGIC = 0xFD2FB528

function scan(buffer) {
  const frames = []
  let offset = 0
  let tornStart
  while (offset < buffer.length) {
    const start = offset
    const torn = () => { tornStart = start; return false }
    if (buffer.length - offset < 4) { torn(); break }
    if (buffer.readUInt32LE(offset) !== ZSTD_MAGIC) throw new Error(`invalid zstd frame magic at byte ${offset}`)
    offset += 4
    if (offset === buffer.length) { torn(); break }
    const descriptor = buffer.readUInt8(offset)
    offset += 1
    if ((descriptor & 0x18) !== 0) throw new Error(`reserved zstd frame-header bit at byte ${offset - 1}`)
    const contentSizeFlag = descriptor >>> 6
    const singleSegment = (descriptor & 0x20) !== 0
    const checksum = (descriptor & 0x04) !== 0
    const dictionaryFlag = descriptor & 0x03
    const dictionaryBytes = dictionaryFlag === 3 ? 4 : dictionaryFlag
    const contentSizeBytes = contentSizeFlag === 0 ? (singleSegment ? 1 : 0) : 1 << contentSizeFlag
    const headerBytes = (singleSegment ? 0 : 1) + dictionaryBytes + contentSizeBytes
    if (buffer.length - offset < headerBytes) { torn(); break }
    offset += headerBytes
    let complete = false
    while (!complete) {
      if (buffer.length - offset < 3) { torn(); break }
      const blockHeader = buffer.readUIntLE(offset, 3)
      offset += 3
      const lastBlock = (blockHeader & 1) !== 0
      const blockType = (blockHeader >>> 1) & 0x03
      const blockSize = blockHeader >>> 3
      if (blockType === 0x03) throw new Error(`reserved zstd block type at byte ${offset - 3}`)
      const payloadBytes = blockType === 0x01 ? 1 : blockSize
      if (buffer.length - offset < payloadBytes) { torn(); break }
      offset += payloadBytes
      if (lastBlock) complete = true
    }
    if (!complete) break
    if (checksum) {
      if (buffer.length - offset < 4) { torn(); break }
      offset += 4
    }
    frames.push({ start, end: offset })
  }
  return { frames, tornStart }
}

const [input, output] = process.argv.slice(2)
if (!input || !output) {
  console.error('usage: decompress-zstd-jsonl.mjs <input.zstd> <output.jsonl>')
  process.exit(2)
}
const compressed = readFileSync(input)
const scanned = scan(compressed)
if (scanned.frames.length === 0) throw new Error('no complete zstd frames')
const parts = scanned.frames.map(({ start, end }) => zstdDecompressSync(compressed.subarray(start, end)))
writeFileSync(output, Buffer.concat(parts))
if (scanned.tornStart !== undefined) console.error(`warning: torn final zstd frame at byte ${scanned.tornStart}; complete prefix extracted`)
