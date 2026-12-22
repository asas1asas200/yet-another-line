import { readdirSync } from 'node:fs'
import { expect, test, type Locator, type Page } from './window'
import type { FakeResponse, FakeScenario } from '../../src/adapter/fake'
import { formatBytes } from '../../src/format/bytes'
import {
  LANGUAGES,
  OFFERED_LOCALES,
  STATUS,
  compatibilityLine,
  count,
  localeLine,
  open,
  pushStatus,
  reached,
  release,
  statusLine,
  tr,
} from './fake'

/** The settings against the fake adapter: the view, its tabs, and General, in each language. */

const TABS = [
  'general',
  'notifications',
  'input',
  'display',
  'files',
  'runtime',
  'maintenance',
  'about',
]

/**
 * The tabs this build has no content for yet: those without a `<Name>Tab.vue`, found the way the
 * dialog finds them (`src/settings/tabs.ts`), so a change that fills a tab changes nothing here.
 */
const FILLED = readdirSync(new URL('../../src/settings/tabs', import.meta.url))
  .map((file) => file.match(/^([A-Za-z]+)Tab\.vue$/)?.[1]?.toLowerCase())
  .filter((id) => id !== undefined)
const EMPTY = TABS.filter((tab) => !FILLED.includes(tab))

const language = (value: string, extra = 'restart=no'): string =>
  `@@config key=general.language value=${value} default=system set=${value === 'system' ? 'no' : 'yes'} ${extra}`

const runtimeSelected = (value: string): string =>
  `@@config key=runtime.selected value=${value} default=recommended set=${value === 'recommended' ? 'no' : 'yes'} restart=no`

const displayScale = (value: string, extra = 'restart=no'): string =>
  `@@config key=display.scale value=${value} default=auto set=${value === 'auto' ? 'no' : 'yes'} ${extra}`

/** `ya-line scale`: the setting, the scale in use, and ya-line's guess with where it came from. */
const scaleLine = (guess: number, source: string): string =>
  `@@scale setting=auto guess=${guess} percent=${guess}${['xft-dpi', 'screen', 'physical'].includes(source) ? ` guess.dpi=${(guess * 96) / 100}` : ''} guess.source=${source}`

/** `ya-line fonts`: what shows a language, and for one none covers, the font ya-line offers. */
const fontLine = (language: string, covered: string, family = '', offer = ''): string =>
  `@@font language=${language} covered=${covered}${family ? ` family="${family}"` : ''}${offer ? ` offer=${offer}` : ''}`

const offerLine = (
  id: string,
  name: string,
  languages: string,
  size: number,
  downloaded = 'no',
): string =>
  `@@font-offer id=${id} name="${name}" languages=${languages} size=${size} licence="SIL Open Font License 1.1" licence.url=https://openfontlicense.org/ url=https://fonts.example/${id} sha256=${'0'.repeat(64)} downloaded=${downloaded}`

/** The fonts of a computer with Chinese, Japanese and Korean fonts, an emoji font in one colour,
 * and none for Thai. */
const fonts = (
  thai: string[] = [fontLine('th', 'no', '', 'noto-sans-thai')],
  thaiDownloaded = 'no',
): string[] => [
  fontLine('zh-tw', 'yes', 'Noto Sans CJK TC', 'noto-sans-cjk'),
  fontLine('zh-cn', 'yes', 'Noto Sans CJK SC', 'noto-sans-cjk'),
  fontLine('ja', 'yes', 'Noto Sans CJK JP', 'noto-sans-cjk'),
  fontLine('ko', 'yes', 'Noto Sans CJK KR', 'noto-sans-cjk'),
  ...thai,
  fontLine('emoji', 'yes', 'Symbola'),
  offerLine('noto-sans-cjk', 'Noto Sans CJK', 'zh-tw,zh-cn,ja,ko', 19484784),
  offerLine('noto-sans-thai', 'Noto Sans Thai', 'th', 37780, thaiDownloaded),
]

/** The fonts once Noto Sans Thai is in the Environment. */
const fontsWithThai = (): string[] =>
  fonts([fontLine('th', 'yes', 'Noto Sans Thai', 'noto-sans-thai')], 'yes')

/**
 * The fonts of a computer whose one emoji font is in colour, which ya-line keeps from Wine: emoji
 * are covered by none, and ya-line offers Noto Emoji; or, once it is downloaded, covered by it.
 */
const fontsWithoutEmoji = (downloaded = false): string[] => [
  ...fonts().filter((line) => !line.includes('language=emoji')),
  downloaded
    ? fontLine('emoji', 'yes', 'Noto Emoji', 'noto-emoji')
    : fontLine('emoji', 'no', '', 'noto-emoji'),
  offerLine('noto-emoji', 'Noto Emoji', 'emoji', 1982596, downloaded ? 'yes' : 'no'),
]

const compatibilityFetch = (value: string): string =>
  `@@config key=compatibility.fetch value=${value} default=true set=${value === 'true' ? 'no' : 'yes'} restart=no`

const startOnLogin = (value: string): string =>
  `@@config key=general.start_on_login value=${value} default=false set=${value === 'false' ? 'no' : 'yes'} restart=no`

const trayBridge = (value: string, extra = 'restart=no'): string =>
  `@@config key=tray.bridge value=${value} default=true set=${value === 'true' ? 'no' : 'yes'} ${extra}`

const inputSetting = (key: string, value: string, extra = 'restart=no'): string =>
  `@@config key=${key} value=${value} default=auto set=${value === 'auto' ? 'no' : 'yes'} ${extra}`

/** `ya-line input`: what the desktop runs and what Wine is set up for. */
const inputRecord = (found: string, method: string, xim = 'yes', extra = ''): string =>
  `@@input found=${found} ${extra} method=${method} method.auto=yes xim=${xim} style=over-the-spot style.auto=yes style.default=over-the-spot`

const compositorRules = (value: string, extra = 'restart=no'): string =>
  `@@config key=compositor.rules value=${value} default=true set=${value === 'true' ? 'no' : 'yes'} ${extra}`

const shadowsHide = (value: string, extra = 'restart=no'): string =>
  `@@config key=shadows.hide value=${value} default=true set=${value === 'true' ? 'no' : 'yes'} ${extra}`

/** A side's resize zone setting: the top off by default, the others on. */
const resizeSide = (side: string, value: string, extra = 'restart=no'): string => {
  const fallback = side === 'top' ? 'false' : 'true'
  return `@@config key=resize.${side} value=${value} default=${fallback} set=${value === fallback ? 'no' : 'yes'} ${extra}`
}

const openWithLine = (value: string): string =>
  `@@config key=folders.open_with value=${value} default=native set=${value === 'native' ? 'no' : 'yes'} restart=no`

const filesOpenWithLine = (value: string, restart = 'no'): string =>
  `@@config key=files.open_with value=${value} default=native set=${value === 'native' ? 'no' : 'yes'} restart=${restart}`

const dialogsLine = (value: string, restart = 'no'): string =>
  `@@config key=folders.dialogs value=${value} default=native set=${value === 'native' ? 'no' : 'yes'} restart=${restart}`

const openCommandLine = (value: string): string =>
  `@@config key=folders.open_command value="${value}" default="" set=${value === '' ? 'no' : 'yes'} restart=no`

const notificationsMode = (value: string, extra = 'restart=no'): string =>
  `@@config key=notifications.mode value=${value} default=popups set=${value === 'popups' ? 'no' : 'yes'} ${extra}`

const PLACES = {
  config: '/home/someone/.config/ya-line',
  data: '/home/someone/.local/share/ya-line',
  cache: '/home/someone/.cache/ya-line',
  logs: '/home/someone/.local/state/ya-line/logs',
}

const measuring = (name: keyof typeof PLACES) =>
  `@@place name=${name} path=${PLACES[name]} state=measuring`

/** `ya-line paths`: every place at once, then their sizes once the test lets it measure. */
const PATHS: FakeResponse = {
  script: [
    { out: measuring('config') },
    { out: measuring('data') },
    { out: measuring('cache') },
    { out: measuring('logs') },
    { hold: 'measure' },
    { out: `@@place name=config path=${PLACES.config} state=measured size=8192` },
    { out: `@@place name=data path=${PLACES.data} state=measured size=943216000` },
    { out: `@@place name=cache path=${PLACES.cache} state=absent size=0` },
    {
      out: `@@place name=logs path=${PLACES.logs} state=unknown reason="permission denied"`,
    },
  ],
}

/** The Input tab's scenario: fcitx5 runs, and both settings say auto. */
function inputScenario(responses: FakeScenario['responses'] = {}): FakeScenario {
  return scenario({
    'config get input.method': { lines: [inputSetting('input.method', 'auto')] },
    'config get input.style': { lines: [inputSetting('input.style', 'auto')] },
    input: { lines: [inputRecord('fcitx5', 'fcitx5')] },
    ...responses,
  })
}

function scenario(responses: FakeScenario['responses'] = {}): FakeScenario {
  return {
    status: [STATUS.stopped],
    responses: {
      'config get general.language': { lines: [language('system')] },
      'config get environment.default.locale': { lines: [localeLine('system')] },
      'config get general.start_on_login': { lines: [startOnLogin('false')] },
      'config get tray.bridge': { lines: [trayBridge('true')] },
      'config get compatibility.fetch': { lines: [compatibilityFetch('true')] },
      compatibility: { lines: [compatibilityLine()] },
      'config get notifications.mode': { lines: [notificationsMode('popups')] },
      'config get compositor.rules': { lines: [compositorRules('true')] },
      'config get shadows.hide': { lines: [shadowsHide('true')] },
      'config get resize.top': { lines: [resizeSide('top', 'false')] },
      'config get resize.bottom': { lines: [resizeSide('bottom', 'true')] },
      'config get resize.left': { lines: [resizeSide('left', 'true')] },
      'config get resize.right': { lines: [resizeSide('right', 'true')] },
      fonts: { lines: fonts() },
      'config get display.scale': { lines: [displayScale('auto')] },
      'config get runtime.selected': { lines: [runtimeSelected('recommended')] },
      'config get folders.open_with': { lines: [openWithLine('native')] },
      'config get files.open_with': { lines: [filesOpenWithLine('native')] },
      'config get folders.dialogs': { lines: [dialogsLine('native')] },
      'config get folders.open_command': { lines: [openCommandLine('')] },
      scale: { lines: [scaleLine(150, 'xft-dpi')] },
      paths: PATHS,
      ...responses,
    },
  }
}

async function openSettings(page: Page): Promise<void> {
  await page.getByTestId('open-settings').click()
  await expect(page.getByTestId('settings')).toBeVisible()
}

async function choose(page: Page, title: string): Promise<void> {
  await page.getByTestId('setting-language').click()
  await page.getByRole('option', { name: title, exact: true }).click()
}

const messagesOf = (page: Page) => page.getByTestId('setting-language').locator('.v-messages')
const localeMessagesOf = (page: Page) => page.getByTestId('setting-locale').locator('.v-messages')
const trayMessagesOf = (page: Page) =>
  page.getByTestId('setting-tray-bridge').locator('.v-messages')
const traySwitch = (page: Page) => page.getByTestId('setting-tray-bridge').locator('input')
const startSwitch = (page: Page) => page.getByTestId('setting-start-on-login').locator('input')
const startMessagesOf = (page: Page) =>
  page.getByTestId('setting-start-on-login').locator('.v-messages')
const compositorSwitch = (page: Page) =>
  page.getByTestId('setting-compositor-rules').locator('input')
const compositorMessagesOf = (page: Page) =>
  page.getByTestId('setting-compositor-rules').locator('.v-messages')
const shadowsSwitch = (page: Page) => page.getByTestId('setting-shadows').locator('input')
const shadowsMessagesOf = (page: Page) => page.getByTestId('setting-shadows').locator('.v-messages')
const modeMessagesOf = (page: Page) =>
  page.getByTestId('setting-notifications').locator('.v-messages')

async function openNotifications(page: Page): Promise<void> {
  await openSettings(page)
  await page.getByTestId('tab-notifications').click()
  await expect(page.getByTestId('panel-notifications')).toBeVisible()
}

async function openInput(page: Page): Promise<void> {
  await openSettings(page)
  await page.getByTestId('tab-input').click()
  await expect(page.getByTestId('panel-input')).toBeVisible()
}

async function openDisplay(page: Page): Promise<void> {
  await openSettings(page)
  await page.getByTestId('tab-display').click()
  await expect(page.getByTestId('panel-display')).toBeVisible()
}

async function chooseIn(page: Page, testId: string, title: string): Promise<void> {
  await page.getByTestId(testId).click()
  await page.getByRole('option', { name: title, exact: true }).click()
}

async function chooseMode(page: Page, title: string): Promise<void> {
  await page.getByTestId('setting-notifications').click()
  await page.getByRole('option', { name: title, exact: true }).click()
}

/**
 * The Enter that accepts what an input method composed, as a page gets it: a press that says it is
 * composing, which WebKitGTK does not name Enter, and a release like any other Enter's.
 */
async function acceptComposed(input: Locator): Promise<void> {
  await input.dispatchEvent('keydown', { key: 'Enter', isComposing: true })
  await input.dispatchEvent('keyup', { key: 'Enter' })
}

/** A box's edges, rounded to the pixel. */
async function edges(page: Page, testId: string) {
  const box = (await page.getByTestId(testId).boundingBox())!
  return {
    left: Math.round(box.x),
    top: Math.round(box.y),
    right: Math.round(box.x + box.width),
    bottom: Math.round(box.y + box.height),
  }
}

