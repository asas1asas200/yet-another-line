import { expect, test, type Page } from './window'
import type { FakeResponse, FakeScenario } from '../../src/adapter/fake'
import {
  LANGUAGES,
  OFFERED_LOCALES,
  STATUS,
  count,
  history,
  localeLine,
  noticeLine,
  open,
  pushStatus,
  reached,
  release,
  statusLine,
  tr,
} from './fake'

/**
 * The installation guide against the fake adapter (`docs/launcher.md`): every page in
 * each language, Back, Skip, a reload on every page, failure and retry, the guide run again from
 * the settings, and what a Wipe brings back.
 */

const PAGES = [
  'welcome',
  'computer',
  'languages',
  'typing',
  'display',
  'folders',
  'login',
  'install',
  'finish',
] as const

const cfg = (key: string, value: string, dflt: string, extra = 'restart=no'): string =>
  `@@config key=${key} value=${value} default=${dflt} set=${value === dflt ? 'no' : 'yes'} ${extra}`

/** `guide.step` as ya-line reports it. */
const stepLine = (value: string): string => cfg('guide.step', value, 'welcome')

/** Every place the guide keeps, as ya-line confirms it. */
const STEP_WRITES: Record<string, FakeResponse> = Object.fromEntries(
  [...PAGES, 'done'].map((page) => [`config set guide.step ${page}`, { lines: [stepLine(page)] }]),
)

const NOT_INSTALLED = statusLine({ notice: 'yes', 'runtime.state': 'missing' })
const NOT_ACKNOWLEDGED = statusLine({ notice: 'no' })
const INSTALLED = STATUS.stopped

/** One check of `ya-line doctor`. */
const check = (code: string, severity: string, result: string, extra = ''): string =>
  `@@check code=${code} severity=${severity} result=${result} finding="what was found"${extra}`

/** The Host's checks of a computer that has what ya-line needs. */
const HOST: [string, string][] = [
  ['host/architecture', 'blocker'],
  ['host/c-library', 'blocker'],
  ['host/display', 'blocker'],
  ['host/libraries', 'blocker'],
  ['host/optional-libraries', 'warning'],
  ['host/session-bus', 'warning'],
  ['host/notifications', 'warning'],
  ['host/opener', 'warning'],
  ['host/disk-space', 'blocker'],
  ['host/origin-output', 'warning'],
  // Shown on pages of their own, not on Your computer.
  ['host/tray', 'warning'],
  ['host/fonts', 'warning'],
]
const passed = (except: string[] = []): string[] => [
  ...HOST.filter(([code]) => !except.includes(code)).map(([code, severity]) =>
    check(code, severity, 'passed'),
  ),
  check('host/xwayland', 'blocker', 'skipped'),
  check('environment/runtime', 'blocker', 'failed', ' remedy="Install."'),
]
/** The codes Your computer lists on Details: every Host check but those shown elsewhere. */
const LISTED = HOST.map(([code]) => code).filter(
  (code) => !['host/tray', 'host/fonts'].includes(code),
)

const fontLine = (language: string, covered: string, family = '', offer = ''): string =>
  `@@font language=${language} covered=${covered}${family ? ` family="${family}"` : ''}${offer ? ` offer=${offer}` : ''}`
const offerLine = (id: string, name: string, languages: string, size: number): string =>
  `@@font-offer id=${id} name="${name}" languages=${languages} size=${size} licence="SIL Open Font License 1.1" licence.url=https://openfontlicense.org/ url=https://fonts.example/${id} sha256=${'0'.repeat(64)} downloaded=no`
const OFFERS = [
  offerLine('noto-sans-cjk', 'Noto Sans CJK', 'zh-tw,zh-cn,ja,ko', 19484784),
  offerLine('noto-sans-thai', 'Noto Sans Thai', 'th', 37780),
  offerLine('noto-emoji', 'Noto Emoji', 'emoji', 1982596),
]
const CJK = [
  fontLine('zh-tw', 'yes', 'Noto Sans CJK TC', 'noto-sans-cjk'),
  fontLine('zh-cn', 'yes', 'Noto Sans CJK SC', 'noto-sans-cjk'),
  fontLine('ja', 'yes', 'Noto Sans CJK JP', 'noto-sans-cjk'),
  fontLine('ko', 'yes', 'Noto Sans CJK KR', 'noto-sans-cjk'),
]
/** No font for Thai: ya-line offers Noto Sans Thai. */
const NO_THAI = [
  ...CJK,
  fontLine('th', 'no', '', 'noto-sans-thai'),
  fontLine('emoji', 'yes', 'Symbola', 'noto-emoji'),
  ...OFFERS,
]
const EVERY_FONT = [
  ...CJK,
  fontLine('th', 'yes', 'Noto Sans Thai', 'noto-sans-thai'),
  fontLine('emoji', 'yes', 'Symbola', 'noto-emoji'),
  ...OFFERS,
]

