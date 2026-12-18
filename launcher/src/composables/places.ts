import { reactive } from 'vue'
import type { Adapter } from '../adapter/types'
import { get } from '../adapter/records'
import { runCommand } from './ya-line'
import type { Failure } from './flow'

/** The places `ya-line paths` reports, in the order the window lists them. */
export const PLACES = ['config', 'data', 'cache', 'logs'] as const
export type PlaceName = (typeof PLACES)[number]

/**
 * One place as `ya-line paths` reported it. `state` is `measuring` until its size is known, then
 * `measured` (with `size` in bytes), `absent` when nothing is there yet, or `unknown` when it could
 * not be measured. Before its first record a place has no path and is still being measured.
 */
export interface Place {
  path: string | undefined
  state: 'measuring' | 'measured' | 'absent' | 'unknown'
  size: number | undefined
}

export interface PlacesState {
  places: Record<PlaceName, Place>
  /** `ya-line paths` has ended: a place without a path will not get one now. */
  done: boolean
  /** Why `ya-line paths` failed; null when it did not. */
  failure: Omit<Failure, 'activity'> | null
}

const STATES = ['measuring', 'measured', 'absent', 'unknown'] as const

function isPlace(name: string | undefined): name is PlaceName {
  return (PLACES as readonly string[]).includes(name ?? '')
}

export function createPlaces(adapter: Adapter): { state: PlacesState; load(): Promise<void> } {
  const fresh = (): Record<PlaceName, Place> =>
    Object.fromEntries(
      PLACES.map((name) => [name, { path: undefined, state: 'measuring', size: undefined }]),
    ) as Record<PlaceName, Place>
  const state = reactive<PlacesState>({ places: fresh(), done: false, failure: null })

  return {
    state,
    async load() {
      state.places = fresh()
      state.done = false
      state.failure = null
      try {
        const { exitCode, error } = await runCommand(adapter, ['paths'], (record) => {
          const name = get(record, 'name')
          if (record.kind !== 'place' || !isPlace(name)) return
          const reported = get(record, 'state')
          const sizeText = get(record, 'size')
          const size = sizeText === undefined || sizeText === '' ? NaN : Number(sizeText)
          let known: Place['state'] = (STATES as readonly string[]).includes(reported ?? '')
            ? (reported as Place['state'])
            : 'unknown'
          // A size that is not a number is not shown as zero.
          if (known === 'measured' && !Number.isFinite(size)) known = 'unknown'
          state.places[name] = {
            path: get(record, 'path'),
            state: known,
            size: known === 'measured' ? size : undefined,
          }
        })
        if (error || exitCode !== 0) state.failure = { error, exitCode }
      } catch {
        state.failure = { error: null, exitCode: null }
      }
      // A place still measuring when the command has ended will not be measured now.
      for (const name of PLACES) {
        if (state.places[name].state === 'measuring') state.places[name].state = 'unknown'
      }
      state.done = true
    },
  }
}
