import { expect, test, type Page } from './window'
import type { FakeScenario } from '../../src/adapter/fake'
import { formatBytes } from '../../src/format/bytes'
import {
  LANGUAGES,
  STATUS,
  count,
  open,
  pushStatus,
  reached,
  release,
  statusLine,
  tr,
} from './fake'

/**
 * Updates of ya-line in the Launcher window, in each language (`docs/update.md`): the notice of a
 * newer release, with Update, its progress and the window of the new version, or the release's page
 * alone where the AppImage cannot be replaced; the look the window makes as it opens while the
 * application does not run; and the updates in the General settings. And the notice of the Runtime
 * the Compatibility list recommends in place of the one in use (`docs/runtime.md`), named by its
 * revision, with Update and its progress.
 */

const newer = (fields: Record<string, string> = {}) =>
  statusLine({
    state: 'stopped',
    installed: 'yes',
    stamp: 'fresh',
    'application.version': '9.5.0',
    'runtime.state': 'ready',
    'runtime.version': '11.21',
    'ya-line.newest': '9.9.9',
    'ya-line.newer': 'yes',
    ...fields,
  })

/** The status of an application that runs on `ya-line4` while the list recommends `ya-line5`. */
const runtimeOffered = (fields: Record<string, string> = {}) =>
  statusLine({
    state: 'running',
    session: 'running',
    supervisor: 'running',
    installed: 'yes',
    stamp: 'fresh',
    'application.version': '9.5.0',
    'runtime.id': 'kron4ek-11.21-wow64-ya-line4',
    'runtime.source': 'managed',
    'runtime.state': 'ready',
    'runtime.version': '11.21',
    'runtime.update': 'kron4ek-11.21-wow64-ya-line5',
    'runtime.update.version': '11.21',
    'runtime.update.size': '97860312',
    ...fields,
  })

/** `ya-line update` as a build that looks reports it, with these values over those. */
function updateLine(fields: Record<string, string> = {}): string {
  const all: Record<string, string> = {
    address: 'https://releases.example/ya-line/releases',
    check: 'on',
    checked: '2026-12-19T09:00:00Z',
    outcome: 'received',
    reason: '',
    newest: '9.9.9',
    newer: 'yes',
    page: 'https://releases.example/ya-line/releases/tag/v9.9.9',
    'runs-as': 'plain',
    download: 'ya-line-x86_64.AppImage',
    size: '83886080',
    replaceable: 'yes',
    ...fields,
  }
  const pairs = Object.entries(all).map(([key, value]) => `${key}=${value === '' ? '""' : value}`)
  return `@@update ${pairs.join(' ')}`
}

const setting = (key: string, value: string, fallback: string) =>
  `@@config key=${key} value=${value} default=${fallback} set=${value === fallback ? 'no' : 'yes'} restart=no`

