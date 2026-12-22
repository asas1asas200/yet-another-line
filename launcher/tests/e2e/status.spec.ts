import { expect, test } from './window'
import { STATUS_HOLD } from '../../src/adapter/fake'
import {
  LANGUAGES,
  NOT_INSTALLED,
  STATUS,
  endStatus,
  open,
  pushStatus,
  reached,
  release,
  statusLine,
  tr,
} from './fake'

const UNREADABLE =
  '@@error code=config/unreadable message="The configuration file could not be read." reason="/home/u/.config/ya-line/config.toml: expected a table"'

test.describe('in English', () => {
  test.use({ locale: 'en-US' })

  test('says it is loading until the status arrives, then shows it', async ({ page }) => {
    await open(page, {})
    await expect(page.getByTestId('status-loading')).toContainText('Checking')
    await expect(page.getByTestId('status-state')).toHaveCount(0)
    await pushStatus(page, NOT_INSTALLED)
    await expect(page.getByTestId('status-loading')).toHaveCount(0)
    const state = page.getByTestId('status-state')
    await expect(state).toHaveAttribute('data-state', 'not-installed')
    await expect(state).toHaveText('Not installed')
  })

  test('follows the stream as the state changes', async ({ page }) => {
    await open(page, { status: [NOT_INSTALLED] })
    await expect(page.getByTestId('status-state')).toHaveText('Not installed')
    await pushStatus(page, '@@status state=running installed=yes session=running')
    await expect(page.getByTestId('status-state')).toHaveText('Running')
  })

  test('a failure in the status stream shows its translated message and code, not a raw line', async ({
    page,
  }) => {
    await open(page, {
      status: [
        '@@error code=paths/relative-root message="YA_LINE_ROOT is set to a relative path." reason=YA_LINE_ROOT=rel',
      ],
    })
    await expect(page.getByTestId('status-error')).toHaveAttribute(
      'data-code',
      'paths/relative-root',
    )
    await expect(page.getByTestId('error-message')).toHaveText(
      'YA_LINE_ROOT is set to a relative path.',
    )
    await expect(page.getByTestId('error-code')).toHaveText('Error code: paths/relative-root')
    await expect(page.getByTestId('error-reason')).toHaveText('Details: YA_LINE_ROOT=rel')
    await expect(page.getByText('@@error')).toHaveCount(0)
  })

  test('a failure of a command the window runs is shown too', async ({ page }) => {
    await open(page, {
      status: [NOT_INSTALLED],
      responses: { 'config get general.language': { lines: [UNREADABLE], exitCode: 1 } },
    })
    const failure = page.getByTestId('command-error')
    await expect(failure).toHaveAttribute('data-code', 'config/unreadable')
    await expect(failure.getByTestId('error-message')).toHaveText(
      'The configuration file could not be read.',
    )
    await expect(failure.getByTestId('error-remedy')).toContainText('named in the details')
    // The status is still shown beside the failure.
    await expect(page.getByTestId('status-state')).toHaveText('Not installed')
  })

  test('a code this window does not know falls back to the message ya-line sent', async ({
    page,
  }) => {
    await open(page, {
      status: ['@@error code=future/thing message="Something new went wrong."'],
    })
    await expect(page.getByTestId('error-message')).toHaveText('Something new went wrong.')
    await expect(page.getByTestId('error-code')).toHaveText('Error code: future/thing')
  })

  test('a state this window does not know is shown as unknown', async ({ page }) => {
    await open(page, { status: ['@@status state=from-the-future'] })
    await expect(page.getByTestId('status-state')).toHaveText('Unknown')
  })

  test('a status stream that ends turns the state to unknown, then follows again', async ({
    page,
  }) => {
    await open(page, { status: ['@@status state=running installed=yes session=running'] })
    await expect(page.getByTestId('status-state')).toHaveText('Running')
    await endStatus(page)
    await expect(page.getByTestId('status-state')).toHaveText('Unknown')
    await expect(page.getByTestId('status-lost')).toBeVisible()
    // The window subscribes again by itself, and the truth comes back.
    await reached(page, STATUS_HOLD)
    await release(page, STATUS_HOLD)
    await expect(page.getByTestId('status-state')).toHaveText('Running')
    await expect(page.getByTestId('status-lost')).toHaveCount(0)
  })

  test('nothing is shown in another language while the setting is on its way', async ({ page }) => {
    await open(page, {
      status: [NOT_INSTALLED],
      responses: {
        'config get general.language': {
          script: [
            { hold: 'setting' },
            { out: '@@config key=general.language value=ja default=system set=yes restart=no' },
          ],
        },
      },
    })
    await reached(page, 'setting')
    await expect(page.getByTestId('status-loading')).toBeVisible()
    await expect(page.getByTestId('status-state')).toHaveCount(0)
    await release(page, 'setting')
    await expect(page.getByTestId('status-state')).toHaveText('未インストール')
  })
})

