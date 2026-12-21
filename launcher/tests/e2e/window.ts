import { test as plain, type BrowserContext } from '@playwright/test'
import { LANGUAGES, type Language } from './fake'

export { expect, type Locator, type Page } from '@playwright/test'

/** Whether each scenario runs in every language, as the whole check has it, and not in one. */
const EVERY_LANGUAGE = process.env.YA_LINE_E2E_LANGUAGES === 'all'

interface Scenario {
  /**
   * Set by `test.use({ language })` in a block written once for each of `LANGUAGES`: the window's
   * language there. Of the scenarios of the three blocks, each runs in one language, chosen by its
   * title so that it stays the same, and in all three in the whole check (docs/checks.md).
   */
  language: Language | undefined
  chosenLanguage: void
}

/**
 * Playwright's `test` with what makes a scenario quick: a worker's pages of one language share a
 * browser context, whose caches keep the window's code compiled, and nothing in them moves, so that
 * a click waits for no transition. A page has nothing of the one before it: the window keeps nothing
 * but in its tab's session storage.
 */
export const test = plain.extend<Scenario, { contexts: Map<string, BrowserContext> }>({
  language: [undefined, { option: true }],
  locale: async ({ language }, use) => use(language?.locale ?? 'en-US'),
  chosenLanguage: [
    async ({ language }, use, info) => {
      const sum = [...info.title].reduce((all, letter) => all + letter.codePointAt(0)!, 0)
      const chosen = LANGUAGES[sum % LANGUAGES.length]
      const elsewhere = !EVERY_LANGUAGE && language !== undefined && language !== chosen
      info.skip(elsewhere, `it runs in ${chosen.name}`)
      await use()
    },
    { auto: true },
  ],
  contexts: [
    // Playwright reads what a fixture needs from its first parameter, which must be a pattern.
    // eslint-disable-next-line no-empty-pattern
    async ({}, use) => {
      const contexts = new Map<string, BrowserContext>()
      await use(contexts)
      for (const context of contexts.values()) await context.close()
    },
    { scope: 'worker' },
  ],
  context: async ({ browser, contexts, locale }, use) => {
    const context = contexts.get(locale!) ?? (await browser.newContext())
    if (!contexts.has(locale!)) {
      contexts.set(locale!, context)
      await context.addInitScript(() => {
        const still = new CSSStyleSheet()
        still.replaceSync(
          '*, ::before, ::after { transition: none !important; animation: none !important }',
        )
        document.adoptedStyleSheets = [still]
      })
    }
    await use(context)
  },
  page: async ({ context }, use) => {
    const page = await context.newPage()
    await use(page)
    await page.close()
  },
})
