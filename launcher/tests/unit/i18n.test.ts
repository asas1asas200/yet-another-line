import { describe, expect, it } from 'vitest'
import { LOCALES, messages, resolveLocale } from '../../src/i18n'

function keys(value: unknown, prefix = ''): string[] {
  if (typeof value !== 'object' || value === null) return [prefix]
  return Object.entries(value).flatMap(([k, v]) => keys(v, prefix ? `${prefix}.${k}` : k))
}

describe('translations', () => {
  it('every language has exactly the English keys', () => {
    const english = keys(messages.en).sort()
    for (const locale of LOCALES) {
      expect(keys(messages[locale]).sort(), locale).toEqual(english)
    }
  })

  it('no message is empty', () => {
    for (const locale of LOCALES) {
      for (const key of keys(messages[locale])) {
        const value = key
          .split('.')
          .reduce<unknown>((o, k) => (o as Record<string, unknown>)[k], messages[locale])
        expect(typeof value === 'string' && value.trim() !== '', `${locale} ${key}`).toBe(true)
      }
    }
  })

  it('call the Runtime by its name in their own language, never by the English one', () => {
    for (const locale of ['ja', 'zh-TW'] as const) {
      const english = JSON.stringify(messages[locale], null, 1)
        .split('\n')
        .filter((line) => /: ".*Runtime/.test(line))
      expect(english, locale).toEqual([])
    }
  })
})

describe('the language', () => {
  it('follows the setting when it names a language', () => {
    expect(resolveLocale('ja', ['en-US'])).toBe('ja')
    expect(resolveLocale('zh-TW', ['ja-JP'])).toBe('zh-TW')
  })

  it('follows the system when the setting is system or unknown', () => {
    expect(resolveLocale('system', ['ja-JP', 'en-US'])).toBe('ja')
    expect(resolveLocale(undefined, ['zh-TW'])).toBe('zh-TW')
    expect(resolveLocale('system', ['zh-Hant-HK'])).toBe('zh-TW')
    expect(resolveLocale('klingon', ['fr-FR', 'en-GB'])).toBe('en')
    expect(resolveLocale('system', ['fr-FR'])).toBe('en')
  })
})
