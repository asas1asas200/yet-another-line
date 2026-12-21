import { beforeEach, describe, expect, it } from 'vitest'
import {
  anyAwaitsRestart,
  awaitsRestart,
  changesSoFar,
  noteApplicationRestarted,
  noteApplicationState,
  noteChangeAwaitingRestart,
} from '../../src/composables/setting'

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