test.describe('in Japanese', () => {
  test.use({ locale: 'ja-JP' })

  test('follows the system language', async ({ page }) => {
    await open(page, { status: [NOT_INSTALLED] })
    await expect(page.getByTestId('status-state')).toHaveText('未インストール')
  })

  test('translates failures', async ({ page }) => {
    await open(page, {
      status: [NOT_INSTALLED],
      responses: { 'config get general.language': { lines: [UNREADABLE], exitCode: 1 } },
    })
    await expect(page.getByTestId('error-message')).toHaveText(
      '設定ファイルを読み込めませんでした。',
    )
    await expect(page.getByTestId('error-code')).toHaveText('エラーコード：config/unreadable')
  })
})

test.describe('in Traditional Chinese', () => {
  test.use({ locale: 'zh-TW' })

  test('follows the system language', async ({ page }) => {
    await open(page, { status: [NOT_INSTALLED] })
    await expect(page.getByTestId('status-state')).toHaveText('尚未安裝')
  })

  test('loading and failures are translated', async ({ page }) => {
    await open(page, {})
    await expect(page.getByTestId('status-loading')).toHaveText('檢查中…')
    await pushStatus(
      page,
      '@@error code=paths/relative-root message="YA_LINE_ROOT is set to a relative path."',
    )
    await expect(page.getByTestId('error-message')).toHaveText('YA_LINE_ROOT 被設為相對路徑。')
  })
})

test.describe('the language setting', () => {
  test.use({ locale: 'en-US' })

  test('overrides the system language', async ({ page }) => {
    await open(page, {
      status: [NOT_INSTALLED],
      responses: {
        'config get general.language': {
          lines: ['@@config key=general.language value=ja default=system set=yes restart=no'],
        },
      },
    })
    await expect(page.getByTestId('status-state')).toHaveText('未インストール')
  })

  test('system keeps the system language', async ({ page }) => {
    await open(page, {
      status: [NOT_INSTALLED],
      responses: {
        'config get general.language': {
          lines: ['@@config key=general.language value=system default=system set=no restart=no'],
        },
      },
    })
    await expect(page.getByTestId('status-state')).toHaveText('Not installed')
  })
})

test.describe('without the ya-line command', () => {
  test.use({ locale: 'en-US' })

  test('the window says so instead of loading forever', async ({ page }) => {
    await open(page, { unavailable: true })
    await expect(page.getByTestId('status-unavailable')).toHaveText(
      'The ya-line command could not be started.',
    )
    await expect(page.getByTestId('status-loading')).toHaveCount(0)
  })
})