/** The settings as a view of the window, and the restart notice, in English. */
test.describe('The settings view', () => {
  const english = LANGUAGES.find((lang) => lang.locale.startsWith('en'))!
  const t = (key: string, params?: Record<string, string>) => tr(english.messages, key, params)
  test.use({ locale: english.locale })

  /** A scenario whose language change waits for the application to restart. */
  const waiting = (
    responses: Record<string, FakeResponse | FakeResponse[]> = {},
  ): FakeScenario => ({
    ...scenario({
      'config set general.language en': { lines: [language('en', 'restart=yes')] },
      ...responses,
    }),
    status: [STATUS.running],
  })
  /** The restart notice above the settings' tabs, and the one in the main view behind them. */
  const inSettings = (page: Page) => page.getByTestId('settings-body').getByTestId('restart-notice')
  const inMain = (page: Page) => page.getByTestId('main-view').getByTestId('restart-notice')
  const notices = (page: Page) => page.getByTestId('restart-notice')

  test('the settings fill the window under the title bar and follow its size', async ({ page }) => {
    await page.setViewportSize({ width: 900, height: 700 })
    await open(page, scenario())
    await openSettings(page)
    await expect(page.getByTestId('settings-title')).toHaveText(t('settings.title'))
    await expect(page.getByTestId('open-settings')).toHaveCount(0)
    const bar = (await page.locator('.v-app-bar').boundingBox())!
    const under = Math.round(bar.y + bar.height)
    const wide = await edges(page, 'settings')
    expect({ ...wide, top: 0 }).toEqual({ left: 0, top: 0, right: 900, bottom: 700 })
    // Its top meets the title bar's bottom, whose border it may run under.
    expect(Math.abs(wide.top - under)).toBeLessThanOrEqual(1)
    await page.setViewportSize({ width: 700, height: 520 })
    await expect
      .poll(() => edges(page, 'settings'))
      .toEqual({ left: 0, top: wide.top, right: 700, bottom: 520 })
    // The tab's content scrolls inside the view, not the window.
    await page.getByTestId('tab-display').click()
    await expect(page.getByTestId('panel-display')).toBeVisible()
    expect(
      await page.evaluate(() => document.documentElement.scrollHeight <= window.innerHeight),
    ).toBe(true)
    const body = page.getByTestId('settings-body')
    expect(await body.evaluate((el) => el.scrollHeight > el.clientHeight)).toBe(true)
  })

  test('in a narrow window the tabs show their icons alone, named by their labels and tooltips', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 520, height: 600 })
    await open(page, scenario())
    await openSettings(page)
    await expect(page.getByTestId('settings')).toHaveAttribute('data-narrow', 'yes')
    for (const id of TABS) {
      const tab = page.getByTestId(`tab-${id}`)
      await expect(tab).toHaveAttribute('aria-label', t(`settings.tabs.${id}`))
      await expect(tab).toHaveText('')
      await expect(page.getByRole('tab', { name: t(`settings.tabs.${id}`) })).toHaveCount(1)
    }
    await page.getByTestId('tab-display').hover()
    await expect(page.getByRole('tooltip', { name: t('settings.tabs.display') })).toBeVisible()
    await page.getByTestId('tab-display').click()
    await expect(page.getByTestId('panel-display')).toBeVisible()
    // Wider, the tabs name themselves again.
    await page.setViewportSize({ width: 800, height: 600 })
    await expect(page.getByTestId('settings')).toHaveAttribute('data-narrow', 'no')
    await expect(page.getByTestId('tab-display')).toHaveText(t('settings.tabs.display'))
    await expect(page.getByTestId('tab-display')).not.toHaveAttribute('aria-label')
  })

  test('the back button and Escape bring back the main view, which went on behind the settings', async ({
    page,
  }) => {
    await open(page, { ...scenario(), status: [STATUS.running] })
    await expect(page.getByTestId('action-primary')).toHaveText(t('action.show'))
    await openSettings(page)
    await expect(page.getByTestId('action-primary')).toBeHidden()
    await page.keyboard.press('Escape')
    await expect(page.getByTestId('settings')).toHaveCount(0)
    await expect(page.getByTestId('product')).toHaveText(t('app.name'))
    await expect(page.getByTestId('action-primary')).toHaveText(t('action.show'))
    // An open list takes Escape for itself.
    await openSettings(page)
    await page.getByTestId('setting-language').click()
    await expect(page.getByRole('option').first()).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.getByRole('option')).toHaveCount(0)
    await expect(page.getByTestId('settings')).toBeVisible()
    await page.getByTestId('settings-close').click()
    await expect(page.getByTestId('settings')).toHaveCount(0)
    await expect(page.getByTestId('action-primary')).toBeVisible()
  })

  test('a change that waits for a restart shows the restart notice on every tab and in the main view, and Restart now runs ya-line restart', async ({
    page,
  }) => {
    await open(page, waiting({ restart: { script: [{ hold: 'restart' }] } }))
    await openSettings(page)
    await expect(page.getByTestId('setting-language')).toContainText(
      t('settings.general.languages.system'),
    )
    await expect(notices(page)).toHaveCount(0)
    await choose(page, t('settings.general.languages.en'))
    await expect(inSettings(page).getByTestId('restart-notice-text')).toHaveText(
      t('settings.restartNotice'),
    )
    await expect(messagesOf(page)).toHaveText(t('settings.restart'))
    await page.getByTestId('tab-about').click()
    await expect(inSettings(page)).toBeVisible()
    await page.getByTestId('settings-close').click()
    await expect(notices(page)).toHaveCount(1)
    await expect(inMain(page).getByTestId('restart-notice-text')).toHaveText(
      t('settings.restartNotice'),
    )
    const restart = inMain(page).getByTestId('restart-application')
    await expect(restart).toHaveText(t('action.restartApplication'))
    // Restart now ends the application and starts it again; Show and Stop wait meanwhile.
    await restart.click()
    await reached(page, 'restart')
    expect(await count(page, 'restart')).toBe(1)
    await expect(restart).toBeDisabled()
    await expect(page.getByTestId('action-primary')).toBeDisabled()
    await expect(page.getByTestId('action-stop')).toBeDisabled()
    await release(page, 'restart')
    // Once it went through, nothing waits for a restart any more, here or in the settings.
    await expect(notices(page)).toHaveCount(0)
    await expect(page.getByTestId('action-primary')).toBeEnabled()
    // The settings read the language again, which the fake answers as at first.
    await openSettings(page)
    await expect(page.getByTestId('setting-language')).toContainText(
      t('settings.general.languages.system'),
    )
    await expect(notices(page)).toHaveCount(0)
    await expect(messagesOf(page)).not.toContainText(t('settings.restart'))
  })

  test('Restart now in the settings runs ya-line restart, says it is under way, and leaves only a change made meanwhile waiting', async ({
    page,
  }) => {
    await open(
      page,
      waiting({
        restart: [{ script: [{ hold: 'restart' }] }, { lines: [] }],
        'config set tray.bridge false': { lines: [trayBridge('false', 'restart=yes')] },
      }),
    )
    await openSettings(page)
    await choose(page, t('settings.general.languages.en'))
    const restart = inSettings(page).getByTestId('restart-application')
    await restart.click()
    await reached(page, 'restart')
    await expect(restart).toBeDisabled()
    await expect(restart).toContainText(t('action.restartingApplication'))
    // The application that starts may have read the switch before it changed.
    await traySwitch(page).click()
    await expect(traySwitch(page)).not.toBeChecked()
    await release(page, 'restart')
    await expect(restart).toBeEnabled()
    await expect(trayMessagesOf(page)).toContainText(t('settings.restart'))
    await expect(messagesOf(page)).not.toContainText(t('settings.restart'))
    await restart.click()
    await expect(notices(page)).toHaveCount(0)
    expect(await count(page, 'restart')).toBe(2)
  })

  test('a restart that failed says why and keeps the notice', async ({ page }) => {
    await open(
      page,
      waiting({
        restart: {
          lines: [
            '@@error code=session/stop-failed message="Some programs did not end." reason="x"',
          ],
          exitCode: 1,
        },
      }),
    )
    await openSettings(page)
    await choose(page, t('settings.general.languages.en'))
    await inSettings(page).getByTestId('restart-application').click()
    await page.getByTestId('settings-close').click()
    await expect(page.getByTestId('action-error')).toHaveAttribute(
      'data-activity',
      'restartApplication',
    )
    await expect(inMain(page)).toBeVisible()
    await expect(inMain(page).getByTestId('restart-application')).toBeEnabled()
  })

  test('the restart notice goes once the application has stopped', async ({ page }) => {
    await open(page, waiting())
    await openSettings(page)
    await choose(page, t('settings.general.languages.en'))
    await expect(inSettings(page)).toBeVisible()
    await pushStatus(page, STATUS.stopped)
    await expect(notices(page)).toHaveCount(0)
    await page.getByTestId('settings-close').click()
    await expect(notices(page)).toHaveCount(0)
    await expect(page.getByTestId('action-primary')).toHaveText(t('action.start'))
  })

  test('a change made while the application does not run shows no restart notice, and one made as it starts does', async ({
    page,
  }) => {
    await open(page, {
      ...waiting({
        start: { script: [{ hold: 'start' }] },
        'config set tray.bridge false': { lines: [trayBridge('false', 'restart=yes')] },
      }),
      status: [STATUS.stopped],
    })
    await openSettings(page)
    await choose(page, t('settings.general.languages.en'))
    await expect(page.getByTestId('setting-language')).toContainText(
      t('settings.general.languages.en'),
    )
    await expect(notices(page)).toHaveCount(0)
    await page.getByTestId('settings-close').click()
    await expect(notices(page)).toHaveCount(0)
    // The start reads the settings before the status says that the application runs.
    await page.getByTestId('action-primary').click()
    await reached(page, 'start')
    await openSettings(page)
    await traySwitch(page).click()
    await expect(traySwitch(page)).not.toBeChecked()
    await pushStatus(page, STATUS.provisioning)
    await pushStatus(page, STATUS.stopped)
    await pushStatus(page, STATUS.running)
    await release(page, 'start')
    await expect(inSettings(page)).toBeVisible()
    await expect(trayMessagesOf(page)).toContainText(t('settings.restart'))
  })
})