/** What General asks for, answered as a fresh install would, with these responses over those. */
function settings(responses: FakeScenario['responses'] = {}): FakeScenario {
  const plain = (key: string, value: string) => ({ lines: [setting(key, value, value)] })
  return {
    status: [STATUS.stopped],
    responses: {
      'config get general.language': plain('general.language', 'system'),
      'config get environment.default.locale': plain('environment.default.locale', 'system'),
      'config get general.start_on_login': plain('general.start_on_login', 'false'),
      'config get tray.bridge': plain('tray.bridge', 'true'),
      'config get compositor.rules': plain('compositor.rules', 'true'),
      'config get shadows.hide': plain('shadows.hide', 'true'),
      'config get resize.top': plain('resize.top', 'false'),
      'config get resize.bottom': plain('resize.bottom', 'true'),
      'config get resize.left': plain('resize.left', 'true'),
      'config get resize.right': plain('resize.right', 'true'),
      'config get compatibility.fetch': plain('compatibility.fetch', 'true'),
      'config get update.check': plain('update.check', 'true'),
      'config get update.variant': plain('update.variant', 'same'),
      update: { lines: [updateLine({ newer: 'no', newest: '0.1.0' })] },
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

for (const language of LANGUAGES) {
  const t = (key: string, params?: Record<string, string>) => tr(language.messages, key, params)

  test.describe(`in ${language.name}`, () => {
    test.use({ language })

    test('a newer release is said; Update shows its progress, then opens the new version', async ({
      page,
    }) => {
      await open(page, {
        status: [newer()],
        responses: {
          update: { lines: [updateLine()] },
          'update install': {
            script: [
              { out: '@@progress step=download done=0 total=83886080' },
              { out: '@@progress step=download done=41943040 total=83886080' },
              { hold: 'download' },
              { out: '@@progress step=verify done=83886080 total=83886080' },
              {
                out: '@@update installed=9.9.9 image=/home/someone/Applications/ya-line-x86_64.AppImage',
              },
            ],
          },
          'update relaunch': { lines: ['@@update relaunched=yes'] },
        },
      })
      await expect(page.getByTestId('update-text')).toHaveText(
        t('status.update.text', { version: '9.9.9' }),
      )
      const install = page.getByTestId('update-install')
      await expect(install).toContainText('83.9')
      await expect(page.getByTestId('update-manual')).toHaveCount(0)
      await install.click()
      await reached(page, 'download')
      await expect(install).toHaveText(t('status.update.installing'))
      await expect(page.getByTestId('progress')).toHaveAttribute('data-step', 'download')
      await expect(page.getByTestId('update-page')).toBeDisabled()
      // The update goes on, and shows, when the guide took the main view's place meanwhile.
      await openGeneral(page)
      await page.getByTestId('guide-again').click()
      await expect(page.getByTestId('update-notice')).toHaveCount(0)
      await page.getByTestId('guide-leave').click()
      await expect(page.getByTestId('progress')).toHaveAttribute('data-step', 'download')
      await expect(install).toBeDisabled()
      await release(page, 'download')
      await expect(page.getByTestId('update-installed')).toHaveText(
        t('status.update.installed', { version: '9.9.9' }),
      )
      await expect(page.getByTestId('update-error')).toHaveCount(0)
      await page.getByTestId('update-relaunch').click()
      await expect.poll(() => page.evaluate(() => window.__yaLineFake!.quits)).toBe(1)
      expect(await count(page, 'update relaunch')).toBe(1)
      expect(await count(page, 'update install')).toBe(1)

      // Nothing is said while this ya-line is the newest, or no look found a release.
      for (const value of ['no', '']) {
        await pushStatus(page, newer({ 'ya-line.newer': value }))
        await expect(page.getByTestId('update-notice')).toHaveCount(0)
      }
    })

    test('where the AppImage cannot be replaced, the notice says why and offers the page alone', async ({
      page,
    }) => {
      await open(page, {
        status: [newer()],
        responses: {
          update: { lines: [updateLine({ replaceable: 'unwritable', why: 'read-only' })] },
          'update open-page': {
            script: [
              { hold: 'open' },
              { out: '@@update opened=https://releases.example/ya-line/releases/tag/v9.9.9' },
            ],
          },
        },
      })
      await expect(page.getByTestId('update-manual')).toHaveText(
        t('status.update.manual.unwritable'),
      )
      await expect(page.getByTestId('update-install')).toHaveCount(0)
      const notes = page.getByTestId('update-page')
      await expect(notes).toHaveText(t('status.update.notes'))
      await notes.click()
      await reached(page, 'open')
      await expect(notes).toHaveText(t('status.update.opening'))
      await release(page, 'open')
      await expect(notes).toHaveText(t('status.update.notes'))
      expect(await count(page, 'update open-page')).toBe(1)
      expect(await count(page, 'update install')).toBe(0)
    })

    test('an update that fails says why, and the version that runs stays', async ({ page }) => {
      await open(page, {
        status: [newer()],
        responses: {
          update: { lines: [updateLine()] },
          'update install': {
            lines: [
              '@@error code=update/probe-failed message="The new version did not start on this computer, so it was not put in place." reason="fuse: device not found"',
            ],
            exitCode: 1,
          },
        },
      })
      await page.getByTestId('update-install').click()
      const error = page.getByTestId('update-error')
      await expect(error).toHaveAttribute('data-code', 'update/probe-failed')
      await expect(error.getByTestId('error-message')).toHaveText(
        t('error.codes.update/probe-failed.message'),
      )
      await expect(error.getByTestId('error-reason')).toContainText('fuse: device not found')
      await expect(page.getByTestId('update-installed')).toHaveCount(0)
      await expect(page.getByTestId('update-install')).toBeEnabled()
      // Why it failed still shows when the guide took the main view's place meanwhile.
      await openGeneral(page)
      await page.getByTestId('guide-again').click()
      await expect(page.getByTestId('update-notice')).toHaveCount(0)
      await page.getByTestId('guide-leave').click()
      await expect(page.getByTestId('update-install')).toBeEnabled()
      await expect(error).toHaveAttribute('data-code', 'update/probe-failed')
    })

    test('the recommended Runtime is said by its revision; Update installs it with its progress', async ({
      page,
    }) => {
      await open(page, {
        status: [runtimeOffered()],
        responses: {
          'runtime update': {
            script: [
              { out: '@@progress step=download done=48930156 total=97860312' },
              { hold: 'update' },
              { out: '@@progress step=unpack done=0 total=0' },
              {
                out: '@@runtime id=kron4ek-11.21-wow64-ya-line5 source=managed installed=yes selected=yes recommended=yes version=11.21',
              },
            ],
          },
          'runtime list': { lines: [] },
        },
      })
      // ya-line4 and ya-line5 are both Wine 11.21: the revision tells them apart.
      const runtime = t('status.summary.wineRevision', { version: '11.21', revision: 'ya-line5' })
      await expect(page.getByTestId('runtime-update-text')).toHaveText(
        t('status.runtimeUpdate.text', { runtime }),
      )
      const update = page.getByTestId('runtime-update-install')
      await expect(update).toHaveText(
        t('status.runtimeUpdate.update', { size: formatBytes(97860312, language.locale) }),
      )
      await expect(page.getByTestId('runtime-note')).toHaveCount(0)
      // Nothing is downloaded until Update is pressed.
      expect(await count(page, 'runtime update')).toBe(0)
      await update.click()
      await reached(page, 'update')
      await expect(page.getByTestId('progress')).toHaveAttribute('data-done', '48930156')
      await expect(update).toBeDisabled()
      await release(page, 'update')
      await expect(page.getByTestId('progress')).toHaveCount(0)
      expect(await count(page, 'runtime update')).toBe(1)
      // Made while the application runs: it takes the Runtime as it starts again.
      await expect(page.getByTestId('restart-notice')).toBeVisible()
      // Once the status offers no update, the notice goes.
      await pushStatus(
        page,
        runtimeOffered({
          'runtime.update': '',
          'runtime.update.version': '',
          'runtime.update.size': '',
        }),
      )
      await expect(page.getByTestId('runtime-update-notice')).toHaveCount(0)
    })

    test('a recommended Runtime kept already is updated to without a download', async ({
      page,
    }) => {
      await open(page, { status: [runtimeOffered({ 'runtime.update.size': '0' })] })
      await expect(page.getByTestId('runtime-update-install')).toHaveText(
        t('status.runtimeUpdate.updateKept'),
      )
    })

    test('a Runtime update that fails says why, and Update can be pressed again', async ({
      page,
    }) => {
      await open(page, {
        status: [runtimeOffered()],
        responses: {
          'runtime use /opt/no-wine': {
            lines: [
              '@@error code=runtime/not-found message="There is no such Runtime." reason="there is no Wine at /opt/no-wine"',
            ],
            exitCode: 1,
          },
          'runtime update': {
            lines: [
              '@@error code=runtime/download-failed message="The Runtime could not be downloaded." reason="connection refused"',
            ],
            exitCode: 1,
          },
        },
      })
      // A Wine the settings could not select says so there, and nothing beside Update.
      await page.getByTestId('open-settings').click()
      await page.getByTestId('tab-runtime').click()
      await page.getByTestId('runtime-path').locator('input').fill('/opt/no-wine')
      await page.getByTestId('runtime-path-use').click()
      await expect(page.getByTestId('runtime-failure')).toHaveText(
        t('error.codes.runtime/not-found.message'),
      )
      await page.getByTestId('settings-close').click()
      await expect(page.getByTestId('runtime-update-install')).toBeEnabled()
      await expect(page.getByTestId('runtime-update-error')).toHaveCount(0)
      await page.getByTestId('runtime-update-install').click()
      await expect(page.getByTestId('runtime-update-error')).toHaveText(
        t('error.codes.runtime/download-failed.message'),
      )
      await expect(page.getByTestId('runtime-update-install')).toBeEnabled()
      await expect(page.getByTestId('runtime-update-notice')).toBeVisible()
    })

    test('the window looks for a newer release as it opens while the application does not run', async ({
      page,
    }) => {
      await open(page, { status: [STATUS.stopped] })
      await expect.poll(() => count(page, 'update check --opening')).toBe(1)
      // Once a window: a later status asks for no other look.
      await pushStatus(page, STATUS.notInstalled)
      await expect(page.getByTestId('status-state')).toHaveText(t('status.state.not-installed'))
      expect(await count(page, 'update check --opening')).toBe(1)
    })

    test('the window makes no look as it opens while the application runs', async ({ page }) => {
      await open(page, { status: [STATUS.running] })
      await expect(page.getByTestId('status-state')).toHaveText(t('status.state.running'))
      expect(await count(page, 'update check --opening')).toBe(0)
    })

    test('General switches the looks, chooses the AppImage an update downloads and checks now', async ({
      page,
    }) => {
      await open(
        page,
        settings({
          'config set update.check false': {
            lines: [setting('update.check', 'false', 'true')],
          },
          'config set update.variant full': {
            lines: [setting('update.variant', 'full', 'same')],
          },
          'update check': {
            script: [{ hold: 'check' }, { out: updateLine() }],
          },
        }),
      )
      await openGeneral(page)
      const area = page.getByTestId('update')
      await expect(area.getByTestId('setting-update').locator('.v-messages')).toHaveText(
        t('settings.general.updateHint'),
      )
      const toggle = page.getByTestId('setting-update').locator('input')
      await expect(toggle).toBeChecked()
      await toggle.click()
      await expect.poll(() => count(page, 'config set update.check false')).toBe(1)
      await expect(toggle).not.toBeChecked()

      await page.getByTestId('setting-update-variant').click()
      await page
        .getByRole('option', { name: t('settings.general.updateVariants.full'), exact: true })
        .click()
      await expect.poll(() => count(page, 'config set update.variant full')).toBe(1)

      // A look asked for is made whatever the switch says.
      const check = page.getByTestId('update-check')
      await check.click()
      await reached(page, 'check')
      await expect(check).toHaveText(t('settings.general.updateChecking'))
      await release(page, 'check')
      await expect(page.getByTestId('update-outcome')).toHaveText(
        t('settings.general.updateOutcome.newer', { version: '9.9.9' }),
      )
    })

    test('a build that looks on no release page says so and General offers nothing to switch', async ({
      page,
    }) => {
      await open(
        page,
        settings({ update: { lines: [updateLine({ check: 'unavailable', address: '' })] } }),
      )
      await openGeneral(page)
      await expect(page.getByTestId('setting-update').locator('.v-messages')).toHaveText(
        t('settings.general.updateUnavailable'),
      )
      await expect(page.getByTestId('setting-update').locator('input')).toBeDisabled()
      await expect(page.getByTestId('update-check')).toBeDisabled()
    })
  })
}
