import { reactive } from 'vue'
import type { Adapter } from '../adapter/types'
import { get, type YalRecord } from '../adapter/records'
import { runCommand } from './yal'
import type { Failure } from './flow'

/**
 * The Compatibility list as `yal compatibility` reports it, and a fetch the user asks for with
 * `yal compatibility fetch`, which reports the same record once it has ended.
 */
export interface CompatibilityState {
  /** True while `yal compatibility` runs. */
  loading: boolean
  /**
   * Whether yal fetches the list: `on`, `off` (the setting is off), `unavailable` (this build
   * names no address), `unknown`; undefined until yal has said.
   */
  fetch: string | undefined
  /** When the list in use was published, as yal wrote it (UTC); undefined until yal has said. */
  published: string | undefined
  /** True while a fetch the user asked for runs. */
  checking: boolean
  /** What the last fetch the user asked for came to: `updated`, `not-newer` or `unusable`. */
  outcome: string | undefined
  /** Why `yal compatibility` or the last fetch failed; null when neither did. */
  failure: Omit<Failure, 'activity'> | null
}

export interface Compatibility {
  readonly state: CompatibilityState
  /** Reads the list in use and whether yal fetches it. */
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
  const read = async (args: string[]): Promise<YalRecord | null> => {
    const records: YalRecord[] = []
    let found: YalRecord | null = null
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
      // yal itself could not be run.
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
