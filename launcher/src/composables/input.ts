import { reactive } from 'vue'
import type { Adapter } from '../adapter/types'
import { get } from '../adapter/records'
import { runCommand } from './ya-line'
import type { Failure } from './flow'

/**
 * The input method as `ya-line input` reports it (`docs/input.md`): what the desktop runs, and what
 * Wine is set up for. Each is undefined until ya-line has reported it, and again after a report
 * that failed, so that nothing stale shows.
 */
export interface InputState {
  /** The input method the desktop runs: `fcitx5`, `ibus`, `other` or `none`. */
  found: string | undefined
  /** For `other`, the name of its XIM server. */
  foundServer: string | undefined
  /** The one Wine is set up for. */
  method: string | undefined
  /** Whether its XIM server answers: `yes`, `no`, `none` without an input method, or `unknown`
   * when the X display could not be asked. */
  xim: string | undefined
  /** The input style Wine asks for. */
  style: string | undefined
  /** The input style ya-line chooses when the setting leaves it to ya-line. */
  styleDefault: string | undefined
  /** True while `ya-line input` runs. */
  loading: boolean
  /** Why `ya-line input` failed; null when it did not. */
  failure: Omit<Failure, 'activity'> | null
}

export interface Input {
  readonly state: InputState
  /** Asks ya-line again. */
  load(): Promise<void>
}

const inputs = new WeakMap<Adapter, Input>()

/**
 * The window's report of the input method: one for every part of it that shows it, as whether Wine
 * can use the input method changes with the one chosen in the Input tab.
 */
export function inputFor(adapter: Adapter): Input {
  let input = inputs.get(adapter)
  if (!input) {
    input = createInput(adapter)
    inputs.set(adapter, input)
  }
  return input
}

export function createInput(adapter: Adapter): Input {
  const state = reactive<InputState>({
    found: undefined,
    foundServer: undefined,
    method: undefined,
    xim: undefined,
    style: undefined,
    styleDefault: undefined,
    loading: false,
    failure: null,
  })
  function forget(): void {
    state.found = undefined
    state.foundServer = undefined
    state.method = undefined
    state.xim = undefined
    state.style = undefined
    state.styleDefault = undefined
  }
  return {
    state,
    async load() {
      state.loading = true
      state.failure = null
      try {
        const { exitCode, error } = await runCommand(adapter, ['input'], (record) => {
          if (record.kind !== 'input') return
          state.found = get(record, 'found')
          state.foundServer = get(record, 'found.server')
          state.method = get(record, 'method')
          state.xim = get(record, 'xim')
          state.style = get(record, 'style')
          state.styleDefault = get(record, 'style.default')
        })
        if (error || exitCode !== 0) {
          state.failure = { error, exitCode }
          forget()
        }
      } catch {
        state.failure = { error: null, exitCode: null }
        forget()
      }
      state.loading = false
    },
  }
}
