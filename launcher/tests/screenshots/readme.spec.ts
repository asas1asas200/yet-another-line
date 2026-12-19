import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import type { FakeScenario } from '../../src/adapter/fake'
import { THIS_VERSION, compatibilityLine, localeLine, open, statusLine } from '../e2e/fake'

/**
 * The README's screenshots of the Launcher window, made by `scripts/readme-screenshots`: its pages
 * against the fake adapter, with the browser tests' invented values. Only ya-line's own window is
 * in them, never a window of LINE's (ADR 0006). They run only through `npm run screenshots`, with
 * YA_LINE_SCREENSHOTS naming the folder they go to, and never in the browser tests.
 */

const OUT = process.env.YA_LINE_SCREENSHOTS ?? ''

/** The window, a little larger than it opens, so that every page shown fits it. */
const WINDOW = { width: 600, height: 640 }
/** The window wide enough for the settings dialog's full width. */
const WIDE = { width: 860, height: 640 }

test.skip(OUT === '', 'YA_LINE_SCREENSHOTS names no folder for the screenshots')
// Twice the pixels, for screens that have them; the script reduces their colours.
test.use({ viewport: WINDOW, deviceScaleFactor: 2 })

const cfg = (key: string, value: string, dflt: string): string =>
  `@@config key=${key} value=${value} default=${dflt} set=${value === dflt ? 'no' : 'yes'} restart=no`

/** Installed, on the Runtime ya-line recommends, a version of LINE its list says works. */
const RUNNING = statusLine({
  state: 'running',
  installed: 'yes',
  session: 'running',
  supervisor: 'running',
  'supervisor.version': THIS_VERSION,
  'supervisor.current': 'yes',
  processes: '7',
  'windows.main': '1',
  tray: 'xembed',
  unread: 'yes',
  notifications: 'service',
  stamp: 'fresh',
  'application.profile': 'line',
  'application.version': '26.7.0.4043',
  'application.compatibility': 'works',
  'runtime.id': 'kron4ek-11.21-wow64-ya-line3',
  'runtime.state': 'ready',
  'runtime.version': '11.21',
})

/** One check of `ya-line doctor`. */
const check = (code: string, severity: string, result: string, extra = ''): string =>
  `@@check code=${code} severity=${severity} result=${result} finding="what was found"${extra}`

/** Doctor on an X11 desktop that has everything ya-line needs but GStreamer's video decoders. */
const DOCTOR = [
  check('host/architecture', 'blocker', 'passed'),
  check('host/c-library', 'blocker', 'passed'),
  check('host/display', 'blocker', 'passed'),
  check('host/xwayland', 'blocker', 'skipped'),
  check('host/origin-output', 'warning', 'passed'),
  check('host/libraries', 'blocker', 'passed'),
  check('host/optional-libraries', 'warning', 'passed'),
  check('host/session-bus', 'warning', 'passed'),
  check('host/notifications', 'warning', 'passed'),
  check('host/tray', 'info', 'passed'),
  check('host/input-method', 'info', 'passed'),
  check('host/xim', 'warning', 'passed'),
  check('host/ibus-xim', 'warning', 'skipped'),
  check('host/opener', 'warning', 'passed'),
  check(
    'host/media-decoders',
    'warning',
    'failed',
    ' remedy="Install GStreamer\'s libav plugin." install="sudo apt install gstreamer1.0-libav" family=debian packages=gstreamer1.0-libav',
  ),
  check('host/shared-folders', 'warning', 'passed'),
  check('host/scale', 'info', 'passed'),
  check('host/fonts', 'warning', 'passed'),
  check('host/disk-space', 'blocker', 'passed'),
  check('environment/runtime', 'warning', 'failed', ' remedy="Install it."'),
]

const fontLine = (language: string, family: string, offer: string): string =>
  `@@font language=${language} covered=yes family="${family}" offer=${offer}`

/** A font for every language, emoji in one colour, and Twemoji Mozilla for emoji in colour. */
const FONTS = [
  fontLine('zh-tw', 'Noto Sans CJK TC', 'noto-sans-cjk'),
  fontLine('zh-cn', 'Noto Sans CJK SC', 'noto-sans-cjk'),
  fontLine('ja', 'Noto Sans CJK JP', 'noto-sans-cjk'),
  fontLine('ko', 'Noto Sans CJK KR', 'noto-sans-cjk'),
  fontLine('th', 'Noto Sans Thai', 'noto-sans-thai'),
  fontLine('emoji', 'Noto Emoji', 'noto-emoji'),
  fontLine('emoji-colour', 'Twemoji Mozilla', 'twemoji'),
]

const HOME = '/home/someone'
const PATHS = [
  `@@place name=config path=${HOME}/.config/ya-line state=measured size=12288`,
  `@@place name=data path=${HOME}/.local/share/ya-line state=measured size=2147483648`,
  `@@place name=cache path=${HOME}/.cache/ya-line state=measured size=81788928`,
  `@@place name=logs path=${HOME}/.local/state/ya-line/logs state=measured size=1048576`,
]

/** `ya-line update` as a build that looks reports it, its last look finding no newer release. */
const UPDATE = [
  '@@update address=https://releases.example/ya-line/releases check=on',
  'checked=2026-12-19T09:00:00Z outcome=received reason="" newest=0.1.0 newer=no page=""',
  'runs-as=plain download="" size="" replaceable=yes',
].join(' ')

