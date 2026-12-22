import { expect, test, type Page } from './window'
import { STATUS_HOLD, type FakeEvent, type FakeResponse } from '../../src/adapter/fake'
import {
  LANGUAGES,
  STATUS,
  count,
  endStatus,
  ended,
  history,
  open,
  pushStatus,
  reached,
  release,
  statusLine,
  tr,
} from './fake'

/** The main view's flow against the fake adapter: every state and transition, in each language. */

const out = (lines: string[]): FakeEvent[] => lines.map((line) => ({ out: line }))

const SATISFIED = [
  'runtime',
  'prefix',
  'graphics',
  'fonts',
  'input',
  'scale',
  'handoff',
  'folders',
  'application',
].map((id) => `@@step id=${id} state=satisfied`)

const NOT_INSTALLED_READY = statusLine({ 'runtime.state': 'ready', 'runtime.version': '11.21' })

/** A first installation: every step needed, with real numbers for the download only. */
const INSTALL: FakeResponse = {
  script: [
    { status: STATUS.provisioning },
    ...out([
      '@@step id=runtime state=needed reason="the Runtime is not installed"',
      '@@step id=prefix state=needed reason="there is no Prefix"',
      '@@step id=graphics state=unknown reason="there is no Prefix to look in"',
      '@@step id=fonts state=needed reason="there is no font configuration"',
      '@@step id=input state=unknown reason="there is no Prefix to look in"',
      '@@step id=scale state=needed reason="no DPI is set"',
      '@@step id=handoff state=needed reason="ya-line\'s handler of links ' +
        'is missing or out of date"',
      '@@step id=folders state=needed reason="1 changes, the first RemoveRootDrive"',
      '@@step id=application state=needed reason="the application is not installed"',
      '@@step id=runtime state=applying',
      '@@progress step=download done=25000000 total=100000000',
    ]),
    { hold: 'download' },
    ...out([
      '@@progress step=download done=100000000 total=100000000',
      '@@progress step=verify done=100000000 total=100000000',
      '@@progress step=unpack done=400000000 total=400000000',
      '@@step id=runtime state=applied',
      '@@step id=prefix state=applying',
      '@@progress step=prefix done=0',
    ]),
    { hold: 'prefix' },
    ...out([
      '@@step id=prefix state=applied',
      '@@step id=graphics state=applying',
      '@@step id=graphics state=applied',
      '@@step id=fonts state=applying',
      '@@step id=fonts state=applied',
      '@@step id=input state=applying',
      '@@step id=input state=applied',
      '@@step id=scale state=applying',
      '@@step id=scale state=applied',
      '@@step id=handoff state=applying',
      '@@step id=handoff state=applied',
      '@@step id=folders state=applying',
      '@@step id=folders state=applied',
      '@@step id=application state=applying',
      '@@progress step=download done=4000000 total=4000000',
      '@@progress step=install done=0',
    ]),
    { hold: 'installer' },
    ...out(['@@step id=application state=applied', '@@provision environment=default stamp=fresh']),
    { status: STATUS.stopped },
  ],
}

/** An installation whose installer fails. */
const INSTALL_FAILS: FakeResponse = {
  exitCode: 1,
  script: [
    { status: STATUS.provisioning },
    ...out([
      ...SATISFIED.slice(0, -1),
      '@@step id=application state=needed reason="the application is not installed"',
      '@@step id=application state=applying',
      '@@progress step=install done=0',
      '@@step id=application state=failed reason="the installer ended with exit status: 2"',
      '@@error code=provision/install-failed message="The application\'s installer did not finish successfully." reason="the installer ended with exit status: 2"',
    ]),
    { status: NOT_INSTALLED_READY },
  ],
}

/** The run after it: what is done stays done, and the failed step is applied again. */
const INSTALL_CONTINUES: FakeResponse = {
  script: [
    { status: STATUS.provisioning },
    ...out([
      ...SATISFIED.slice(0, -1),
      '@@step id=application state=needed reason="the application is not installed"',
      '@@step id=application state=applying',
      '@@progress step=install done=0',
    ]),
    { hold: 'again' },
    ...out(['@@step id=application state=applied', '@@provision environment=default stamp=fresh']),
    { status: STATUS.stopped },
  ],
}

