import { reactive, ref } from 'vue'
import type { Adapter } from '../adapter/types'
import { get } from '../adapter/records'
import { runCommand } from './ya-line'
import type { Failure } from './flow'
import { awaitsRestart, noteChangeAwaitingRestart } from './setting'

/** One Shared folder as `ya-line folders` reports it (`docs/folders.md`). */
export interface SharedFolder {
  /** A personal folder's id, `downloads`, or `drive`. */
  kind: string
  /** A drive's letter, `d`. */
  letter: string | undefined
  /** Whether the settings share it; a drive always is. */
  shared: boolean
  /** The Host's folder; empty for a personal folder the Host's settings do not locate. */
  host: string
  /** Whether the Host's folder is there. */
  exists: boolean
  /** Whether the Host's folder gave an answer; one that gave none counts as not there. */
  answers: boolean
  /** Why ya-line does not share a Host folder that is there: `root`, `prefix`, or empty. */
  refused: string
  /** What the Prefix has for it now: `link`, `folder`, `other-link` or `missing`. */
  prefix: string
  /** The folders a personal folder's former contents were set aside in, by name. */
  kept: string[]
}

export interface FoldersState {
  /**
   * The Shared folders ya-line reported last, here or to another part of the window that shows
   * them, as the guide's page behind the settings does; undefined until ya-line has reported them
   * here, and after a report that failed here.
   */
  readonly folders: SharedFolder[] | undefined
  /** True while `ya-line folders` runs. */
  loading: boolean
  /** True while a change is being written. */
  saving: boolean
  /** Why the last report or change failed; null when it did not. */
  failure: Omit<Failure, 'activity'> | null
  /** A change was made while the application ran, which it sees once it restarts. */
  readonly restart: boolean
}

/** The key under which a change of the Shared folders waits for a restart. */
const RESTART_KEY = 'folders'

export interface Folders {
  readonly state: FoldersState
  load(): Promise<void>
  /** Shares a personal folder, or stops sharing it. */
  share(kind: string, shared: boolean): Promise<boolean>
  /** Shares another folder as a drive, under the letter ya-line picks. */
  addDrive(path: string): Promise<boolean>
  /** Stops sharing the folder of a drive. */
  removeDrive(letter: string): Promise<boolean>
}

const kept = new WeakMap<Adapter, { folders: SharedFolder[] }>()

/** The report ya-line made last: the window's, for every part of it that shows the folders. */
function reportOf(adapter: Adapter): { folders: SharedFolder[] } {
  let report = kept.get(adapter)
  if (!report) {
    report = reactive<{ folders: SharedFolder[] }>({ folders: [] })
    kept.set(adapter, report)
  }
  return report
}

export function createFolders(adapter: Adapter): Folders {
  const report = reportOf(adapter)
  const reported = ref(false)
  const state = reactive<FoldersState>({
    get folders() {
      return reported.value ? report.folders : undefined
    },
    // Loading from the start, so that no empty frame shows before the first report.
    loading: true,
    saving: false,
    failure: null,
    get restart() {
      return awaitsRestart(RESTART_KEY)
    },
  })

  async function load(): Promise<void> {
    state.loading = true
    state.failure = null
    const folders: SharedFolder[] = []
    try {
      const { exitCode, error } = await runCommand(adapter, ['folders'], (record) => {
        if (record.kind !== 'folder') return
        folders.push({
          kind: get(record, 'kind') ?? '',
          letter: get(record, 'letter'),
          shared: get(record, 'shared') === 'yes',
          host: get(record, 'host') ?? '',
          exists: get(record, 'exists') === 'yes',
          answers: get(record, 'answers') !== 'no',
          refused: get(record, 'refused') ?? '',
          prefix: get(record, 'prefix') ?? '',
          kept: (get(record, 'kept') ?? '').split(', ').filter((name) => name !== ''),
        })
      })
      reported.value = !error && exitCode === 0
      if (reported.value) report.folders = folders
      else state.failure = { error, exitCode }
    } catch {
      state.failure = { error: null, exitCode: null }
      reported.value = false
    }
    state.loading = false
  }

  /** Runs a command that changes the settings; on success notes the change and asks ya-line for the
   * folders again. */
  async function config(args: string[]): Promise<boolean> {
    state.saving = true
    state.failure = null
    let ok = false
    try {
      const { exitCode, error } = await runCommand(adapter, args, () => {})
      ok = !error && exitCode === 0
      if (!ok) state.failure = { error, exitCode }
    } catch {
      state.failure = { error: null, exitCode: null }
    }
    state.saving = false
    if (ok) {
      noteChangeAwaitingRestart(RESTART_KEY)
      await load()
    }
    return ok
  }

  return {
    state,
    load,
    share: (kind, shared) => config(['config', 'set', `folders.${kind}`, String(shared)]),
    // ya-line picks the letter: the first that no setting and no drive of the Prefix takes.
    addDrive: (path) => config(['folders', 'share', path]),
    removeDrive: (letter) => config(['config', 'unset', `folders.drive.${letter}`]),
  }
}
