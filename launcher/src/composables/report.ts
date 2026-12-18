import { reactive } from 'vue'
import type { Adapter, SaveLabels } from '../adapter/types'
import { runCommand } from './ya-line'
import type { Failure } from './flow'

/** What the Diagnostic report has done last, after it was built. */
export type ReportDone = 'copied' | 'saved' | 'cancelled'

export interface ReportState {
  /** The report as `ya-line report` printed it, line by line; null until one is built. */
  text: string | null
  /** True while `ya-line report` runs. */
  building: boolean
  /** Why the last build failed; null when it did not. */
  failure: Omit<Failure, 'activity'> | null
  /** What the last Copy or Save did; null before either, and while one runs. */
  done: ReportDone | null
  /** Which of Copy and Save failed last; null when neither did. */
  actionFailed: 'copy' | 'save' | null
  /** Why, in the desktop's few words; '' when it did not say. */
  actionReason: string
  /** True while `ya-line logs --open` runs. */
  opening: boolean
  /** Why the logs' folder could not be opened; null when it could. */
  openFailure: Omit<Failure, 'activity'> | null
}

export interface Report {
  readonly state: ReportState
  /** Builds the report anew with `ya-line report`. */
  build(): Promise<void>
  /** Puts the report shown on the clipboard. */
  copy(): Promise<void>
  /** Saves the report shown where the user chooses. */
  save(labels: SaveLabels): Promise<void>
  /** Opens the folder of the logs with the desktop's file manager (`ya-line logs --open`). */
  openLogs(): Promise<void>
}

const reports = new WeakMap<Adapter, Report>()

/** What a failure of the desktop says, as text. */
function reasonOf(error: unknown): string {
  if (error instanceof Error) return error.message
  return typeof error === 'string' ? error : ''
}

/**
 * The window's Diagnostic report of `adapter`: one for the window's life, so that a report built
 * stays shown when the Settings are closed and opened again.
 */
export function reportFor(adapter: Adapter): Report {
  let report = reports.get(adapter)
  if (!report) {
    report = createReport(adapter)
    reports.set(adapter, report)
  }
  return report
}

/**
 * The Diagnostic report (`docs/report.md`): the text `ya-line report` prints, which the user reads
 * before anything else can be done with it, then copies or saves, exactly as shown.
 */
export function createReport(adapter: Adapter): Report {
  const state = reactive<ReportState>({
    text: null,
    building: false,
    failure: null,
    done: null,
    actionFailed: null,
    actionReason: '',
    opening: false,
    openFailure: null,
  })

  return {
    state,
    async build() {
      state.building = true
      state.failure = null
      state.done = null
      state.actionFailed = null
      state.actionReason = ''
      const lines: string[] = []
      try {
        const { exitCode, error } = await runCommand(
          adapter,
          ['report'],
          () => {},
          (text) => lines.push(text),
        )
        if (error || exitCode !== 0) {
          state.failure = { error, exitCode }
        } else {
          state.text = lines.join('\n')
        }
      } catch {
        state.failure = { error: null, exitCode: null }
      }
      state.building = false
    },
    async copy() {
      if (state.text === null || state.building) return
      state.done = null
      state.actionFailed = null
      state.actionReason = ''
      try {
        await adapter.copyText(state.text)
        state.done = 'copied'
      } catch (e) {
        state.actionFailed = 'copy'
        state.actionReason = reasonOf(e)
      }
    },
    async save(labels) {
      if (state.text === null || state.building) return
      state.done = null
      state.actionFailed = null
      state.actionReason = ''
      try {
        state.done = (await adapter.saveText(state.text, labels)) ? 'saved' : 'cancelled'
      } catch (e) {
        state.actionFailed = 'save'
        state.actionReason = reasonOf(e)
      }
    },
    async openLogs() {
      state.opening = true
      state.openFailure = null
      try {
        const { exitCode, error } = await runCommand(adapter, ['logs', '--open'])
        if (error || exitCode !== 0) state.openFailure = { error, exitCode }
      } catch {
        state.openFailure = { error: null, exitCode: null }
      }
      state.opening = false
    },
  }
}
