import { reactive } from 'vue'
import type { Adapter } from '../adapter/types'
import { get, type YaLineRecord } from '../adapter/records'
import { runCommand } from './ya-line'
import type { Failure, ProgressView } from './flow'

/**
 * Updates of ya-line itself as `ya-line update` reports them (`docs/update.md`): where and whether
 * ya-line looks for a newer release, what the last look found, and what an update would download
 * and replace here; a look the user asks for (`ya-line update check`); an update
 * (`ya-line update install`), with its progress; the page of the newest release
 * (`ya-line update open-page`); and, once an update is in place, the window of the new version
 * (`ya-line update relaunch`), after which this window closes.
 */
export interface UpdateState {
  /** True while `ya-line update` runs. */
  loading: boolean
  /**
   * Whether ya-line looks by itself: `on`, `off`, `unavailable` (this build names no release page)
   * or `unknown`; undefined until ya-line has said.
   */
  check: string | undefined
  /** The version of the newest release the last look found; undefined when none. */
  newest: string | undefined
  /** Whether that release is newer than this ya-line: `yes`, `no`, or undefined. */
  newer: string | undefined
  /** The size in bytes of the AppImage an update would download; undefined when unknown. */
  size: number | undefined
  /**
   * Whether an update can replace the AppImage this ya-line runs from: `yes`, or why not
   * (`not-an-appimage`, `unwritable`); undefined until ya-line has said.
   */
  replaceable: string | undefined
  /** True while a look the user asked for runs. */
  checking: boolean
  /** What the last look the user asked for came to: `received`, or undefined when it failed. */
  outcome: string | undefined
  /** True while an update runs. */
  installing: boolean
  /** The progress of the update's step under way. */
  progress: ProgressView | null
  /** The version an update put in place while this window ran; undefined before. */
  installed: string | undefined
  /** True while the release's page is being opened. */
  opening: boolean
  /** True while the window of the new version is being opened. */
  relaunching: boolean
  /** Why the last command failed; null when it did not. */
  failure: Omit<Failure, 'activity'> | null
}

export interface Update {
  readonly state: UpdateState
  /** Reads where and whether ya-line looks, and what an update would do here. */
  load(): Promise<void>
  /** Looks for a newer release now. */
  check(): Promise<void>
  /** Downloads the newer release's AppImage and puts it in place. */
  install(): Promise<void>
  /** Opens the newest release's page in the web browser. */
  openPage(): Promise<void>
  /** Opens the window of the new version, then closes this one. */
  relaunch(): Promise<void>
}

const kept = new WeakMap<Adapter, Update>()

/**
 * The window's update of `adapter`, which the notice in the main view shows: one for the window's
 * life, so that an update goes on, and is shown, when the guide took the main view's place
 * meanwhile. Check now in the settings has a state of its own, as what it comes to is said there.
 */
export function updateFor(adapter: Adapter): Update {
  let update = kept.get(adapter)
  if (!update) {
    update = createUpdate(adapter)
    kept.set(adapter, update)
  }
  return update
}

export function createUpdate(adapter: Adapter): Update {
  const state = reactive<UpdateState>({
    loading: true,
    check: undefined,
    newest: undefined,
    newer: undefined,
    size: undefined,
    replaceable: undefined,
    checking: false,
    outcome: undefined,
    installing: false,
    progress: null,
    installed: undefined,
    opening: false,
    relaunching: false,
    failure: null,
  })

  /** Takes what an `update` record says of the release page and the newest release. */
  const take = (record: YaLineRecord): void => {
    const check = get(record, 'check')
    if (check !== undefined) state.check = check
    if (get(record, 'newest') !== undefined) state.newest = get(record, 'newest') || undefined
    if (get(record, 'newer') !== undefined) state.newer = get(record, 'newer') || undefined
    const size = Number(get(record, 'size'))
    if (get(record, 'size') !== undefined) state.size = size > 0 ? size : undefined
    const replaceable = get(record, 'replaceable')
    if (replaceable !== undefined) state.replaceable = replaceable
  }

  /**
   * Runs one command, taking its `update` records and its progress; gives the last `update`
   * record, or null.
   */
  const run = async (args: string[]): Promise<YaLineRecord | null> => {
    let last: YaLineRecord | null = null
    try {
      const { exitCode, error } = await runCommand(adapter, args, (record) => {
        if (record.kind === 'update') {
          take(record)
          last = record
        } else if (record.kind === 'progress') {
          const done = Number(get(record, 'done'))
          const total = Number(get(record, 'total'))
          state.progress = {
            step: get(record, 'step') ?? '',
            ...(Number.isFinite(done) && get(record, 'done') !== undefined ? { done } : {}),
            ...(total > 0 ? { total } : {}),
          }
        }
      })
      state.failure = error || exitCode !== 0 ? { error, exitCode } : null
    } catch {
      // ya-line itself could not be run.
      state.failure = { error: null, exitCode: null }
    }
    state.progress = null
    return last
  }

  return {
    state,
    async load() {
      state.loading = true
      await run(['update'])
      state.loading = false
    },
    async check() {
      state.checking = true
      state.outcome = undefined
      const record = await run(['update', 'check'])
      state.outcome = !state.failure && record ? get(record, 'outcome') : undefined
      state.checking = false
    },
    async install() {
      state.installing = true
      const record = await run(['update', 'install'])
      const installed = record ? get(record, 'installed') : undefined
      if (!state.failure && installed) state.installed = installed
      state.installing = false
    },
    async openPage() {
      state.opening = true
      await run(['update', 'open-page'])
      state.opening = false
    },
    async relaunch() {
      state.relaunching = true
      await run(['update', 'relaunch'])
      if (!state.failure) {
        try {
          await adapter.quit()
        } catch {
          // The new window is open; this one stays until the user closes it.
        }
      }
      state.relaunching = false
    },
  }
}