for (const lang of LANGUAGES) {
  const t = (key: string) => tr(lang.messages, key)

  test.describe(`the Unread indicator in ${lang.name}`, () => {
    test.use({ language: lang })

    test('says yes or no as ya-line reports it, and anything else as unknown, never as no', async ({
      page,
    }) => {
      const running = (unread: string) =>
        statusLine({ state: 'running', installed: 'yes', session: 'running', unread })
      await open(page, { status: [running('yes')] })
      const unread = page.getByTestId('unread')
      await expect(unread).toHaveText(t('status.summary.unreadYes'))
      await expect(unread).toHaveAttribute('data-known', 'yes')
      await pushStatus(page, running('no'))
      await expect(unread).toHaveText(t('status.summary.unreadNo'))
      await expect(unread).toHaveAttribute('data-known', 'yes')
      await pushStatus(page, running('unknown'))
      await expect(unread).toHaveText(t('status.summary.unknown'))
      await expect(unread).toHaveAttribute('data-known', 'no')
      // A value this window does not know is unknown too.
      await pushStatus(page, running('maybe'))
      await expect(unread).toHaveText(t('status.summary.unknown'))
      await expect(unread).toHaveAttribute('data-known', 'no')
    })

    test('is unknown from a ya-line whose records have no such key', async ({ page }) => {
      await open(page, { status: ['@@status state=running installed=yes session=running'] })
      await expect(page.getByTestId('status-state')).toHaveAttribute('data-state', 'running')
      const unread = page.getByTestId('unread')
      await expect(unread).toHaveText(t('status.summary.unknown'))
      await expect(unread).toHaveAttribute('data-known', 'no')
    })

    test('is unknown while the status is on its way, and while nothing runs', async ({ page }) => {
      await open(page, {})
      const unread = page.getByTestId('unread')
      await expect(unread).toHaveText(t('status.summary.unknown'))
      await pushStatus(page, STATUS.stopped)
      await expect(page.getByTestId('status-state')).toHaveAttribute('data-state', 'stopped')
      await expect(unread).toHaveText(t('status.summary.unknown'))
      await expect(unread).not.toHaveText(t('status.summary.unreadNo'))
    })
  })
}

for (const lang of LANGUAGES) {
  const t = (key: string, params?: Record<string, string>) => tr(lang.messages, key, params)

  test.describe(`the Runtime in the summary, in ${lang.name}`, () => {
    test.use({ language: lang })

    test("says the system's Wine or a Wine at a path, which the list does not know, and the update it recommends", async ({
      page,
    }) => {
      const on = (fields: Record<string, string>) =>
        statusLine({
          state: 'stopped',
          installed: 'yes',
          'runtime.state': 'ready',
          'runtime.version': '11.21',
          ...fields,
        })
      await open(page, { status: [on({})] })
      const runtime = page.getByTestId('runtime-version')
      await expect(runtime).toHaveText(t('status.summary.wine', { version: '11.21' }))
      await expect(page.getByTestId('runtime-note')).toHaveCount(0)
      await pushStatus(
        page,
        on({ 'runtime.id': 'system', 'runtime.source': 'system', 'runtime.version': '9.0' }),
      )
      await expect(runtime).toContainText(t('status.summary.systemWine', { version: '9.0' }))
      await expect(page.getByTestId('runtime-note')).toHaveText(t('status.summary.runtimeUnlisted'))
      await pushStatus(
        page,
        on({ 'runtime.id': '/opt/wine', 'runtime.source': 'path', 'runtime.version': '10.0' }),
      )
      await expect(runtime).toContainText(t('status.summary.pathWine', { version: '10.0' }))
      await expect(page.getByTestId('runtime-note')).toHaveText(t('status.summary.runtimeUnlisted'))
      await pushStatus(
        page,
        on({
          'runtime.update': 'kron4ek-11.22-wow64',
          'runtime.update.version': '11.22',
          'runtime.update.size': '85000000',
        }),
      )
      await expect(runtime).toContainText(t('status.summary.wine', { version: '11.21' }))
      // The update the list recommends has a notice of its own, not a note.
      await expect(page.getByTestId('runtime-note')).toHaveCount(0)
      await expect(page.getByTestId('runtime-update-text')).toHaveText(
        t('status.runtimeUpdate.text', {
          runtime: t('status.summary.wine', { version: '11.22' }),
        }),
      )
      // Updated while the application runs: it runs on the Runtime it started with until then.
      await pushStatus(
        page,
        statusLine({
          state: 'running',
          session: 'running',
          installed: 'yes',
          stamp: 'foreign',
          'runtime.state': 'ready',
          'runtime.version': '11.22',
        }),
      )
      await expect(page.getByTestId('runtime-note')).toHaveText(
        t('status.summary.runtimeNextStart'),
      )
    })
  })
}