for (const lang of LANGUAGES) {
  const t = (key: string, params?: Record<string, string>) => tr(lang.messages, key, params)
  /** The window's own name for this language, as `general.language` and the i18n use it. */
  const code = lang.locale.startsWith('ja') ? 'ja' : lang.locale.startsWith('zh') ? 'zh-TW' : 'en'
  /** Another language to change to, and its translations. */
  const other = LANGUAGES[(LANGUAGES.indexOf(lang) + 1) % LANGUAGES.length]
  const otherCode = other.locale.startsWith('ja')
    ? 'ja'
    : other.locale.startsWith('zh')
      ? 'zh-TW'
      : 'en'

  test.describe(`in ${lang.name}`, () => {
    test.use({ language: lang })

    test('the settings have the eight tabs at one height, and a tab without content says so', async ({
      page,
    }) => {
      await open(page, scenario())
      await openSettings(page)
      await expect(page.getByTestId('settings-title')).toHaveText(t('settings.title'))
      const ids = await page
        .locator('[data-testid="settings"] [role="tab"]')
        .evaluateAll((els) => els.map((el) => el.getAttribute('data-testid')))
      expect(ids).toEqual(TABS.map((id) => `tab-${id}`))
      const heights = new Set<number>()
      for (const id of TABS) {
        await page.getByTestId(`tab-${id}`).click()
        await expect(page.getByTestId(`tab-${id}`)).toHaveText(t(`settings.tabs.${id}`))
        const panel = page.getByTestId(`panel-${id}`)
        await expect(panel).toBeVisible()
        if (EMPTY.includes(id)) {
          await expect(panel.getByTestId('tab-empty')).toContainText(t('settings.empty.title'))
          await expect(panel.getByTestId('tab-empty')).toContainText(t('settings.empty.text'))
        } else {
          await expect(panel.getByTestId('tab-empty')).toHaveCount(0)
        }
        const box = await page.getByTestId('settings').boundingBox()
        heights.add(Math.round(box!.height))
      }
      expect([...heights]).toHaveLength(1)
      await page.getByTestId('settings-close').click()
      await expect(page.getByTestId('settings')).toHaveCount(0)
    })

    test('General changes the language through ya-line config set, and it takes effect at once', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          [`config set general.language ${otherCode}`]: { lines: [language(otherCode)] },
          'config set general.language system': { lines: [language('system')] },
        }),
      )
      await openSettings(page)
      const select = page.getByTestId('setting-language')
      await expect(select).toContainText(t('settings.general.languages.system'))
      await expect(select).toContainText(t('settings.general.language'))
      await choose(page, tr(lang.messages, `settings.general.languages.${otherCode}`))
      expect(await count(page, `config set general.language ${otherCode}`)).toBe(1)
      // The window speaks the other language at once, the settings included.
      await expect(page.getByTestId('settings-title')).toHaveText(
        tr(other.messages, 'settings.title'),
      )
      await expect(page.getByTestId('tab-general')).toHaveText(
        tr(other.messages, 'settings.tabs.general'),
      )
      await expect(page.locator('html')).toHaveAttribute('lang', otherCode)
      await expect(page.getByTestId('action-primary')).toHaveText(
        tr(other.messages, 'action.start'),
      )
      // Back to the system's language, which is this test's.
      await choose(page, tr(other.messages, 'settings.general.languages.system'))
      expect(await count(page, 'config set general.language system')).toBe(1)
      await expect(page.getByTestId('settings-title')).toHaveText(t('settings.title'))
      await expect(page.locator('html')).toHaveAttribute('lang', code)
      // Neither change needs a restart, so neither says so.
      await expect(messagesOf(page)).not.toContainText(t('settings.restart'))
    })

    test('a change that needs the application restarted says so beside the control until it has stopped', async ({
      page,
    }) => {
      await open(page, {
        ...scenario({
          [`config set general.language ${code}`]: { lines: [language(code, 'restart=yes')] },
        }),
        status: [STATUS.running],
      })
      await openSettings(page)
      await expect(page.getByTestId('setting-language')).toContainText(
        t('settings.general.languages.system'),
      )
      await expect(messagesOf(page)).not.toContainText(t('settings.restart'))
      await choose(page, t(`settings.general.languages.${code}`))
      await expect(messagesOf(page)).toHaveText(t('settings.restart'))
      // Closing the settings changes nothing: the application has not restarted.
      await page.getByTestId('settings-close').click()
      await expect(page.getByTestId('settings')).toHaveCount(0)
      await openSettings(page)
      await expect(messagesOf(page)).toHaveText(t('settings.restart'))
      // Once the application has stopped, its next start reads the change.
      await pushStatus(page, STATUS.stopped)
      await expect(messagesOf(page)).not.toContainText(t('settings.restart'))
    })

    test('a change that would need a restart says nothing while the application does not run', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          [`config set general.language ${code}`]: { lines: [language(code, 'restart=yes')] },
        }),
      )
      await openSettings(page)
      await choose(page, t(`settings.general.languages.${code}`))
      expect(await count(page, `config set general.language ${code}`)).toBe(1)
      await expect(page.getByTestId('setting-language')).toContainText(
        t(`settings.general.languages.${code}`),
      )
      await expect(messagesOf(page)).not.toContainText(t('settings.restart'))
    })

    test('while the setting is read or written the control is disabled and says why', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          // The window reads the language as it opens; the tab's own read is the second.
          'config get general.language': [
            { lines: [language('system')] },
            { script: [{ hold: 'get' }, { out: language('system') }] },
          ],
          [`config set general.language ${otherCode}`]: {
            script: [{ hold: 'set' }, { out: language(otherCode) }],
          },
        }),
      )
      await openSettings(page)
      const field = page.getByTestId('setting-language')
      const area = page.getByTestId('setting-language-area')
      const tooltip = async (): Promise<string | null> => {
        await page.mouse.move(0, 0)
        await area.hover()
        const id = await area.getAttribute('aria-describedby')
        return id === null ? null : page.locator(`[id="${id}"]`).textContent()
      }
      await reached(page, 'get')
      await expect(field.locator('input[role=combobox]')).toBeDisabled()
      await expect(messagesOf(page)).toHaveText(t('settings.loading'))
      await expect.poll(tooltip).toBe(t('settings.loading'))
      await release(page, 'get')
      await expect(field.locator('input[role=combobox]')).toBeEnabled()
      await expect(messagesOf(page)).not.toContainText(t('settings.loading'))
      await choose(page, t(`settings.general.languages.${otherCode}`))
      await reached(page, 'set')
      await expect(field.locator('input[role=combobox]')).toBeDisabled()
      await expect.poll(tooltip).toBe(t('settings.saving'))
      await release(page, 'set')
      await expect(page.locator('html')).toHaveAttribute('lang', otherCode)
    })

    test("a value ya-line refuses shows the code's message beside the control and changes nothing", async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          [`config set general.language ${otherCode}`]: {
            exitCode: 1,
            lines: [
              '@@error code=config/unwritable message="The configuration file could not be written." reason="/home/someone/.config/ya-line/config.toml: read-only file system"',
            ],
          },
        }),
      )
      await openSettings(page)
      await choose(page, t(`settings.general.languages.${otherCode}`))
      await expect(messagesOf(page)).toHaveText(t('error.codes.config/unwritable.message'))
      // ya-line kept the old value, and so does the window.
      await expect(page.getByTestId('setting-language')).toContainText(
        t('settings.general.languages.system'),
      )
      await expect(page.getByTestId('settings-title')).toHaveText(t('settings.title'))
      await expect(page.locator('html')).toHaveAttribute('lang', code)
    })

    test("General offers the application's language and region, each locale by its name, and sets it through ya-line config set", async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          'config set environment.default.locale ja_JP.UTF-8': {
            lines: [localeLine('ja_JP.UTF-8')],
          },
          'config set environment.default.locale system': { lines: [localeLine('system')] },
        }),
      )
      await openSettings(page)
      const select = page.getByTestId('setting-locale')
      await expect(select).toContainText(t('settings.general.locale'))
      await expect(select).toContainText(t('settings.general.locales.system'))
      // One sentence says what it changes: LINE's language at its first start, which LINE keeps,
      // and, changed later, dates, numbers and the code page from the next start.
      await expect(localeMessagesOf(page)).toHaveText(t('settings.general.localeHint'))
      await select.click()
      const offered = [
        t('settings.general.locales.system'),
        ...OFFERED_LOCALES.map(([id, name]) => `${t(`settings.general.locales.${id}`)} (${name})`),
      ]
      await expect(page.getByRole('option')).toHaveText(offered)
      const japanese = `${t('settings.general.locales.ja')} (ja_JP.UTF-8)`
      await page.getByRole('option', { name: japanese, exact: true }).click()
      expect(await count(page, 'config set environment.default.locale ja_JP.UTF-8')).toBe(1)
      await expect(select).toContainText(japanese)
      // The window's own language is another setting: it stays as it was.
      await expect(page.locator('html')).toHaveAttribute('lang', code)
      // The application does not run, so its next start takes the change: no note of a restart.
      await expect(localeMessagesOf(page)).toHaveText(t('settings.general.localeHint'))
      await chooseIn(page, 'setting-locale', t('settings.general.locales.system'))
      expect(await count(page, 'config set environment.default.locale system')).toBe(1)
      await expect(select).toContainText(t('settings.general.locales.system'))
    })

    test('a language and region chosen while the application runs says it takes effect at a restart', async ({
      page,
    }) => {
      await open(page, {
        ...scenario({
          'config set environment.default.locale zh_TW.UTF-8': {
            lines: [localeLine('zh_TW.UTF-8')],
          },
        }),
        status: [STATUS.running],
      })
      await openSettings(page)
      await chooseIn(page, 'setting-locale', `${t('settings.general.locales.zh-TW')} (zh_TW.UTF-8)`)
      await expect(localeMessagesOf(page)).toContainText(t('settings.general.localeHint'))
      await expect(localeMessagesOf(page)).toContainText(t('settings.restart'))
      await pushStatus(page, STATUS.stopped)
      await expect(localeMessagesOf(page)).not.toContainText(t('settings.restart'))
    })

    test('a locale chosen another way shows by its name, and one ya-line refuses says why and changes nothing', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          'config get environment.default.locale': { lines: [localeLine('fr_FR.UTF-8')] },
          'config set environment.default.locale ko_KR.UTF-8': {
            exitCode: 1,
            lines: [
              '@@error code=config/invalid-value message="That value is not allowed for this setting." reason="ko_KR.UTF-8 is no locale: the Host has neither it nor a source of that name to compile it from"',
            ],
          },
        }),
      )
      await openSettings(page)
      const select = page.getByTestId('setting-locale')
      await expect(select).toContainText('fr_FR.UTF-8')
      await chooseIn(page, 'setting-locale', `${t('settings.general.locales.ko')} (ko_KR.UTF-8)`)
      await expect(localeMessagesOf(page)).toHaveText(t('error.codes.config/invalid-value.message'))
      await expect(select).toContainText('fr_FR.UTF-8')
    })

    test('while the language and region is read the select is disabled and says why', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          'config get environment.default.locale': {
            script: [{ hold: 'locale' }, { out: localeLine('th_TH.UTF-8') }],
          },
        }),
      )
      await openSettings(page)
      const area = page.getByTestId('setting-locale-area')
      await reached(page, 'locale')
      await expect(
        page.getByTestId('setting-locale').locator('input[role=combobox]'),
      ).toBeDisabled()
      await expect(localeMessagesOf(page)).toHaveText(t('settings.loading'))
      await page.mouse.move(0, 0)
      await area.hover()
      const id = await area.getAttribute('aria-describedby')
      expect(id).not.toBeNull()
      await expect(page.locator(`[id="${id}"]`)).toHaveText(t('settings.loading'))
      await release(page, 'locale')
      await expect(page.getByTestId('setting-locale')).toContainText(
        `${t('settings.general.locales.th')} (th_TH.UTF-8)`,
      )
      await expect(localeMessagesOf(page)).toHaveText(t('settings.general.localeHint'))
    })

    test('General switches start on login through ya-line config set', async ({ page }) => {
      await open(
        page,
        scenario({
          'config set general.start_on_login true': { lines: [startOnLogin('true')] },
          'config set general.start_on_login false': { lines: [startOnLogin('false')] },
        }),
      )
      await openSettings(page)
      await expect(page.getByTestId('setting-start-on-login')).toContainText(
        t('settings.general.startOnLogin'),
      )
      // The status cannot tell whether the desktop shows a tray: the switch says only what it does.
      await expect(startMessagesOf(page)).toHaveText(t('settings.general.startOnLoginHint'))
      await expect(startSwitch(page)).not.toBeChecked()
      await startSwitch(page).click()
      await expect(startSwitch(page)).toBeChecked()
      expect(await count(page, 'config set general.start_on_login true')).toBe(1)
      await startSwitch(page).click()
      await expect(startSwitch(page)).not.toBeChecked()
      expect(await count(page, 'config set general.start_on_login false')).toBe(1)
      await expect(startMessagesOf(page)).not.toContainText(t('settings.restart'))
    })

    test('where the status finds no tray, start on login says how to show the application', async ({
      page,
    }) => {
      await open(page, {
        ...scenario(),
        status: [STATUS.stopped.replace('tray=unknown', 'tray=none')],
      })
      await openSettings(page)
      await expect(startMessagesOf(page)).toContainText(t('settings.general.startOnLoginHint'))
      await expect(startMessagesOf(page)).toContainText(t('settings.general.startOnLoginNoTray'))
      // Once a tray shows, the line about showing it without one goes.
      await pushStatus(page, STATUS.stopped.replace('tray=unknown', 'tray=statusnotifier'))
      await expect(startMessagesOf(page)).toHaveText(t('settings.general.startOnLoginHint'))
    })

    test('start on login that cannot be set up stays off and says why', async ({ page }) => {
      await open(
        page,
        scenario({
          'config set general.start_on_login true': {
            exitCode: 1,
            lines: [
              '@@error code=desktop/unwritable message="The menu entry, its icon or the file that starts the application on login could not be written or removed." reason="the file that starts the application on login could not be written: permission denied"',
            ],
          },
        }),
      )
      await openSettings(page)
      await startSwitch(page).click()
      await expect(startMessagesOf(page)).toContainText(t('error.codes.desktop/unwritable.message'))
      await expect(startSwitch(page)).not.toBeChecked()
    })

    test('General switches the Tray bridge through ya-line config set', async ({ page }) => {
      await open(
        page,
        scenario({
          'config set tray.bridge false': { lines: [trayBridge('false')] },
          'config set tray.bridge true': { lines: [trayBridge('true')] },
        }),
      )
      await openSettings(page)
      await expect(page.getByTestId('setting-tray-bridge')).toContainText(
        t('settings.general.trayBridge'),
      )
      await expect(trayMessagesOf(page)).toHaveText(t('settings.general.trayBridgeHint'))
      await expect(traySwitch(page)).toBeChecked()
      await traySwitch(page).click()
      await expect(traySwitch(page)).not.toBeChecked()
      expect(await count(page, 'config set tray.bridge false')).toBe(1)
      await traySwitch(page).click()
      await expect(traySwitch(page)).toBeChecked()
      expect(await count(page, 'config set tray.bridge true')).toBe(1)
      // Neither change reaches an application that does not run only once it restarts.
      await expect(trayMessagesOf(page)).not.toContainText(t('settings.restart'))
    })

    test('a Tray bridge switched while the application runs says it takes effect at a restart', async ({
      page,
    }) => {
      await open(page, {
        ...scenario({
          'config set tray.bridge false': { lines: [trayBridge('false', 'restart=yes')] },
        }),
        status: [STATUS.running],
      })
      await openSettings(page)
      await traySwitch(page).click()
      await expect(trayMessagesOf(page)).toContainText(t('settings.restart'))
      await expect(traySwitch(page)).not.toBeChecked()
    })

    test('General switches the Compositor rules through ya-line config set', async ({ page }) => {
      await open(
        page,
        scenario({
          'config set compositor.rules false': { lines: [compositorRules('false')] },
          'config set compositor.rules true': { lines: [compositorRules('true')] },
        }),
      )
      await openSettings(page)
      await expect(page.getByTestId('setting-compositor-rules')).toContainText(
        t('settings.general.compositorRules'),
      )
      await expect(compositorMessagesOf(page)).toHaveText(t('settings.general.compositorRulesHint'))
      await expect(compositorSwitch(page)).toBeChecked()
      await compositorSwitch(page).click()
      await expect(compositorSwitch(page)).not.toBeChecked()
      expect(await count(page, 'config set compositor.rules false')).toBe(1)
      await compositorSwitch(page).click()
      await expect(compositorSwitch(page)).toBeChecked()
      expect(await count(page, 'config set compositor.rules true')).toBe(1)
    })

    test('a hint that wraps keeps its lines apart', async ({ page }) => {
      // Narrow enough that the Compositor rules' hint takes more than one line.
      await page.setViewportSize({ width: 640, height: 800 })
      await open(page, scenario())
      await openSettings(page)
      // The hint, not the word that it is loading, which may still be leaving as it comes.
      const text = t('settings.general.compositorRulesHint')
      const hint = compositorMessagesOf(page).locator('span', { hasText: text })
      await expect(hint).toHaveText(text)
      // Its own line height, not where its lines' boxes lie: a line of CJK and Latin text has a
      // box for each font, each as high as its font.
      const { lineHeight, size, height } = await hint.evaluate((element) => {
        const style = getComputedStyle(element)
        const size = parseFloat(style.fontSize)
        const lineHeight = style.lineHeight.endsWith('px')
          ? parseFloat(style.lineHeight)
          : parseFloat(style.lineHeight) * size
        return { lineHeight, size, height: element.getBoundingClientRect().height }
      })
      expect(height).toBeGreaterThan(lineHeight * 1.5)
      expect(lineHeight).toBeGreaterThanOrEqual(size * 1.25)
    })

    test('Compositor rules switched while the application runs say they take effect at a restart', async ({
      page,
    }) => {
      await open(page, {
        ...scenario({
          'config set compositor.rules false': {
            lines: [compositorRules('false', 'restart=yes')],
          },
        }),
        status: [STATUS.running],
      })
      await openSettings(page)
      await compositorSwitch(page).click()
      await expect(compositorMessagesOf(page)).toContainText(t('settings.restart'))
      await expect(compositorSwitch(page)).not.toBeChecked()
    })

    test('while the Compositor rules setting is read the switch is disabled and says why', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          'config get compositor.rules': {
            script: [{ hold: 'rules' }, { out: compositorRules('false') }],
          },
        }),
      )
      await openSettings(page)
      const area = page.getByTestId('setting-compositor-rules-area')
      await reached(page, 'rules')
      await expect(compositorSwitch(page)).toBeDisabled()
      await expect(compositorMessagesOf(page)).toHaveText(t('settings.loading'))
      await page.mouse.move(0, 0)
      await area.hover()
      const id = await area.getAttribute('aria-describedby')
      expect(id).not.toBeNull()
      await expect(page.locator(`[id="${id}"]`)).toHaveText(t('settings.loading'))
      await release(page, 'rules')
      await expect(compositorSwitch(page)).toBeEnabled()
      await expect(compositorSwitch(page)).not.toBeChecked()
    })

    test('General switches the hiding of shadow frames through ya-line config set', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          'config set shadows.hide false': { lines: [shadowsHide('false')] },
          'config set shadows.hide true': { lines: [shadowsHide('true')] },
        }),
      )
      await openSettings(page)
      await expect(page.getByTestId('setting-shadows')).toContainText(t('settings.general.shadows'))
      await expect(shadowsMessagesOf(page)).toHaveText(t('settings.general.shadowsHint'))
      await expect(shadowsSwitch(page)).toBeChecked()
      await shadowsSwitch(page).click()
      await expect(shadowsSwitch(page)).not.toBeChecked()
      expect(await count(page, 'config set shadows.hide false')).toBe(1)
      await shadowsSwitch(page).click()
      await expect(shadowsSwitch(page)).toBeChecked()
      expect(await count(page, 'config set shadows.hide true')).toBe(1)
    })

    test('shadow frames switched while the application runs say it takes effect at a restart', async ({
      page,
    }) => {
      await open(page, {
        ...scenario({
          'config set shadows.hide false': { lines: [shadowsHide('false', 'restart=yes')] },
        }),
        status: [STATUS.running],
      })
      await openSettings(page)
      await shadowsSwitch(page).click()
      await expect(shadowsMessagesOf(page)).toContainText(t('settings.restart'))
      await expect(shadowsSwitch(page)).not.toBeChecked()
    })

    test('while the shadow frames setting is read the switch is disabled and says why', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          'config get shadows.hide': {
            script: [{ hold: 'shadows' }, { out: shadowsHide('false') }],
          },
        }),
      )
      await openSettings(page)
      const area = page.getByTestId('setting-shadows-area')
      await reached(page, 'shadows')
      await expect(shadowsSwitch(page)).toBeDisabled()
      await expect(shadowsMessagesOf(page)).toHaveText(t('settings.loading'))
      await page.mouse.move(0, 0)
      await area.hover()
      const id = await area.getAttribute('aria-describedby')
      expect(id).not.toBeNull()
      await expect(page.locator(`[id="${id}"]`)).toHaveText(t('settings.loading'))
      await release(page, 'shadows')
      await expect(shadowsSwitch(page)).toBeEnabled()
      await expect(shadowsSwitch(page)).not.toBeChecked()
    })

    test('General has the top edge resize off and the other sides on, each written through ya-line config set', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          'config set resize.top true': { lines: [resizeSide('top', 'true')] },
          'config set resize.left false': { lines: [resizeSide('left', 'false')] },
        }),
      )
      await openSettings(page)
      const section = page.getByTestId('setting-resize')
      await expect(section).toContainText(t('settings.general.resize'))
      await expect(page.getByTestId('setting-resize-hint')).toHaveText(
        t('settings.general.resizeHint'),
      )
      const box = (side: string) => page.getByTestId(`setting-resize-${side}`).getByRole('checkbox')
      await expect(box('top')).not.toBeChecked()
      for (const side of ['bottom', 'left', 'right']) await expect(box(side)).toBeChecked()
      await box('top').click()
      await expect(box('top')).toBeChecked()
      expect(await count(page, 'config set resize.top true')).toBe(1)
      await box('left').click()
      await expect(box('left')).not.toBeChecked()
      expect(await count(page, 'config set resize.left false')).toBe(1)
      await expect(page.getByTestId('setting-resize-restart')).toHaveCount(0)
    })

    test('an edge resize side switched while the application runs says it takes effect at a restart', async ({
      page,
    }) => {
      await open(page, {
        ...scenario({
          'config set resize.top true': { lines: [resizeSide('top', 'true', 'restart=yes')] },
        }),
        status: [STATUS.running],
      })
      await openSettings(page)
      await page.getByTestId('setting-resize-top').getByRole('checkbox').click()
      await expect(page.getByTestId('setting-resize-restart')).toHaveText(t('settings.restart'))
    })

    test('Input shows the input method the desktop runs, and what Wine is set up for', async ({
      page,
    }) => {
      await open(page, inputScenario())
      await openInput(page)
      await expect(page.getByTestId('input-found')).toHaveText(
        t('settings.input.found', { method: t('settings.input.methods.fcitx5') }),
      )
      const method = page.getByTestId('setting-input-method')
      await expect(method).toContainText(t('settings.input.method'))
      await expect(method).toContainText(
        t('settings.input.auto', { value: t('settings.input.methods.fcitx5') }),
      )
      await expect(method.locator('.v-messages')).toHaveText(t('settings.input.methodHint'))
      const style = page.getByTestId('setting-input-style')
      await expect(style).toContainText(
        t('settings.input.auto', { value: t('settings.input.styles.over-the-spot') }),
      )
      await expect(style.locator('.v-messages')).toHaveText(t('settings.input.styleHint'))
      await expect(page.getByTestId('input-no-xim')).toHaveCount(0)
      // Two styles, which both input methods offer as Wine asks for them, and Automatic.
      await style.click()
      await expect(page.getByRole('option')).toHaveText([
        t('settings.input.auto', { value: t('settings.input.styles.over-the-spot') }),
        t('settings.input.styles.over-the-spot'),
        t('settings.input.styles.root'),
      ])
    })

    test('Input names an input method and a style through ya-line config set, and asks ya-line again', async ({
      page,
    }) => {
      await open(page, {
        ...inputScenario({
          'config set input.method ibus': {
            lines: [inputSetting('input.method', 'ibus', 'restart=yes')],
          },
          'config set input.style root': {
            lines: [inputSetting('input.style', 'root', 'restart=yes')],
          },
        }),
        status: [STATUS.running],
      })
      await openInput(page)
      await chooseIn(page, 'setting-input-method', t('settings.input.methods.ibus'))
      await expect(page.getByTestId('setting-input-method')).toContainText(
        t('settings.input.methods.ibus'),
      )
      expect(await count(page, 'config set input.method ibus')).toBe(1)
      await expect(page.getByTestId('setting-input-method').locator('.v-messages')).toContainText(
        t('settings.restart'),
      )
      await chooseIn(page, 'setting-input-style', t('settings.input.styles.root'))
      expect(await count(page, 'config set input.style root')).toBe(1)
      await expect(page.getByTestId('setting-input-style').locator('.v-messages')).toContainText(
        t('settings.restart'),
      )
      // Asked once as the tab opened, and again after each change.
      expect(await count(page, 'input')).toBe(3)
    })

    test('a choice made while the application does not run says nothing of a restart', async ({
      page,
    }) => {
      await open(
        page,
        inputScenario({
          'config set input.method ibus': {
            lines: [inputSetting('input.method', 'ibus', 'restart=yes')],
          },
        }),
      )
      await openInput(page)
      await chooseIn(page, 'setting-input-method', t('settings.input.methods.ibus'))
      expect(await count(page, 'config set input.method ibus')).toBe(1)
      await expect(page.getByTestId('setting-input-method').locator('.v-messages')).toHaveText(
        t('settings.input.methodHint'),
      )
    })

    test('Input names an input method ya-line does not know by its XIM server', async ({
      page,
    }) => {
      await open(
        page,
        inputScenario({
          input: { lines: [inputRecord('other', 'none', 'none', 'found.server=uim')] },
        }),
      )
      await openInput(page)
      await expect(page.getByTestId('input-found')).toHaveText(
        t('settings.input.foundOther', { name: 'uim' }),
      )
      await expect(page.getByTestId('setting-input-method')).toContainText(
        t('settings.input.auto', { value: 'uim' }),
      )
    })

    test('a setting that could not be read can still be chosen', async ({ page }) => {
      await open(
        page,
        inputScenario({
          'config get input.method': {
            lines: ['@@error code=config/unreadable reason=x'],
            exitCode: 1,
          },
          'config set input.method fcitx5': {
            lines: [inputSetting('input.method', 'fcitx5')],
          },
        }),
      )
      await openInput(page)
      const select = page.getByTestId('setting-input-method')
      await expect(select.locator('input[role="combobox"]')).toBeEnabled()
      await chooseIn(page, 'setting-input-method', t('settings.input.methods.fcitx5'))
      expect(await count(page, 'config set input.method fcitx5')).toBe(1)
      await expect(select).toContainText(t('settings.input.methods.fcitx5'))
    })

    test('Input says so when no input method runs', async ({ page }) => {
      await open(page, inputScenario({ input: { lines: [inputRecord('none', 'none', 'none')] } }))
      await openInput(page)
      await expect(page.getByTestId('input-found')).toHaveText(t('settings.input.foundNone'))
      await expect(page.getByTestId('setting-input-method')).toContainText(
        t('settings.input.auto', { value: t('settings.input.methods.none') }),
      )
      await expect(page.getByTestId('input-no-xim')).toHaveCount(0)
    })

    test('Input warns when the XIM server of the input method does not answer', async ({
      page,
    }) => {
      await open(
        page,
        inputScenario({
          input: { lines: [inputRecord('ibus', 'ibus', 'no')] },
        }),
      )
      await openInput(page)
      await expect(page.getByTestId('input-no-xim')).toHaveText(t('settings.input.noXim'))
    })

    test('while the input method setting is read its select is disabled and says why', async ({
      page,
    }) => {
      await open(
        page,
        inputScenario({
          'config get input.method': {
            script: [{ hold: 'method' }, { out: inputSetting('input.method', 'auto') }],
          },
        }),
      )
      await openInput(page)
      const area = page.getByTestId('setting-input-method-area')
      await reached(page, 'method')
      await expect(
        page.getByTestId('setting-input-method').locator('input[role="combobox"]'),
      ).toBeDisabled()
      await page.mouse.move(0, 0)
      await area.hover()
      const id = await area.getAttribute('aria-describedby')
      expect(id).not.toBeNull()
      await expect(page.locator(`[id="${id}"]`)).toHaveText(t('settings.loading'))
      await release(page, 'method')
      await expect(
        page.getByTestId('setting-input-method').locator('input[role="combobox"]'),
      ).toBeEnabled()
    })

    test('Display offers Automatic, naming the scale ya-line guessed, and 100 to 300 percent', async ({
      page,
    }) => {
      await open(page, scenario())
      await openDisplay(page)
      const select = page.getByTestId('setting-scale')
      await expect(select).toContainText(t('settings.display.scale'))
      await expect(select).toContainText(t('settings.display.scaleAuto', { percent: '150' }))
      await expect(select.locator('.v-messages')).toHaveText(t('settings.display.scaleHint'))
      await select.click()
      await expect(page.getByRole('option')).toHaveText([
        t('settings.display.scaleAuto', { percent: '150' }),
        ...['100', '125', '150', '175', '200', '225', '250', '300'].map((percent) =>
          t('settings.display.percent', { percent }),
        ),
      ])
    })

    test('a scale chosen while the application runs is set through ya-line config set and says it takes effect at a restart', async ({
      page,
    }) => {
      await open(page, {
        ...scenario({
          'config set display.scale 200': { lines: [displayScale('200', 'restart=yes')] },
        }),
        status: [STATUS.running],
      })
      await openDisplay(page)
      await chooseIn(page, 'setting-scale', t('settings.display.percent', { percent: '200' }))
      expect(await count(page, 'config set display.scale 200')).toBe(1)
      await expect(page.getByTestId('setting-scale')).toContainText(
        t('settings.display.percent', { percent: '200' }),
      )
      await expect(page.getByTestId('setting-scale').locator('.v-messages')).toContainText(
        t('settings.restart'),
      )
    })

    test("when the desktop's scale could not be detected, Display says Automatic is 100 percent", async ({
      page,
    }) => {
      await open(page, scenario({ scale: { lines: [scaleLine(100, 'none')] } }))
      await openDisplay(page)
      const select = page.getByTestId('setting-scale')
      await expect(select).toContainText(t('settings.display.scaleAuto', { percent: '100' }))
      await expect(select.locator('.v-messages')).toContainText(
        t('settings.display.scaleUndetected'),
      )
    })

    test('a guess ya-line could not report says why, and Automatic names no scale', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          scale: {
            exitCode: 1,
            lines: ['@@error code=internal/unexpected message="Something went wrong." reason="x"'],
          },
        }),
      )
      await openDisplay(page)
      const select = page.getByTestId('setting-scale')
      await expect(select).toContainText(
        t('settings.display.scaleAutoNamed', { value: t('settings.unknown') }),
      )
      await expect(select.locator('.v-messages')).toContainText(
        t('error.codes.internal/unexpected.message'),
      )
    })

    test('until ya-line has guessed, Automatic names no scale', async ({ page }) => {
      await open(
        page,
        scenario({ scale: { script: [{ hold: 'scale' }, { out: scaleLine(150, 'xft-dpi') }] } }),
      )
      await openDisplay(page)
      await reached(page, 'scale')
      const select = page.getByTestId('setting-scale')
      await expect(select).toContainText(
        t('settings.display.scaleAutoNamed', { value: t('settings.loading') }),
      )
      await expect(select).not.toContainText('150')
      await release(page, 'scale')
      await expect(select).toContainText(t('settings.display.scaleAuto', { percent: '150' }))
    })

    test('Display shows the font of each language, and offers one for a language none covers', async ({
      page,
    }) => {
      await open(page, scenario())
      await openDisplay(page)
      const row = (language: string) => page.getByTestId(`font-${language}`)
      await expect(row('zh-tw')).toContainText(t('settings.display.languages.zh-tw'))
      await expect(row('zh-tw')).toContainText('Noto Sans CJK TC')
      await expect(row('ja')).toContainText('Noto Sans CJK JP')
      await expect(row('th')).toContainText(t('settings.display.languages.th'))
      await expect(row('th')).toContainText(t('settings.display.noFont'))
      await expect(row('emoji')).toContainText(
        t('settings.display.emojiFont', { family: 'Symbola' }),
      )
      const offer = page.getByTestId('offer-noto-sans-thai')
      await expect(offer).toContainText(
        t('settings.display.offer', {
          languages: t('settings.display.languages.th'),
          name: 'Noto Sans Thai',
        }),
      )
      await expect(offer.getByTestId('offer-details')).toHaveText(
        t('settings.display.offerDetails', {
          size: formatBytes(37780, lang.locale),
          licence: 'SIL Open Font License 1.1',
        }),
      )
      // The languages that have a font are offered nothing.
      await expect(page.getByTestId('offer-noto-sans-cjk')).toHaveCount(0)
      await expect(page.getByTestId('fonts-restart')).toHaveCount(0)
      // Nor emoji, which a font in one colour covers.
      await expect(page.getByTestId('offer-noto-emoji')).toHaveCount(0)
    })

    test('Display offers Noto Emoji when no emoji font in one colour covers emoji, and shows it once downloaded', async ({
      page,
    }) => {
      await open(page, {
        ...scenario({
          fonts: { lines: fontsWithoutEmoji() },
          'fonts download noto-emoji': {
            lines: ['@@font-downloaded id=noto-emoji restart=yes', ...fontsWithoutEmoji(true)],
          },
        }),
      })
      await openDisplay(page)
      await expect(page.getByTestId('font-emoji')).toContainText(t('settings.display.noEmojiFont'))
      const offer = page.getByTestId('offer-noto-emoji')
      await expect(offer).toContainText(
        t('settings.display.offer', {
          languages: t('settings.display.languages.emoji'),
          name: 'Noto Emoji',
        }),
      )
      await expect(offer.getByTestId('offer-details')).toHaveText(
        t('settings.display.offerDetails', {
          size: formatBytes(1982596, lang.locale),
          licence: 'SIL Open Font License 1.1',
        }),
      )
      await offer.getByTestId('offer-download').click()
      await expect(page.getByTestId('font-emoji')).toContainText(
        t('settings.display.emojiFont', { family: 'Noto Emoji' }),
      )
      await expect(page.getByTestId('offer-noto-emoji')).toHaveCount(0)
      expect(await count(page, 'fonts download noto-emoji')).toBe(1)
    })

    test('Display says whether emoji can show in colour, and offers the colour font with the credit its licence asks for', async ({
      page,
    }) => {
      const attribution =
        'Twemoji Mozilla 0.7.0. Emoji art from Twemoji, under CC BY 4.0. Changed by ya-line.'
      const twemoji = (downloaded: string): string =>
        `@@font-offer id=twemoji name="Twemoji Mozilla" languages=emoji-colour size=1474284 licence="CC BY 4.0 and Apache License 2.0" licence.url=https://creativecommons.org/licenses/by/4.0/ attribution="${attribution}" url=https://fonts.example/twemoji sha256=${'0'.repeat(64)} downloaded=${downloaded}`
      const colour = (covered: string, family = ''): string[] => [
        ...fonts(),
        fontLine('emoji-colour', covered, family, 'twemoji'),
        twemoji(covered === 'yes' ? 'yes' : 'no'),
      ]
      // A Runtime without the fix: no offer, and why.
      await open(page, {
        ...scenario({ fonts: [{ lines: colour('unavailable') }, { lines: colour('no') }] }),
      })
      await openDisplay(page)
      await expect(page.getByTestId('font-emoji-colour')).toContainText(
        t('settings.display.languages.emoji-colour'),
      )
      await expect(page.getByTestId('font-emoji-colour')).toContainText(
        t('settings.display.colourEmojiUnavailable'),
      )
      await expect(page.getByTestId('offer-twemoji')).toHaveCount(0)
      // The emoji row keeps the font in one colour, which emoji the colour font lacks show in.
      await expect(page.getByTestId('font-emoji')).toContainText(
        t('settings.display.emojiFont', { family: 'Symbola' }),
      )
      // A Runtime with it, chosen while the settings are open: the font is offered.
      await pushStatus(
        page,
        statusLine({ state: 'stopped', installed: 'yes', 'runtime.capabilities': 'colour-emoji' }),
      )
      await expect(page.getByTestId('font-emoji-colour')).toContainText(
        t('settings.display.noColourEmojiFont'),
      )
      await expect(page.getByTestId('offer-twemoji')).toBeVisible()
    })

    test('Display offers the colour emoji font on a Runtime that draws it, credits it, and shows it once downloaded', async ({
      page,
    }) => {
      const attribution =
        'Twemoji Mozilla 0.7.0. Emoji art from Twemoji, under CC BY 4.0. Changed by ya-line.'
      const twemoji = (downloaded: string): string =>
        `@@font-offer id=twemoji name="Twemoji Mozilla" languages=emoji-colour size=1474284 licence="CC BY 4.0 and Apache License 2.0" licence.url=https://creativecommons.org/licenses/by/4.0/ attribution="${attribution}" url=https://fonts.example/twemoji sha256=${'0'.repeat(64)} downloaded=${downloaded}`
      const colour = (covered: string, family = ''): string[] => [
        ...fonts(),
        fontLine('emoji-colour', covered, family, 'twemoji'),
        twemoji(covered === 'yes' ? 'yes' : 'no'),
      ]
      await open(page, {
        ...scenario({
          fonts: { lines: colour('no') },
          'fonts download twemoji': {
            lines: [
              '@@font-downloaded id=twemoji restart=yes',
              ...colour('yes', 'Twemoji Mozilla'),
            ],
          },
        }),
      })
      await openDisplay(page)
      await expect(page.getByTestId('font-emoji-colour')).toContainText(
        t('settings.display.noColourEmojiFont'),
      )
      const offer = page.getByTestId('offer-twemoji')
      await expect(offer).toContainText(
        t('settings.display.offer', {
          languages: t('settings.display.languages.emoji-colour'),
          name: 'Twemoji Mozilla',
        }),
      )
      await expect(offer.getByTestId('offer-details')).toHaveText(
        t('settings.display.offerDetails', {
          size: formatBytes(1474284, lang.locale),
          licence: 'CC BY 4.0 and Apache License 2.0',
        }),
      )
      await expect(offer.getByTestId('offer-attribution')).toHaveText(attribution)
      await offer.getByTestId('offer-download').click()
      await expect(page.getByTestId('font-emoji-colour')).toContainText(
        t('settings.display.colourEmojiFont', { family: 'Twemoji Mozilla' }),
      )
      await expect(page.getByTestId('offer-twemoji')).toHaveCount(0)
      expect(await count(page, 'fonts download twemoji')).toBe(1)
    })

    test('a font downloaded while the application runs shows its progress, then the font, and says it takes effect at a restart', async ({
      page,
    }) => {
      await open(page, {
        ...scenario({
          'fonts download noto-sans-thai': {
            script: [
              { out: '@@progress step=download done=18890 total=37780' },
              { hold: 'download' },
              { out: '@@progress step=download done=37780 total=37780' },
              { out: '@@font-downloaded id=noto-sans-thai restart=yes' },
              ...fontsWithThai().map((line) => ({ out: line })),
            ],
          },
        }),
        status: [STATUS.running],
      })
      await openDisplay(page)
      await page.getByTestId('offer-download').click()
      await reached(page, 'download')
      const progress = page.getByTestId('progress')
      await expect(progress).toHaveAttribute('data-done', '18890')
      await expect(progress).toHaveAttribute('data-total', '37780')
      // The download goes on, and shows, when the settings are closed and opened again.
      await page.getByTestId('settings-close').click()
      await openDisplay(page)
      await expect(progress).toHaveAttribute('data-done', '18890')
      await expect(page.getByTestId('offer-download')).toBeDisabled()
      await release(page, 'download')
      await expect(page.getByTestId('font-th')).toContainText('Noto Sans Thai')
      await expect(page.getByTestId('offer-noto-sans-thai')).toHaveCount(0)
      await expect(page.getByTestId('fonts-restart')).toHaveText(t('settings.restart'))
      expect(await count(page, 'fonts download noto-sans-thai')).toBe(1)
    })

    test('a font downloaded while the application does not run says nothing of a restart', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          'fonts download noto-sans-thai': {
            lines: ['@@font-downloaded id=noto-sans-thai restart=yes', ...fontsWithThai()],
          },
        }),
      )
      await openDisplay(page)
      await page.getByTestId('offer-download').click()
      await expect(page.getByTestId('font-th')).toContainText('Noto Sans Thai')
      await expect(page.getByTestId('fonts-restart')).toHaveCount(0)
    })

    test('a download that fails says why, and the font stays offered', async ({ page }) => {
      await open(
        page,
        scenario({
          'fonts download noto-sans-thai': {
            exitCode: 1,
            lines: [
              '@@error code=fonts/download-failed message="The font could not be downloaded." reason="the server answered 404"',
            ],
          },
        }),
      )
      await openDisplay(page)
      await page.getByTestId('offer-download').click()
      await expect(page.getByTestId('offer-failure')).toContainText(
        t('error.codes.fonts/download-failed.message'),
      )
      await expect(page.getByTestId('font-th')).toContainText(t('settings.display.noFont'))
      await expect(page.getByTestId('offer-download')).toBeEnabled()
      // Why it failed still shows when the settings open again.
      await page.getByTestId('settings-close').click()
      await openDisplay(page)
      await expect(page.getByTestId('offer-download')).toBeEnabled()
      await expect(page.getByTestId('offer-failure')).toBeVisible()
    })

    test('while ya-line looks at the fonts, Display says so and shows none yet', async ({
      page,
    }) => {
      const held = (hold: string): FakeResponse => ({
        script: [{ hold }, ...fonts().map((line) => ({ out: line }))],
      })
      await open(page, scenario({ fonts: [held('fonts'), held('again')] }))
      await openDisplay(page)
      await reached(page, 'fonts')
      await expect(page.getByTestId('fonts-loading')).toHaveText(t('settings.loading'))
      await expect(page.getByTestId('font-zh-tw')).toHaveCount(0)
      await release(page, 'fonts')
      await expect(page.getByTestId('font-zh-tw')).toContainText('Noto Sans CJK TC')
      await expect(page.getByTestId('offer-noto-sans-thai')).toBeVisible()
      // Nor does it show what it found before while it looks again.
      await page.getByTestId('settings-close').click()
      await openDisplay(page)
      await reached(page, 'again')
      await expect(page.getByTestId('fonts-loading')).toHaveText(t('settings.loading'))
      await expect(page.getByTestId('offer-noto-sans-thai')).toHaveCount(0)
      await release(page, 'again')
      await expect(page.getByTestId('offer-noto-sans-thai')).toBeVisible()
    })

    test('a language whose font ya-line could not tell shows as unknown', async ({ page }) => {
      await open(
        page,
        scenario({
          fonts: {
            lines: [
              fontLine('zh-tw', 'unknown', '', 'noto-sans-cjk'),
              fontLine('emoji', 'unknown'),
              offerLine('noto-sans-cjk', 'Noto Sans CJK', 'zh-tw,zh-cn,ja,ko', 19484784),
            ],
          },
        }),
      )
      await openDisplay(page)
      await expect(page.getByTestId('font-zh-tw')).toContainText(t('settings.unknown'))
      await expect(page.getByTestId('font-emoji')).toContainText(t('settings.unknown'))
      await expect(page.getByTestId('offer-noto-sans-cjk')).toHaveCount(0)
    })

    test('fonts ya-line could not report say why', async ({ page }) => {
      await open(
        page,
        scenario({
          fonts: {
            exitCode: 1,
            lines: ['@@error code=internal/unexpected message="Something went wrong." reason="x"'],
          },
        }),
      )
      await openDisplay(page)
      await expect(page.getByTestId('fonts-failure')).toContainText(
        t('error.codes.internal/unexpected.message'),
      )
      await expect(page.getByTestId('font-zh-tw')).toHaveCount(0)
    })

    test('Notifications chooses how new messages announce themselves through ya-line config set', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          'config set notifications.mode native': { lines: [notificationsMode('native')] },
          'config set notifications.mode both': { lines: [notificationsMode('both')] },
        }),
      )
      await openNotifications(page)
      const select = page.getByTestId('setting-notifications')
      await expect(select).toContainText(t('settings.notifications.mode'))
      await expect(select).toContainText(t('settings.notifications.modes.popups'))
      await expect(modeMessagesOf(page)).toHaveText(t('settings.notifications.hint'))
      await chooseMode(page, t('settings.notifications.modes.native'))
      await expect(select).toContainText(t('settings.notifications.modes.native'))
      expect(await count(page, 'config set notifications.mode native')).toBe(1)
      await chooseMode(page, t('settings.notifications.modes.both'))
      await expect(select).toContainText(t('settings.notifications.modes.both'))
      expect(await count(page, 'config set notifications.mode both')).toBe(1)
      await expect(page.getByTestId('notifications-missing')).toHaveCount(0)
    })

    test('Notifications says beside the choice when the desktop has no notification service', async ({
      page,
    }) => {
      await open(page, {
        ...scenario({
          'config set notifications.mode native': { lines: [notificationsMode('native')] },
          'config set notifications.mode popups': { lines: [notificationsMode('popups')] },
        }),
        status: [statusLine({ state: 'stopped', installed: 'yes', notifications: 'none' })],
      })
      await openNotifications(page)
      const missing = page.getByTestId('notifications-missing')
      // The application's own Popups need no service.
      await expect(page.getByTestId('setting-notifications')).toContainText(
        t('settings.notifications.modes.popups'),
      )
      await expect(missing).toHaveCount(0)
      await chooseMode(page, t('settings.notifications.modes.native'))
      await expect(missing).toHaveText(t('settings.notifications.missing'))
      await pushStatus(
        page,
        statusLine({ state: 'stopped', installed: 'yes', notifications: 'service' }),
      )
      await expect(missing).toHaveCount(0)
      await pushStatus(
        page,
        statusLine({ state: 'stopped', installed: 'yes', notifications: 'none' }),
      )
      await expect(missing).toHaveText(t('settings.notifications.missing'))
      await chooseMode(page, t('settings.notifications.modes.popups'))
      await expect(missing).toHaveCount(0)
    })

    test('a notification mode chosen while the application runs says it takes effect at a restart', async ({
      page,
    }) => {
      await open(page, {
        ...scenario({
          'config set notifications.mode native': {
            lines: [notificationsMode('native', 'restart=yes')],
          },
        }),
        status: [STATUS.running],
      })
      await openNotifications(page)
      await chooseMode(page, t('settings.notifications.modes.native'))
      await expect(modeMessagesOf(page)).toContainText(t('settings.restart'))
    })

    test('while the notification mode is read the choice is disabled and says why', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          'config get notifications.mode': {
            script: [{ hold: 'mode' }, { out: notificationsMode('both') }],
          },
        }),
      )
      await openNotifications(page)
      const area = page.getByTestId('setting-notifications-area')
      await reached(page, 'mode')
      await expect(page.getByTestId('setting-notifications').locator('input')).toBeDisabled()
      await expect(modeMessagesOf(page)).toHaveText(t('settings.loading'))
      await page.mouse.move(0, 0)
      await area.hover()
      const id = await area.getAttribute('aria-describedby')
      expect(id).not.toBeNull()
      await expect(page.locator(`[id="${id}"]`)).toHaveText(t('settings.loading'))
      await release(page, 'mode')
      await expect(page.getByTestId('setting-notifications')).toContainText(
        t('settings.notifications.modes.both'),
      )
      await expect(modeMessagesOf(page)).toHaveText(t('settings.notifications.hint'))
    })

    test('while the Tray bridge setting is read the switch is disabled, shows no value and says why', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          'config get tray.bridge': { script: [{ hold: 'tray' }, { out: trayBridge('false') }] },
        }),
      )
      await openSettings(page)
      const area = page.getByTestId('setting-tray-bridge-area')
      await reached(page, 'tray')
      await expect(traySwitch(page)).toBeDisabled()
      await expect(traySwitch(page)).not.toBeChecked()
      await expect(
        page
          .getByTestId('setting-tray-bridge')
          .locator('.v-selection-control--indeterminate, [aria-checked="mixed"]'),
      ).not.toHaveCount(0)
      await expect(trayMessagesOf(page)).toHaveText(t('settings.loading'))
      await page.mouse.move(0, 0)
      await area.hover()
      const id = await area.getAttribute('aria-describedby')
      expect(id).not.toBeNull()
      await expect(page.locator(`[id="${id}"]`)).toHaveText(t('settings.loading'))
      await release(page, 'tray')
      await expect(traySwitch(page)).toBeEnabled()
      await expect(traySwitch(page)).not.toBeChecked()
      await expect(trayMessagesOf(page)).toHaveText(t('settings.general.trayBridgeHint'))
    })

    test('General shows where ya-line keeps its files, measuring each and then its size', async ({
      page,
    }) => {
      await open(page, scenario())
      await openSettings(page)
      await reached(page, 'measure')
      for (const name of Object.keys(PLACES) as (keyof typeof PLACES)[]) {
        const row = page.getByTestId(`place-${name}`)
        await expect(row).toContainText(t(`settings.general.places.${name}`))
        await expect(row.getByTestId('place-path')).toHaveText(PLACES[name])
        await expect(row.getByTestId('place-size')).toHaveText(t('settings.general.size.measuring'))
        await expect(row).toHaveAttribute('data-state', 'measuring')
      }
      await release(page, 'measure')
      await expect(page.getByTestId('place-config').getByTestId('place-size')).toHaveText(
        formatBytes(8192, code),
      )
      await expect(page.getByTestId('place-data').getByTestId('place-size')).toHaveText(
        formatBytes(943216000, code),
      )
      await expect(page.getByTestId('place-cache').getByTestId('place-size')).toHaveText(
        t('settings.general.size.absent'),
      )
      await expect(page.getByTestId('place-logs').getByTestId('place-size')).toHaveText(
        t('settings.unknown'),
      )
      await expect(page.getByTestId('places-error')).toHaveCount(0)
    })

    test('a list of places ya-line could not give says why, and no size is guessed', async ({
      page,
    }) => {
      await open(page, scenario({ paths: { unavailable: true } }))
      await openSettings(page)
      await expect(page.getByTestId('places-error')).toHaveText(t('error.noYaLine'))
      for (const name of Object.keys(PLACES)) {
        const row = page.getByTestId(`place-${name}`)
        // Neither a path nor a size is coming, and neither is shown as still on its way.
        await expect(row.getByTestId('place-path')).toHaveText(t('settings.unknown'))
        await expect(row.getByTestId('place-size')).toHaveText(t('settings.unknown'))
      }
    })

    test('without ya-line the settings cannot be opened, and the button says why', async ({
      page,
    }) => {
      await open(page, { unavailable: true })
      const button = page.getByTestId('open-settings')
      await expect(button).toBeDisabled()
      await page.mouse.move(0, 0)
      const area = page.getByTestId('open-settings-area')
      await area.hover()
      await expect(area).toHaveAttribute('aria-describedby', /.+/)
      const id = await area.getAttribute('aria-describedby')
      await expect(page.locator(`[id="${id}"]`)).toHaveText(t('action.why.noYaLine'))
    })
  })
}

