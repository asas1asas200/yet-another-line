import { readFileSync, readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { expect, test } from '@playwright/test'
import { STATUS, open } from './fake'

/** Every file under `dir` whose name ends in `.vue`. */
function components(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name)
    if (statSync(path).isDirectory()) return components(path)
    return path.endsWith('.vue') ? [path] : []
  })
}

// Vuetify 4 left out Vuetify 3's type scale, such as `text-caption`: a class nothing styles leaves
// the text as its parent's, without a word.
test('every text class a template names is one the window styles', async ({ page }) => {
  await open(page, { status: [STATUS.stopped] })
  await expect(page.getByTestId('open-settings')).toBeVisible()
  // Every class a rule of the window's style sheets names, the theme's colours among them.
  const styled = await page.evaluate(() => {
    const names = new Set<string>()
    const walk = (rules: CSSRuleList) => {
      for (const rule of Array.from(rules)) {
        if (rule instanceof CSSStyleRule) {
          for (const found of rule.selectorText.matchAll(/\.(text-[\w-]+)/g)) {
            names.add(found[1] ?? '')
          }
        } else if ('cssRules' in rule) {
          walk((rule as CSSGroupingRule).cssRules)
        }
      }
    }
    for (const sheet of Array.from(document.styleSheets)) walk(sheet.cssRules)
    return [...names]
  })
  expect(styled).toContain('text-body-small')
  expect(styled).toContain('text-accent')
  const named = components(fileURLToPath(new URL('../../src', import.meta.url))).flatMap((path) =>
    [...readFileSync(path, 'utf8').matchAll(/\bclass="([^"]*)"/g)].flatMap((found) =>
      (found[1] ?? '')
        .split(/\s+/)
        .filter((name) => name.startsWith('text-'))
        .map((name) => ({ path, name })),
    ),
  )
  expect(named.length).toBeGreaterThan(0)
  expect(named.filter(({ name }) => !styled.includes(name))).toEqual([])
})
