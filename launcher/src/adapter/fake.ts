import type { Adapter } from './types'

/**
 * A scripted replacement for `yal`, so the frontend runs in a browser during development and
 * tests; production builds do not contain it. Tests configure it before the page loads through
 * `window.__yalFakeScenario` and drive it afterwards through `window.__yalFake`.
 */
export interface FakeResponse {
  /** Lines the command prints. */
  lines: string[]
  /** Its exit status. */
  exitCode?: number
  /** How long it takes, in milliseconds. */
  delayMs?: number
}

export interface FakeScenario {
  /** Responses by command line, such as `config get general.language`. */
  responses?: Record<string, FakeResponse>
  /** Lines the status stream starts with; without them the stream waits for `pushStatus`. */
  status?: string[]
  /** Delay before the first status lines, in milliseconds. */
  statusDelayMs?: number
  /** Behave as if the yal command could not be started at all. */
  unavailable?: boolean
}

export class FakeAdapter implements Adapter {
  readonly calls: string[][] = []
  private readonly subscribers = new Map<(line: string) => void, () => void>()

  constructor(private readonly scenario: FakeScenario = {}) {}

  async run(args: string[], onLine: (line: string) => void): Promise<number> {
    this.calls.push(args)
    if (this.scenario.unavailable) throw new Error('yal could not be started')
    const response = this.scenario.responses?.[args.join(' ')] ?? { lines: [] }
    await sleep(response.delayMs ?? 0)
    for (const line of response.lines) onLine(line)
    return response.exitCode ?? 0
  }

  async subscribeStatus(onLine: (line: string) => void, onEnd: () => void): Promise<() => void> {
    this.calls.push(['status', '--watch'])
    if (this.scenario.unavailable) throw new Error('yal could not be started')
    this.subscribers.set(onLine, onEnd)
    const initial = this.scenario.status
    if (initial) {
      void sleep(this.scenario.statusDelayMs ?? 0).then(() => {
        for (const line of initial) onLine(line)
      })
    }
    return () => {
      this.subscribers.delete(onLine)
    }
  }

  /** Sends a line to every status subscriber. */
  pushStatus(line: string): void {
    for (const subscriber of this.subscribers.keys()) subscriber(line)
  }

  /** Ends every status stream, as a `yal status --watch` that died would. */
  endStatus(): void {
    const ends = [...this.subscribers.values()]
    this.subscribers.clear()
    for (const end of ends) end()
  }

  /** How many status streams are open now. */
  get statusSubscribers(): number {
    return this.subscribers.size
  }
}

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms))
}