/** `ya-line folders`: a Shared folder. */
const folderLine = (
  kind: string,
  windows: string,
  shared: string,
  host: string,
  exists = 'yes',
  extra = '',
): string =>
  `@@folder kind=${kind} windows=${windows} shared=${shared} host=${host} exists=${exists} prefix=${shared === 'yes' && exists === 'yes' ? 'link' : 'folder'}${extra}`

/** What the line of a folder whose file system gave no answer says besides. */
const NO_ANSWER = ' answers=no'

const PERSONAL = [
  ['desktop', 'Desktop'],
  ['documents', 'Documents'],
  ['downloads', 'Downloads'],
  ['pictures', 'Pictures'],
  ['videos', 'Videos'],
] as const

/** The five personal folders, shared, each the Host's own; `change` replaces some of them. */
const folderLines = (change: Record<string, string> = {}, drives: string[] = []): string[] => [
  ...PERSONAL.map(
    ([kind, windows]) =>
      change[kind] ?? folderLine(kind, windows, 'yes', `/home/someone/${windows}`),
  ),
  ...drives,
]

const driveLine = (letter: string, host: string, exists = 'yes'): string =>
  folderLine('drive', `${letter.toUpperCase()}:`, 'yes', host, exists, ` letter=${letter}`)

async function openFiles(page: Page): Promise<void> {
  await openSettings(page)
  await page.getByTestId('tab-files').click()
  await expect(page.getByTestId('panel-files')).toBeVisible()
}

