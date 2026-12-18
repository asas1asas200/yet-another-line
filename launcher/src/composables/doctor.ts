import { reactive } from 'vue'
import type { Adapter } from '../adapter/types'
import { get } from '../adapter/records'
import type { Failure } from './flow'
import { runCommand } from './ya-line'

/**
 * Doctor's checks of the Host (`docs/doctor.md`), as `ya-line doctor` reports them: one per code,
 * with the worst of its findings. The records' words are English; the window says each check in its
 * own language by its code (`doctor.<code>.name`, and the code's message and remedy). /
 */
export interface DoctorCheck {
  code: string
  /** `blocker`, `warning` or `info`. */
  severity: string
  /** `passed`, `failed`, `unknown` or `skipped`: the worst of its findings. */
  result: string
  /** The command that installs what is missing, when a failed finding names one. */
  install: string | undefined
}

export interface DoctorState {
  checks: DoctorCheck[]
  /** True while `ya-line doctor` runs. */
  loading: boolean
  /** Whether `ya-line doctor` has reported since it was asked. */
  ran: boolean
  /** Why `ya-line doctor` reported no check; null when it did. */
  failure: Omit<Failure, 'activity'> | null
}

/**
 * The checks another page of the guide shows in its own way: the fonts, the input method, the
 * scale, the Shared folders and the tray.
 */
export const ELSEWHERE = [
  'host/fonts',
  'host/input-method',
  'host/xim',
  'host/ibus-xim',
  'host/scale',
  'host/shared-folders',
  'host/tray',
] as const

/**
 * Whether the Your computer page shows `check`: a check of the Host's, but one another page shows
 * in its own way, unless it is a blocker that failed, which nothing may hide.
 */
export function shownOnComputerPage(check: DoctorCheck): boolean {
  if (!check.code.startsWith('host/')) return false
  if (check.severity === 'blocker' && check.result === 'failed') return true
  return !(ELSEWHERE as readonly string[]).includes(check.code)
}

const ORDER = ['failed', 'unknown', 'passed', 'skipped']

/** The worse of two results: failed, then unknown, then passed, then skipped. */
export function worse(a: string, b: string): string {
  const rank = (result: string) => {
    const at = ORDER.indexOf(result)
    return at < 0 ? ORDER.length : at
  }
  return rank(b) < rank(a) ? b : a
}

/** Whether a blocker among `checks` failed, which leaves nothing to install. */
export function blocked(checks: DoctorCheck[]): boolean {
  return checks.some((check) => check.severity === 'blocker' && check.result === 'failed')
}

export function createDoctor(adapter: Adapter): { state: DoctorState; load(): Promise<void> } {
  const state = reactive<DoctorState>({ checks: [], loading: false, ran: false, failure: null })
  return {
    state,
    async load() {
      state.loading = true
      state.failure = null
      const checks: DoctorCheck[] = []
      try {
        const { exitCode, error } = await runCommand(adapter, ['doctor'], (record) => {
          if (record.kind !== 'check') return
          const code = get(record, 'code') ?? ''
          const result = get(record, 'result') ?? 'unknown'
          const install = result === 'failed' ? get(record, 'install') : undefined
          const known = checks.find((check) => check.code === code)
          if (known) {
            known.result = worse(known.result, result)
            known.install ??= install
          } else {
            checks.push({ code, severity: get(record, 'severity') ?? 'info', result, install })
          }
        })
        // A failed blocker ends `ya-line doctor` with its error: the checks it reported stand.
        if (checks.length === 0) state.failure = { error, exitCode }
      } catch {
        state.failure = { error: null, exitCode: null }
      }
      state.checks = checks
      state.ran = true
      state.loading = false
    },
  }
}