const STARTED: FakeEvent[] = [
  { status: STATUS.running },
  { out: STATUS.running },
  { out: '@@session environment=default event=started' },
]

/** The fields of the fixtures' running status, to vary one of them. */
const STATUS_FIELDS = {
  running: {
    state: 'running',
    session: 'running',
    supervisor: 'running',
    processes: '6',
    installed: 'yes',
    stamp: 'fresh',
    'application.version': '1.0.0',
    'runtime.state': 'ready',
    'runtime.version': '11.21',
  },
}

/** Points at a disabled control and expects the tooltip that says why it is disabled. */
async function expectWhy(page: Page, area: string, text: string): Promise<void> {
  // A tooltip opens as the pointer comes in: one already resting there, as after a click, would
  // not open one that became active under it.
  await page.mouse.move(0, 0)
  const activator = page.getByTestId(area)
  await activator.hover()
  // The control names its own tooltip; another may still be fading out with the same words.
  await expect(activator).toHaveAttribute('aria-describedby', /.+/)
  const id = await activator.getAttribute('aria-describedby')
  const tooltip = page.locator(`[id="${id}"]`)
  await expect(tooltip).toBeVisible()
  await expect(tooltip).toHaveText(text)
}

const step = (page: Page, id: string) => page.locator(`[data-testid=step][data-step="${id}"]`)

