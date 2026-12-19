import { expect, test, type Page } from '@playwright/test'
import type { FakeResponse, FakeScenario } from '../../src/adapter/fake'
import {
  LANGUAGES,
  STATUS,
  compatibilityLine,
  count,
  open,
  pushStatus,
  reached,
  release,
  statusLine,
  tr,
} from './fake'

/**
 * The Compatibility list in the Launcher window, in each language: what the list says of the
 * installed version in the status summary, its advice while that version is known not to work, and
 * the list in the General settings, with the switch for its daily fetch and Check now.
 */

const installed = (fields: Record<string, string>) =>
  statusLine({
    state: 'stopped',
    installed: 'yes',
    stamp: 'fresh',
    'application.version': '9.5.0',
    'runtime.state': 'ready',
    'runtime.version': '11.21',
    ...fields,
  })

const fetchSetting = (value: string): string =>
  `@@config key=compatibility.fetch value=${value} default=true set=${value === 'true' ? 'no' : 'yes'} restart=no`

/** What General asks for besides the Compatibility list, answered as a fresh install would. */
function settings(responses: FakeScenario['responses'] = {}): FakeScenario {
  return {
    status: [STATUS.stopped],
    responses: {
      'config get general.language': {
        lines: ['@@config key=general.language value=system default=system set=no restart=no'],
      },
      'config get environment.default.locale': {
        lines: [
          '@@config key=environment.default.locale value=system default=system set=no restart=yes',
        ],
      },
      'config get general.start_on_login': {
        lines: ['@@config key=general.start_on_login value=false default=false set=no restart=no'],
      },
      'config get tray.bridge': {
        lines: ['@@config key=tray.bridge value=true default=true set=no restart=no'],
      },
      'config get compositor.rules': {
        lines: ['@@config key=compositor.rules value=true default=true set=no restart=no'],
      },
      'config get shadows.hide': {
        lines: ['@@config key=shadows.hide value=true default=true set=no restart=no'],
      },
      'config get resize.top': {
        lines: ['@@config key=resize.top value=false default=false set=no restart=no'],
      },
      'config get resize.bottom': {
        lines: ['@@config key=resize.bottom value=true default=true set=no restart=no'],
      },
      'config get resize.left': {
        lines: ['@@config key=resize.left value=true default=true set=no restart=no'],
      },
      'config get resize.right': {
        lines: ['@@config key=resize.right value=true default=true set=no restart=no'],
      },
      'config get compatibility.fetch': { lines: [fetchSetting('true')] },
      compatibility: { lines: [compatibilityLine()] },
      paths: { lines: [] },
      ...responses,
    },
  }
}

async function openGeneral(page: Page): Promise<void> {
  await page.getByTestId('open-settings').click()
  await expect(page.getByTestId('settings')).toBeVisible()
  await expect(page.getByTestId('panel-general')).toBeVisible()
}

/** Points at a disabled control and expects the tooltip that says why it is disabled. */
async function expectWhy(page: Page, area: string, text: string): Promise<void> {
  await page.mouse.move(0, 0)
  const activator = page.getByTestId(area)
  await activator.hover()
  await expect(activator).toHaveAttribute('aria-describedby', /.+/)
  const id = await activator.getAttribute('aria-describedby')
  const tooltip = page.locator(`[id="${id}"]`)
  await expect(tooltip).toBeVisible()
  await expect(tooltip).toHaveText(text)
}

/** A date as the window writes it in its language `code`, by the page's own formatter. */
async function dateInPage(page: Page, code: string, iso: string): Promise<string> {
  return page.evaluate(
    ([locale, when]) =>
      new Intl.DateTimeFormat(locale, { dateStyle: 'long', timeZone: 'UTC' }).format(
        new Date(when),
      ),
    [code, iso],
  )
}

const switchOf = (page: Page) => page.getByTestId('setting-compatibility').locator('input')
const messagesOf = (page: Page) => page.getByTestId('setting-compatibility').locator('.v-messages')

