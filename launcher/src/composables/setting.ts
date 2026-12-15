import { reactive } from 'vue'
import type { Adapter } from '../adapter/types'
import { get, type YalRecord } from '../adapter/records'
import { runCommand } from './yal'
import type { Failure } from './flow'

/**
 * One setting as the settings dialog shows it: read with `yal config get`, changed with
 * `yal config set`, and nothing else. The value is what yal last reported; a change that yal
 * refused leaves it as it was and keeps the failure beside the control.
 */
export interface SettingState {
  /** The value yal reported; undefined until it has. */
  value: string | undefined
  /** True while the value is being read. */
  loading: boolean
  /** True while a change is being written. */
  saving: boolean
  /** Why the last read or change failed; null when it did not. */
  failure: Omit<Failure, 'activity'> | null
  /** A change was written that reaches a running application only after it restarts. */
  restart: boolean
}

export interface Setting {
  readonly state: SettingState
  /** Reads the value again. */
  load(): Promise<void>
  /** Writes a new value; resolves to true when yal took it. */
  change(value: string): Promise<boolean>
}

/** The `config` record of `key` among a command's records, if it reported one. */
function entryOf(records: YalRecord[], key: string): YalRecord | undefined {
  return records.filter((r) => r.kind === 'config' && get(r, 'key') === key).at(-1)
}

/** Runs a `config` command and returns its record for `key`, or why it failed. */
async function config(
  adapter: Adapter,
  args: string[],
  key: string,
): Promise<{ entry?: YalRecord; failure: SettingState['failure'] }> {
  const records: YalRecord[] = []
  try {
    const { exitCode, error } = await runCommand(adapter, args, (r) => records.push(r))
    const entry = entryOf(records, key)
    if (error || exitCode !== 0 || !entry) return { failure: { error, exitCode } }
    return { entry, failure: null }
  } catch {
    // yal itself could not be run.
    return { failure: { error: null, exitCode: null } }
  }
}

export function createSetting(adapter: Adapter, key: string): Setting {
  const state = reactive<SettingState>({
    value: undefined,
    loading: true,
    saving: false,
    failure: null,
    restart: false,
  })

  return {
    state,
    async load() {
      state.loading = true
      const { entry, failure } = await config(adapter, ['config', 'get', key], key)
      state.loading = false
      state.failure = failure
      if (entry) state.value = get(entry, 'value')
    },
    async change(value: string) {
      state.saving = true
      state.failure = null
      const { entry, failure } = await config(adapter, ['config', 'set', key, value], key)
      state.saving = false
      if (!entry) {
        state.failure = failure
        return false
      }
      state.value = get(entry, 'value')
      if (get(entry, 'restart') === 'yes') state.restart = true
      return true
    },
  }
}
