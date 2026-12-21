import { reactive, ref } from 'vue'
import type { Adapter } from '../adapter/types'
import { get, type YaLineRecord } from '../adapter/records'
import { runCommand } from './ya-line'
import type { Failure } from './flow'

/**
 * One setting as the settings show it: read with `ya-line config get`, changed with
 * `ya-line config set`, and nothing else. The value is what ya-line last reported; a change that
 * ya-line refused leaves it as it was and keeps the failure beside the control.
 */
export interface SettingState {
  /**
   * The value ya-line reported last, to this control or to another of the same setting, as a page
   * of the guide behind the settings has; undefined until ya-line has answered this one.
   */
  readonly value: string | undefined
  /** True while the value is being read. */
  loading: boolean
  /** True while a change is being written. */
  saving: boolean
  /** Why the last read or change failed; null when it did not. */
  failure: Omit<Failure, 'activity'> | null
  /**
   * A change was written while the application ran, or was being started, that reaches it only once
   * it restarts. It stays true until the application has stopped or restarted, also after the
   * settings were closed and opened again.
   */
  readonly restart: boolean
}

/**
 * The settings changed while the application ran, or was being started, that reach it only once it
 * restarts: each by its key, with the number of its last change. They are kept for as long as the
 * window lives, not by one opening of the settings, and forgotten once the application is not
 * running or has restarted: its next start reads every setting anew.
 */
const awaitingRestart = reactive(new Map<string, number>())
let changes = 0
let applicationRuns = false
let applicationStarts = false

/**
 * Tells the settings what the status says of the application, on every status, and whether the
 * window is starting it: `state` is the status record's `state`. An unknown state changes nothing.
 *
 * A start reads the settings before the status says that the application runs, so that a change
 * made meanwhile is kept. What waited as the application ended goes all the same, in the middle of
 * a restart too: the start that follows reads it.
 */
export function noteApplicationState(state: string | undefined, starting: boolean): void {
  if (state === 'running') {
    applicationRuns = true
  } else if (state === 'stopped' || state === 'not-installed' || state === 'provisioning') {
    if (applicationRuns || !starting) awaitingRestart.clear()
    applicationRuns = false
  }
  applicationStarts = starting
}

/**
 * Notes that a change that reaches the application only once it restarts was made under `key`: a
 * setting, or a change outside `ya-line config`, such as a font downloaded into the Environment.
 * It is kept only while the application runs or is being started.
 */
export function noteChangeAwaitingRestart(key: string): void {
  if (applicationRuns || applicationStarts) awaitingRestart.set(key, ++changes)
}

/** How many changes were noted so far, for {@link noteApplicationRestarted}. */
export function changesSoFar(): number {
  return changes
}

/** Whether a change under `key` waits for the application to restart. */
export function awaitsRestart(key: string): boolean {
  return awaitingRestart.has(key)
}

/**
 * Whether any change waits for the application to restart, which the restart notice says, in the
 * settings and in the main view.
 */
export function anyAwaitsRestart(): boolean {
  return awaitingRestart.size > 0
}

/**
 * Forgets the changes that waited for a restart once the application has restarted: it read them
 * as it started, also when the status never said it had stopped in between. Those are the ones
 * noted `before` the restart began; it may have read a setting before one made since.
 */
export function noteApplicationRestarted(before: number): void {
  for (const [key, change] of awaitingRestart) {
    if (change <= before) awaitingRestart.delete(key)
  }
}

export interface Setting {
  readonly state: SettingState
  /** Reads the value again. */
  load(): Promise<void>
  /** Writes a new value; resolves to true when ya-line took it. */
  change(value: string): Promise<boolean>
}

/** The `config` record of `key` among a command's records, if it reported one. */
function entryOf(records: YaLineRecord[], key: string): YaLineRecord | undefined {
  return records.filter((r) => r.kind === 'config' && get(r, 'key') === key).at(-1)
}

/** Runs a `config` command and returns its record for `key`, or why it failed. */
async function config(
  adapter: Adapter,
  args: string[],
  key: string,
): Promise<{ entry?: YaLineRecord; failure: SettingState['failure'] }> {
  const records: YaLineRecord[] = []
  try {
    const { exitCode, error } = await runCommand(adapter, args, (r) => records.push(r))
    const entry = entryOf(records, key)
    if (error || exitCode !== 0 || !entry) return { failure: { error, exitCode } }
    return { entry, failure: null }
  } catch {
    // ya-line itself could not be run.
    return { failure: { error: null, exitCode: null } }
  }
}

const kept = new WeakMap<Adapter, Record<string, string | undefined>>()

/** What ya-line reported last of each setting, by key: the window's, for every control of one. */
function valuesOf(adapter: Adapter): Record<string, string | undefined> {
  let values = kept.get(adapter)
  if (!values) {
    values = reactive<Record<string, string | undefined>>({})
    kept.set(adapter, values)
  }
  return values
}

export function createSetting(adapter: Adapter, key: string): Setting {
  const values = valuesOf(adapter)
  const answered = ref(false)
  const state = reactive<SettingState>({
    get value() {
      return answered.value ? values[key] : undefined
    },
    loading: true,
    saving: false,
    failure: null,
    get restart() {
      return awaitingRestart.has(key)
    },
  })

  function take(entry: YaLineRecord): void {
    values[key] = get(entry, 'value')
    answered.value = true
  }

  return {
    state,
    async load() {
      state.loading = true
      const { entry, failure } = await config(adapter, ['config', 'get', key], key)
      state.loading = false
      state.failure = failure
      if (entry) take(entry)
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
      take(entry)
      if (get(entry, 'restart') === 'yes') noteChangeAwaitingRestart(key)
      return true
    },
  }
}