for (const lang of LANGUAGES) {
  const t = (key: string, params?: Record<string, string>) => tr(lang.messages, key, params)

  test.describe(`Files, in ${lang.name}`, () => {
    test.use({ language: lang })

    test('Files lists the Shared folders and says in one sentence that they are tidiness, not security', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          folders: {
            lines: folderLines({
              pictures: folderLine('pictures', 'Pictures', 'no', '/home/someone/Pictures'),
              videos: folderLine('videos', 'Videos', 'yes', '/home/someone/Videos', 'no'),
              documents: folderLine('documents', 'Documents', 'yes', '/srv/docs', 'no', NO_ANSWER),
              desktop: folderLine('desktop', 'Desktop', 'yes', '', 'no'),
            }),
          },
        }),
      )
      await openFiles(page)
      await expect(page.getByTestId('files-statement')).toHaveText(t('settings.files.statement'))
      const folder = (kind: string) => page.getByTestId(`folder-${kind}`)
      await expect(folder('downloads')).toContainText(t('settings.files.personal.downloads'))
      await expect(folder('downloads')).toContainText('/home/someone/Downloads')
      await expect(folder('downloads').locator('input')).toBeChecked()
      await expect(folder('pictures').locator('input')).not.toBeChecked()
      await expect(folder('pictures')).toContainText(t('settings.files.notShared'))
      await expect(folder('videos')).toContainText(
        t('settings.files.missing', { path: '/home/someone/Videos' }),
      )
      await expect(folder('documents')).toContainText(
        t('settings.files.noAnswer', { path: '/srv/docs' }),
      )
      await expect(folder('desktop')).toContainText(t('settings.files.notLocated'))
      await expect(page.getByTestId('drives-none')).toHaveText(t('settings.files.noDrives'))
      await expect(page.getByTestId('files-restart')).toHaveCount(0)
    })

    test('Files says how folders the application opens show, native by default, and changes it through ya-line config set', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          folders: { lines: folderLines() },
          'config set folders.open_with wine': { lines: [openWithLine('wine')] },
          'config set folders.open_with command': { lines: [openWithLine('command')] },
        }),
      )
      await openFiles(page)
      const select = page.getByTestId('setting-open-with')
      await expect(select).toContainText(t('settings.files.openModes.native'))
      await expect(select.locator('.v-messages')).toHaveText(t('settings.files.openHints.native'))
      await expect(page.getByTestId('open-command')).toHaveCount(0)
      await chooseIn(page, 'setting-open-with', t('settings.files.openModes.wine'))
      expect(await count(page, 'config set folders.open_with wine')).toBe(1)
      await expect(select.locator('.v-messages')).toHaveText(t('settings.files.openHints.wine'))
      await expect(page.getByTestId('open-command')).toHaveCount(0)
      await chooseIn(page, 'setting-open-with', t('settings.files.openModes.command'))
      expect(await count(page, 'config set folders.open_with command')).toBe(1)
      await expect(select.locator('.v-messages')).toHaveText(t('settings.files.openHints.command'))
      // The command field comes with the choice, and says there is no command yet.
      const field = page.getByTestId('setting-open-command')
      await expect(field.locator('.v-messages')).toContainText(t('settings.files.commandNone'))
      await expect(field.locator('.v-messages')).toContainText(t('settings.files.commandHint'))
      // A running application uses the choice from its next folder on: nothing waits for a
      // restart.
      await expect(page.getByTestId('files-restart')).toHaveCount(0)
    })

    test('Files says how files the application opens open, native by default, and changes it through ya-line config set', async ({
      page,
    }) => {
      // While the application runs.
      await open(page, {
        ...scenario({
          folders: { lines: folderLines() },
          'config set files.open_with wine': { lines: [filesOpenWithLine('wine', 'yes')] },
        }),
        status: [STATUS.running],
      })
      await openFiles(page)
      const select = page.getByTestId('setting-files-open-with')
      await expect(select).toContainText(t('settings.files.fileModes.native'))
      await expect(select.locator('.v-messages')).toHaveText(t('settings.files.fileHints.native'))
      await chooseIn(page, 'setting-files-open-with', t('settings.files.fileModes.wine'))
      expect(await count(page, 'config set files.open_with wine')).toBe(1)
      // The Prefix's file types change at the next start: the choice says so.
      await expect(select.locator('.v-messages')).toContainText(t('settings.files.fileHints.wine'))
      await expect(select.locator('.v-messages')).toContainText(t('settings.restart'))
    })

    test("Files says whose file dialogs the application shows, the desktop's own by default, and changes it through ya-line config set", async ({
      page,
    }) => {
      // While the application runs.
      await open(page, {
        ...scenario({
          folders: { lines: folderLines() },
          'config set folders.dialogs wine': { lines: [dialogsLine('wine', 'yes')] },
        }),
        status: [STATUS.running],
      })
      await openFiles(page)
      const select = page.getByTestId('setting-dialogs')
      await expect(select).toContainText(t('settings.files.dialogModes.native'))
      await expect(select.locator('.v-messages')).toHaveText(t('settings.files.dialogHints.native'))
      await chooseIn(page, 'setting-dialogs', t('settings.files.dialogModes.wine'))
      expect(await count(page, 'config set folders.dialogs wine')).toBe(1)
      // The application's dialogs change at its next start: the choice says so.
      await expect(select.locator('.v-messages')).toContainText(
        t('settings.files.dialogHints.wine'),
      )
      await expect(select.locator('.v-messages')).toContainText(t('settings.restart'))
    })

    test('Files saves the command through ya-line config set, with the button or Enter, and only once it changed', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          folders: { lines: folderLines() },
          'config get folders.open_with': { lines: [openWithLine('command')] },
          'config set folders.open_command dolphin --select %f': {
            lines: [openCommandLine('dolphin --select %f')],
          },
          'config set folders.open_command nautilus %d': {
            lines: [openCommandLine('nautilus %d')],
          },
        }),
      )
      await openFiles(page)
      const input = page.getByTestId('setting-open-command').locator('input')
      const save = page.getByTestId('open-command-save')
      await expect(input).toHaveValue('')
      await expect(save).toBeDisabled()
      await page.mouse.move(0, 0)
      const area = page.getByTestId('open-command-save-area')
      await area.hover()
      await expect(area).toHaveAttribute('aria-describedby', /.+/)
      const id = await area.getAttribute('aria-describedby')
      await expect(page.locator(`[id="${id}"]`)).toHaveText(t('settings.files.saveNeedsChange'))
      await input.fill('dolphin --select %f')
      await expect(save).toBeEnabled()
      await save.click()
      expect(await count(page, 'config set folders.open_command dolphin --select %f')).toBe(1)
      await expect(save).toBeDisabled()
      await expect(
        page.getByTestId('setting-open-command').locator('.v-messages'),
      ).not.toContainText(t('settings.files.commandNone'))
      await input.fill('nautilus %d')
      await acceptComposed(input)
      expect(await count(page, 'config set folders.open_command nautilus %d')).toBe(0)
      await expect(input).toHaveValue('nautilus %d')
      await input.press('Enter')
      expect(await count(page, 'config set folders.open_command nautilus %d')).toBe(1)
      await expect(input).toHaveValue('nautilus %d')
      // Enter on a command that did not change runs nothing.
      await input.press('Enter')
      expect(await count(page, 'config set folders.open_command nautilus %d')).toBe(1)
    })

    test('a command ya-line refuses says why beside the field and keeps what was typed', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          folders: { lines: folderLines() },
          'config get folders.open_with': { lines: [openWithLine('command')] },
          "config set folders.open_command fm 'x": {
            exitCode: 2,
            lines: [
              '@@error code=config/invalid-value message="That value is not allowed for this setting." reason="folders.open_command: a single quote is not closed"',
            ],
          },
        }),
      )
      await openFiles(page)
      const input = page.getByTestId('setting-open-command').locator('input')
      await input.fill("fm 'x")
      await page.getByTestId('open-command-save').click()
      await expect(page.getByTestId('setting-open-command').locator('.v-messages')).toHaveText(
        t('error.codes.config/invalid-value.message'),
      )
      await expect(input).toHaveValue("fm 'x")
    })

    test('Files stops sharing a folder through ya-line config set, and says a running application sees it at a restart', async ({
      page,
    }) => {
      await open(page, {
        ...scenario({
          folders: [
            { lines: folderLines() },
            {
              lines: folderLines({
                downloads: folderLine('downloads', 'Downloads', 'no', '/home/someone/Downloads'),
              }),
            },
          ],
          'config set folders.downloads false': { lines: [] },
        }),
        status: [STATUS.running],
      })
      await openFiles(page)
      await page.getByTestId('folder-downloads').locator('input').click()
      expect(await count(page, 'config set folders.downloads false')).toBe(1)
      await expect(page.getByTestId('folder-downloads').locator('input')).not.toBeChecked()
      await expect(page.getByTestId('files-restart')).toHaveText(t('settings.restart'))
    })

    test('Files shares another folder through ya-line, which picks its letter, and stops sharing it', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          folders: [
            { lines: folderLines() },
            { lines: folderLines({}, [driveLine('d', '/home/someone/Projects')]) },
            { lines: folderLines() },
            { lines: folderLines({}, [driveLine('d', '/home/someone/Projects')]) },
          ],
          'folders share /home/someone/Projects': { lines: [] },
          'config unset folders.drive.d': { lines: [] },
        }),
      )
      await openFiles(page)
      const area = page.getByTestId('drive-add-area')
      const reason = async (): Promise<string | null> => {
        await page.mouse.move(0, 0)
        await area.hover()
        const id = await area.getAttribute('aria-describedby')
        return id === null ? null : page.locator(`[id="${id}"]`).textContent()
      }
      // Disabled, and saying why, until the field holds a folder ya-line would take.
      await expect(page.getByTestId('drive-add')).toBeDisabled()
      await expect.poll(reason).toBe(t('settings.files.addNeedsPath'))
      const input = page.getByTestId('drive-path').locator('input')
      for (const refused of ['relative/path', '/', '/..']) {
        await input.fill(refused)
        await expect(page.getByTestId('drive-add')).toBeDisabled()
      }
      await input.fill('/home/someone/Projects')
      await acceptComposed(input)
      expect(await count(page, 'folders share /home/someone/Projects')).toBe(0)
      await expect(input).toHaveValue('/home/someone/Projects')
      await page.getByTestId('drive-add').click()
      expect(await count(page, 'folders share /home/someone/Projects')).toBe(1)
      await expect(page.getByTestId('drive-d')).toContainText('D:')
      await expect(page.getByTestId('drive-d')).toContainText('/home/someone/Projects')
      // Changed while the application does not run: nothing waits for a restart.
      await expect(page.getByTestId('files-restart')).toHaveCount(0)
      await page.getByTestId('drive-d-remove').click()
      expect(await count(page, 'config unset folders.drive.d')).toBe(1)
      await expect(page.getByTestId('drives-none')).toBeVisible()
      // Enter in the field adds the folder as the button does.
      await input.fill('/home/someone/Projects')
      await input.press('Enter')
      expect(await count(page, 'folders share /home/someone/Projects')).toBe(2)
      await expect(page.getByTestId('drive-d')).toBeVisible()
    })

    test('Files says why a folder is not shared and where the files from before went', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          folders: {
            lines: folderLines(
              {
                downloads: folderLine('downloads', 'Downloads', 'yes', '/', 'yes', ' refused=root'),
                documents: folderLine(
                  'documents',
                  'Documents',
                  'yes',
                  '/home/someone/.local/share/ya-line/prefix/x',
                  'yes',
                  ' refused=prefix',
                ),
                pictures: folderLine(
                  'pictures',
                  'Pictures',
                  'yes',
                  '/home/someone/Pictures',
                  'yes',
                  ' kept="Pictures (kept), Pictures (kept 2)"',
                ),
              },
              [
                driveLine('d', '/home/someone/Gone', 'no'),
                folderLine('drive', 'E:', 'yes', '/', 'yes', ' letter=e refused=root'),
                '@@folder kind=drive windows=F: shared=yes host=/home/someone/Media exists=yes prefix=other-link letter=f',
                folderLine('drive', 'G:', 'yes', '/srv/films', 'no', ` letter=g${NO_ANSWER}`),
              ],
            ),
          },
          'folders share /home/someone/More': {
            exitCode: 1,
            lines: [
              '@@error code=folders/no-free-letter message="No drive letter is free." reason="every letter from D to Y is taken"',
            ],
          },
        }),
      )
      await openFiles(page)
      const folder = (kind: string) => page.getByTestId(`folder-${kind}`)
      await expect(folder('downloads')).toContainText(t('settings.files.refusedRoot'))
      await expect(folder('documents')).toContainText(
        t('settings.files.refusedPrefix', { path: '/home/someone/.local/share/ya-line/prefix/x' }),
      )
      await expect(folder('pictures')).toContainText('/home/someone/Pictures')
      await expect(folder('pictures')).toContainText(
        t('settings.files.kept', { names: 'Pictures (kept)”, “Pictures (kept 2)' }),
      )
      await expect(page.getByTestId('drive-d')).toContainText(
        t('settings.files.driveMissing', { path: '/home/someone/Gone' }),
      )
      await expect(page.getByTestId('drive-e')).toContainText(t('settings.files.driveRefusedRoot'))
      await expect(page.getByTestId('drive-f')).toContainText(
        t('settings.files.driveTaken', { path: '/home/someone/Media' }),
      )
      await expect(page.getByTestId('drive-g')).toContainText(
        t('settings.files.driveNoAnswer', { path: '/srv/films' }),
      )
      // Each sentence shows whole, with what to do at its end.
      for (const letter of ['d', 'e', 'f', 'g']) {
        const about = page.getByTestId(`drive-${letter}`).locator('.v-list-item-subtitle')
        expect(await about.evaluate((el) => el.scrollHeight - el.clientHeight)).toBe(0)
      }
      // No letter left: ya-line says so, and nothing is added.
      await page.getByTestId('drive-path').locator('input').fill('/home/someone/More')
      await page.getByTestId('drive-add').click()
      await expect(page.getByTestId('files-failure')).toContainText(
        t('error.codes.folders/no-free-letter.message'),
      )
    })

    test('a list ya-line could not give says why, and no folder shows', async ({ page }) => {
      await open(page, scenario({ folders: { lines: [], exitCode: 1 } }))
      await openFiles(page)
      await expect(page.getByTestId('files-failure')).toBeVisible()
      await expect(page.getByTestId('folder-downloads')).toHaveCount(0)
    })
  })
}