const PERSONAL: [string, string][] = [
  ['desktop', 'Desktop'],
  ['documents', 'Documents'],
  ['downloads', 'Downloads'],
  ['pictures', 'Pictures'],
  ['videos', 'Videos'],
]
const folderLine = (kind: string, windows: string, shared: string, host: string, exists = 'yes') =>
  `@@folder kind=${kind} windows=${windows} shared=${shared} host=${host} exists=${exists} prefix=${shared === 'yes' && exists === 'yes' ? 'link' : 'folder'}`
const folders = (change: Record<string, string> = {}): string[] =>
  PERSONAL.map(
    ([kind, windows]) =>
      change[kind] ?? folderLine(kind, windows, 'yes', `/home/someone/${windows}`),
  )

const inputRecord = (found: string, method: string): string =>
  `@@input found=${found} method=${method} xim=yes style=over-the-spot style.default=over-the-spot`

/** Every command the guide's pages run, answered as on a computer that has what ya-line needs. */
function responses(step: string, more: FakeScenario['responses'] = {}): FakeScenario['responses'] {
  return {
    'config get general.language': { lines: [cfg('general.language', 'system', 'system')] },
    'config get environment.default.locale': { lines: [localeLine('system')] },
    'config get guide.step': { lines: [stepLine(step)] },
    ...STEP_WRITES,
    doctor: { lines: passed() },
    fonts: { lines: NO_THAI },
    'config get fonts.download': { lines: [cfg('fonts.download', 'true', 'true')] },
    'config get input.method': { lines: [cfg('input.method', 'auto', 'auto', 'restart=no')] },
    'config get input.style': { lines: [cfg('input.style', 'auto', 'auto', 'restart=no')] },
    input: { lines: [inputRecord('fcitx5', 'fcitx5')] },
    'config get display.scale': { lines: [cfg('display.scale', 'auto', 'auto')] },
    scale: {
      lines: ['@@scale setting=auto guess=150 percent=150 guess.dpi=144 guess.source=xft-dpi'],
    },
    folders: { lines: folders() },
    'config get general.start_on_login': {
      lines: [cfg('general.start_on_login', 'false', 'false')],
    },
    ...more,
  }
}

function scenario(
  step: string,
  more: FakeScenario['responses'] = {},
  status: string[] = [NOT_INSTALLED],
): FakeScenario {
  return { status, responses: responses(step, more) }
}

const guide = (page: Page) => page.getByTestId('guide')
const forward = (page: Page, testid: string) => page.getByTestId(testid)

/** Waits for the guide to show `name`. */
async function onPage(page: Page, name: string): Promise<void> {
  await expect(guide(page)).toHaveAttribute('data-page', name)
}

/** The tooltip of a disabled control, found through its area. */
async function tooltipOf(page: Page, area: string): Promise<string | null> {
  const at = page.getByTestId(area)
  await page.mouse.move(0, 0)
  await at.hover()
  const id = await at.getAttribute('aria-describedby')
  return id === null ? null : page.locator(`[id="${id}"]`).textContent()
}

