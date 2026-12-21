import { reactive } from 'vue'
import type { Adapter } from '../adapter/types'
import { get, type YaLineRecord } from '../adapter/records'
import { runCommand } from './ya-line'
import type { Failure, ProgressView } from './flow'
import { awaitsRestart, noteChangeAwaitingRestart } from './setting'

/** One Runtime as `ya-line runtime list` reports it (`docs/runtime.md`). */
export interface RuntimeEntry {
  /** A Managed runtime's identifier, `system`, or the path the user gave. */
  id: string
  /** `managed`, `system` or `path`. */
  source: string
  installed: boolean
  /** `yes`, `no` or `unknown`. */
  selected: string
  recommended: boolean
  /** The Wine version it answers with now; empty when it does not. */
  version: string
  /** What ya-line keeps a Managed runtime as: `current`, `previous`, or empty. */
  kept: string
  /** The space a Managed runtime takes, in bytes; undefined when ya-line did not say. */
  size: number | undefined
}

/** What the window does to the Runtime the application runs on. */
export type RuntimeAction = 'update' | 'rollback' | 'use'

export interface RuntimesState {
  /** The Runtimes; undefined until ya-line has reported them, and after a report that failed. */
  runtimes: RuntimeEntry[] | undefined
  /** True while `ya-line runtime list` runs. */
  loading: boolean
  /** Why the last report failed; null when it did not. */
  failure: Omit<Failure, 'activity'> | null
  /** What is being done now; null while nothing is. */
  busy: RuntimeAction | null
  /** The update's progress, once it has reported any. */
  progress: ProgressView | null
  /** The last change, with why it failed; null when it did not. */
  actionFailure: { action: RuntimeAction; failure: Omit<Failure, 'activity'> } | null
  /** A change was made while the application ran, which it sees once it restarts. */
  readonly restart: boolean
}

/** The key under which a change of the Runtime waits for a restart. */
const RESTART_KEY = 'runtime'

function entryOf(record: YaLineRecord): RuntimeEntry {
  const size = Number(get(record, 'size') ?? '')
  return {
    id: get(record, 'id') ?? '',
    source: get(record, 'source') ?? '',
    installed: get(record, 'installed') === 'yes',
    selected: get(record, 'selected') ?? 'unknown',
    recommended: get(record, 'recommended') === 'yes',
    version: get(record, 'version') ?? '',
    kept: get(record, 'kept') ?? '',
    size: Number.isFinite(size) && size > 0 ? size : undefined,
  }
}

export interface Runtimes {
  readonly state: RuntimesState
  load(): Promise<void>
  /** Installs the Runtime the list recommends and runs the application on it from its next start. */
  update(): Promise<boolean>
  /** Goes back to the Runtime kept from before the last update. */
  rollback(): Promise<boolean>
  /** Selects a Runtime: `recommended`, `system`, a Managed runtime's identifier or a path. */
  use(choice: string): Promise<boolean>
}

const kept = new WeakMap<Adapter, Runtimes>()

/**
 * The window's Runtimes of `adapter`: one for the window's life, so that an update goes on, and is
 * shown, when the Settings are closed and opened again.
 */
export function runtimesFor(adapter: Adapter): Runtimes {
  let runtimes = kept.get(adapter)
  if (!runtimes) {
    runtimes = createRuntimes(adapter)
    kept.set(adapter, runtimes)
  }
  return runtimes
}

export function createRuntimes(adapter: Adapter): Runtimes {
  const state = reactive<RuntimesState>({
    runtimes: undefined,
    // Loading from the start, so that no empty frame shows before the first report.
    loading: true,
    failure: null,
    busy: null,
    progress: null,
    actionFailure: null,
    get restart() {
      return awaitsRestart(RESTART_KEY)
    },
  })

  async function load(): Promise<void> {
    state.loading = true
    state.failure = null
    const runtimes: RuntimeEntry[] = []
    try {
      const { exitCode, error } = await runCommand(adapter, ['runtime', 'list'], (record) => {
        if (record.kind === 'runtime') runtimes.push(entryOf(record))
      })
      if (error || exitCode !== 0) {
        state.failure = { error, exitCode }
        state.runtimes = undefined
      } else {
        state.runtimes = runtimes
      }
    } catch {
      state.failure = { error: null, exitCode: null }
      state.runtimes = undefined
    }
    state.loading = false
  }

  /**
   * Runs a command that changes the Runtime; on success notes the change and asks ya-line again.
   */
  async function change(action: RuntimeAction, args: string[]): Promise<boolean> {
    state.busy = action
    state.progress = null
    state.actionFailure = null
    let ok = false
    try {
      const { exitCode, error } = await runCommand(adapter, args, (record) => {
        if (record.kind !== 'progress') return
        const done = Number(get(record, 'done'))
        const total = Number(get(record, 'total'))
        state.progress = {
          step: get(record, 'step') ?? 'download',
          done: Number.isFinite(done) ? done : undefined,
          total: Number.isFinite(total) && total > 0 ? total : undefined,
        }
      })
      ok = !error && exitCode === 0
      if (!ok) state.actionFailure = { action, failure: { error, exitCode } }
    } catch {
      state.actionFailure = { action, failure: { error: null, exitCode: null } }
    }
    state.busy = null
    state.progress = null
    if (ok) {
      noteChangeAwaitingRestart(RESTART_KEY)
      await load()
    }
    return ok
  }

  return {
    state,
    load,
    update: () => change('update', ['runtime', 'update']),
    rollback: () => change('rollback', ['runtime', 'rollback']),
    use: (choice) => change('use', ['runtime', 'use', choice]),
  }
}
