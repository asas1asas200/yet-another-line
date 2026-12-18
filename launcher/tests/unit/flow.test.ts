import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick } from 'vue'
import { FakeAdapter, type FakeScenario } from '../../src/adapter/fake'
import { SETTLE_MS, createFlow } from '../../src/composables/flow'
import { createYaLineState } from '../../src/composables/ya-line'

function setup(scenario: FakeScenario, state: string) {
  const yaLine = createYaLineState()
  yaLine.loading = false
  yaLine.status = { state }
  const fake = new FakeAdapter(scenario)
  const flow = createFlow(yaLine)
  flow.attach(fake)
  return { yaLine, fake, flow }
}

/** Lets the fake's timers and promises run. */
async function settle(): Promise<void> {
  await vi.advanceTimersByTimeAsync(0)
  await nextTick()
}

describe('the flow', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    sessionStorage.clear()
  })
  afterEach(() => {
    vi.useRealTimers()
  })

  it('keeps a command that succeeded under way until the status shows its outcome', async () => {
    const { yaLine, flow } = setup({ responses: { stop: {} } }, 'running')
    const run = flow.run('stop')
    await settle()
    await run
    expect(flow.state.busy.stop).toBe(true)
    yaLine.status = { state: 'stopped' }
    await settle()
    expect(flow.state.busy.stop).toBe(false)
  })

  it('follows the status as it is when the outcome does not come in time', async () => {
    const { flow } = setup({ responses: { start: {} } }, 'stopped')
    await flow.run('start')
    expect(flow.state.busy.start).toBe(true)
    await vi.advanceTimersByTimeAsync(SETTLE_MS - 1)
    expect(flow.state.busy.start).toBe(true)
    await vi.advanceTimersByTimeAsync(1)
    expect(flow.state.busy.start).toBe(false)
  })

  it('ends at once when the status already shows the outcome', async () => {
    const { flow } = setup({ responses: { show: {} } }, 'running')
    await flow.run('show')
    expect(flow.state.busy.show).toBe(false)
  })

  it('does not run a command that is under way already', async () => {
    const { fake, flow } = setup(
      { responses: { provision: { script: [{ hold: 'h' }] } } },
      'not-installed',
    )
    const first = flow.run('install')
    await settle()
    await flow.run('install')
    expect(fake.count('provision')).toBe(1)
    fake.release('h')
    await first
  })

  it('keeps the steps of a failure until the next run, and drops those of a success', async () => {
    const failing = {
      exitCode: 1,
      lines: [
        '@@step id=runtime state=satisfied',
        '@@step id=application state=failed reason=x',
        '@@error code=provision/install-failed message=m',
      ],
    }
    const passing = {
      lines: ['@@step id=runtime state=satisfied', '@@step id=application state=applied'],
    }
    const { yaLine, flow } = setup(
      { responses: { provision: [failing, passing] } },
      'not-installed',
    )
    await flow.run('install')
    expect(flow.state.failure?.error?.code).toBe('provision/install-failed')
    expect(flow.state.failure?.activity).toBe('install')
    expect(flow.state.steps.map((s) => s.state)).toEqual(['satisfied', 'failed'])
    expect(flow.state.busy.install).toBe(false)

    const again = flow.run('install')
    expect(flow.state.failure).toBeNull()
    await again
    yaLine.status = { state: 'stopped' }
    await settle()
    expect(flow.state.busy.install).toBe(false)
    expect(flow.state.steps).toEqual([])
  })

  it('drops the progress of a step once the step has ended', async () => {
    const { fake, flow } = setup(
      {
        responses: {
          provision: {
            script: [
              { out: '@@step id=runtime state=applying' },
              { out: '@@progress step=download done=5 total=10' },
              { hold: 'a' },
              { out: '@@step id=runtime state=applied' },
              { hold: 'b' },
            ],
          },
        },
      },
      'not-installed',
    )
    const run = flow.run('install')
    await settle()
    expect(flow.state.progress).toEqual({ step: 'download', done: 5, total: 10 })
    fake.release('a')
    await settle()
    expect(flow.state.progress).toBeNull()
    fake.release('b')
    await run
  })

  it('takes no failure from a start that a stop ended', async () => {
    const { yaLine, fake, flow } = setup(
      {
        responses: {
          start: {
            exitCode: 1,
            script: [{ hold: 'window' }, { out: '@@error code=session/stopped message=m' }],
          },
          stop: { script: [{ hold: 'stopped' }] },
        },
      },
      'running',
    )
    const start = flow.run('start')
    await settle()
    const stop = flow.run('stop')
    await settle()
    fake.release('window')
    await start
    expect(flow.state.failure).toBeNull()
    expect(flow.state.busy.start).toBe(false)
    yaLine.status = { state: 'stopped' }
    fake.release('stopped')
    await stop
    expect(flow.state.busy.stop).toBe(false)
  })

  it('keeps a failed install under way until the status no longer says provisioning', async () => {
    const { yaLine, fake, flow } = setup(
      {
        responses: {
          provision: [
            { exitCode: 1, lines: ['@@error code=provision/install-failed message=m'] },
            {},
          ],
        },
      },
      'provisioning',
    )
    await flow.run('install')
    expect(flow.state.failure?.error?.code).toBe('provision/install-failed')
    expect(flow.state.busy.install).toBe(true)
    // A retry need not wait for the status.
    await flow.run('install')
    expect(fake.count('provision')).toBe(2)
    expect(flow.state.failure).toBeNull()
    yaLine.status = { state: 'stopped' }
    await settle()
    expect(flow.state.busy.install).toBe(false)
  })

  it('says a command could not run, with no exit status', async () => {
    const { flow } = setup({ responses: { show: { unavailable: true } } }, 'running')
    await flow.run('show')
    expect(flow.state.failure).toEqual({ activity: 'show', error: null, exitCode: null })
  })

  it('names the level a stop is trying, until the stop has ended', async () => {
    const { yaLine, fake, flow } = setup(
      {
        responses: {
          stop: {
            script: [
              { out: '@@stop environment=default level=end-session state=trying processes=3' },
              { hold: 'h' },
              { out: '@@stop environment=default level=force state=trying processes=1' },
              { out: '@@stop environment=default level=force state=done' },
            ],
          },
        },
      },
      'running',
    )
    const run = flow.run('stop')
    await settle()
    expect(flow.state.stopLevel).toBe('end-session')
    fake.release('h')
    await run
    expect(flow.state.stopLevel).toBe('force')
    yaLine.status = { state: 'stopped' }
    await settle()
    expect(flow.state.stopLevel).toBeNull()
  })
})
