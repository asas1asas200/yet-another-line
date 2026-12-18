/**
 * The record protocol, read side. See docs/records.md; the test vectors in
 * crates/ya-line/tests/vectors/records.json are shared with the Rust implementation.
 */

export interface YaLineRecord {
  kind: string
  fields: [string, string][]
}

export type Line = { type: 'record'; record: YaLineRecord } | { type: 'text'; text: string }

const KIND = /^[a-z][a-z0-9-]*$/
const KEY = /^[a-z0-9][a-z0-9._-]*$/

export function get(record: YaLineRecord, key: string): string | undefined {
  for (let i = record.fields.length - 1; i >= 0; i--) {
    if (record.fields[i][0] === key) return record.fields[i][1]
  }
  return undefined
}

function trimNewline(line: string): string {
  if (line.endsWith('\n')) line = line.slice(0, -1)
  if (line.endsWith('\r')) line = line.slice(0, -1)
  return line
}

/** Reads one value from the start of `input`; returns it and the rest, or null when malformed. */
function readValue(input: string): [string, string] | null {
  if (!input.startsWith('"')) {
    const end = input.indexOf(' ')
    const bare = end < 0 ? input : input.slice(0, end)
    if (bare.includes('"') || bare.includes('\\')) return null
    return [bare, end < 0 ? '' : input.slice(end)]
  }
  let value = ''
  const chars = Array.from(input.slice(1))
  let consumed = 1
  for (let i = 0; i < chars.length; i++) {
    const c = chars[i]
    consumed += c.length
    if (c === '"') return [value, input.slice(consumed)]
    if (c !== '\\') {
      value += c
      continue
    }
    const e = chars[++i]
    if (e === undefined) return null
    consumed += e.length
    if (e === '"') value += '"'
    else if (e === '\\') value += '\\'
    else if (e === 'n') value += '\n'
    else if (e === 'r') value += '\r'
    else if (e === 't') value += '\t'
    else if (e === 'u') {
      if (chars[++i] !== '{') return null
      consumed += 1
      let hex = ''
      for (;;) {
        const d = chars[++i]
        if (d === undefined) return null
        consumed += d.length
        if (d === '}') break
        if (!/^[0-9a-fA-F]$/.test(d) || hex.length >= 6) return null
        hex += d
      }
      const code = parseInt(hex, 16)
      if (!hex || code > 0x10ffff || (code >= 0xd800 && code <= 0xdfff)) return null
      value += String.fromCodePoint(code)
    } else return null
  }
  return null
}

/** Parses a record line; returns null when the line is not a well-formed record. */
export function parseRecord(line: string): YaLineRecord | null {
  line = trimNewline(line)
  if (!line.startsWith('@@')) return null
  let rest = line.slice(2)
  const space = rest.indexOf(' ')
  const kind = space < 0 ? rest : rest.slice(0, space)
  if (!KIND.test(kind)) return null
  rest = space < 0 ? '' : rest.slice(space)
  const fields: [string, string][] = []
  for (;;) {
    rest = rest.replace(/^ +/, '')
    if (rest === '') break
    const eq = rest.indexOf('=')
    if (eq < 0) return null
    const key = rest.slice(0, eq)
    if (!KEY.test(key)) return null
    const read = readValue(rest.slice(eq + 1))
    if (!read) return null
    const [value, after] = read
    if (!(after === '' || after.startsWith(' '))) return null
    fields.push([key, value])
    rest = after
  }
  return { kind, fields }
}

export function parseLine(line: string): Line {
  const record = parseRecord(line)
  return record ? { type: 'record', record } : { type: 'text', text: trimNewline(line) }
}

/**
 * What a reader knows after the status records it has seen: every key is kept, later values
 * replace earlier ones, and a status record without `reason` clears the previous reason.
 */
export class StatusView {
  readonly values = new Map<string, string>()

  apply(record: YaLineRecord): boolean {
    if (record.kind !== 'status') return false
    if (get(record, 'reason') === undefined) this.values.delete('reason')
    for (const [key, value] of record.fields) this.values.set(key, value)
    return true
  }

  get(key: string): string | undefined {
    return this.values.get(key)
  }
}

/** One failure reported by `ya-line`. */
export interface YaLineError {
  code: string
  message: string
  reason?: string
}

export function errorOf(record: YaLineRecord): YaLineError | null {
  if (record.kind !== 'error') return null
  const code = get(record, 'code')
  if (!code) return null
  return { code, message: get(record, 'message') ?? '', reason: get(record, 'reason') }
}
