import { createI18n } from 'vue-i18n'
import en from './en.json'
import ja from './ja.json'
import zhTW from './zh-TW.json'

export const LOCALES = ['en', 'zh-TW', 'ja'] as const
export type Locale = (typeof LOCALES)[number]

export const messages = { en, 'zh-TW': zhTW, ja }

/**
 * The language to show: the `general.language` setting when it names one, otherwise the first
 * of the system's preferred languages ya-line has, otherwise English.
 */
export function resolveLocale(setting: string | undefined, preferred: readonly string[]): Locale {
  if (setting && (LOCALES as readonly string[]).includes(setting)) return setting as Locale
  for (const tag of preferred) {
    const lower = tag.toLowerCase()
    if (lower.startsWith('ja')) return 'ja'
    if (lower.startsWith('zh')) return 'zh-TW'
    if (lower.startsWith('en')) return 'en'
  }
  return 'en'
}

export function systemLanguages(): readonly string[] {
  return navigator.languages?.length ? navigator.languages : [navigator.language]
}

export const i18n = createI18n({
  legacy: false,
  locale: resolveLocale(undefined, systemLanguages()),
  fallbackLocale: 'en',
  messages,
})

export function setLocale(locale: Locale): void {
  i18n.global.locale.value = locale
  document.documentElement.lang = locale
}