for (const language of LANGUAGES) {
  const t = (key: string, params?: Record<string, string>) => tr(language.messages, key, params)
  /** The window's own name for this language, as its translations use it. */
  const code = language.locale.startsWith('ja')
    ? 'ja'
    : language.locale.startsWith('zh')
      ? 'zh-TW'
      : 'en'

  test.describe(`in ${language.name}`, () => {
    test.use({ locale: language.locale })

    test('the summary says what the list says of the installed version, and unknown otherwise', async ({
      page,
    }) => {
      await open(page, { status: [installed({ 'application.compatibility': 'works' })] })
      const cell = page.getByTestId('application-compatibility')
      await expect(cell).toHaveText(t('status.compatibility.works'))
      await expect(cell).toHaveAttribute('data-known', 'yes')
      for (const value of ['broken', 'untested']) {
        await pushStatus(page, installed({ 'application.compatibility': value }))
        await expect(cell).toHaveText(t(`status.compatibility.${value}`))
        await expect(cell).toHaveAttribute('data-known', 'yes')
      }
      // Untested is untested, never works; what ya-line cannot tell, or a word it does not know, is
      // unknown.
      for (const value of ['unknown', '', 'from-the-future']) {
        await pushStatus(page, installed({ 'application.compatibility': value }))
        await expect(cell).toHaveText(t('status.summary.unknown'))
        await expect(cell).toHaveAttribute('data-known', 'no')
      }
      await pushStatus(page, STATUS.notInstalled)
      await expect(cell).toHaveText(t('status.summary.notInstalled'))
      await expect(cell).toHaveAttribute('data-known', 'yes')
    })

    test('a version known not to work is said so, with the advice the list gives', async ({
      page,
    }) => {
      await open(page, { status: [installed({ 'application.compatibility': 'broken' })] })
      const advisory = page.getByTestId('compatibility-advisory')
      await expect(page.getByTestId('compatibility-broken')).toHaveText(t('status.broken'))
      // Without advice, the alert says only that it does not work.
      await expect(page.getByTestId('compatibility-advice')).toHaveCount(0)
      for (const advice of ['update-ya-line', 'switch-runtime', 'wait']) {
        await pushStatus(
          page,
          installed({ 'application.compatibility': 'broken', 'application.advisory': advice }),
        )
        await expect(advisory).toHaveAttribute('data-advisory', advice)
        await expect(page.getByTestId('compatibility-advice')).toHaveText(
          t(`status.advisory.${advice}`),
        )
      }
      // No alert while the version works, is untested, or its status is not known.
      for (const value of ['works', 'untested', 'unknown']) {
        await pushStatus(
          page,
          installed({ 'application.compatibility': value, 'application.advisory': 'wait' }),
        )
        await expect(page.getByTestId('application-compatibility')).toHaveAttribute(
          'data-value',
          value,
        )
        await expect(advisory).toHaveCount(0)
      }
    })

    test('General switches the daily fetch through ya-line config set and names the list in use', async ({
      page,
    }) => {
      await open(
        page,
        settings({
          'config set compatibility.fetch false': { lines: [fetchSetting('false')] },
          'config set compatibility.fetch true': { lines: [fetchSetting('true')] },
        }),
      )
      await openGeneral(page)
      await expect(page.getByTestId('setting-compatibility')).toContainText(
        t('settings.general.compatibility'),
      )
      await expect(messagesOf(page)).toHaveText(t('settings.general.compatibilityHint'))
      await expect(page.getByTestId('compatibility-published')).toHaveText(
        t('settings.general.compatibilityInUse', {
          date: await dateInPage(page, code, '2026-12-16T00:00:00Z'),
        }),
      )
      await expect(switchOf(page)).toBeChecked()
      await switchOf(page).click()
      await expect(switchOf(page)).not.toBeChecked()
      expect(await count(page, 'config set compatibility.fetch false')).toBe(1)
      // Off, Check now waits and says why.
      await expect(page.getByTestId('compatibility-check')).toBeDisabled()
      await expectWhy(page, 'compatibility-check-area', t('settings.general.compatibilityOff'))
      await switchOf(page).click()
      await expect(switchOf(page)).toBeChecked()
      expect(await count(page, 'config set compatibility.fetch true')).toBe(1)
      await expect(page.getByTestId('compatibility-check')).toBeEnabled()
    })

    test('Check now fetches the list and says what came of it', async ({ page }) => {
      const outcomes: FakeResponse[] = [
        {
          script: [
            { hold: 'fetch' },
            {
              out: compatibilityLine({
                source: 'fetched',
                published: '2026-12-20T12:00:00Z',
                outcome: 'updated',
              }),
            },
          ],
        },
        {
          lines: [
            compatibilityLine({
              source: 'fetched',
              published: '2026-12-20T12:00:00Z',
              outcome: 'not-newer',
              reason: 'not later',
            }),
          ],
        },
        {
          lines: [
            compatibilityLine({
              source: 'fetched',
              published: '2026-12-20T12:00:00Z',
              outcome: 'unusable',
              reason: 'its schema, 2, is not one this ya-line understands (1)',
            }),
          ],
        },
        {
          lines: [
            compatibilityLine({
              source: 'fetched',
              published: '2026-12-20T12:00:00Z',
              outcome: 'failed',
              reason: 'the server answered 503',
            }),
            '@@error code=compatibility/fetch-failed message="The Compatibility list could not be fetched." reason="the server answered 503"',
          ],
          exitCode: 1,
        },
      ]
      await open(page, settings({ 'compatibility fetch': outcomes }))
      await openGeneral(page)
      const check = page.getByTestId('compatibility-check')
      await expect(check).toHaveText(t('settings.general.compatibilityCheck'))
      await check.click()
      await reached(page, 'fetch')
      await expect(check).toHaveText(t('settings.general.compatibilityChecking'))
      await expect(check).toBeDisabled()
      await release(page, 'fetch')
      await expect(page.getByTestId('compatibility-outcome')).toHaveText(
        t('settings.general.compatibilityOutcome.updated'),
      )
      await expect(page.getByTestId('compatibility-published')).toHaveText(
        t('settings.general.compatibilityInUse', {
          date: await dateInPage(page, code, '2026-12-20T12:00:00Z'),
        }),
      )
      for (const outcome of ['not-newer', 'unusable']) {
        await check.click()
        await expect(page.getByTestId('compatibility-outcome')).toHaveText(
          t(`settings.general.compatibilityOutcome.${outcome}`),
        )
        await expect(page.getByTestId('compatibility-error')).toHaveCount(0)
      }
      // A fetch that received no list fails with its code, whose message the window shows.
      await check.click()
      await expect(page.getByTestId('compatibility-error')).toHaveText(
        t('error.codes.compatibility/fetch-failed.message'),
      )
      await expect(page.getByTestId('compatibility-outcome')).toHaveCount(0)
      expect(await count(page, 'compatibility fetch')).toBe(4)
    })

    test('a build that fetches no list says so, and neither control can be used', async ({
      page,
    }) => {
      await open(
        page,
        settings({
          compatibility: { lines: [compatibilityLine({ address: '', fetch: 'unavailable' })] },
        }),
      )
      await openGeneral(page)
      await expect(page.getByTestId('compatibility-published')).toHaveText(
        t('settings.general.compatibilityInUse', {
          date: await dateInPage(page, code, '2026-12-16T00:00:00Z'),
        }),
      )
      await expect(page.getByTestId('setting-compatibility').locator('input')).toBeDisabled()
      await expect(page.getByTestId('compatibility-check')).toBeDisabled()
      await expectWhy(
        page,
        'compatibility-check-area',
        t('settings.general.compatibilityUnavailable'),
      )
      await expectWhy(
        page,
        'setting-compatibility-area',
        t('settings.general.compatibilityUnavailable'),
      )
      expect(await count(page, 'compatibility fetch')).toBe(0)
    })

    test('while the list is read, Check now waits and says so', async ({ page }) => {
      await open(
        page,
        settings({
          compatibility: { script: [{ hold: 'read' }, { out: compatibilityLine() }] },
        }),
      )
      await openGeneral(page)
      await reached(page, 'read')
      await expect(page.getByTestId('compatibility-published')).toHaveText(t('settings.loading'))
      await expect(page.getByTestId('compatibility-check')).toBeDisabled()
      await expectWhy(page, 'compatibility-check-area', t('settings.loading'))
      await release(page, 'read')
      await expect(page.getByTestId('compatibility-check')).toBeEnabled()
    })
  })
}
