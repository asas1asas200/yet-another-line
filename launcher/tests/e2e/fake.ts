import type { Page } from '@playwright/test'
import type { FakeAdapter, FakeScenario } from '../../src/adapter/fake'

declare global {
  interface Window {
    __yalFakeScenario?: FakeScenario
    __yalFake?: FakeAdapter
  }
}

/** Loads the window with the fake adapter set up for this scenario. */
export async function open(page: Page, scenario: FakeScenario): Promise<void> {
  await page.addInitScript((s) => {
    window.__yalFakeScenario = s
  }, scenario)
  await page.goto('/')
}

export async function pushStatus(page: Page, line: string): Promise<void> {
  await page.waitForFunction(() => (window.__yalFake?.statusSubscribers ?? 0) > 0)
  await page.evaluate((l) => window.__yalFake!.pushStatus(l), line)
}

export async function endStatus(page: Page): Promise<void> {
  await page.evaluate(() => window.__yalFake!.endStatus())
}

export const NOT_INSTALLED =
  '@@status environment=default state=not-installed installed=no session=stopped'