/** Every command the window's pages run, answered as on a computer that has what ya-line needs. */
function scenario(step: string, status: string): FakeScenario {
  return {
    status: [status],
    responses: {
      'config get general.language': { lines: [cfg('general.language', 'system', 'system')] },
      'config get environment.default.locale': { lines: [localeLine('system')] },
      'config get guide.step': { lines: [cfg('guide.step', step, 'welcome')] },
      doctor: { lines: DOCTOR },
      'config get general.start_on_login': {
        lines: [cfg('general.start_on_login', 'true', 'false')],
      },
      'config get tray.bridge': { lines: [cfg('tray.bridge', 'true', 'true')] },
      'config get compatibility.fetch': { lines: [cfg('compatibility.fetch', 'true', 'true')] },
      compatibility: {
        lines: [compatibilityLine({ source: 'fetched', published: '2026-12-18T15:50:00Z' })],
      },
      'config get compositor.rules': { lines: [cfg('compositor.rules', 'true', 'true')] },
      'config get shadows.hide': { lines: [cfg('shadows.hide', 'true', 'true')] },
      'config get resize.top': { lines: [cfg('resize.top', 'false', 'false')] },
      'config get resize.bottom': { lines: [cfg('resize.bottom', 'true', 'true')] },
      'config get resize.left': { lines: [cfg('resize.left', 'true', 'true')] },
      'config get resize.right': { lines: [cfg('resize.right', 'true', 'true')] },
      'config get update.check': { lines: [cfg('update.check', 'true', 'true')] },
      'config get update.variant': { lines: [cfg('update.variant', 'same', 'same')] },
      update: { lines: [UPDATE] },
      paths: { lines: PATHS },
      'config get display.scale': { lines: [cfg('display.scale', 'auto', 'auto')] },
      scale: {
        lines: ['@@scale setting=auto guess=125 percent=125 guess.dpi=120 guess.source=xft-dpi'],
      },
      fonts: { lines: FONTS },
    },
  }
}

/** Keeps the window as a screenshot once its fonts are in and nothing moves. */
async function keep(page: Page, name: string): Promise<void> {
  await page.evaluate(() => document.fonts.ready)
  await page.mouse.move(0, 0)
  // Vuetify's ripples and transitions end within a moment.
  await page.waitForTimeout(600)
  await page.screenshot({ path: join(OUT, `${name}.png`), animations: 'disabled' })
}

async function openSettings(page: Page, tab: string): Promise<void> {
  await page.getByTestId('open-settings').click()
  await expect(page.getByTestId('settings')).toBeVisible()
  await page.getByTestId(`tab-${tab}`).click()
  await expect(page.getByTestId(`panel-${tab}`)).toBeVisible()
}

/** The window's pages in each README's language, the settings in English only. */
const LANGUAGES = [
  { name: 'en', locale: 'en-US', suffix: '' },
  { name: 'zh-TW', locale: 'zh-TW', suffix: '-zh-TW' },
  { name: 'ja', locale: 'ja-JP', suffix: '-ja' },
]

for (const { name, locale, suffix } of LANGUAGES) {
  test.describe(`in ${name}`, () => {
    test.use({ locale })

    test('the installation guide: Welcome', async ({ page }) => {
      await open(page, scenario('welcome', statusLine({ notice: 'no' })))
      await expect(page.getByTestId('guide')).toHaveAttribute('data-page', 'welcome')
      await expect(page.getByTestId('notice-acknowledge')).toBeEnabled()
      await keep(page, `guide-welcome${suffix}`)
    })

    test('the installation guide: Your computer, with what Doctor found', async ({ page }) => {
      await open(page, scenario('computer', statusLine({ notice: 'yes' })))
      await expect(page.getByTestId('computer-problem')).toBeVisible()
      await keep(page, `guide-computer${suffix}`)
    })

    test('the main view, the application running', async ({ page }) => {
      await open(page, scenario('done', RUNNING))
      await expect(page.getByTestId('action-stop')).toBeEnabled()
      await keep(page, `main-running${suffix}`)
    })
  })
}

test.describe('in English', () => {
  test.use({ locale: 'en-US' })

  test.describe('the settings', () => {
    test.use({ viewport: WIDE })

    test('General, its switches for the tray and windows', async ({ page }) => {
      await open(page, scenario('done', RUNNING))
      await openSettings(page, 'general')
      await expect(page.getByTestId('panel-general')).toContainText(HOME)
      // From the Tray bridge to the sides that resize a window: no setting cut at either edge.
      await page.evaluate(() => {
        const body = document.querySelector('[data-testid=settings-body] .v-window')!
        const first = document.querySelector('[data-testid=setting-tray-bridge-area]')!
        const top = first.getBoundingClientRect().top - body.getBoundingClientRect().top
        body.scrollTop += top - 6
      })
      await keep(page, 'settings-general')
    })

    test('Display, the scale and the font of each language', async ({ page }) => {
      await open(page, scenario('done', RUNNING))
      await openSettings(page, 'display')
      await expect(page.getByTestId('font-emoji-colour')).toContainText('Twemoji Mozilla')
      await keep(page, 'settings-display')
    })
  })
})