/** `ya-line runtime list`: one Runtime. */
const runtimeLine = (fields: Record<string, string>): string => {
  const all: Record<string, string> = {
    id: 'kron4ek-11.21-wow64',
    source: 'managed',
    installed: 'yes',
    selected: 'no',
    recommended: 'no',
    version: '11.21',
    path: '/data/runtimes/kron4ek-11.21-wow64/bin/wine',
    kept: '',
    size: '',
    ...fields,
  }
  const pairs = Object.entries(all).map(([key, value]) => `${key}=${value === '' ? '""' : value}`)
  return `@@runtime ${pairs.join(' ')}`
}

/** A Session running on the Managed runtime 11.21, with these status values over those. */
const runningOn = (fields: Record<string, string> = {}): string =>
  statusLine({
    state: 'running',
    session: 'running',
    supervisor: 'running',
    installed: 'yes',
    'runtime.state': 'ready',
    'runtime.version': '11.21',
    ...fields,
  })

async function openRuntime(page: Page): Promise<void> {
  await openSettings(page)
  await page.getByTestId('tab-runtime').click()
  await expect(page.getByTestId('panel-runtime')).toBeVisible()
}

for (const lang of LANGUAGES) {
  const t = (key: string, params?: Record<string, string>) => tr(lang.messages, key, params)

  test.describe(`Runtime, in ${lang.name}`, () => {
    test.use({ language: lang })

    test('Runtime offers the update the list recommends, with its size, and downloads only when asked', async ({
      page,
    }) => {
      await open(page, {
        ...scenario({
          'runtime list': [
            {
              lines: [
                runtimeLine({ kept: 'current', selected: 'yes', size: '512000000' }),
                runtimeLine({
                  id: 'kron4ek-11.22-wow64',
                  installed: 'no',
                  recommended: 'yes',
                  version: '',
                  path: '',
                }),
              ],
            },
            {
              lines: [
                runtimeLine({ kept: 'previous', size: '512000000' }),
                runtimeLine({
                  id: 'kron4ek-11.22-wow64',
                  recommended: 'yes',
                  selected: 'yes',
                  version: '11.22',
                  kept: 'current',
                  size: '530000000',
                }),
              ],
            },
          ],
          'runtime update': {
            script: [
              { out: '@@progress step=download done=42500000 total=85000000' },
              { hold: 'update' },
              { out: '@@progress step=unpack done=0 total=0' },
              {
                out: runtimeLine({ id: 'kron4ek-11.22-wow64', selected: 'yes', version: '11.22' }),
              },
            ],
          },
        }),
        status: [
          runningOn({
            'runtime.update': 'kron4ek-11.22-wow64',
            'runtime.update.version': '11.22',
            'runtime.update.size': '85000000',
          }),
        ],
      })
      await openRuntime(page)
      await expect(page.getByTestId('runtime-in-use')).toHaveText(
        t('status.summary.wine', { version: '11.21' }),
      )
      await expect(page.getByTestId('runtime-unlisted')).toHaveCount(0)
      await expect(page.getByTestId('runtime-offer')).toContainText(
        t('settings.runtime.offer', { runtime: t('status.summary.wine', { version: '11.22' }) }),
      )
      await expect(page.getByTestId('runtime-update')).toHaveText(
        t('settings.runtime.update', { size: formatBytes(85000000, lang.locale) }),
      )
      await expect(page.getByTestId('runtime-kept-kron4ek-11.21-wow64')).toContainText(
        t('settings.runtime.current'),
      )
      await expect(page.getByTestId('runtime-kept-kron4ek-11.21-wow64')).toContainText(
        formatBytes(512000000, lang.locale),
      )
      // Nothing is downloaded until the update is pressed.
      expect(await count(page, 'runtime update')).toBe(0)
      await page.getByTestId('runtime-update').click()
      await reached(page, 'update')
      // The main view's notice, behind the settings, follows the same update.
      const progress = page.getByTestId('panel-runtime').getByTestId('progress')
      await expect(progress).toHaveAttribute('data-done', '42500000')
      await expect(page.getByTestId('runtime-update')).toBeDisabled()
      await release(page, 'update')
      await expect(progress).toHaveCount(0)
      expect(await count(page, 'runtime update')).toBe(1)
      await expect(page.getByTestId('runtime-kept-kron4ek-11.22-wow64')).toContainText(
        t('settings.runtime.current'),
      )
      await expect(page.getByTestId('runtime-kept-kron4ek-11.21-wow64')).toContainText(
        t('settings.runtime.previous'),
      )
      // Made while the application runs: it takes effect at a restart.
      await expect(page.getByTestId('runtime-restart')).toHaveText(t('settings.restart'))
    })

    test('Runtime goes back to the Runtime kept from before the last update', async ({ page }) => {
      await open(page, {
        ...scenario({
          'runtime list': {
            lines: [
              runtimeLine({ kept: 'current', selected: 'yes', size: '512000000' }),
              runtimeLine({
                id: 'kron4ek-11.20-wow64',
                version: '11.20',
                kept: 'previous',
                size: '500000000',
              }),
            ],
          },
          'runtime rollback': {
            lines: [runtimeLine({ id: 'kron4ek-11.20-wow64', version: '11.20', selected: 'yes' })],
          },
        }),
        status: [runningOn({ 'runtime.previous': 'kron4ek-11.20-wow64' })],
      })
      await openRuntime(page)
      await expect(page.getByTestId('runtime-offer')).toHaveCount(0)
      await expect(page.getByTestId('runtime-previous')).toContainText(
        t('settings.runtime.rollbackHint'),
      )
      const back = page.getByTestId('runtime-rollback')
      await expect(back).toHaveText(
        t('settings.runtime.rollback', {
          runtime: t('status.summary.wine', { version: '11.20' }),
        }),
      )
      await back.click()
      expect(await count(page, 'runtime rollback')).toBe(1)
      await expect(page.getByTestId('runtime-restart')).toHaveText(t('settings.restart'))
    })

    test('Runtime tells two kept Runtimes of one Wine version apart by their revision', async ({
      page,
    }) => {
      const current = 'kron4ek-11.21-wow64-ya-line4'
      const previous = 'kron4ek-11.21-wow64-ya-line3'
      await open(page, {
        ...scenario({
          'runtime list': {
            lines: [
              runtimeLine({ id: current, kept: 'current', selected: 'yes', size: '512000000' }),
              runtimeLine({ id: previous, kept: 'previous', size: '500000000' }),
            ],
          },
        }),
        status: [runningOn({ 'runtime.id': current, 'runtime.previous': previous })],
      })
      await openRuntime(page)
      const named = (revision: string): string =>
        t('status.summary.wineRevision', { version: '11.21', revision })
      await expect(page.getByTestId(`runtime-kept-${current}`)).toContainText(named('ya-line4'))
      await expect(page.getByTestId(`runtime-kept-${previous}`)).toContainText(named('ya-line3'))
      await expect(page.getByTestId('runtime-rollback')).toHaveText(
        t('settings.runtime.rollback', { runtime: named('ya-line3') }),
      )
    })

    test("Runtime takes the system's Wine or a Wine at a path, and says why it refuses one", async ({
      page,
    }) => {
      await open(page, {
        ...scenario({
          'runtime list': {
            lines: [
              runtimeLine({ kept: 'current', selected: 'yes', size: '512000000' }),
              runtimeLine({
                id: 'system',
                source: 'system',
                version: '9.0',
                path: '/usr/bin/wine',
              }),
            ],
          },
          'runtime use system': { lines: [] },
          'runtime use /opt/no-wine': {
            exitCode: 1,
            lines: [
              '@@error code=runtime/not-found message="There is no such Runtime." reason="there is no Wine at /opt/no-wine"',
            ],
          },
        }),
      })
      await openRuntime(page)
      const area = page.getByTestId('runtime-path-use-area')
      const reason = async (): Promise<string | null> => {
        await page.mouse.move(0, 0)
        await area.hover()
        const id = await area.getAttribute('aria-describedby')
        return id === null ? null : page.locator(`[id="${id}"]`).textContent()
      }
      await expect(page.getByTestId('runtime-path-use')).toBeDisabled()
      await expect.poll(reason).toBe(t('settings.runtime.pathNeeded'))
      const input = page.getByTestId('runtime-path').locator('input')
      await input.fill('/opt/no-wine')
      await acceptComposed(input)
      expect(await count(page, 'runtime use /opt/no-wine')).toBe(0)
      await expect(input).toHaveValue('/opt/no-wine')
      await page.getByTestId('runtime-path-use').click()
      expect(await count(page, 'runtime use /opt/no-wine')).toBe(1)
      await expect(page.getByTestId('runtime-failure')).toContainText(
        t('error.codes.runtime/not-found.message'),
      )
      // The refused path stays, and Enter in the field tries it as the button does.
      await expect(page.getByTestId('runtime-path-use')).toBeEnabled()
      await input.press('Enter')
      expect(await count(page, 'runtime use /opt/no-wine')).toBe(2)
      await expect(page.getByTestId('runtime-use-system')).toHaveText(
        t('settings.runtime.useSystem', { version: '9.0' }),
      )
      await page.getByTestId('runtime-use-system').click()
      expect(await count(page, 'runtime use system')).toBe(1)
    })

    test("Runtime on the system's Wine says the list does not know it, and goes back to the recommended one", async ({
      page,
    }) => {
      await open(page, {
        ...scenario({
          'runtime list': {
            lines: [
              runtimeLine({ kept: 'current', size: '512000000' }),
              runtimeLine({
                id: 'system',
                source: 'system',
                selected: 'yes',
                version: '9.0',
                path: '/usr/bin/wine',
              }),
            ],
          },
          'runtime use recommended': { lines: [] },
          'config get runtime.selected': { lines: [runtimeSelected('system')] },
        }),
        status: [
          runningOn({
            'runtime.id': 'system',
            'runtime.source': 'system',
            'runtime.version': '9.0',
          }),
        ],
      })
      await openRuntime(page)
      await expect(page.getByTestId('runtime-in-use')).toHaveText(
        t('status.summary.systemWine', { version: '9.0' }),
      )
      await expect(page.getByTestId('runtime-unlisted')).toHaveText(t('settings.runtime.unlisted'))
      await page.getByTestId('runtime-use-recommended').click()
      expect(await count(page, 'runtime use recommended')).toBe(1)
    })

    test("what the selected Runtime lacks of ya-line's fixes is said under it, and before another Wine is chosen", async ({
      page,
    }) => {
      const on = (source: string, capabilities: string): string =>
        runningOn({
          'runtime.id': source === 'managed' ? 'kron4ek-11.21-wow64' : source,
          'runtime.source': source,
          'runtime.capabilities': capabilities,
        })
      await open(page, {
        ...scenario({
          'runtime list': { lines: [runtimeLine({ kept: 'current', selected: 'yes' })] },
        }),
        status: [on('managed', 'none')],
      })
      await openRuntime(page)
      const lacks = page.getByTestId('runtime-lacks')
      // Each fix's symptom, in the order the window lists them, and a list of some in the
      // window's language, joined by its separators.
      const symptom = Object.fromEntries(
        [
          ['calls', 'calls'],
          ['colour-emoji', 'colourEmoji'],
          ['video-messages', 'videoMessages'],
          ['monitor-layouts', 'monitorLayouts'],
          ['tiled-windows', 'tiledWindows'],
          ['dropped-files', 'droppedFiles'],
          ['work-area', 'workArea'],
          ['pasted-files', 'pastedFiles'],
          ['file-chooser', 'fileChooser'],
          ['screen-capture', 'screenCapture'],
        ].map(([name, key]) => [name, t(`settings.runtime.symptoms.${key}`)]),
      )
      const every = Object.keys(symptom)
      const listed = (names: string[]): string =>
        names
          .slice(0, -1)
          .map((name) => symptom[name])
          .join(t('settings.runtime.lacks.separator')) +
        t('settings.runtime.lacks.lastSeparator') +
        symptom[names[names.length - 1]]
      const lacking = (...names: string[]): string =>
        t('settings.runtime.lacks.many', { list: listed(names) })
      await expect(lacks).toHaveText(lacking(...every))
      await expect(page.getByTestId('runtime-other-lacks')).toHaveText(
        t('settings.runtime.otherLacks', { list: listed(every) }),
      )
      await pushStatus(page, on('managed', 'calls'))
      await expect(lacks).toHaveText(lacking(...every.slice(1)))
      await pushStatus(page, on('managed', 'calls,colour-emoji'))
      await expect(lacks).toHaveText(lacking(...every.slice(2)))
      // The third revision of ya-line's Runtime, before the X11 driver's fixes.
      await pushStatus(page, on('managed', 'calls,colour-emoji,video-messages'))
      await expect(lacks).toHaveText(lacking(...every.slice(3)))
      // A Runtime with the first five fixes alone lacks the files, the dialogs and the capture.
      await pushStatus(
        page,
        on('managed', 'calls,colour-emoji,video-messages,monitor-layouts,tiled-windows'),
      )
      await expect(lacks).toHaveText(lacking(...every.slice(5)))
      await pushStatus(page, on('managed', every.slice(1).join(',')))
      await expect(lacks).toHaveText(t('settings.runtime.lacks.one', { 0: symptom.calls }))
      // ya-line's recommended Runtime has every fix: nothing is said.
      await pushStatus(page, on('managed', every.join(',')))
      await expect(lacks).toHaveCount(0)
      // The system's Wine, or one at a path: ya-line cannot tell.
      await pushStatus(page, on('system', 'unknown'))
      await expect(lacks).toHaveText(t('settings.runtime.lacks.unknown', { list: listed(every) }))
      await pushStatus(page, on('path', 'unknown'))
      await expect(lacks).toHaveText(t('settings.runtime.lacks.unknown', { list: listed(every) }))
      // A selection that cannot be read says nothing of fixes: ya-line reports no source then.
      await pushStatus(
        page,
        statusLine({
          state: 'unknown',
          'runtime.id': '',
          'runtime.source': '',
          'runtime.state': 'unknown',
          'runtime.capabilities': 'unknown',
        }),
      )
      await expect(lacks).toHaveCount(0)
      // The sentence before the choice stays whatever is selected.
      await expect(page.getByTestId('runtime-other-lacks')).toBeVisible()
    })

    test('a system without Wine of its own: the button stays, disabled, and says why', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          'runtime list': { lines: [runtimeLine({ kept: 'current', selected: 'yes' })] },
        }),
      )
      await openRuntime(page)
      const area = page.getByTestId('runtime-use-system-area')
      await expect(page.getByTestId('runtime-use-system')).toBeDisabled()
      await expect(page.getByTestId('runtime-use-system')).toHaveText(
        t('settings.runtime.useSystemNone'),
      )
      await page.mouse.move(0, 0)
      await area.hover()
      const id = await area.getAttribute('aria-describedby')
      await expect(page.locator(`[id="${id}"]`)).toHaveText(t('settings.runtime.noSystem'))
    })
  })
}

