import { expect, test, type Page } from '@playwright/test'
import { LANGUAGES, count, history, noticeLine, open, pushStatus, statusLine, tr } from './fake'

/**
 * The first-run notice (docs/notice.md), in each language: it comes before Install and Start can
 * be pressed while the status says it is not acknowledged, one acknowledgement through ya-line lets
 * them, and a window opened again follows the status and does not show it; a Wipe that removed the
 * settings brings it back.
 */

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

/** The sentences of a text, in any of the three languages. */
function sentences(text: string): string[] {
  return text
    .split(/(?<=[.。])\s*/)
    .map((sentence) => sentence.trim())
    .filter(Boolean)
}

const TERMS_PAGE: Record<string, string> = {
  en: 'https://terms.line.me/line_terms?lang=en',
  ja: 'https://terms.line.me/line_terms?lang=ja',
  'zh-TW': 'https://terms.line.me/line_terms?lang=zh-Hant',
}

const INSTALLED = {
  installed: 'yes',
  stamp: 'fresh',
  'application.version': '1.0.0',
  'application.compatibility': 'works',
  'runtime.state': 'ready',
  'runtime.version': '11.21',
}
const NOT_INSTALLED_UNACKNOWLEDGED = statusLine({ notice: 'no' })
const NOT_INSTALLED_ACKNOWLEDGED = statusLine({ notice: 'yes' })
const STOPPED = (notice: string) => statusLine({ state: 'stopped', ...INSTALLED, notice })
const RUNNING = (notice: string) =>
  statusLine({
    state: 'running',
    session: 'running',
    supervisor: 'running',
    'supervisor.current': 'yes',
    processes: '6',
    'windows.main': '1',
    ...INSTALLED,
    notice,
  })
const ACKNOWLEDGED = { lines: [noticeLine(true)] }

