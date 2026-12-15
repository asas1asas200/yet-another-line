import { describe, expect, it } from 'vitest'
import { formatBytes } from '../../src/format/bytes'

describe('formatBytes', () => {
  it('uses the largest decimal unit that keeps the number at least 1, kilobytes at the least', () => {
    expect(formatBytes(0, 'en')).toBe('0 kB')
    expect(formatBytes(512, 'en')).toBe('0.5 kB')
    expect(formatBytes(1000, 'en')).toBe('1 kB')
    expect(formatBytes(944_640, 'en')).toBe('944.6 kB')
    expect(formatBytes(1_048_576, 'en')).toBe('1 MB')
    expect(formatBytes(97_860_312, 'en')).toBe('97.9 MB')
    expect(formatBytes(2_500_000_000, 'en')).toBe('2.5 GB')
    expect(formatBytes(5_000_000_000_000, 'en')).toBe('5,000 GB')
  })

  it('writes numbers the way each language does', () => {
    expect(formatBytes(97_860_312, 'ja')).toBe('97.9 MB')
    expect(formatBytes(97_860_312, 'zh-TW')).toBe('97.9 MB')
  })
})
