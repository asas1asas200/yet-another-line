import { reactive } from 'vue'
import type { Adapter } from '../adapter/types'
import { get } from '../adapter/records'
import { runCommand } from './ya-line'
import type { Failure } from './flow'

/**
 * The scale as `ya-line scale` reports it (`docs/scale.md`): ya-line's guess at what the desktop
 * wants, which Automatic stands for, and where it came from. Each is undefined until ya-line has
 * reported it, and again after a report that failed. /
 */
export interface ScaleState {
  /** The percentage ya-line guessed. */
  guess: number | undefined
  /** Where the guess came from: `xft-dpi`, `compositor`, `screen`, `physical`, or `none` when
   * nothing could be told. */
  source: string | undefined
  /** True while `ya-line scale` runs. */
  loading: boolean
  /** Why `ya-line scale` failed; null when it did not. */
  failure: Omit<Failure, 'activity'> | null
}

export function createScale(adapter: Adapter): { state: ScaleState; load(): Promise<void> } {
  const state = reactive<ScaleState>({
    guess: undefined,
    source: undefined,
    loading: false,
    failure: null,
  })
  return {
    state,
    async load() {
      state.loading = true
      state.failure = null
      let guess: number | undefined
      let source: string | undefined
      try {
        const { exitCode, error } = await runCommand(adapter, ['scale'], (record) => {
          if (record.kind !== 'scale') return
          const value = Number(get(record, 'guess'))
          guess = Number.isFinite(value) && value > 0 ? value : undefined
          source = get(record, 'guess.source')
        })
        if (error || exitCode !== 0) {
          state.failure = { error, exitCode }
          guess = undefined
          source = undefined
        }
      } catch {
        state.failure = { error: null, exitCode: null }
        guess = undefined
        source = undefined
      }
      state.guess = guess
      state.source = source
      state.loading = false
    },
  }
}
