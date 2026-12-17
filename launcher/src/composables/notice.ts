import { reactive } from 'vue'
import type { Adapter } from '../adapter/types'
import { get, type YalError } from '../adapter/records'
import { runCommand } from './yal'

/** The code of a failure to open the terms, as yal reports it. */
const OPEN_FAILED = 'notice/open-failed'

/** The languages the terms of use open in, as `yal notice --open-terms` takes them. */
export const TERMS_LANGUAGES = ['en', 'ja', 'zh-TW'] as const

/**
 * Whether the notice is acknowledged, as the window's actions need it: `checking` until a status
 * record has said.
 */
export type NoticeAnswer = 'yes' | 'no' | 'checking'

/**
 * The answer `status` gives (its `notice` key), or `yes` while an acknowledgement yal confirmed
 * stands. `unknown`, as when the settings cannot be read, holds nothing back: an install then
 * fails with what is wrong with them.
 */
export function answerOf(status: Record<string, string>, confirmed: boolean): NoticeAnswer {
  if (confirmed) return 'yes'
  const said = status.notice
  if (said === 'no') return 'no'
  if (said === 'yes' || said === 'unknown') return 'yes'
  return 'checking'
}

export interface NoticeState {
  /**
   * Whether yal has confirmed an acknowledgement since the status last changed its word on the
   * notice: it stands for the status until the status says so too, a moment later.
   */
  confirmed: boolean
  /** True while the acknowledgement is being recorded. */
  acknowledging: boolean
  /** Whether recording it failed last, and the error yal reported then, if any. */
  failed: boolean
  failure: YalError | null
  /** Why the terms could not be opened last, with their address; null when they could. */
  openFailure: YalError | null
}

export interface Notice {
  readonly state: NoticeState
  /** Records the acknowledgement (`yal notice --acknowledge`). */
  acknowledge(): Promise<void>
  /** The status has a word of its own on the notice now, which stands from here on. */
  settle(): void
  /** Opens the terms of use in `language` with the desktop's web browser, through yal. */
  openTerms(language: string): Promise<void>
}

const notices = new WeakMap<Adapter, Notice>()

/** The first-run notice of `adapter`'s yal: one for the window's life, the main view's and About's. */
export function noticeFor(adapter: Adapter): Notice {
  let notice = notices.get(adapter)
  if (!notice) {
    notice = createNotice(adapter)
    notices.set(adapter, notice)
  }
  return notice
}

/**
 * The first-run notice (`docs/notice.md`): what yal is, shown until the user acknowledges it
 * once. yal keeps the acknowledgement in the settings and every status record says whether it is
 * there, so the window follows the status, never a memory of its own: a Wipe that removes the
 * settings, from the window or from a shell, brings the notice back.
 */
export function createNotice(adapter: Adapter): Notice {
  const state = reactive<NoticeState>({
    confirmed: false,
    acknowledging: false,
    failed: false,
    failure: null,
    openFailure: null,
  })

  return {
    state,
    async acknowledge() {
      state.acknowledging = true
      state.failed = false
      state.failure = null
      let said = false
      try {
        const result = await runCommand(adapter, ['notice', '--acknowledge'], (record) => {
          if (record.kind === 'notice') said = get(record, 'acknowledged') === 'yes'
        })
        state.confirmed = result.exitCode === 0 && said
        state.failed = !state.confirmed
        state.failure = result.error
      } catch {
        state.failed = true
      } finally {
        state.acknowledging = false
      }
    },
    settle() {
      state.confirmed = false
    },
    async openTerms(language) {
      const known = (TERMS_LANGUAGES as readonly string[]).includes(language) ? language : 'en'
      state.openFailure = null
      let failure: YalError | null = null
      try {
        const result = await runCommand(adapter, ['notice', '--open-terms', known])
        if (result.exitCode !== 0) failure = result.error ?? { code: OPEN_FAILED, message: '' }
      } catch {
        failure = { code: OPEN_FAILED, message: '' }
      }
      state.openFailure = failure
    },
  }
}
