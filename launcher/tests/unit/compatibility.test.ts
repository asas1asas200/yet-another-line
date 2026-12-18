import Ajv from 'ajv'
import { describe, expect, it } from 'vitest'
import list from '../../../compatibility/list.json'
import schema from '../../../compatibility/schema.json'
import vectors from '../../../crates/ya-line/tests/vectors/compatibility.json'

/**
 * The Compatibility list's source in the repository against its published schema, and the
 * schema against the shared vectors: it accepts and refuses each list as the vectors say, beside
 * ya-line's own reader, which `crates/ya-line/src/compatibility/tests.rs` holds to the same
 * vectors. /
 */

type Change = { set: string; to: unknown } | { remove: string }

/** The vectors' base list with a case's changes made, each at a JSON Pointer. */
function changed(base: unknown, changes: Change[]): unknown {
  let list = JSON.parse(JSON.stringify(base)) as unknown
  for (const change of changes) {
    const pointer = 'set' in change ? change.set : change.remove
    if (pointer === '') {
      if ('set' in change) list = JSON.parse(JSON.stringify(change.to)) as unknown
      continue
    }
    const parts = pointer.split('/').slice(1)
    const key = parts.pop() as string
    let parent = list as Record<string, unknown>
    for (const part of parts) parent = parent[part] as Record<string, unknown>
    if ('set' in change) {
      parent[key] = JSON.parse(JSON.stringify(change.to)) as unknown
    } else if (Array.isArray(parent)) {
      parent.splice(Number(key), 1)
    } else {
      delete parent[key]
    }
  }
  return list
}

const validate = new Ajv({ allErrors: true }).compile(schema)

describe('the Compatibility list', () => {
  it('its source in the repository follows the published schema', () => {
    const valid = validate(list)
    expect(validate.errors ?? []).toEqual([])
    expect(valid).toBe(true)
  })

  it('the vectors hold enough cases to tell', () => {
    expect(vectors.cases.length).toBeGreaterThan(30)
    expect(vectors.cases.some((c) => c.schema)).toBe(true)
    expect(vectors.cases.some((c) => !c.schema)).toBe(true)
  })

  it.each(vectors.cases.map((c) => [c.name, c] as const))(
    'the schema judges %s as the vectors say',
    (_name, c) => {
      const valid = validate(changed(vectors.base, c.changes as unknown as Change[]))
      expect(valid, JSON.stringify(validate.errors)).toBe(c.schema)
    },
  )
})
