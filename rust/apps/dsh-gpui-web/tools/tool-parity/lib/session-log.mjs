/**
 * Reader for the repository's append-only session JSONL artifacts. Zstandard
 * artifacts are concatenated, independently checksummed frames; plaintext
 * `.jsonl` artifacts are accepted too because the persistence backend can be
 * configured with `compression: "none"`. Implementation uses only node:zlib
 * in Node 24+ and follows packages/session/session-persistence-jsonl's frame
 * scanner, including torn-tail detection.
 */

import { readFileSync } from 'node:fs'
import { constants, zstdCompress, zstdDecompress } from 'node:zlib'
import { promisify } from 'node:util'

const zstdCompressAsync = promisify(zstdCompress)
const zstdDecompressAsync = promisify(zstdDecompress)
const ZSTD_MAGIC = 0xFD2FB528

export class SessionLogError extends Error {
  constructor(message) {
    super(message)
    this.name = 'SessionLogError'
  }
}

/** Locate complete zstd frames and report the byte offset of a torn final frame. */
export function scanZstdFrames(buffer, maxFrames = Number.POSITIVE_INFINITY) {
  const frames = []
  let offset = 0
  while (offset < buffer.length) {
    const start = offset
    if (buffer.length - offset < 4) return { frames, tornStart: start }
    if (buffer.readUInt32LE(offset) !== ZSTD_MAGIC) {
      throw new SessionLogError(`corrupt Zstandard session log: invalid frame magic at byte ${offset}`)
    }
    offset += 4
    if (offset === buffer.length) return { frames, tornStart: start }

    const descriptor = buffer.readUInt8(offset)
    offset++
    if ((descriptor & 0x18) !== 0) {
      throw new SessionLogError(`corrupt Zstandard session log: reserved frame-header bit at byte ${offset - 1}`)
    }
    const contentSizeFlag = descriptor >>> 6
    const singleSegment = (descriptor & 0x20) !== 0
    const checksum = (descriptor & 0x04) !== 0
    const dictionaryFlag = descriptor & 0x03
    const dictionaryBytes = dictionaryFlag === 3 ? 4 : dictionaryFlag
    const contentSizeBytes = contentSizeFlag === 0
      ? (singleSegment ? 1 : 0)
      : 1 << contentSizeFlag
    const remainingHeaderBytes = (singleSegment ? 0 : 1) + dictionaryBytes + contentSizeBytes
    if (buffer.length - offset < remainingHeaderBytes) return { frames, tornStart: start }
    offset += remainingHeaderBytes

    for (;;) {
      if (buffer.length - offset < 3) return { frames, tornStart: start }
      const blockHeader = buffer.readUIntLE(offset, 3)
      offset += 3
      const lastBlock = (blockHeader & 1) !== 0
      const blockType = (blockHeader >>> 1) & 0x03
      const blockSize = blockHeader >>> 3
      if (blockType === 0x03) {
        throw new SessionLogError(`corrupt Zstandard session log: reserved block type at byte ${offset - 3}`)
      }
      const payloadBytes = blockType === 0x01 ? 1 : blockSize
      if (buffer.length - offset < payloadBytes) return { frames, tornStart: start }
      offset += payloadBytes
      if (lastBlock) break
    }
    if (checksum) {
      if (buffer.length - offset < 4) return { frames, tornStart: start }
      offset += 4
    }
    frames.push({ start, end: offset })
    if (frames.length === maxFrames) return { frames }
  }
  return { frames }
}

/** Compress one frame with the same checksum setting as the session persistence backend. */
export async function compressZstdFrame(input) {
  return zstdCompressAsync(Buffer.isBuffer(input) ? input : Buffer.from(input), {
    params: { [constants.ZSTD_c_checksumFlag]: 1 },
  })
}

export async function decompressZstdFrame(input) {
  return zstdDecompressAsync(input)
}

async function decompressZstdPrefix(input) {
  return zstdDecompressAsync(input, { finishFlush: constants.ZSTD_e_flush })
}

function parseJsonLines(text, source) {
  const rows = []
  const lines = text.split(/\r?\n/)
  for (let index = 0; index < lines.length; index++) {
    if (lines[index] === '') continue
    try {
      rows.push({ value: JSON.parse(lines[index]), line: index + 1 })
    } catch (error) {
      throw new SessionLogError(`${source}: line ${index + 1}: malformed JSON (${error instanceof Error ? error.message : String(error)})`)
    }
  }
  return rows
}

/**
 * Decode a session artifact buffer. Complete zstd frames are authoritative.
 * A torn final frame is metadata by default, matching the existing read-session
 * helper; callers may opt into best-effort prefix recovery explicitly.
 */
export async function decodeSessionLog(buffer, options = {}) {
  const source = options.source ?? '<buffer>'
  const recoverTorn = options.recoverTorn === true
  const warnings = []
  let text = ''
  const metadata = {
    compression: 'none',
    frames: 0,
    torn: false,
    truncatedBytes: 0,
    recoveredTornBytes: 0,
  }

  if (buffer.length >= 4 && buffer.readUInt32LE(0) === ZSTD_MAGIC) {
    metadata.compression = 'zstd'
    const scan = scanZstdFrames(buffer)
    metadata.frames = scan.frames.length
    metadata.torn = scan.tornStart !== undefined
    metadata.truncatedBytes = scan.tornStart === undefined ? 0 : buffer.length - scan.tornStart
    const parts = []
    for (let index = 0; index < scan.frames.length; index++) {
      const frame = scan.frames[index]
      try {
        parts.push((await decompressZstdFrame(buffer.subarray(frame.start, frame.end))).toString('utf8'))
      } catch (error) {
        throw new SessionLogError(`${source}: cannot decompress zstd frame ${index + 1}: ${error instanceof Error ? error.message : String(error)}`)
      }
    }
    let recoveredTorn = false
    if (scan.tornStart !== undefined) {
      if (recoverTorn && buffer.length > scan.tornStart) {
        try {
          const recovered = (await decompressZstdPrefix(buffer.subarray(scan.tornStart))).toString('utf8')
          metadata.recoveredTornBytes = recovered.length
          if (recovered.length > 0) recoveredTorn = true
          parts.push(recovered)
          warnings.push('recovered a best-effort torn final zstd frame')
        } catch {
          warnings.push('ignored an unrecoverable torn final zstd frame')
        }
      } else {
        warnings.push('ignored a torn final zstd frame')
      }
    }
    if (scan.frames.length === 0 && !recoveredTorn) {
      throw new SessionLogError(`${source}: no complete zstd frames${scan.tornStart === undefined ? '' : ' before EOF'}`)
    }
    text = parts.join('')
  } else {
    text = buffer.toString('utf8')
  }

  const rows = parseJsonLines(text, source)
  const first = rows[0]?.value
  if (typeof first !== 'object' || first === null || Array.isArray(first) || first.type !== 'session') {
    throw new SessionLogError(`${source}: first JSONL row is not a session header`)
  }
  return {
    header: first,
    events: rows.slice(1).map(row => row.value),
    rows,
    warnings,
    metadata,
  }
}

export async function readSessionLogFile(path, options = {}) {
  let buffer
  try {
    buffer = readFileSync(path)
  } catch (error) {
    throw new SessionLogError(`${path}: cannot read file (${error instanceof Error ? error.message : String(error)})`)
  }
  return decodeSessionLog(buffer, { ...options, source: path })
}