for (const language of LANGUAGES) {
  const t = (key: string, params?: Record<string, string>) => tr(language.messages, key, params)
  const code = language.locale.startsWith('ja')
    ? 'ja'
    : language.locale.startsWith('zh')
      ? 'zh-TW'
      : 'en'

  test.describe(`in ${language.name}`, () => {
    test.use({ locale: language.locale })

    test('on the first run the notice comes before Install, and once acknowledged it is not shown again', async ({
      page,
    }) => {
      await open(page, {
        status: [NOT_INSTALLED_UNACKNOWLEDGED],
        responses: { 'notice --acknowledge': ACKNOWLEDGED },
      })
      const notice = page.getByTestId('notice')
      await expect(notice).toBeVisible()
      await expect(notice).toContainText(t('notice.title'))
      await expect(page.getByTestId('notice-text')).toHaveText(t('notice.text'))
      // At most four short sentences, and one acknowledgement.
      const said = sentences(t('notice.text'))
      expect(said.length).toBeLessThanOrEqual(4)
      for (const sentence of said)
        expect(sentence.length).toBeLessThanOrEqual(code === 'en' ? 120 : 70)
      await expect(notice.getByRole('button')).toHaveCount(2)
      await expect(page.getByTestId('notice-acknowledge')).toHaveText(t('notice.acknowledge'))

      // Install is there, and waits for the notice.
      const install = page.getByTestId('action-primary')
      await expect(install).toHaveAttribute('data-action', 'install')
      await expect(install).toBeDisabled()
      await expectWhy(page, 'action-primary-area', t('action.why.notice'))

      // ya-line's answer lets Install at once; the status says so a moment later.
      await page.getByTestId('notice-acknowledge').click()
      await expect(notice).toHaveCount(0)
      await expect(install).toBeEnabled()
      expect(await count(page, 'notice --acknowledge')).toBe(1)
      await pushStatus(page, NOT_INSTALLED_ACKNOWLEDGED)
      await expect(notice).toHaveCount(0)
      await expect(install).toBeEnabled()

      // The window opened again follows the status, which says it is acknowledged: no notice, and
      // nothing asked of it.
      await open(page, { status: [NOT_INSTALLED_ACKNOWLEDGED] })
      await expect(page.getByTestId('action-primary')).toHaveAttribute('data-action', 'install')
      await expect(page.getByTestId('action-primary')).toBeEnabled()
      await expect(page.getByTestId('notice')).toHaveCount(0)
      expect(await count(page, 'notice --acknowledge')).toBe(0)
      const asked = await history(page)
      expect(asked.filter((command) => command === 'notice --acknowledge')).toHaveLength(1)
    })

    test('Start waits for the notice as Install does, Show and Stop do not, and Repair and Reinstall wait too', async ({
      page,
    }) => {
      await open(page, { status: [STOPPED('no')] })
      await expect(page.getByTestId('notice')).toBeVisible()
      await expect(page.getByTestId('action-primary')).toHaveAttribute('data-action', 'start')
      await expect(page.getByTestId('action-primary')).toBeDisabled()
      await expectWhy(page, 'action-primary-area', t('action.why.notice'))

      // A running application, as after a ya-line whose notice says something new: shown and
      // stopped as ever, with the notice above.
      await open(page, { status: [RUNNING('no')] })
      await expect(page.getByTestId('action-primary')).toHaveAttribute('data-action', 'show')
      await expect(page.getByTestId('action-primary')).toBeEnabled()
      await expect(page.getByTestId('action-stop')).toBeEnabled()
      await expect(page.getByTestId('notice')).toBeVisible()
      await page.getByTestId('open-settings').click()
      await page.getByTestId('tab-maintenance').click()
      for (const level of ['repair', 'reinstall']) {
        await expect(page.getByTestId(`reset-${level}-button`)).toBeDisabled()
        await expectWhy(page, `reset-${level}-area`, t('settings.maintenance.notice'))
      }
      await expect(page.getByTestId('reset-wipe-button')).toBeEnabled()
    })

    test('a Wipe that removed the settings, from anywhere, or an install refused for the notice, brings it back', async ({
      page,
    }) => {
      await open(page, { status: [STOPPED('yes')] })
      await expect(page.getByTestId('action-primary')).toHaveAttribute('data-action', 'start')
      await expect(page.getByTestId('action-primary')).toBeEnabled()
      await expect(page.getByTestId('notice')).toHaveCount(0)
      // What a Wipe leaves: first nothing installed, the settings still there; then those gone.
      await pushStatus(page, NOT_INSTALLED_ACKNOWLEDGED)
      await expect(page.getByTestId('notice')).toHaveCount(0)
      await pushStatus(page, NOT_INSTALLED_UNACKNOWLEDGED)
      await expect(page.getByTestId('notice')).toBeVisible()
      await expect(page.getByTestId('action-primary')).toBeDisabled()

      await open(page, {
        status: [NOT_INSTALLED_ACKNOWLEDGED],
        responses: {
          provision: {
            lines: [
              '@@error code=notice/unacknowledged message="The first-run notice has not been acknowledged yet, so nothing is installed." reason="the first-run notice above has not been acknowledged"',
            ],
            script: [{ status: NOT_INSTALLED_UNACKNOWLEDGED }],
            exitCode: 1,
          },
        },
      })
      await expect(page.getByTestId('action-primary')).toBeEnabled()
      await page.getByTestId('action-primary').click()
      await expect(page.getByTestId('notice')).toBeVisible()
      await expect(page.getByTestId('action-primary')).toBeDisabled()
      // The refusal is the notice's to explain: no failure beside it, and no Try again around it.
      await expect(page.getByTestId('action-error')).toHaveCount(0)
      await expect(page.getByTestId('retry')).toHaveCount(0)
    })

    test('an acknowledgement ya-line could not record says why, and can be tried again', async ({
      page,
    }) => {
      await open(page, {
        status: [NOT_INSTALLED_UNACKNOWLEDGED],
        responses: {
          'notice --acknowledge': [
            {
              lines: [
                '@@error code=config/unreadable message="The configuration file could not be read." reason="config.toml: expected a value"',
              ],
              exitCode: 1,
            },
            ACKNOWLEDGED,
          ],
        },
      })
      await page.getByTestId('notice-acknowledge').click()
      const failed = page.getByTestId('notice-acknowledge-failed')
      await expect(failed).toBeVisible()
      await expect(failed.getByTestId('error-message')).toHaveText(
        t('error.codes.config/unreadable.message'),
      )
      await expect(page.getByTestId('action-primary')).toBeDisabled()
      await page.getByTestId('notice-acknowledge').click()
      await expect(page.getByTestId('notice')).toHaveCount(0)
      await expect(page.getByTestId('action-primary')).toBeEnabled()
    })

    test("the terms open through ya-line in the window's language, and a failure names their page", async ({
      page,
    }) => {
      const asked = `notice --open-terms ${code}`
      await open(page, {
        status: [NOT_INSTALLED_UNACKNOWLEDGED],
        responses: {
          [asked]: [
            { lines: [`${noticeLine(false)} opened=${TERMS_PAGE[code]}`] },
            {
              lines: [
                `@@error code=notice/open-failed message="The terms of use could not be opened." reason="xdg-open is not installed; the terms are at ${TERMS_PAGE[code]}"`,
              ],
              exitCode: 1,
            },
          ],
        },
      })
      await expect(page.getByTestId('notice-terms')).toHaveText(t('notice.terms'))
      await page.getByTestId('notice-terms').click()
      await expect.poll(() => count(page, asked)).toBe(1)
      await expect(page.getByTestId('notice-terms-failed')).toHaveCount(0)
      // Opening them is no acknowledgement.
      await expect(page.getByTestId('notice')).toBeVisible()

      await page.getByTestId('notice-terms').click()
      const failed = page.getByTestId('notice-terms-failed')
      await expect(failed).toBeVisible()
      await expect(failed.getByTestId('error-message')).toHaveText(
        t('error.codes.notice/open-failed.message'),
      )
      await expect(failed.getByTestId('error-reason')).toContainText(TERMS_PAGE[code]!)
    })
  })
}
