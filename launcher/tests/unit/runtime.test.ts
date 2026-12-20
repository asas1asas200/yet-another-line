import { describe, expect, it } from 'vitest'
import { managedText, revision } from '../../src/format/runtime'

/** A translation function that shows the key and its parameters, as the tests read them. */
function t(key: string, params?: Record<string, unknown>): string {
  return `${key} ${JSON.stringify(params ?? {})}`
}

describe('revision', () => {
  it("is the last part of a managed Runtime's identifier that names ya-line's fixes", () => {
    expect(revision('kron4ek-11.21-wow64-ya-line4')).toBe('ya-line4')
    expect(revision('kron4ek-11.21-wow64-ya-line12')).toBe('ya-line12')
  })

  it('is empty for a Runtime without them, and for a name that only looks alike', () => {
    expect(revision('kron4ek-11.21-wow64')).toBe('')
    expect(revision('kron4ek-11.21-wow64-ya-line')).toBe('')
    expect(revision('ya-line4-kron4ek-11.21-wow64')).toBe('')
  })
})

describe('managedText', () => {
  it('tells two Runtimes of one Wine version apart by their revision', () => {
    expect(managedText(t, 'kron4ek-11.21-wow64-ya-line3', '11.21')).toBe(
      'status.summary.wineRevision {"version":"11.21","revision":"ya-line3"}',
    )
    expect(managedText(t, 'kron4ek-11.21-wow64-ya-line4', '11.21')).toBe(
      'status.summary.wineRevision {"version":"11.21","revision":"ya-line4"}',
    )
  })

  it('names the Wine version alone for a Runtime without a revision, and the identifier without a version', () => {
    expect(managedText(t, 'kron4ek-11.21-wow64', '11.21')).toBe(
      'status.summary.wine {"version":"11.21"}',
    )
    expect(managedText(t, 'kron4ek-11.21-wow64-ya-line4', '')).toBe('kron4ek-11.21-wow64-ya-line4')
  })
})
