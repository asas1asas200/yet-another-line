import { describe, expect, it } from 'vitest'
import vectors from '../../../crates/ya-line/tests/vectors/records.json'
import { StatusView, errorOf, parseLine, parseRecord } from '../../src/adapter/records'

describe('the record reader', () => {
  it.each(vectors.records)('reads $line', ({ line, kind, fields }) => {
    expect(parseRecord(line)).toEqual({ kind, fields })
  })

  it.each(vectors.text)('treats %j as text', (line) => {
    expect(parseLine(line)).toEqual({ type: 'text', text: line })
  })

  it('keeps keys it does not know and clears a stale reason', () => {
    const view = new StatusView()
    view.apply(parseRecord('@@status state=stopped reason=crashed future=1')!)
    expect(view.get('reason')).toBe('crashed')
    view.apply(parseRecord('@@status state=running')!)
    expect(view.get('reason')).toBeUndefined()
    expect(view.get('future')).toBe('1')
    expect(view.apply(parseRecord('@@progress step=x')!)).toBe(false)
  })

  it('reads error records', () => {
    expect(errorOf(parseRecord('@@error code=cli/usage message="Bad." reason=x')!)).toEqual({
      code: 'cli/usage',
      message: 'Bad.',
      reason: 'x',
    })
    expect(errorOf(parseRecord('@@status code=cli/usage')!)).toBeNull()
  })
})