for (const lang of LANGUAGES) {
  const t = (key: string, params?: Record<string, string>) => tr(lang.messages, key, params)

  test.describe(`Runtime, what is true now, in ${lang.name}`, () => {
    test.use({ language: lang })

    /** The tooltip a disabled control's area shows. */
    async function reasonOf(page: Page, area: string): Promise<string | null> {
      const at = page.getByTestId(area)
      await page.mouse.move(0, 0)
      await at.hover()
      const id = await at.getAttribute('aria-describedby')
      return id === null ? null : page.locator(`[id="${id}"]`).textContent()
    }

    test('with nothing to go back to and the recommended Runtime selected, the buttons say why they are disabled', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          'runtime list': { lines: [runtimeLine({ kept: 'current', selected: 'yes' })] },
        }),
      )
      await openRuntime(page)
      await expect(page.getByTestId('runtime-rollback')).toBeDisabled()
      await expect(page.getByTestId('runtime-rollback')).toHaveText(
        t('settings.runtime.rollbackGeneric'),
      )
      await expect
        .poll(() => reasonOf(page, 'runtime-rollback-area'))
        .toBe(t('settings.runtime.noPrevious'))
      await expect(page.getByTestId('runtime-use-recommended')).toBeDisabled()
      await expect
        .poll(() => reasonOf(page, 'runtime-use-recommended-area'))
        .toBe(t('settings.runtime.followingRecommended'))
      await expect(page.getByTestId('runtime-kept-kron4ek-11.21-wow64')).toContainText(
        t('settings.runtime.selectedTag'),
      )
    })

    test('after an update made while the application runs, it says the application runs on the Runtime it started with, and an update kept already downloads nothing', async ({
      page,
    }) => {
      await open(page, {
        ...scenario({
          'runtime list': {
            lines: [
              runtimeLine({ kept: 'previous', size: '512000000' }),
              runtimeLine({
                id: 'kron4ek-11.22-wow64',
                version: '11.22',
                kept: 'current',
                selected: 'yes',
              }),
            ],
          },
        }),
        status: [
          runningOn({
            stamp: 'foreign',
            'runtime.id': 'kron4ek-11.22-wow64',
            'runtime.version': '11.22',
            'runtime.previous': 'kron4ek-11.21-wow64',
            'runtime.update': 'kron4ek-11.23-wow64',
            'runtime.update.version': '11.23',
            'runtime.update.size': '0',
          }),
        ],
      })
      await openRuntime(page)
      await expect(page.getByTestId('runtime-in-use')).toHaveText(
        t('status.summary.wine', { version: '11.22' }),
      )
      await expect(page.getByTestId('runtime-next-start')).toHaveText(
        t('settings.runtime.nextStart'),
      )
      await expect(page.getByTestId('runtime-update')).toHaveText(t('settings.runtime.updateKept'))
      await expect(page.getByTestId('runtime-rollback')).toHaveText(
        t('settings.runtime.rollback', {
          runtime: t('status.summary.wine', { version: '11.21' }),
        }),
      )
    })
  })
}

/** The reason the tooltip of `area` gives, as a person hovering it reads it. */
async function reasonAt(page: Page, area: string): Promise<string | null> {
  const at = page.getByTestId(area)
  await page.mouse.move(0, 0)
  await at.hover()
  const id = await at.getAttribute('aria-describedby')
  return id === null ? null : page.locator(`[id="${id}"]`).textContent()
}

async function openMaintenance(page: Page): Promise<void> {
  await openSettings(page)
  await page.getByTestId('tab-maintenance').click()
  await expect(page.getByTestId('panel-maintenance')).toBeVisible()
}