for (const language of LANGUAGES) {
  const t = (key: string, params?: Record<string, string>) => tr(language.messages, key, params)

  test.describe(`the guide, in ${language.name}`, () => {
    test.use({ language })

    test('a first start shows the guide on its first page, its place counted, and no Install', async ({
      page,
    }) => {
      await open(page, scenario('welcome'))
      await onPage(page, 'welcome')
      await expect(guide(page)).toHaveAttribute('data-mode', 'first')
      await expect(page.getByTestId('guide-title')).toHaveText(t('guide.welcome.title'))
      await expect(page.getByTestId('guide-count')).toHaveText(
        t('guide.of', { n: '1', total: '9' }),
      )
      await expect(page.getByTestId('action-primary')).toHaveCount(0)
      // Nothing is installed until the guide's own Installing page.
      expect(await count(page, 'provision')).toBe(0)
    })

    test('an installed application, a guide done, or a setting ya-line cannot read show the main view', async ({
      page,
    }) => {
      await open(page, scenario('done'))
      await expect(page.getByTestId('action-primary')).toHaveAttribute('data-action', 'install')
      await expect(guide(page)).toHaveCount(0)

      await open(page, scenario('typing', {}, [INSTALLED]))
      await expect(page.getByTestId('action-primary')).toHaveAttribute('data-action', 'start')
      await expect(guide(page)).toHaveCount(0)
      // An installation made another way ends the guide's work, so that a Wipe that keeps the
      // settings offers the main view's Install.
      await expect.poll(() => history(page)).toContain('config set guide.step done')

      await open(page, scenario('welcome', { 'config get guide.step': { exitCode: 2 } }))
      await expect(page.getByTestId('action-primary')).toHaveAttribute('data-action', 'install')
      await expect(guide(page)).toHaveCount(0)
    })

    test('Welcome: the notice, the terms in the window language, the language, and I understand', async ({
      page,
    }) => {
      await open(
        page,
        scenario(
          'welcome',
          {
            'notice --acknowledge': { lines: [noticeLine(true)] },
            'config set general.language ja': { lines: [cfg('general.language', 'ja', 'system')] },
          },
          [NOT_ACKNOWLEDGED],
        ),
      )
      await onPage(page, 'welcome')
      await expect(page.getByTestId('notice-text')).toHaveText(t('notice.text'))
      await expect(page.getByTestId('guide-skip')).toHaveCount(0)
      await expect(page.getByTestId('guide-back')).toHaveCount(0)
      await expect(page.getByTestId('setting-language-summary')).toHaveText(
        t('guide.valueOf', {
          name: t('settings.general.language'),
          value: t('settings.general.languages.system'),
        }),
      )
      await page.getByTestId('notice-terms').click()
      const code = language.locale === 'en-US' ? 'en' : language.locale === 'ja-JP' ? 'ja' : 'zh-TW'
      await expect.poll(() => history(page)).toContain(`notice --open-terms ${code}`)

      // Change offers the General tab's choice, which takes effect at once.
      await page.getByTestId('guide-change-language').click()
      await page.getByTestId('setting-language').click()
      await page
        .getByRole('option', { name: t('settings.general.languages.ja'), exact: true })
        .click()
      const ja = LANGUAGES.find((l) => l.locale === 'ja-JP')!
      await expect(page.getByTestId('guide-title')).toHaveText(
        tr(ja.messages, 'guide.welcome.title'),
      )

      await forward(page, 'notice-acknowledge').click()
      await onPage(page, 'computer')
      expect(await count(page, 'notice --acknowledge')).toBe(1)
      await expect.poll(() => history(page)).toContain('config set guide.step computer')
    })

    test('Welcome: an acknowledgement ya-line refuses keeps the page and says why', async ({
      page,
    }) => {
      await open(
        page,
        scenario(
          'welcome',
          {
            'notice --acknowledge': {
              lines: ['@@error code=config/unwritable message="the settings could not be written"'],
              exitCode: 1,
            },
          },
          [NOT_ACKNOWLEDGED],
        ),
      )
      await forward(page, 'notice-acknowledge').click()
      await expect(page.getByTestId('notice-acknowledge-failed')).toBeVisible()
      await onPage(page, 'welcome')
      await expect(forward(page, 'notice-acknowledge')).toBeEnabled()
    })

    test('Welcome: a notice acknowledged already offers Skip in place of I understand', async ({
      page,
    }) => {
      await open(page, scenario('welcome'))
      await expect(page.getByTestId('guide-acknowledged')).toHaveText(
        t('guide.welcome.acknowledged'),
      )
      await expect(forward(page, 'notice-acknowledge')).toHaveCount(0)
      await page.getByTestId('guide-skip').click()
      await onPage(page, 'computer')
      expect(await count(page, 'notice --acknowledge')).toBe(0)
    })

    test('Your computer: ready, with each check on Details, and Next goes on', async ({ page }) => {
      await open(page, scenario('computer'))
      await expect(page.getByTestId('computer-ready')).toHaveText(t('guide.computer.ready'))
      await expect(page.getByTestId('computer-problem')).toHaveCount(0)
      await page.getByTestId('computer-details').click()
      const listed = page.getByTestId('computer-check')
      await expect(listed).toHaveCount(LISTED.length)
      // Each check's icon says its result to a screen reader.
      await expect(
        listed.getByRole('img', { name: t('guide.computer.result.passed') }),
      ).toHaveCount(LISTED.length)
      for (const code of LISTED) {
        await expect(page.locator(`[data-testid=computer-check][data-code="${code}"]`)).toHaveText(
          t(`doctor.${code}.name`),
        )
      }
      await forward(page, 'guide-next').click()
      await onPage(page, 'languages')
    })

    test('Your computer: a warning says what and why in the window language, and Next goes on', async ({
      page,
    }) => {
      await open(
        page,
        scenario('computer', {
          doctor: {
            lines: [
              ...passed(['host/notifications']),
              check(
                'host/notifications',
                'warning',
                'failed',
                ' remedy="Install a notification service."',
              ),
            ],
          },
        }),
      )
      const problem = page.getByTestId('computer-problem')
      await expect(problem).toHaveAttribute('data-code', 'host/notifications')
      await expect(problem.getByTestId('problem-message')).toHaveText(
        t('error.codes.host/notifications.message'),
      )
      await expect(problem.getByTestId('problem-remedy')).toHaveText(
        t('error.codes.host/notifications.remedy'),
      )
      await expect(page.getByTestId('computer-ready')).toBeVisible()
      await forward(page, 'guide-next').click()
      await onPage(page, 'languages')
    })

    test('Your computer: a failed blocker holds Next with why, its command copies, and Check again asks again', async ({
      page,
    }) => {
      const install = 'sudo apt install xwayland'
      await open(
        page,
        scenario('computer', {
          doctor: [
            {
              lines: [
                ...passed(),
                check(
                  'host/xwayland',
                  'blocker',
                  'failed',
                  ` install="${install}" remedy="Install it."`,
                ),
              ].filter((line) => !line.includes('result=skipped')),
            },
            { lines: passed() },
          ],
        }),
      )
      const problem = page.getByTestId('computer-problem')
      await expect(problem).toHaveAttribute('data-severity', 'blocker')
      await expect(problem.getByTestId('problem-install')).toHaveText(install)
      await expect(page.getByTestId('computer-ready')).toHaveCount(0)
      await expect(forward(page, 'guide-next')).toBeDisabled()
      expect(await tooltipOf(page, 'guide-forward-area')).toBe(t('guide.computer.blocked'))
      await problem.getByTestId('problem-copy').click()
      expect(await page.evaluate(() => window.__yaLineFake!.copied)).toEqual([install])
      await expect(problem.getByTestId('problem-copy')).toHaveText(t('guide.computer.copied'))

      await page.getByTestId('computer-check-again').click()
      await expect(page.getByTestId('computer-ready')).toBeVisible()
      expect(await count(page, 'doctor')).toBe(2)
      await expect(forward(page, 'guide-next')).toBeEnabled()
    })

    test('Your computer: Doctor that cannot run says why and holds Next', async ({ page }) => {
      await open(page, scenario('computer', { doctor: { exitCode: 3 } }))
      await expect(page.getByTestId('computer-failure')).toHaveText(
        t('error.ended', { status: '3' }),
      )
      await expect(forward(page, 'guide-next')).toBeDisabled()
      expect(await tooltipOf(page, 'guide-forward-area')).toBe(t('guide.why.unchecked'))
    })

    test('Languages: the font ya-line will download with its size and licence, and Change switches it off', async ({
      page,
    }) => {
      await open(
        page,
        scenario('languages', {
          'config set fonts.download false': { lines: [cfg('fonts.download', 'false', 'true')] },
        }),
      )
      await expect(page.getByTestId('font-th')).toContainText(t('settings.display.noFont'))
      const offer = page.getByTestId('guide-font-download')
      await expect(offer).toHaveCount(1)
      await expect(offer).toHaveAttribute('data-offer', 'noto-sans-thai')
      await expect(offer).toContainText(
        t('guide.languages.willDownload', { name: 'Noto Sans Thai' }),
      )
      await expect(offer.getByTestId('offer-details')).toContainText('SIL Open Font License 1.1')
      // Nothing is downloaded before the Installing page.
      expect(await count(page, 'fonts download noto-sans-thai')).toBe(0)

      await page.getByTestId('guide-change-fonts').click()
      await page.getByTestId('setting-fonts-download').locator('input').click()
      await expect.poll(() => history(page)).toContain('config set fonts.download false')
      await expect(page.getByTestId('guide-fonts-not-downloaded')).toBeVisible()
      await expect(offer).toHaveCount(0)
    })

    test('Languages: with every language covered nothing is said; installed, the Download buttons', async ({
      page,
    }) => {
      const colour = [...EVERY_FONT, fontLine('emoji-colour', 'no', '', 'noto-emoji')]
      await open(page, scenario('languages', { fonts: [{ lines: EVERY_FONT }, { lines: colour }] }))
      await expect(page.getByTestId('font-th')).toContainText('Noto Sans Thai')
      await expect(page.getByTestId('guide-font-download')).toHaveCount(0)
      await expect(page.getByTestId('guide-change-fonts')).toHaveCount(0)
      // A Runtime that draws emoji in colour, chosen in the settings meanwhile.
      await pushStatus(page, statusLine({ 'runtime.capabilities': 'colour-emoji' }))
      await expect(page.getByTestId('font-emoji-colour')).toBeVisible()
      await expect(page.getByTestId('guide-font-download')).toHaveCount(1)

      // Run again on an installed application: its offers are downloaded with their buttons.
      await open(page, scenario('done', {}, [INSTALLED]))
      await page.getByTestId('open-settings').click()
      await page.getByTestId('guide-again').click()
      await page.getByTestId('guide-skip').click()
      await forward(page, 'guide-next').click()
      await onPage(page, 'languages')
      await expect(page.getByTestId('offer-noto-sans-thai')).toBeVisible()
      await expect(page.getByTestId('offer-download')).toBeEnabled()
    })

    test("Languages: the application's language and region, the system's unless changed, says LINE takes its language from it at its first start, and Change writes it", async ({
      page,
    }) => {
      await open(
        page,
        scenario('languages', {
          'config set environment.default.locale zh_TW.UTF-8': {
            lines: [localeLine('zh_TW.UTF-8')],
          },
        }),
      )
      await onPage(page, 'languages')
      await expect(page.getByTestId('setting-locale-summary')).toHaveText(
        t('guide.valueOf', {
          name: t('settings.general.locale'),
          value: t('settings.general.locales.system'),
        }),
      )
      await expect(page.getByTestId('setting-locale-sentence')).toHaveText(
        t('guide.languages.locale'),
      )
      // Change offers the General tab's choice, its locales and its setting.
      await page.getByTestId('guide-change-locale').click()
      await expect(page.getByTestId('guide-change-locale')).toHaveCount(0)
      const select = page.getByTestId('setting-locale')
      await expect(select.locator('.v-messages')).toHaveText(t('guide.languages.locale'))
      await select.click()
      await expect(page.getByRole('option')).toHaveText([
        t('settings.general.locales.system'),
        ...OFFERED_LOCALES.map(([id, name]) => `${t(`settings.general.locales.${id}`)} (${name})`),
      ])
      const traditional = `${t('settings.general.locales.zh-TW')} (zh_TW.UTF-8)`
      await page.getByRole('option', { name: traditional, exact: true }).click()
      await expect
        .poll(() => history(page))
        .toContain('config set environment.default.locale zh_TW.UTF-8')
      await expect(select).toContainText(traditional)
      // Before the first start, nothing waits for a restart.
      await expect(select.locator('.v-messages')).toHaveText(t('guide.languages.locale'))
      await forward(page, 'guide-next').click()
      await onPage(page, 'typing')
    })

    test("Languages: Next alone writes no locale; run again once installed, the sentence is the General tab's", async ({
      page,
    }) => {
      await open(page, scenario('languages'))
      await expect(page.getByTestId('setting-locale-sentence')).toHaveText(
        t('guide.languages.locale'),
      )
      await forward(page, 'guide-next').click()
      await onPage(page, 'typing')
      const asked = await history(page)
      expect(asked.filter((c) => c.startsWith('config set environment.default.locale'))).toEqual([])

      // Installed, LINE may have chosen its language already: the General tab's sentence says what
      // a change reaches then.
      await open(page, scenario('done', {}, [INSTALLED]))
      await page.getByTestId('open-settings').click()
      await page.getByTestId('guide-again').click()
      await page.getByTestId('guide-skip').click()
      await forward(page, 'guide-next').click()
      await onPage(page, 'languages')
      await expect(page.getByTestId('setting-locale-sentence')).toHaveText(
        t('settings.general.localeHint'),
      )
    })

    test('Languages: fonts that cannot be told are unknown, and Next goes on', async ({ page }) => {
      await open(page, scenario('languages', { fonts: { exitCode: 2 } }))
      await expect(page.getByTestId('fonts-failure')).toBeVisible()
      await forward(page, 'guide-next').click()
      await onPage(page, 'typing')
    })

    test('Typing: what the desktop runs, and Change writes the input method', async ({ page }) => {
      await open(
        page,
        scenario('typing', {
          'config set input.method ibus': { lines: [cfg('input.method', 'ibus', 'auto')] },
        }),
      )
      await expect(page.getByTestId('input-found')).toHaveText(
        t('settings.input.found', { method: t('settings.input.methods.fcitx5') }),
      )
      await expect(page.getByTestId('input-method-summary')).toContainText(
        t('settings.input.auto', { value: t('settings.input.methods.fcitx5') }),
      )
      await page.getByTestId('guide-change-input').click()
      await page.getByTestId('setting-input-method').click()
      await page
        .getByRole('option', { name: t('settings.input.methods.ibus'), exact: true })
        .click()
      await expect.poll(() => history(page)).toContain('config set input.method ibus')
    })

    test('Display: the scale, one that could not be detected, and Change writes it', async ({
      page,
    }) => {
      await open(
        page,
        scenario('display', {
          'config set display.scale 200': { lines: [cfg('display.scale', '200', 'auto')] },
        }),
      )
      await expect(page.getByTestId('setting-scale-summary')).toContainText(
        t('settings.display.scaleAuto', { percent: '150' }),
      )
      await page.getByTestId('guide-change-scale').click()
      await page.getByTestId('setting-scale').click()
      await page
        .getByRole('option', {
          name: t('settings.display.percent', { percent: '200' }),
          exact: true,
        })
        .click()
      await expect.poll(() => history(page)).toContain('config set display.scale 200')

      await open(
        page,
        scenario('display', {
          scale: { lines: ['@@scale setting=auto guess=100 percent=100 guess.source=none'] },
        }),
      )
      await expect(page.getByTestId('setting-scale-summary')).toContainText(
        t('settings.display.scaleUndetected'),
      )
    })

    test('Shared folders: five shared, a change written, a refusal kept with its message, a missing one said', async ({
      page,
    }) => {
      await open(
        page,
        scenario('folders', {
          folders: [
            {
              lines: folders({
                desktop: folderLine('desktop', 'Desktop', 'yes', '/home/someone/Desktop', 'no'),
              }),
            },
            {
              lines: folders({
                desktop: folderLine('desktop', 'Desktop', 'yes', '/home/someone/Desktop', 'no'),
                videos: folderLine('videos', 'Videos', 'no', '/home/someone/Videos'),
              }),
            },
          ],
          'config set folders.videos false': { lines: [cfg('folders.videos', 'false', 'true')] },
          'config set folders.pictures false': {
            lines: ['@@error code=config/unwritable message="the settings could not be written"'],
            exitCode: 1,
          },
        }),
      )
      for (const [kind] of PERSONAL) {
        await expect(page.getByTestId(`folder-${kind}`).locator('input')).toBeChecked()
      }
      await expect(page.getByTestId('folder-desktop')).toContainText(
        t('settings.files.missing', { path: '/home/someone/Desktop' }),
      )
      await page.getByTestId('folder-videos').locator('input').click()
      await expect.poll(() => history(page)).toContain('config set folders.videos false')
      await expect(page.getByTestId('folder-videos').locator('input')).not.toBeChecked()

      await page.getByTestId('folder-pictures').locator('input').click()
      await expect(page.getByTestId('files-failure')).toHaveText(
        t('error.codes.config/unwritable.message'),
      )
      await expect(page.getByTestId('folder-pictures').locator('input')).toBeChecked()
    })

    test('Menu and login: the switch off, the tray sentence, and Install as the way on', async ({
      page,
    }) => {
      const startOnLogin = (value: string): FakeResponse => ({
        lines: [cfg('general.start_on_login', value, 'false')],
      })
      await open(
        page,
        scenario(
          'login',
          {
            // The page, General as the settings open, and the page after the Wipe.
            'config get general.start_on_login': [
              startOnLogin('false'),
              startOnLogin('true'),
              startOnLogin('false'),
            ],
            'config set general.start_on_login true': startOnLogin('true'),
            'reset wipe --settings': {
              script: [
                { out: '@@reset level=wipe state=started' },
                { hold: 'wipe' },
                { out: '@@reset level=wipe state=done' },
              ],
            },
          },
          [statusLine({ notice: 'yes', tray: 'none' })],
        ),
      )
      await expect(page.getByTestId('guide-menu')).toHaveText(t('guide.login.menu'))
      const on = page.getByTestId('setting-start-on-login')
      await expect(on.locator('input')).not.toBeChecked()
      await expect(on).toContainText(t('settings.general.startOnLoginNoTray'))
      await on.locator('input').click()
      await expect.poll(() => history(page)).toContain('config set general.start_on_login true')
      await expect(forward(page, 'guide-install')).toHaveText(t('action.install'))

      // A Wipe that takes the settings: Install waits for it, and then the page asks ya-line anew.
      await page.getByTestId('open-settings').click()
      await page.getByTestId('tab-maintenance').click()
      await page.getByTestId('reset-wipe-button').click()
      await page.getByTestId('wipe-settings').locator('input').click()
      await page.getByTestId('wipe-confirmed').click()
      await reached(page, 'wipe')
      await page.getByTestId('settings-close').click()
      await expect(forward(page, 'guide-install')).toBeDisabled()
      expect(await tooltipOf(page, 'guide-forward-area')).toBe(t('action.why.reset'))
      await release(page, 'wipe')
      await expect(forward(page, 'guide-install')).toBeEnabled()
      await expect(on.locator('input')).toBeEnabled()
      await expect(on.locator('input')).not.toBeChecked()
    })

    test('Installing: one provision, its steps, Back held while it runs, Try again after a failure, then Done', async ({
      page,
    }) => {
      const failing: FakeResponse = {
        script: [
          { status: STATUS.provisioning },
          { out: '@@step id=runtime state=needed reason="not there"' },
          { out: '@@step id=font-downloads state=needed reason="Noto Sans Thai to download"' },
          { out: '@@step id=runtime state=applying' },
          { out: '@@progress step=download done=25000000 total=100000000' },
          { hold: 'download' },
          { out: '@@step id=runtime state=failed reason="the download failed"' },
          { out: '@@error code=runtime/download-failed message="the download failed"' },
          { status: NOT_INSTALLED },
        ],
        exitCode: 1,
      }
      const going: FakeResponse = {
        script: [
          { status: STATUS.provisioning },
          { out: '@@step id=runtime state=needed reason="not there"' },
          { out: '@@step id=runtime state=applying' },
          { out: '@@step id=runtime state=applied' },
          { out: '@@step id=font-downloads state=applying' },
          { out: '@@progress step=download done=10000 total=37780' },
          { hold: 'fonts' },
          { out: '@@step id=font-downloads state=applied' },
          { out: '@@provision stamp=fresh' },
          { status: STATUS.stopped },
        ],
      }
      const repair: FakeResponse = {
        script: [
          { out: '@@reset level=repair state=started' },
          { hold: 'repair' },
          { out: '@@reset level=repair state=done' },
        ],
      }
      await open(page, scenario('login', { provision: [failing, going], 'reset repair': repair }))
      await forward(page, 'guide-install').click()
      await onPage(page, 'install')
      await reached(page, 'download')
      await expect.poll(() => history(page)).toContain('config set guide.step install')
      await expect(
        page.locator('[data-testid=step][data-step=runtime][data-state=applying]'),
      ).toBeVisible()
      await expect(page.getByTestId('guide-back')).toBeDisabled()
      expect(await tooltipOf(page, 'guide-back-area')).toBe(t('guide.why.installing'))
      await release(page, 'download')
      await expect(page.getByTestId('action-error')).toHaveAttribute(
        'data-code',
        'runtime/download-failed',
      )
      await expect(page.getByTestId('guide-back')).toBeEnabled()
      await expect(forward(page, 'guide-continue')).toHaveCount(0)

      // A reset from the settings: Try again waits for it.
      await page.getByTestId('open-settings').click()
      await page.getByTestId('tab-maintenance').click()
      await page.getByTestId('reset-repair-button').click()
      await reached(page, 'repair')
      await page.getByTestId('settings-close').click()
      await expect(page.getByTestId('retry')).toBeDisabled()
      expect(await tooltipOf(page, 'retry-area')).toBe(t('action.why.reset'))
      await release(page, 'repair')
      await expect(page.getByTestId('retry')).toBeEnabled()

      await page.getByTestId('retry').click()
      await reached(page, 'fonts')
      await expect(
        page.locator('[data-testid=step][data-step=font-downloads][data-state=applying]'),
      ).toContainText(t('steps.font-downloads'))
      await release(page, 'fonts')
      await onPage(page, 'finish')
      expect(await count(page, 'provision')).toBe(2)
      await expect(page.getByTestId('guide-finished')).toHaveText(t('guide.finish.text'))
      await expect(page.getByTestId('guide-back')).toHaveCount(0)
    })

    test('Installing: an installation another ya-line runs is waited for, and its end moves on', async ({
      page,
    }) => {
      await open(page, scenario('install', {}, [STATUS.provisioning]))
      await expect(page.getByTestId('guide-install-elsewhere')).toContainText(
        t('action.why.provisioning'),
      )
      await expect(forward(page, 'guide-continue')).toHaveCount(0)
      await pushStatus(page, STATUS.stopped)
      await onPage(page, 'finish')
      expect(await count(page, 'provision')).toBe(0)
    })

    test('Installing: opened again after an interrupted installation, it says so and runs nothing until Continue', async ({
      page,
    }) => {
      await open(page, scenario('install', { provision: { lines: [], exitCode: 0 } }))
      await expect(page.getByTestId('guide-install-interrupted')).toHaveText(
        t('guide.install.interrupted'),
      )
      expect(await count(page, 'provision')).toBe(0)
      await forward(page, 'guide-continue').click()
      await expect.poll(() => count(page, 'provision')).toBe(1)
    })

    test('Done: Start LINE starts it, keeps done, and the main view follows', async ({ page }) => {
      await open(
        page,
        scenario('install', { start: { script: [{ status: STATUS.running }] } }, [INSTALLED]),
      )
      // An installation that ended while the window was closed opens on Done.
      await onPage(page, 'finish')
      await forward(page, 'guide-start').click()
      await expect(guide(page)).toHaveCount(0)
      await expect(page.getByTestId('action-primary')).toHaveAttribute('data-action', 'show')
      const asked = await history(page)
      expect(asked).toContain('start')
      expect(asked.indexOf('config set guide.step done')).toBeGreaterThan(asked.indexOf('start'))
    })

    test('Back keeps what was written, and the window opens again on the page it was left on', async ({
      page,
    }) => {
      for (const name of PAGES.slice(0, 7)) {
        await open(page, scenario(name))
        await onPage(page, name)
        await expect(page.getByTestId('guide-title')).toHaveText(t(`guide.${name}.title`))
      }
      await open(page, scenario('display'))
      await page.getByTestId('guide-back').click()
      await onPage(page, 'typing')
      await expect.poll(() => history(page)).toContain('config set guide.step typing')
      await forward(page, 'guide-next').click()
      await onPage(page, 'display')
      // Nothing the user did not change was written.
      const asked = await history(page)
      expect(asked.filter((c) => c.startsWith('config set') && !c.includes('guide.step'))).toEqual(
        [],
      )
    })

    test('the guide run again from the settings keeps nothing, offers Skip where done, and can be left', async ({
      page,
    }) => {
      await open(page, scenario('done', {}, [INSTALLED]))
      await page.getByTestId('open-settings').click()
      await page.getByTestId('guide-again').click()
      await expect(page.getByTestId('settings')).toBeHidden()
      await onPage(page, 'welcome')
      await expect(guide(page)).toHaveAttribute('data-mode', 'again')
      await page.getByTestId('guide-skip').click()
      for (const name of PAGES.slice(1, 7)) {
        await onPage(page, name)
        await forward(page, 'guide-next').click()
      }
      await onPage(page, 'install')
      await expect(page.getByTestId('guide-installed')).toHaveText(t('guide.install.installed'))
      await page.getByTestId('guide-skip').click()
      await onPage(page, 'finish')
      await page.getByTestId('guide-leave').click()
      await expect(guide(page)).toHaveCount(0)
      const asked = await history(page)
      expect(asked.filter((c) => c.startsWith('config set guide.step'))).toEqual([])
      expect(await count(page, 'provision')).toBe(0)

      // While the guide of an installation shows, the settings say it is open.
      await open(page, scenario('typing'))
      await page.getByTestId('open-settings').click()
      await expect(page.getByTestId('guide-again')).toBeDisabled()
      expect(await tooltipOf(page, 'guide-again-area')).toBe(t('settings.general.guideShown'))
    })

    test('a Wipe shows Install, and the guide once the settings are gone too; the guide on Done goes back to Installing', async ({
      page,
    }) => {
      await open(
        page,
        scenario(
          'done',
          {
            'config get guide.step': [
              { lines: [stepLine('done')] },
              { lines: [stepLine('done')] },
              { lines: [stepLine('welcome')] },
            ],
          },
          [INSTALLED],
        ),
      )
      await expect(page.getByTestId('action-primary')).toHaveAttribute('data-action', 'start')
      // The application goes first, the settings last, when they go: until then Install shows.
      await pushStatus(page, NOT_INSTALLED)
      await expect(page.getByTestId('action-primary')).toHaveAttribute('data-action', 'install')
      await expect(guide(page)).toHaveCount(0)
      await pushStatus(page, NOT_ACKNOWLEDGED)
      await onPage(page, 'welcome')

      await open(page, scenario('finish', {}, [INSTALLED]))
      await onPage(page, 'finish')
      await pushStatus(page, NOT_INSTALLED)
      await onPage(page, 'install')
      await expect(forward(page, 'guide-continue')).toBeEnabled()
    })
  })
}

test.describe('the guide and the settings', () => {
  test("settings opened before a first install's guide shows stay open over it", async ({
    page,
  }) => {
    // The guide's place read slowly, as on a busy computer: the settings open first.
    await open(page, {
      status: [NOT_INSTALLED],
      responses: responses('welcome', {
        'config get guide.step': { script: [{ hold: 'step' }, { out: stepLine('welcome') }] },
      }),
    })
    await reached(page, 'step')
    await page.getByTestId('open-settings').click()
    await expect(page.getByTestId('settings')).toBeVisible()
    await release(page, 'step')
    await onPage(page, 'welcome')
    await expect(page.getByTestId('settings')).toBeVisible()
    // Closed, they leave the guide.
    await page.getByTestId('settings-close').click()
    await expect(page.getByTestId('settings')).toBeHidden()
    await expect(guide(page)).toBeVisible()
  })
})
