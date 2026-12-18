import { expect, test, type Page } from '@playwright/test'
import {
  LANGUAGES,
  STATUS,
  history,
  open,
  pushStatus,
  reached,
  release,
  statusLine,
  tr,
} from './fake'

/**
 * A Supervisor of another version of ya-line looks after the running application, as after the
 * AppImage was replaced while it ran (docs/appimage.md): the window says so and offers a restart,
 * which leaves the application running. In each language.
 */

const OTHER_VERSION = '0.0.9+000000000000'

const running = (fields: Record<string, string>) =>
  statusLine({
    state: 'running',
    installed: 'yes',
    session: 'running',
    supervisor: 'running',
    processes: '6',
    'windows.main': '1',
    stamp: 'fresh',
    'application.version': '1.0.0',
    'runtime.state': 'ready',
    'runtime.version': '11.21',
    ...fields,
  })

const OTHER = running({ 'supervisor.version': OTHER_VERSION, 'supervisor.current': 'no' })
const RESTARTED = '@@supervisor environment=default previous=0.0.9+000000000000 state=restarted'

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

for (const language of LANGUAGES) {
  const t = (key: string, params?: Record<string, string>) => tr(language.messages, key, params)

  test.describe(`in ${language.name}`, () => {
    test.use({ locale: language.locale })

    test('another version of the Supervisor is named, and a restart replaces it while the application runs', async ({
      page,
    }) => {
      await open(page, {
        status: [OTHER],
        responses: {
          'restart-supervisor': {
            script: [{ hold: 'restart' }, { status: STATUS.running }, { out: RESTARTED }],
          },
        },
      })
      const notice = page.getByTestId('supervisor-other')
      await expect(page.getByTestId('supervisor-other-text')).toHaveText(
        t('supervisor.other', { version: OTHER_VERSION }),
      )
      const restart = page.getByTestId('supervisor-restart')
      await expect(restart).toHaveText(t('action.restart'))
      await expect(restart).toBeEnabled()

      await restart.click()
      await reached(page, 'restart')
      await expect(restart).toBeDisabled()
      await expect(restart).toHaveAttribute('aria-busy', 'true')
      await expectWhy(page, 'supervisor-restart-area', t('action.why.wait'))
      // Nothing else touches the application while its Supervisor is replaced.
      await expect(page.getByTestId('action-primary')).toBeDisabled()
      await expect(page.getByTestId('action-stop')).toBeDisabled()
      await release(page, 'restart')
      await expect(notice).toHaveCount(0)
      await expect(page.getByTestId('status-state')).toHaveText(t('status.state.running'))
      await expect(page.getByTestId('action-primary')).toBeEnabled()
      expect((await history(page)).filter((c) => c === 'restart-supervisor')).toHaveLength(1)
      expect(await history(page)).not.toContain('stop')
    })

    test('a Supervisor too old to name its version is still another version', async ({ page }) => {
      await open(page, { status: [running({ 'supervisor.current': 'no' })] })
      await expect(page.getByTestId('supervisor-other-text')).toHaveText(
        t('supervisor.otherUnnamed'),
      )
    })

    test('nothing is said while the Supervisor is of this version, cannot be told, or none runs', async ({
      page,
    }) => {
      await open(page, { status: [STATUS.running] })
      await expect(page.getByTestId('status-state')).toHaveText(t('status.state.running'))
      await expect(page.getByTestId('supervisor-other')).toHaveCount(0)
      await pushStatus(page, running({ 'supervisor.current': 'unknown' }))
      await expect(page.getByTestId('supervisor-other')).toHaveCount(0)
      await pushStatus(page, STATUS.stopped)
      await expect(page.getByTestId('status-state')).toHaveText(t('status.state.stopped'))
      await expect(page.getByTestId('supervisor-other')).toHaveCount(0)
      await pushStatus(page, OTHER)
      await expect(page.getByTestId('supervisor-other')).toBeVisible()
    })

    test('while another action is under way, the restart waits and says why', async ({ page }) => {
      await open(page, {
        status: [OTHER],
        responses: { stop: { script: [{ hold: 'stop' }, { status: STATUS.stopped }] } },
      })
      await page.getByTestId('action-stop').click()
      await reached(page, 'stop')
      await expect(page.getByTestId('supervisor-restart')).toBeDisabled()
      await expectWhy(page, 'supervisor-restart-area', t('action.why.wait'))
      await release(page, 'stop')
      await expect(page.getByTestId('supervisor-other')).toHaveCount(0)
    })

    test('a restart that fails says why and can be tried again', async ({ page }) => {
      await open(page, {
        status: [OTHER],
        responses: {
          'restart-supervisor': {
            lines: [
              '@@error code=session/supervisor-failed message="x" reason="the new Supervisor did not answer"',
            ],
            exitCode: 1,
          },
        },
      })
      await page.getByTestId('supervisor-restart').click()
      const failure = page.getByTestId('action-error')
      await expect(failure).toHaveAttribute('data-activity', 'restart')
      await expect(failure.getByTestId('error-message')).toHaveText(
        t('error.codes.session/supervisor-failed.message'),
      )
      await expect(page.getByTestId('supervisor-restart')).toBeEnabled()
      await failure.getByTestId('retry').click()
      await expect
        .poll(async () => (await history(page)).filter((c) => c === 'restart-supervisor').length)
        .toBe(2)
    })
  })
}
