import type { Adapter, SaveLabels } from './types'

/**
 * A scripted replacement for `ya-line`, so the frontend runs in a browser during development and
 * tests; production builds do not contain it. Tests configure it before the page loads through
 * `window.__yaLineFakeScenario` and drive it afterwards through `window.__yaLineFake`.
 */
export interface FakeResponse {
  /** Lines the command prints at once. */
  lines?: string[]
  /** What the command does after printing `lines`, in order. */
  script?: FakeEvent[]
  /** Its exit status. */
  exitCode?: number
  /** Behave as if `ya-line` could not be started for this command. */
  unavailable?: boolean
}

/**
 * One thing a scripted command does: print a line, send a line to every status stream (the
 * status changing while the command runs), or wait until the test calls `release(name)`. Nothing
 * waits for a time: on a busy computer a test looks late, and must still find what it looks for.
 */
export type FakeEvent = { out: string } | { status: string } | { hold: string }

/** The hold the first lines of a status stream wait at. */
export const STATUS_HOLD = 'status'

export interface FakeScenario {
  /**
   * Responses by command line, such as `config get general.language`. A list answers the calls
   * of that command in turn, and its last response answers every call after it.
   */
  responses?: Record<string, FakeResponse | FakeResponse[]>
  /** Lines the status stream starts with; without them the stream waits for `pushStatus`. */
  status?: string[]
  /** The stream starts with them once the test calls `release(STATUS_HOLD)`. */
  statusHeld?: boolean
  /** Behave as if the ya-line command could not be started at all. */
  unavailable?: boolean
  /**
   * What the save dialog does: `saved` (by default), `cancelled`, or `failed`, as when the file
   * could not be written. A list answers the saves in turn, its last answering every save after it.
   */
  save?: SaveOutcome | SaveOutcome[]
  /** What putting a text on the clipboard does: `copied` (by default), or `failed`. */
  copy?: 'copied' | 'failed'
}

export type SaveOutcome = 'saved' | 'cancelled' | 'failed'

/** Where the fake keeps every command line it was asked to run, across reloads of the page. */
export const HISTORY_KEY = 'ya-line-fake-history'

export class FakeAdapter implements Adapter {
  readonly calls: string[][] = []
  /** The command lines whose commands have ended, in the order they ended. */
  readonly ended: string[] = []
  /** What was put on the clipboard, in turn. */
  readonly copied: string[] = []
  /** What each save dialog was given, in turn, and what it did. */
  readonly saves: { text: string; labels: SaveLabels; outcome: SaveOutcome }[] = []
  /** How many times the window asked to close and end its program. */
  quits = 0
  private readonly subscribers = new Map<(line: string) => void, () => void>()
  private readonly answered = new Map<string, number>()
  private readonly holds = new Map<string, { waiting: (() => void)[]; released: boolean }>()

  constructor(private readonly scenario: FakeScenario = {}) {
    if (!scenario.statusHeld) this.release(STATUS_HOLD)
  }

  async run(args: string[], onLine: (line: string) => void): Promise<number> {
    this.log(args)
    const command = args.join(' ')
    try {
      if (this.scenario.unavailable) throw new Error('ya-line could not be started')
      const response = this.response(command)
      if (response.unavailable) throw new Error('ya-line could not be started')
      for (const line of response.lines ?? []) onLine(line)
      for (const event of response.script ?? []) {
        if ('out' in event) onLine(event.out)
        else if ('status' in event) this.pushStatus(event.status)
        else await this.held(event.hold)
      }
      return response.exitCode ?? 0
    } finally {
      this.ended.push(command)
    }
  }

  async subscribeStatus(onLine: (line: string) => void, onEnd: () => void): Promise<() => void> {
    this.log(['status', '--watch'])
    if (this.scenario.unavailable) throw new Error('ya-line could not be started')
    this.subscribers.set(onLine, onEnd)
    const initial = this.scenario.status
    if (initial) {
      void this.nextTurn()
        .then(() => this.held(STATUS_HOLD))
        .then(() => {
          if (this.subscribers.has(onLine)) for (const line of initial) onLine(line)
        })
    }
    return () => {
      this.subscribers.delete(onLine)
    }
  }

  async copyText(text: string): Promise<void> {
    if (this.scenario.copy === 'failed') throw new Error('no clipboard')
    this.copied.push(text)
  }

  async saveText(text: string, labels: SaveLabels): Promise<boolean> {
    const configured = this.scenario.save ?? 'saved'
    const list = Array.isArray(configured) ? configured : [configured]
    const outcome = list[Math.min(this.saves.length, list.length - 1)] ?? 'saved'
    this.saves.push({ text, labels, outcome })
    if (outcome === 'failed') throw new Error('permission denied')
    return outcome === 'saved'
  }

  async quit(): Promise<void> {
    this.quits += 1
  }

  /** Sends a line to every status subscriber. */
  pushStatus(line: string): void {
    for (const subscriber of this.subscribers.keys()) subscriber(line)
  }

  /**
   * Ends every status stream, as a `ya-line status --watch` that died would. The streams opened
   * after it say nothing until the test calls `release(STATUS_HOLD)`: the window opens one by itself.
   */
  endStatus(): void {
    this.hold(STATUS_HOLD).released = false
    const ends = [...this.subscribers.values()]
    this.subscribers.clear()
    for (const end of ends) end()
  }

  /** How many status streams are open now. */
  get statusSubscribers(): number {
    return this.subscribers.size
  }

  /** Lets every command waiting at `hold: name` go on, and any that reaches it later. */
  release(name: string): void {
    const hold = this.hold(name)
    hold.released = true
    for (const resume of hold.waiting.splice(0)) resume()
  }

  /** How many commands wait at `hold: name` now. */
  waiting(name: string): number {
    return this.hold(name).waiting.length
  }

  /** How many times a command line ran. */
  count(command: string): number {
    return this.calls.filter((call) => call.join(' ') === command).length
  }

  /** Every command line asked for so far, this page and the ones before it in this tab. */
  static history(): string[] {
    try {
      return JSON.parse(sessionStorage.getItem(HISTORY_KEY) ?? '[]') as string[]
    } catch {
      return []
    }
  }

  private log(args: string[]): void {
    this.calls.push(args)
    try {
      const history = FakeAdapter.history()
      history.push(args.join(' '))
      sessionStorage.setItem(HISTORY_KEY, JSON.stringify(history))
    } catch {
      // Without storage only this page's calls are known.
    }
  }

  private response(command: string): FakeResponse {
    const configured = this.scenario.responses?.[command]
    if (!configured) return {}
    if (!Array.isArray(configured)) return configured
    const index = this.answered.get(command) ?? 0
    this.answered.set(command, index + 1)
    return configured[Math.min(index, configured.length - 1)] ?? {}
  }

  private hold(name: string): { waiting: (() => void)[]; released: boolean } {
    let hold = this.holds.get(name)
    if (!hold) {
      hold = { waiting: [], released: false }
      this.holds.set(name, hold)
    }
    return hold
  }

  private held(name: string): Promise<void> {
    const hold = this.hold(name)
    if (hold.released) return Promise.resolve()
    return new Promise((resume) => hold.waiting.push(resume))
  }

  /** What another process prints comes once the window has gone on, never while it asks. */
  private nextTurn(): Promise<void> {
    return new Promise((resolve) => setTimeout(resolve))
  }
}
