import { beforeEach, describe, expect, it } from 'vitest'
import { FakeAdapter, type FakeResponse } from '../../src/adapter/fake'
import {
  anyAwaitsRestart,
  awaitsRestart,
  changesSoFar,
  createSetting,
  noteApplicationRestarted,
  noteApplicationState,
  noteChangeAwaitingRestart,
} from '../../src/composables/setting'

describe('a setting two controls show', () => {
  const key = 'general.start_on_login'
  const answer = (value: string): FakeResponse => ({
    lines: [`@@config key=${key} value=${value} default=false set=yes restart=no`],
  })

  it('has the value ya-line reported last at both, and why one failed at that one alone', async () => {
    const adapter = new FakeAdapter({
      responses: {
        [`config get ${key}`]: answer('false'),
        [`config set ${key} true`]: answer('true'),
        [`config set ${key} soon`]: {
          lines: ['@@error code=config/invalid-value message="Not allowed." reason="soon"'],
          exitCode: 2,
        },
      },
    })
    const tab = createSetting(adapter, key)
    const page = createSetting(adapter, key)
    await tab.load()
    // A control shows no value before ya-line has answered it.
    expect(page.state.value).toBeUndefined()
    await page.load()
    await tab.change('true')
    expect(page.state.value).toBe('true')
    await tab.change('soon')
    expect(tab.state.value).toBe('true')
    expect(tab.state.failure?.error?.code).toBe('config/invalid-value')
    expect(page.state.failure).toBeNull()
  })
})

describe('the changes that wait for a restart of the application', () => {
  // They are the window's: each test begins with an application that does not run.
  beforeEach(() => noteApplicationState('stopped', false))

  it('are kept while the application runs, and go once it has stopped', () => {
    noteChangeAwaitingRestart('before.it.ran')
    noteApplicationState('running', false)
    noteChangeAwaitingRestart('tray.bridge')
    noteApplicationState('unknown', false)
    noteApplicationState('running', false)
    expect(awaitsRestart('before.it.ran')).toBe(false)
    expect(awaitsRestart('tray.bridge')).toBe(true)
    noteApplicationState('stopped', false)
    expect(anyAwaitsRestart()).toBe(false)
  })

  it('go once it has restarted, but for those made since the restart began', () => {
    noteApplicationState('running', false)
    noteChangeAwaitingRestart('general.language')
    noteChangeAwaitingRestart('tray.bridge')
    // The status never says that it stopped in between.
    const before = changesSoFar()
    noteApplicationState('running', true)
    noteChangeAwaitingRestart('tray.bridge')
    noteChangeAwaitingRestart('shadows.hide')
    noteApplicationState('running', false)
    noteApplicationRestarted(before)
    expect(awaitsRestart('general.language')).toBe(false)
    expect(awaitsRestart('tray.bridge')).toBe(true)
    expect(awaitsRestart('shadows.hide')).toBe(true)
  })

  it('go as it stops within a restart, but for those made from then on', () => {
    noteApplicationState('running', false)
    noteChangeAwaitingRestart('general.language')
    noteApplicationState('running', true)
    noteApplicationState('stopped', true)
    expect(anyAwaitsRestart()).toBe(false)
    noteChangeAwaitingRestart('tray.bridge')
    noteApplicationState('running', false)
    expect(awaitsRestart('tray.bridge')).toBe(true)
  })

  it('are kept while it is being started, and go when the start failed', () => {
    noteApplicationState('stopped', true)
    noteChangeAwaitingRestart('tray.bridge')
    for (const state of ['provisioning', 'stopped']) noteApplicationState(state, true)
    expect(awaitsRestart('tray.bridge')).toBe(true)
    noteApplicationState('stopped', false)
    expect(anyAwaitsRestart()).toBe(false)
  })
})
