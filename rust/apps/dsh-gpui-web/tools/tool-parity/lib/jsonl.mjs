/** Dependency-free JSONL reader with line-accurate, content-free errors. */

import { readFileSync } from 'node:fs'

export class JsonlError extends Error {
  constructor(file, line, message) {
    super(`${file}:${line}: ${message}`)
    this.name = 'JsonlError'
    this.file = file
    this.line = line
  }
}

export function parseJsonlText(text, file = '<jsonl>') {
  const rows = []
  const lines = text.split(/\r?\n/)
  for (let index = 0; index < lines.length; index++) {
    const lineNumber = index + 1
    const line = lines[index]
    if (line.trim() === '') continue
    let value
    try {
      value = JSON.parse(line)
    } catch (error) {
      // Do not echo the offending line: captures can carry bearer tokens or cookies.
      throw new JsonlError(file, lineNumber, `malformed JSON (${error instanceof Error ? error.message : String(error)})`)
    }
    rows.push({ value, line: lineNumber })
  }
  return rows
}

export function readJsonlFile(path) {
  let text
  try {
    text = readFileSync(path, 'utf8')
  } catch (error) {
    throw new JsonlError(path, 0, `cannot read file (${error instanceof Error ? error.message : String(error)})`)
  }
  return parseJsonlText(text, path)
}

export function writeJsonl(rows) {
  return rows.map(row => JSON.stringify(row)).join('\n') + (rows.length > 0 ? '\n' : '')
}
