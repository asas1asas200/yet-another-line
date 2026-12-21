import { expect, it } from 'vitest'
import { FakeAdapter, type FakeResponse } from '../../src/adapter/fake'
import { createReset } from '../../src/composables/reset'

const done = (level: string): FakeResponse => ({ lines: [`@@reset level=${level} state=done`] })

it('a Wipe is said with whether the settings went, until ya-line installs again', async () => {
  const reset = createReset(
    new FakeAdapter({
      responses: {
        'reset wipe': done('wipe'),
        'reset wipe --settings': done('wipe'),
        'reset reinstall': done('reinstall'),
      },
    }),
  )
  await reset.run('wipe', false)
  expect(reset.state).toMatchObject({ done: 'wipe', settings: false })
  await reset.run('wipe', false, true)
  expect(reset.state).toMatchObject({ done: 'wipe', settings: true })
  // The status says what the Wipe did a moment after it ended.
  reset.noteState('not-installed')
  expect(reset.state.done).toBe('wipe')
  reset.noteState('provisioning')
  expect(reset.state.done).toBeNull()

  // What the other levels did stays true once they have installed the application.
  await reset.run('reinstall', false)
  reset.noteState('stopped')
  expect(reset.state.done).toBe('reinstall')
})