for (const language of LANGUAGES) {
  const t = (key: string, params?: Record<string, string>) => tr(language.messages, key, params)

  test.describe(`in ${language.name}`, () => {
    test.use({ language })

    test('an empty root offers Install, which shows each step with its progress, then Start', async ({
      page,
    }) => {
      await open(page, { status: [STATUS.notInstalled], responses: { provision: INSTALL } })
      const primary = page.getByTestId('action-primary')
      await expect(primary).toHaveAttribute('data-action', 'install')
      await expect(primary).toHaveText(t('action.install'))
      await expect(primary).toBeEnabled()
      await expect(page.getByTestId('action-stop')).toHaveCount(0)
      await expect(page.getByTestId('steps')).toHaveCount(0)
      await expect(page.getByTestId('application-version')).toHaveText(
        t('status.summary.notInstalled'),
      )
      await expect(page.getByTestId('runtime-version')).toHaveText(t('status.summary.notInstalled'))

      await primary.click()
      await reached(page, 'download')
      expect(await count(page, 'provision')).toBe(1)
      await expect(primary).toHaveText(t('action.installing'))
      await expect(primary).toBeDisabled()
      await expect(page.getByTestId('status-state')).toHaveText(t('status.state.provisioning'))
      await expect(page.getByTestId('step-name')).toHaveText([
        t('steps.runtime'),
        t('steps.prefix'),
        t('steps.graphics'),
        t('steps.fonts'),
        t('steps.input'),
        t('steps.scale'),
        t('steps.handoff'),
        t('steps.folders'),
        t('steps.application'),
      ])
      await expect(step(page, 'runtime')).toHaveAttribute('data-state', 'applying')
      await expect(step(page, 'prefix')).toHaveAttribute('data-state', 'needed')
      await expect(step(page, 'graphics')).toHaveAttribute('data-state', 'unknown')
      await expect(step(page, 'input')).toHaveAttribute('data-state', 'unknown')
      await expect(step(page, 'fonts')).toHaveAttribute('data-state', 'needed')
      await expect(step(page, 'scale')).toHaveAttribute('data-state', 'needed')
      await expect(step(page, 'handoff')).toHaveAttribute('data-state', 'needed')
      await expect(step(page, 'folders')).toHaveAttribute('data-state', 'needed')
      // Real numbers: the record carries them.
      const download = step(page, 'runtime').getByTestId('progress')
      await expect(download).toHaveAttribute('data-indeterminate', 'no')
      await expect(download.getByTestId('progress-label')).toHaveText(t('progress.step.download'))
      await expect(download.getByTestId('progress-numbers')).toHaveText(
        t('progress.of', { done: '25 MB', total: '100 MB' }),
      )
      await expect(download.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '25')
      await release(page, 'download')

      // No numbers in the record: an indeterminate bar and none made up.
      await reached(page, 'prefix')
      await expect(step(page, 'runtime')).toHaveAttribute('data-state', 'applied')
      await expect(step(page, 'runtime').getByTestId('progress')).toHaveCount(0)
      const prefix = step(page, 'prefix').getByTestId('progress')
      await expect(prefix).toHaveAttribute('data-indeterminate', 'yes')
      await expect(prefix.getByTestId('progress-label')).toHaveText(t('progress.step.prefix'))
      await expect(prefix.getByTestId('progress-numbers')).toHaveText('')
      await expect(prefix.getByRole('progressbar')).not.toHaveAttribute('aria-valuenow', /.*/)
      await release(page, 'prefix')

      await reached(page, 'installer')
      await expect(step(page, 'graphics')).toHaveAttribute('data-state', 'applied')
      await expect(step(page, 'input')).toHaveAttribute('data-state', 'applied')
      await expect(step(page, 'fonts')).toHaveAttribute('data-state', 'applied')
      await expect(step(page, 'scale')).toHaveAttribute('data-state', 'applied')
      await expect(step(page, 'handoff')).toHaveAttribute('data-state', 'applied')
      await expect(step(page, 'folders')).toHaveAttribute('data-state', 'applied')
      const install = step(page, 'application').getByTestId('progress')
      await expect(install).toHaveAttribute('data-indeterminate', 'yes')
      await expect(install.getByTestId('progress-label')).toHaveText(t('progress.step.install'))
      await release(page, 'installer')

      await expect(primary).toHaveAttribute('data-action', 'start')
      await expect(primary).toHaveText(t('action.start'))
      await expect(primary).toBeEnabled()
      await expect(page.getByTestId('steps')).toHaveCount(0)
      await expect(page.getByTestId('application-version')).toHaveText('1.0.0')
      await expect(page.getByTestId('runtime-version')).toHaveText(
        t('status.summary.wine', { version: '11.21' }),
      )
    })

    test('a failed step shows its message, its code and a retry that continues from that step', async ({
      page,
    }) => {
      await open(page, {
        status: [NOT_INSTALLED_READY],
        responses: { provision: [INSTALL_FAILS, INSTALL_CONTINUES] },
      })
      await page.getByTestId('action-primary').click()
      const failure = page.getByTestId('action-error')
      await expect(failure).toHaveAttribute('data-code', 'provision/install-failed')
      await expect(failure).toHaveAttribute('data-activity', 'install')
      await expect(failure.getByTestId('error-message')).toHaveText(
        t('error.codes.provision/install-failed.message'),
      )
      await expect(failure.getByTestId('error-code')).toHaveText(
        t('error.code', { code: 'provision/install-failed' }),
      )
      await expect(failure.getByText('@@')).toHaveCount(0)
      await expect(step(page, 'application')).toHaveAttribute('data-state', 'failed')
      await expect(step(page, 'runtime')).toHaveAttribute('data-state', 'satisfied')
      // Each step's icon says its state to a screen reader.
      for (const [id, state] of Object.entries({ application: 'failed', runtime: 'satisfied' })) {
        const icon = step(page, id).getByRole('img', { name: t(`stepState.${state}`) })
        await expect(icon).toBeVisible()
      }
      await expect(page.getByTestId('action-primary')).toHaveText(t('action.install'))

      const retry = failure.getByTestId('retry')
      await expect(retry).toHaveText(t('action.retry'))
      await retry.click()
      await reached(page, 'again')
      expect(await count(page, 'provision')).toBe(2)
      await expect(page.getByTestId('action-error')).toHaveCount(0)
      for (const id of [
        'runtime',
        'prefix',
        'graphics',
        'fonts',
        'input',
        'scale',
        'handoff',
        'folders',
      ]) {
        await expect(step(page, id)).toHaveAttribute('data-state', 'satisfied')
      }
      await expect(step(page, 'application')).toHaveAttribute('data-state', 'applying')
      await release(page, 'again')
      await expect(page.getByTestId('action-primary')).toHaveAttribute('data-action', 'start')
      await expect(page.getByTestId('steps')).toHaveCount(0)
    })

    test("a Host that cannot run the application stops Install with Doctor's remedy and the command to run", async ({
      page,
    }) => {
      const install = 'sudo apt install libx11-6 libfreetype6'
      const reason = `missing: libX11.so.6, libfreetype.so.6; install with: ${install}`
      await open(page, {
        status: [STATUS.notInstalled],
        responses: {
          provision: [
            {
              exitCode: 1,
              script: out([
                `@@check code=host/libraries severity=blocker result=failed finding="missing: libX11.so.6, libfreetype.so.6" remedy="Install the missing packages with the command shown, then try again." family=debian packages="libx11-6 libfreetype6" install="${install}"`,
                `@@error code=host/libraries message="Libraries that Wine needs to run the application are missing." reason="${reason}"`,
              ]),
            },
          ],
        },
      })
      await page.getByTestId('action-primary').click()
      const failure = page.getByTestId('action-error')
      await expect(failure).toHaveAttribute('data-code', 'host/libraries')
      await expect(failure.getByTestId('error-message')).toHaveText(
        t('error.codes.host/libraries.message'),
      )
      await expect(failure.getByTestId('error-remedy')).toHaveText(
        t('error.codes.host/libraries.remedy'),
      )
      await expect(failure.getByTestId('error-reason')).toHaveText(t('error.details', { reason }))
      await expect(failure.getByTestId('error-reason')).toContainText(install)
      await expect(failure.getByTestId('retry')).toBeVisible()
      // Nothing was changed, so no step is shown and Install stays the action.
      await expect(page.getByTestId('steps')).toHaveCount(0)
      await expect(page.getByTestId('action-primary')).toHaveText(t('action.install'))
    })

    test('Start says it is starting, then Show with Stop beside it; each says so while it runs', async ({
      page,
    }) => {
      await open(page, {
        status: [STATUS.stopped],
        responses: {
          start: {
            script: [
              ...out(SATISFIED),
              // The Session runs before its first window shows.
              { status: statusLine({ ...STATUS_FIELDS.running, 'windows.main': '0' }) },
              { hold: 'window' },
              ...STARTED,
            ],
          },
          show: {
            script: [
              { hold: 'shown' },
              { out: STATUS.running },
              { out: '@@session environment=default event=shown' },
            ],
          },
          stop: {
            script: [
              { out: '@@stop environment=default level=end-session state=trying processes=6' },
              { hold: 'end-session' },
              { out: '@@stop environment=default level=wineserver state=trying processes=2' },
              { hold: 'wineserver' },
              { status: STATUS.stopped },
              { out: '@@stop environment=default level=wineserver state=done' },
            ],
          },
        },
      })
      const primary = page.getByTestId('action-primary')
      const stop = page.getByTestId('action-stop')
      await expect(primary).toHaveAttribute('data-action', 'start')
      await expect(primary).toHaveText(t('action.start'))
      await expect(stop).toHaveCount(0)

      await primary.click()
      await reached(page, 'window')
      await expect(primary).toHaveText(t('action.starting'))
      await expect(primary).toBeDisabled()
      await expectWhy(page, 'action-primary-area', t('action.why.wait'))
      // A run of checks alone shows no steps.
      await expect(page.getByTestId('steps')).toHaveCount(0)
      // A Session that runs can be stopped even before its window shows.
      await expect(stop).toBeEnabled()
      await release(page, 'window')
      await expect(primary).toHaveAttribute('data-action', 'show')
      await expect(primary).toHaveText(t('action.show'))
      await expect(primary).toBeEnabled()
      await expect(stop).toHaveText(t('action.stop'))
      await expect(page.getByTestId('status-state')).toHaveText(t('status.state.running'))

      await primary.click()
      await reached(page, 'shown')
      await expect(primary).toHaveText(t('action.showing'))
      await expect(primary).toBeDisabled()
      await expect(stop).toBeEnabled()
      await release(page, 'shown')
      await expect(primary).toHaveText(t('action.show'))
      await expect(primary).toBeEnabled()

      await stop.click()
      await reached(page, 'end-session')
      await expect(stop).toHaveText(t('action.stopping'))
      await expect(stop).toBeDisabled()
      await expectWhy(page, 'action-stop-area', t('action.why.wait'))
      await expect(page.getByTestId('stop-level')).toHaveText(t('stop.end-session'))
      await expect(primary).toBeDisabled()
      await expectWhy(page, 'action-primary-area', t('action.why.wait'))
      await release(page, 'end-session')
      await reached(page, 'wineserver')
      await expect(page.getByTestId('stop-level')).toHaveText(t('stop.wineserver'))
      await release(page, 'wineserver')

      await expect(primary).toHaveAttribute('data-action', 'start')
      await expect(primary).toBeEnabled()
      await expect(stop).toHaveCount(0)
      await expect(page.getByTestId('stop-level')).toHaveCount(0)
      expect(await count(page, 'start')).toBe(1)
      expect(await count(page, 'show')).toBe(1)
      expect(await count(page, 'stop')).toBe(1)
    })

    test('Stop while a start waits for the window ends both, and shows no failure', async ({
      page,
    }) => {
      await open(page, {
        status: [STATUS.stopped],
        responses: {
          start: {
            exitCode: 1,
            script: [
              ...out(SATISFIED),
              { status: statusLine({ ...STATUS_FIELDS.running, 'windows.main': '0' }) },
              { hold: 'window' },
              // What ya-line start says when a stop ended the Session it waited for.
              {
                out: '@@error code=session/stopped message="The application was stopped before it showed a window." reason="the Session was stopped before a main window showed"',
              },
            ],
          },
          stop: {
            script: [
              { out: '@@stop environment=default level=end-session state=trying processes=6' },
              { status: STATUS.stopped },
              { out: '@@stop environment=default level=end-session state=done' },
            ],
          },
        },
      })
      const primary = page.getByTestId('action-primary')
      await primary.click()
      await reached(page, 'window')
      await expect(primary).toHaveText(t('action.starting'))
      await page.getByTestId('action-stop').click()
      await ended(page, 'stop')
      await release(page, 'window')
      await ended(page, 'start')
      await expect(primary).toHaveAttribute('data-action', 'start')
      await expect(primary).toBeEnabled()
      await expect(page.getByTestId('action-error')).toHaveCount(0)
      await expect(page.getByTestId('action-stop')).toHaveCount(0)
      expect(await count(page, 'start')).toBe(1)
    })

    test('after ya-line stop returns, it stays stopping until the status shows the end', async ({
      page,
    }) => {
      await open(page, {
        status: [STATUS.running],
        responses: {
          stop: {
            lines: [
              '@@stop environment=default level=end-session state=trying processes=6',
              '@@stop environment=default level=end-session state=done',
            ],
          },
        },
      })
      const primary = page.getByTestId('action-primary')
      const stop = page.getByTestId('action-stop')
      await stop.click()
      await ended(page, 'stop')
      // The status still says running: nothing flashes Show or Start meanwhile.
      await expect(stop).toHaveText(t('action.stopping'))
      await expect(primary).toBeDisabled()
      await pushStatus(page, STATUS.stopped)
      await expect(primary).toHaveAttribute('data-action', 'start')
      await expect(primary).toBeEnabled()
      await expect(stop).toHaveCount(0)
    })

    test('closed and reopened while the Session runs, it shows running without a flash of another state', async ({
      page,
    }) => {
      // Everything the window shows is written down from before its first frame.
      await page.addInitScript(() => {
        const seen = { states: [] as string[], actions: [] as string[] }
        Object.assign(window, { __seen: seen })
        const note = (list: string[], value: string | null | undefined) => {
          if (value && list[list.length - 1] !== value) list.push(value)
        }
        new MutationObserver(() => {
          const state = document.querySelector('[data-testid=status-state]')
          note(seen.states, state?.getAttribute('data-state'))
          const primary = document.querySelector('[data-testid=action-primary]')
          const loading = primary?.getAttribute('data-loading')
          if (primary) note(seen.actions, `${primary.getAttribute('data-action')}|${loading}`)
        }).observe(document, { subtree: true, childList: true, attributes: true })
      })
      await open(page, { status: [STATUS.running], statusHeld: true })
      await reached(page, STATUS_HOLD)
      await release(page, STATUS_HOLD)
      await expect(page.getByTestId('action-primary')).toHaveAttribute('data-action', 'show')

      // Closing the window and opening it again.
      await page.reload()
      await expect(page.getByTestId('status-loading')).toBeVisible()
      await reached(page, STATUS_HOLD)
      await release(page, STATUS_HOLD)
      await expect(page.getByTestId('action-primary')).toHaveAttribute('data-action', 'show')
      await expect(page.getByTestId('action-stop')).toBeEnabled()
      await expect(page.getByTestId('status-state')).toHaveText(t('status.state.running'))
      const seen = (await page.evaluate(
        () => (window as unknown as { __seen: unknown }).__seen,
      )) as {
        states: string[]
        actions: string[]
      }
      expect(seen.states).toEqual(['running'])
      // The loading button, then Show: not a disabled Unknown or any action's name in between.
      expect(seen.actions).toEqual(['none|yes', 'show|no'])
      // Closing the window asked for nothing: the Session was left running.
      const asked = await history(page)
      expect(
        asked.filter((command) => command !== 'status --watch' && !command.startsWith('config')),
      ).toEqual([])
    })

    test('an installation under way elsewhere is followed, and the action waits for it', async ({
      page,
    }) => {
      await open(page, { status: [STATUS.provisioning] })
      await expect(page.getByTestId('status-state')).toHaveText(t('status.state.provisioning'))
      const primary = page.getByTestId('action-primary')
      await expect(primary).toHaveText(t('action.installing'))
      await expect(primary).toBeDisabled()
      await expectWhy(page, 'action-primary-area', t('action.why.provisioning'))
      await pushStatus(page, STATUS.stopped)
      await expect(primary).toHaveText(t('action.start'))
      await expect(primary).toBeEnabled()
    })

    test('the summary says unknown until a status confirms each value', async ({ page }) => {
      await open(page, {
        status: [statusLine({ state: 'stopped', installed: 'yes', 'runtime.state': 'broken' })],
        statusHeld: true,
      })
      const version = page.getByTestId('application-version')
      const runtime = page.getByTestId('runtime-version')
      await expect(page.getByTestId('status-loading')).toHaveText(t('status.loading'))
      await expect(version).toHaveText(t('status.summary.unknown'))
      await expect(version).toHaveAttribute('data-known', 'no')
      await expect(runtime).toHaveText(t('status.summary.unknown'))
      await expect(page.getByTestId('action-primary')).toHaveAttribute('data-action', 'none')
      await expect(page.getByTestId('action-primary')).toBeDisabled()

      // Installed, but its version could not be read; a Runtime that does not answer.
      await reached(page, STATUS_HOLD)
      await release(page, STATUS_HOLD)
      await expect(page.getByTestId('status-state')).toHaveText(t('status.state.stopped'))
      await expect(version).toHaveText(t('status.summary.unknown'))
      await expect(runtime).toHaveText(t('status.summary.notWorking'))
      await expect(runtime).toHaveAttribute('data-known', 'yes')

      await pushStatus(page, STATUS.running)
      await expect(version).toHaveText('1.0.0')
      await expect(runtime).toHaveText(t('status.summary.wine', { version: '11.21' }))

      // The stream ends: nothing shown is known to be true any more, and no action is offered
      // until the window has checked again.
      await endStatus(page)
      await expect(page.getByTestId('status-state')).toHaveText(t('status.state.unknown'))
      await expect(version).toHaveText(t('status.summary.unknown'))
      await expect(runtime).toHaveText(t('status.summary.unknown'))
      const primary = page.getByTestId('action-primary')
      await expect(primary).toHaveAttribute('data-action', 'none')
      await expect(primary).toBeDisabled()
      await expect(page.getByTestId('action-stop')).toHaveCount(0)
      await expectWhy(page, 'action-primary-area', t('action.why.checking'))
    })

    test('a start that sees no window says why and can be tried again', async ({ page }) => {
      await open(page, {
        status: [STATUS.stopped],
        responses: {
          start: [
            {
              exitCode: 1,
              script: out([
                ...SATISFIED,
                '@@error code=session/no-window message="The application showed no window in time, so it was stopped." reason="no main window within 120 seconds"',
              ]),
            },
            { script: STARTED },
          ],
        },
      })
      await page.getByTestId('action-primary').click()
      const failure = page.getByTestId('action-error')
      await expect(failure).toHaveAttribute('data-code', 'session/no-window')
      await expect(failure).toHaveAttribute('data-activity', 'start')
      await expect(failure.getByTestId('error-message')).toHaveText(
        t('error.codes.session/no-window.message'),
      )
      await expect(page.getByTestId('action-primary')).toHaveText(t('action.start'))
      await failure.getByTestId('retry').click()
      await expect(page.getByTestId('action-primary')).toHaveAttribute('data-action', 'show')
      await expect(page.getByTestId('action-error')).toHaveCount(0)
      expect(await count(page, 'start')).toBe(2)
    })

    test('an action whose command cannot run, or ends without a word, says so', async ({
      page,
    }) => {
      await open(page, {
        status: [STATUS.notInstalled],
        responses: { provision: [{ unavailable: true }, { exitCode: 101 }, INSTALL_CONTINUES] },
      })
      await page.getByTestId('action-primary').click()
      const failure = page.getByTestId('action-error')
      await expect(failure.getByTestId('error-message')).toHaveText(t('error.noYaLine'))
      await failure.getByTestId('retry').click()
      await expect(failure.getByTestId('error-message')).toHaveText(
        t('error.ended', { status: '101' }),
      )
      await failure.getByTestId('retry').click()
      await reached(page, 'again')
      await expect(page.getByTestId('action-error')).toHaveCount(0)
      await release(page, 'again')
      await expect(page.getByTestId('action-primary')).toHaveAttribute('data-action', 'start')
    })

    test('a wait before the checks or before a step stands on its own, and ends with it', async ({
      page,
    }) => {
      await open(page, {
        status: [STATUS.notInstalled],
        responses: {
          provision: {
            script: [
              { out: '@@progress step=wait done=0' },
              { hold: 'other' },
              ...out([
                ...SATISFIED.slice(0, 2),
                '@@step id=graphics state=needed reason="the driver is not set"',
                SATISFIED[3],
                '@@progress step=wait done=0',
              ]),
              { hold: 'idle' },
              { out: '@@step id=graphics state=applying' },
              { hold: 'graphics' },
              ...out([
                '@@step id=graphics state=applied',
                '@@provision environment=default stamp=refreshed',
              ]),
              { status: STATUS.stopped },
            ],
          },
        },
      })
      await page.getByTestId('action-primary').click()
      await reached(page, 'other')
      const waiting = page.getByTestId('steps').getByTestId('progress')
      await expect(waiting).toHaveAttribute('data-step', 'wait')
      await expect(waiting).toHaveAttribute('data-indeterminate', 'yes')
      await expect(waiting.getByTestId('progress-label')).toHaveText(t('progress.step.wait'))
      await release(page, 'other')

      // Before a step that changes the Prefix: on its own, above the steps.
      await reached(page, 'idle')
      await expect(step(page, 'graphics')).toHaveAttribute('data-state', 'needed')
      await expect(waiting).toHaveAttribute('data-step', 'wait')
      await expect(step(page, 'graphics').getByTestId('progress')).toHaveCount(0)
      await release(page, 'idle')

      // The step under way does not inherit it.
      await reached(page, 'graphics')
      await expect(step(page, 'graphics')).toHaveAttribute('data-state', 'applying')
      await expect(page.getByTestId('steps').getByTestId('progress')).toHaveCount(0)
      await release(page, 'graphics')
      await expect(page.getByTestId('action-primary')).toHaveAttribute('data-action', 'start')
      await expect(page.getByTestId('steps')).toHaveCount(0)
    })

    test('after a failed install, the status catches up before the action is offered again', async ({
      page,
    }) => {
      await open(page, {
        status: [NOT_INSTALLED_READY],
        responses: {
          provision: [
            // The stream still says provisioning when the command ends.
            { ...INSTALL_FAILS, script: INSTALL_FAILS.script!.slice(0, -1) },
            INSTALL_CONTINUES,
          ],
        },
      })
      const primary = page.getByTestId('action-primary')
      await primary.click()
      await ended(page, 'provision')
      await expect(page.getByTestId('action-error')).toHaveAttribute(
        'data-code',
        'provision/install-failed',
      )
      // Not an installation under way elsewhere: this window's own, waiting for the status.
      await expect(primary).toBeDisabled()
      await expectWhy(page, 'action-primary-area', t('action.why.wait'))
      await pushStatus(page, NOT_INSTALLED_READY)
      await expect(primary).toHaveAttribute('data-action', 'install')
      await expect(primary).toBeEnabled()
      await expect(page.getByTestId('action-error')).toBeVisible()
      await page.getByTestId('retry').click()
      await reached(page, 'again')
      expect(await count(page, 'provision')).toBe(2)
      await release(page, 'again')
      await expect(primary).toHaveAttribute('data-action', 'start')
    })

    test('a retry runs at once, even while the status has not caught up', async ({ page }) => {
      await open(page, {
        status: [NOT_INSTALLED_READY],
        responses: {
          provision: [
            { ...INSTALL_FAILS, script: INSTALL_FAILS.script!.slice(0, -1) },
            INSTALL_CONTINUES,
          ],
        },
      })
      await page.getByTestId('action-primary').click()
      await ended(page, 'provision')
      await page.getByTestId('retry').click()
      await reached(page, 'again')
      expect(await count(page, 'provision')).toBe(2)
      await expect(page.getByTestId('action-error')).toHaveCount(0)
      await release(page, 'again')
      await expect(page.getByTestId('action-primary')).toHaveAttribute('data-action', 'start')
    })

    test('a state ya-line cannot tell, or no ya-line at all, leaves the action disabled and says why', async ({
      page,
    }) => {
      await open(page, { status: [statusLine({ state: 'unknown', installed: 'unknown' })] })
      const primary = page.getByTestId('action-primary')
      await expect(page.getByTestId('status-state')).toHaveText(t('status.state.unknown'))
      // No action's name is a guess at the state.
      await expect(primary).toHaveAttribute('data-action', 'none')
      await expect(primary).toHaveText(t('status.state.unknown'))
      await expect(primary).toBeDisabled()
      await expectWhy(page, 'action-primary-area', t('action.why.unknown'))

      await open(page, { unavailable: true })
      await expect(page.getByTestId('status-unavailable')).toHaveText(t('error.noYaLine'))
      await expect(primary).toHaveAttribute('data-action', 'none')
      await expect(primary).toBeDisabled()
      await expectWhy(page, 'action-primary-area', t('action.why.noYaLine'))
    })
  })
}
