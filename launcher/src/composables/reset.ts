import { reactive } from 'vue'
import type { Adapter } from '../adapter/types'
import { get } from '../adapter/records'
import { runCommand } from './ya-line'
import type { Failure, ProgressView } from './flow'

/** A reset level, as `ya-line reset` takes it (`docs/reset.md`). */
export type ResetLevel = 'repair' | 'reinstall' | 'wipe'

export interface ResetState {
  /** The level being done now; null while none is. */
  running: ResetLevel | null
  /** Its progress, once it has reported any. */
  progress: ProgressView | null
  /** The level done last, when it was done; a Wipe until ya-line installs again. */
  done: ResetLevel | null
  /** Whether the reset run last was to remove the settings too, as a Wipe may. */
  settings: boolean
  /**
   * How many Wipes went through: what shows the settings is made anew after each, so that it asks
   * ya-line again.
   */
  wipes: number
  /** Why the last reset failed; null when it did not. */
  failure: Omit<Failure, 'activity'> | null
}

export interface Reset {
  readonly state: ResetState
  /**
   * Does a level: `stop` stops the application first, as it runs; `settings`, with wipe, removes
   * the settings too. Resolves to true when it was done.
   */
  run(level: ResetLevel, stop: boolean, settings?: boolean): Promise<boolean>
  /**
   * Takes the application's state as the status says it: once ya-line installs again, not
   * everything a Wipe removed is gone, so that the Wipe is no longer said.
   */
  noteState(state: string | undefined): void
}

const resets = new WeakMap<Adapter, Reset>()

/**
 * The window's reset of `adapter`: one for the window's life, so that a reset goes on, and is
 * shown, when the Settings are closed and opened again, and the main view can wait for it.
 */
export function resetFor(adapter: Adapter): Reset {
  let reset = resets.get(adapter)
  if (!reset) {
    reset = createReset(adapter)
    resets.set(adapter, reset)
  }
  return reset
}

export function createReset(adapter: Adapter): Reset {
  const state = reactive<ResetState>({
    running: null,
    progress: null,
    done: null,
    settings: false,
    wipes: 0,
    failure: null,
  })

  return {
    state,
    async run(level, stop, settings = false) {
      state.running = level
      state.progress = null
      state.done = null
      state.settings = settings
      state.failure = null
      const args = ['reset', level]
      if (stop) args.push('--stop')
      if (settings) args.push('--settings')
      let finished = false
      try {
        const { exitCode, error } = await runCommand(adapter, args, (record) => {
          if (record.kind === 'progress') {
            const done = Number(get(record, 'done'))
            const total = Number(get(record, 'total'))
            state.progress = {
              step: get(record, 'step') ?? 'install',
              done: Number.isFinite(done) ? done : undefined,
              total: Number.isFinite(total) && total > 0 ? total : undefined,
            }
          } else if (record.kind === 'reset' && get(record, 'state') === 'done') {
            finished = true
          }
        })
        if (error || exitCode !== 0 || !finished) {
          state.failure = { error, exitCode }
        } else {
          state.done = level
          if (level === 'wipe') state.wipes += 1
        }
      } catch {
        state.failure = { error: null, exitCode: null }
      }
      state.running = null
      state.progress = null
      return state.done === level
    },
    noteState(said) {
      if (state.done === 'wipe' && ['provisioning', 'stopped', 'running'].includes(said ?? '')) {
        state.done = null
      }
    },
  }
}