const resetLine = (level: string, state: string): string => `@@reset level=${level} state=${state}`

/** A report's first line, as `ya-line report` prints it; the fake gives the rest. */
const yaLineReportFirstLine = "ya-line's Diagnostic report: versions, the system, and the rest."

for (const lang of LANGUAGES) {
  const t = (key: string, params?: Record<string, string>) => tr(lang.messages, key, params)

  test.describe(`Maintenance, in ${lang.name}`, () => {
    test.use({ language: lang })

    test('Maintenance shows the three levels with what each keeps and removes, and repairs with its progress', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          'reset repair': {
            script: [
              { out: resetLine('repair', 'started') },
              { out: '@@progress step=install done=0 total=0' },
              { hold: 'repair' },
              { out: resetLine('repair', 'done') },
            ],
          },
        }),
      )
      await openMaintenance(page)
      for (const level of ['repair', 'reinstall', 'wipe']) {
        await expect(page.getByTestId(`reset-${level}-text`)).toHaveText(
          t(`settings.maintenance.${level}.text`),
        )
        await expect(page.getByTestId(`reset-${level}-button`)).toHaveText(
          t(`settings.maintenance.${level}.button`),
        )
      }
      await expect(page.getByTestId('reset-runs')).toHaveCount(0)
      await page.getByTestId('reset-repair-button').click()
      await reached(page, 'repair')
      await expect(page.getByTestId('reset-reinstall-button')).toBeDisabled()
      await expect
        .poll(() => reasonAt(page, 'reset-reinstall-area'))
        .toBe(t('settings.maintenance.working'))
      await expect(page.getByTestId('progress')).toBeVisible()
      await release(page, 'repair')
      await expect(page.getByTestId('reset-done')).toHaveText(t('settings.maintenance.repair.done'))
      expect(await count(page, 'reset repair')).toBe(1)
      await expect(page.getByTestId('reset-reinstall-button')).toBeEnabled()
    })

    test('while the application runs, each level says it stops it first, and does', async ({
      page,
    }) => {
      await open(page, {
        ...scenario({
          'reset reinstall --stop': {
            lines: [resetLine('reinstall', 'started'), resetLine('reinstall', 'done')],
          },
        }),
        status: [STATUS.running],
      })
      await openMaintenance(page)
      await expect(page.getByTestId('reset-runs')).toHaveText(t('settings.maintenance.runs'))
      await expect(page.getByTestId('reset-reinstall-button')).toHaveText(
        t('settings.maintenance.reinstall.stopButton'),
      )
      await page.getByTestId('reset-reinstall-button').click()
      expect(await count(page, 'reset reinstall --stop')).toBe(1)
      await expect(page.getByTestId('reset-done')).toHaveText(
        t('settings.maintenance.reinstall.done'),
      )
    })

    test('Wipe asks a second time, explicitly, and takes the settings only when asked', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          'reset wipe': {
            lines: [resetLine('wipe', 'started'), resetLine('wipe', 'done')],
          },
          'reset wipe --settings': {
            lines: [resetLine('wipe', 'started'), resetLine('wipe', 'done')],
          },
          // As General opens with the settings, and after the Wipe that took them.
          'config get general.start_on_login': [
            { lines: [startOnLogin('true')] },
            { lines: [startOnLogin('false')] },
          ],
        }),
      )
      await openMaintenance(page)
      await page.getByTestId('reset-wipe-button').click()
      await expect(page.getByTestId('wipe-confirm-text')).toHaveText(
        t('settings.maintenance.confirm.text'),
      )
      await expect(page.getByTestId('wipe-confirm-files')).toHaveText(
        t('settings.maintenance.confirm.files'),
      )
      await page.getByTestId('wipe-cancel').click()
      await expect(page.getByTestId('wipe-confirm-text')).toHaveCount(0)
      expect(await count(page, 'reset wipe')).toBe(0)
      expect(await count(page, 'reset wipe --settings')).toBe(0)
      // Without the settings, and the button says so.
      await page.getByTestId('reset-wipe-button').click()
      await expect(page.getByTestId('wipe-confirmed')).toHaveText(
        t('settings.maintenance.confirm.buttonKeep'),
      )
      await page.getByTestId('wipe-confirmed').click()
      await expect.poll(() => count(page, 'reset wipe')).toBe(1)
      await expect(page.getByTestId('reset-done')).toHaveText(
        t('settings.maintenance.wipe.doneKept'),
      )
      expect(await count(page, 'reset wipe --settings')).toBe(0)
      // With them, asked for, and the button says so.
      await page.getByTestId('reset-wipe-button').click()
      await page.getByTestId('wipe-settings').locator('input').check()
      await expect(page.getByTestId('wipe-confirmed')).toHaveText(
        t('settings.maintenance.confirm.buttonAll'),
      )
      await page.getByTestId('wipe-confirmed').click()
      await expect.poll(() => count(page, 'reset wipe --settings')).toBe(1)
      expect(await count(page, 'reset wipe')).toBe(1)
      await expect(page.getByTestId('reset-done')).toHaveText(t('settings.maintenance.wipe.done'))
      // Once ya-line installs again, not everything is removed any more.
      await pushStatus(page, STATUS.provisioning)
      await expect(page.getByTestId('reset-done')).toHaveCount(0)
      // The other tabs ask ya-line anew.
      await page.getByTestId('tab-general').click()
      await expect(startSwitch(page)).toBeEnabled()
      await expect(startSwitch(page)).not.toBeChecked()
    })

    test('a reset goes on while the Settings are closed, the main view and the Runtime wait for it, and it is shown when they open again', async ({
      page,
    }) => {
      await open(
        page,
        scenario({
          'reset repair': {
            script: [
              { out: resetLine('repair', 'started') },
              { hold: 'repair' },
              { out: resetLine('repair', 'done') },
            ],
          },
          'runtime list': { lines: [] },
          start: {
            exitCode: 1,
            lines: ['@@error code=session/start-failed message="the application did not start"'],
          },
        }),
      )
      // A start that failed, which the main view offers to try again.
      await page.getByTestId('action-primary').click()
      await expect(page.getByTestId('retry')).toBeEnabled()
      await openMaintenance(page)
      await page.getByTestId('reset-repair-button').click()
      await reached(page, 'repair')
      // The report and the logs' folder wait too: a reset changes what they would show.
      for (const control of ['report-build', 'report-open-logs']) {
        await expect(page.getByTestId(control)).toBeDisabled()
        await expect.poll(() => reasonAt(page, `${control}-area`)).toBe(t('action.why.reset'))
      }
      // The Runtime's changes wait, and say why.
      await page.getByTestId('tab-runtime').click()
      await expect(page.getByTestId('runtime-use-recommended')).toBeDisabled()
      await expect
        .poll(() => reasonAt(page, 'runtime-use-recommended-area'))
        .toBe(t('action.why.reset'))
      // Closed, the main view's action waits, and says why.
      await page.getByTestId('settings-close').click()
      await expect(page.getByTestId('settings')).toBeHidden()
      await expect(page.getByTestId('action-primary')).toBeDisabled()
      await expect.poll(() => reasonAt(page, 'action-primary-area')).toBe(t('action.why.reset'))
      await expect(page.getByTestId('retry')).toBeDisabled()
      await expect.poll(() => reasonAt(page, 'retry-area')).toBe(t('action.why.reset'))
      // Opened again, the reset is still shown as under way.
      await openMaintenance(page)
      await expect(page.getByTestId('reset-repair-button')).toBeDisabled()
      await expect(page.getByTestId('reset-working')).toBeVisible()
      await release(page, 'repair')
      await expect(page.getByTestId('reset-done')).toHaveText(t('settings.maintenance.repair.done'))
      expect(await count(page, 'reset repair')).toBe(1)
      await expect(page.getByTestId('reset-reinstall-button')).toBeEnabled()
      await page.getByTestId('settings-close').click()
      await expect(page.getByTestId('action-primary')).toBeEnabled()
      await expect(page.getByTestId('retry')).toBeEnabled()
    })

    test('while ya-line installs the levels wait and say why, and while the state is not known each stops the application first', async ({
      page,
    }) => {
      await open(page, {
        ...scenario({
          'reset repair --stop': {
            lines: [resetLine('repair', 'started'), resetLine('repair', 'done')],
          },
        }),
        status: [STATUS.provisioning],
      })
      await openMaintenance(page)
      await expect(page.getByTestId('reset-repair-button')).toBeDisabled()
      await expect
        .poll(() => reasonAt(page, 'reset-repair-area'))
        .toBe(t('settings.maintenance.waitInstall'))
      await pushStatus(page, statusLine({ state: 'unknown' }))
      await expect(page.getByTestId('reset-repair-button')).toBeEnabled()
      await expect(page.getByTestId('reset-repair-button')).toHaveText(
        t('settings.maintenance.repair.stopButton'),
      )
      // It is not said to run: only that a reset stops it first.
      await expect(page.getByTestId('reset-runs')).toHaveCount(0)
      await page.getByTestId('reset-repair-button').click()
      await expect.poll(() => count(page, 'reset repair --stop')).toBe(1)
      await expect(page.getByTestId('reset-done')).toHaveText(t('settings.maintenance.repair.done'))
    })

    test('the report is shown before it can be copied or saved, and both take it as shown', async ({
      page,
    }) => {
      const report = [
        yaLineReportFirstLine,
        '',
        '## Versions',
        'ya-line: 0.1.0',
        '',
        '## Session log',
        '    @@session event=started time=2026-12-17T01:02:03Z',
      ]
      await open(page, scenario({ report: { lines: report } }))
      await openMaintenance(page)
      await expect(page.getByTestId('report-text')).toHaveText(
        t('settings.maintenance.report.text'),
      )
      await expect(page.getByTestId('report-preview')).toHaveCount(0)
      for (const action of ['copy', 'save']) {
        await expect(page.getByTestId(`report-${action}`)).toBeDisabled()
        await expect
          .poll(() => reasonAt(page, `report-${action}-area`))
          .toBe(t('settings.maintenance.report.readFirst'))
      }
      await page.getByTestId('report-build').click()
      await expect(page.getByTestId('report-preview')).toHaveText(report.join('\n'))
      await expect(page.getByTestId('report-build')).toHaveText(
        t('settings.maintenance.report.again'),
      )
      await page.getByTestId('report-copy').click()
      await expect(page.getByTestId('report-done')).toHaveText(
        t('settings.maintenance.report.copied'),
      )
      expect(await page.evaluate(() => window.__yaLineFake!.copied)).toEqual([report.join('\n')])
      await page.getByTestId('report-save').click()
      await expect(page.getByTestId('report-done')).toHaveText(
        t('settings.maintenance.report.saved'),
      )
      const saves = await page.evaluate(() => window.__yaLineFake!.saves)
      expect(saves).toHaveLength(1)
      expect(saves[0]!.text).toBe(report.join('\n'))
      expect(saves[0]!.labels).toEqual({
        title: t('settings.maintenance.report.saveTitle'),
        accept: t('settings.maintenance.report.saveAccept'),
        cancel: t('settings.maintenance.report.saveCancel'),
        name: t('settings.maintenance.report.fileName'),
      })
      expect(await count(page, 'report')).toBe(1)
    })

    test('a save cancelled or failed says so, and the logs folder opens through ya-line', async ({
      page,
    }) => {
      await open(page, {
        ...scenario({
          report: { lines: [yaLineReportFirstLine] },
          'logs --open': { lines: ['@@logs path=/l opened=yes'] },
        }),
        save: ['cancelled', 'failed'],
      })
      await openMaintenance(page)
      await page.getByTestId('report-build').click()
      await expect(page.getByTestId('report-preview')).toHaveText(yaLineReportFirstLine)
      await page.getByTestId('report-save').click()
      await expect(page.getByTestId('report-done')).toHaveText(
        t('settings.maintenance.report.cancelled'),
      )
      await page.getByTestId('report-save').click()
      await expect(page.getByTestId('report-action-failure')).toHaveText(
        t('settings.maintenance.report.saveFailed', { reason: 'permission denied' }),
      )
      await expect(page.getByTestId('report-done')).toHaveCount(0)
      await page.getByTestId('report-open-logs').click()
      await expect.poll(() => count(page, 'logs --open')).toBe(1)
      await expect(page.getByTestId('report-failure')).toHaveCount(0)
    })

    test('Copy waits while the report is built again, a copy that fails says why, and the report stays shown when the Settings open again', async ({
      page,
    }) => {
      await open(page, {
        ...scenario({
          report: [
            { lines: [yaLineReportFirstLine, 'first'] },
            {
              script: [{ hold: 'again' }, { out: yaLineReportFirstLine }, { out: 'second' }],
            },
          ],
          'logs --open': {
            exitCode: 1,
            lines: [
              '@@error code=logs/none message="There are no logs yet." reason="the Environment has no logs yet"',
            ],
          },
        }),
        copy: 'failed',
      })
      await openMaintenance(page)
      await page.getByTestId('report-build').click()
      await expect(page.getByTestId('report-preview')).toHaveText(`${yaLineReportFirstLine}\nfirst`)
      // Built again: Copy and Save wait, and say why.
      await page.getByTestId('report-build').click()
      await reached(page, 'again')
      for (const action of ['copy', 'save']) {
        await expect(page.getByTestId(`report-${action}`)).toBeDisabled()
        await expect
          .poll(() => reasonAt(page, `report-${action}-area`))
          .toBe(t('settings.maintenance.report.building'))
      }
      await release(page, 'again')
      await expect(page.getByTestId('report-preview')).toHaveText(
        `${yaLineReportFirstLine}\nsecond`,
      )
      // A copy the desktop refuses says why.
      await page.getByTestId('report-copy').click()
      await expect(page.getByTestId('report-action-failure')).toHaveText(
        t('settings.maintenance.report.copyFailed', { reason: 'no clipboard' }),
      )
      // No logs yet: said, with the code's words.
      await page.getByTestId('report-open-logs').click()
      await expect(page.getByTestId('report-failure')).toContainText(
        t('error.codes.logs/none.message'),
      )
      // Closed and opened again, the report is still the one built.
      await page.getByTestId('settings-close').click()
      await expect(page.getByTestId('settings')).toBeHidden()
      await openMaintenance(page)
      await expect(page.getByTestId('report-preview')).toHaveText(
        `${yaLineReportFirstLine}\nsecond`,
      )
      expect(await count(page, 'report')).toBe(2)
    })

    test('a report that cannot be built says why, and nothing can be copied', async ({ page }) => {
      await open(
        page,
        scenario({
          report: {
            exitCode: 1,
            lines: [
              '@@error code=paths/no-home message="There is no home directory." reason="HOME is unset or not an absolute path"',
            ],
          },
        }),
      )
      await openMaintenance(page)
      await page.getByTestId('report-build').click()
      await expect(page.getByTestId('report-failure')).toContainText(
        t('error.codes.paths/no-home.message'),
      )
      await expect(page.getByTestId('report-preview')).toHaveCount(0)
      await expect(page.getByTestId('report-copy')).toBeDisabled()
    })

    test('a reset that fails says why', async ({ page }) => {
      await open(
        page,
        scenario({
          'reset repair': {
            exitCode: 1,
            lines: [
              resetLine('repair', 'started'),
              '@@error code=reset/failed message="Something could not be removed." reason="the logs could not be removed: permission denied"',
            ],
          },
        }),
      )
      await openMaintenance(page)
      await page.getByTestId('reset-repair-button').click()
      await expect(page.getByTestId('reset-failure')).toContainText(
        t('error.codes.reset/failed.message'),
      )
      await expect(page.getByTestId('reset-done')).toHaveCount(0)
    })
  })
}
