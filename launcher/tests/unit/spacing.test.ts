import { describe, expect, it } from 'vitest'
import { messages } from '../../src/i18n'

/** A character of Chinese or Japanese text, its punctuation included. */
const CJK =
  '[\\p{Script=Han}\\p{Script=Hiragana}\\p{Script=Katakana}\\u3000-\\u303f\\uff01-\\uff60]'
/** Where a filled placeholder starts and ends, in a message filled for the check. */
const START = '\u0001'
const END = '\u0002'
/**
 * A space between a placeholder filled with Chinese or Japanese text and the text beside it, which
 * neither language puts there: a translation places its own spacing around such a value.
 */
const STRAY = new RegExp(`${CJK} ${START}${CJK}|${CJK}${END} ${CJK}`, 'u')

/**
 * The placeholders that may be filled with Chinese or Japanese text: a translated name or choice,
 * a list of languages, a reason, a date, a font's family, a folder or a path a user named in their
 * own language. The others hold numbers, versions, codes and other Latin text.
 */
const CJK_CAPABLE = new Set(['languages', 'value', 'reason', 'names', 'date', 'family', 'path'])
/** Messages where a placeholder of another name holds a translated name. */
const CJK_IN: Record<string, string[]> = { 'guide.valueOf': ['name'] }

function entries(value: unknown, prefix = ''): [string, string][] {
  if (typeof value === 'string') return [[prefix, value]]
  if (typeof value !== 'object' || value === null) return []
  return Object.entries(value).flatMap(([k, v]) => entries(v, prefix ? `${prefix}.${k}` : k))
}

/** A message with each placeholder that may hold CJK text filled with some, between markers. */
function filled(key: string, text: string): string {
  return text.replace(/\{(\w+)\}/g, (whole, name: string) =>
    CJK_CAPABLE.has(name) || CJK_IN[key]?.includes(name) ? `${START}泰文和表情符號${END}` : whole,
  )
}

describe('Chinese and Japanese messages', () => {
  it('put no space between a value that may be in their script and the text beside it', () => {
    for (const locale of ['ja', 'zh-TW'] as const) {
      for (const [key, text] of entries(messages[locale])) {
        const shown = filled(key, text)
        expect(STRAY.test(shown), `${locale} ${key}: ${shown}`).toBe(false)
      }
    }
  })

  it('are checked by what would show a stray space', () => {
    // The message the guide's Languages page showed with a space after the list.
    expect(STRAY.test(filled('x', '在有字型涵蓋之前，{languages} 會顯示成方框。'))).toBe(true)
    expect(STRAY.test(filled('x', '「{path}」不存在'))).toBe(false)
    expect(STRAY.test(filled('x', 'ファイル {path}'))).toBe(true)
    // A font's offer is named in Latin letters, which take a space beside Chinese and Japanese.
    expect(STRAY.test(filled('x', 'ya-line 會為 LINE 下載 {name}。'))).toBe(false)
  })
})
