import { describe, expect, it } from 'vitest'
import { FakeAdapter } from '../../src/adapter/fake'
import { blocked, shownOnComputerPage, worse, type DoctorCheck } from '../../src/composables/doctor'
import {
  DONE,
  PAGES,
  after,
  before,
  createGuide,
  isPage,
  placeOf,
} from '../../src/composables/guide'

const check = (code: string, severity: string, result: string): DoctorCheck => ({
  code,
  severity,
  result,
  install: undefined,
})

describe('where the guide shows', () => {
  it('shows the page it was left on while nothing is installed, or another ya-line installs', () => {
    for (const page of PAGES.filter((p) => p !== 'finish')) {
      expect(placeOf(page, 'not-installed')).toBe(page)
      expect(placeOf(page, 'provisioning')).toBe(page)
    }
    // Done waits for an installation: one removed since starts Installing again.
    expect(placeOf('finish', 'not-installed')).toBe('install')
  })

  it('shows Done after an installation it started, and keeps done for one made another way', () => {
    expect(placeOf('install', 'stopped')).toBe('finish')
    expect(placeOf('finish', 'stopped')).toBe('finish')
    expect(placeOf('install', 'running')).toBe(DONE)
    for (const page of PAGES.filter((p) => p !== 'install' && p !== 'finish')) {
      expect(placeOf(page, 'stopped')).toBe(DONE)
      expect(placeOf(page, 'running')).toBe(DONE)
    }
  })

  it('shows the main view once done, and for a place it cannot read', () => {
    for (const state of ['not-installed', 'provisioning', 'stopped', 'running']) {
      expect(placeOf(DONE, state)).toBeNull()
      expect(placeOf(undefined, state)).toBeNull()
      expect(placeOf('elsewhere', state)).toBeNull()
    }
  })

  it('goes page by page, and stays on the first and the last', () => {
    expect(after('welcome')).toBe('computer')
    expect(after('install')).toBe('finish')
    expect(after('finish')).toBe('finish')
    expect(before('computer')).toBe('welcome')
    expect(before('welcome')).toBe('welcome')
    expect(isPage('typing')).toBe(true)
    expect(isPage(DONE)).toBe(false)
    expect(isPage(undefined)).toBe(false)
  })

  it('decides from the place asked for last, when it is asked for again before it was read', async () => {
    const step = (value: string): string =>
      `@@config key=guide.step value=${value} default=welcome set=no restart=no`
    const adapter = new FakeAdapter({
      responses: {
        // As a Wipe removes the application, and then the settings.
        'config get guide.step': [
          { script: [{ hold: 'application' }, { out: step('done') }] },
          { script: [{ hold: 'settings' }, { out: step('welcome') }] },
        ],
      },
    })
    const guide = createGuide(adapter)
    const readings = [guide.load(), guide.load()]
    adapter.release('application')
    await readings[0]
    guide.decide({ state: 'not-installed' })
    expect(guide.state.decided).toBe(false)
    adapter.release('settings')
    await readings[1]
    guide.decide({ state: 'not-installed' })
    expect(guide.state).toMatchObject({ decided: true, shown: true, page: 'welcome' })
  })
})

describe("Doctor's checks on Your computer", () => {
  it('shows the Host checks but those another page shows, unless a blocker failed', () => {
    expect(shownOnComputerPage(check('host/display', 'blocker', 'passed'))).toBe(true)
    expect(shownOnComputerPage(check('host/notifications', 'warning', 'failed'))).toBe(true)
    expect(shownOnComputerPage(check('host/fonts', 'warning', 'failed'))).toBe(false)
    expect(shownOnComputerPage(check('host/tray', 'info', 'passed'))).toBe(false)
    expect(shownOnComputerPage(check('host/scale', 'blocker', 'failed'))).toBe(true)
    expect(shownOnComputerPage(check('environment/runtime', 'blocker', 'failed'))).toBe(false)
  })

  it('takes the worst finding of a check, and is blocked by a failed blocker alone', () => {
    expect(worse('passed', 'failed')).toBe('failed')
    expect(worse('failed', 'unknown')).toBe('failed')
    expect(worse('skipped', 'unknown')).toBe('unknown')
    expect(worse('passed', 'skipped')).toBe('passed')
    expect(blocked([check('host/display', 'blocker', 'failed')])).toBe(true)
    expect(blocked([check('host/display', 'blocker', 'unknown')])).toBe(false)
    expect(blocked([check('host/opener', 'warning', 'failed')])).toBe(false)
  })
})
