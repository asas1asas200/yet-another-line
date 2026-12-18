import { reactive } from 'vue'
import type { Adapter } from '../adapter/types'
import { get, type YaLineRecord } from '../adapter/records'
import { runCommand } from './ya-line'
import type { Failure } from './flow'

/**
 * The Compatibility list as `ya-line compatibility` reports it, and a fetch the user asks for with
 * `ya-line compatibility fetch`, which reports the same record once it has ended.
 */
export interface CompatibilityState {
  /** True while `ya-line compatibility` runs. */
  loading: boolean
  /**
   * Whether ya-line fetches the list: `on`, `off` (the setting is off), `unavailable` (this build
   * names no address), `unknown`; undefined until ya-line has said.
   */
  fetch: string | undefined
  /**
   * When the list in use was published, as ya-line wrote it (UTC); undefined until ya-line has
   * said.
   */
  published: string | undefined
  /** True while a fetch the user asked for runs. */
  checking: boolean
  /** What the last fetch the user asked for came to: `updated`, `not-newer` or `unusable`. */
  outcome: string | undefined
  /** Why `ya-line compatibility` or the last fetch failed; null when neither did. */
  failure: Omit<Failure, 'activity'> | null
}

export interface Compatibility {
  readonly state: CompatibilityState
  /** Reads the list in use and whether ya-line fetches it. */
  load(): Promise<void>
  /** Fetches the list now. */
  check(): Promise<void>
}

export function createCompatibility(adapter: Adapter): Compatibility {
  const state = reactive<CompatibilityState>({
    loading: true,
    fetch: undefined,
    published: undefined,
    checking: false,
    outcome: undefined,
    failure: null,
  })

  /** Runs one command and takes its `compatibility` record; gives the record, or null. */
  const read = async (args: string[]): Promise<YaLineRecord | null> => {
    const records: YaLineRecord[] = []
    let found: YaLineRecord | null = null
    try {
      const { exitCode, error } = await runCommand(adapter, args, (record) => {
        if (record.kind === 'compatibility') records.push(record)
      })
      found = records.at(-1) ?? null
      if (found) {
        state.fetch = get(found, 'fetch')
        state.published = get(found, 'published')
      }
      state.failure = error || exitCode !== 0 || !found ? { error, exitCode } : null
    } catch {
      // ya-line itself could not be run.
      state.failure = { error: null, exitCode: null }
    }
    return found
  }

  return {
    state,
    async load() {
      state.loading = true
      await read(['compatibility'])
      state.loading = false
    },
    async check() {
      state.checking = true
      state.outcome = undefined
      const record = await read(['compatibility', 'fetch'])
      // A fetch that received no list fails with its code, which `failure` holds.
      const outcome = record ? get(record, 'outcome') : undefined
      state.outcome = state.failure || outcome === 'failed' ? undefined : outcome
      state.checking = false
    },
  }
}
