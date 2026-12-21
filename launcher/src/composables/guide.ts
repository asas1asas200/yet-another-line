import { reactive } from 'vue'
import type { Adapter } from '../adapter/types'
import type { Failure } from './flow'
import { createSetting } from './setting'

/** The guide's pages, in their order; `guide.step` names them (`docs/launcher.md`). */
export const PAGES = [
  'welcome',
  'computer',
  'languages',
  'typing',
  'display',
  'folders',
  'login',
  'install',
  'finish',
] as const

export type Page = (typeof PAGES)[number]

/** What `guide.step` says once the guide has ended, or the application was installed another way. */
export const DONE = 'done'

/** The setting that keeps the guide's place. */
export const STEP_SETTING = 'guide.step'

/**
 * `first`: the guide of an installation, shown in place of the main view until it ends, its place
 * kept in ya-line's settings. `again`: the guide run again from the settings, a detour of the
 * user's own that keeps nothing and may be left.
 */
export type GuideMode = 'first' | 'again'

export interface GuideState {
  /** Whether the guide shows in place of the main view. */
  shown: boolean
  mode: GuideMode
  /** The page shown. */
  page: Page
  /**
   * Whether the window knows whether the guide shows: once `guide.step` was read and a status
   * record said the application's state. Until then the window shows that it is loading.
   */
  decided: boolean
  /** Why keeping the place failed last; the guide goes on without being able to resume. */
  failure: Omit<Failure, 'activity'> | null
}

export interface Guide {
  readonly state: GuideState
  /**
   * Reads `guide.step` again, for `decide` to decide anew: where it is read again before it has
   * answered, from the last answer alone.
   */
  load(): Promise<void>
  /**
   * Decides, once after each `load`, from `guide.step` and the status, whether the guide shows and
   * on which page: while the application is not installed, on the page it was left on; on Done
   * when an installation the guide started ended while the window was closed. An installation
   * made another way ends the guide's work: `done` is kept, so that a Wipe that keeps the settings
   * offers the main view's Install. A guide run again stays where it is.
   */
  decide(status: Record<string, string>): void
  /** Shows `page`; in an installation's guide, keeps it as the place. */
  go(page: Page): Promise<void>
  next(): Promise<void>
  back(): Promise<void>
  /** Runs the guide again from its first page, from the settings. */
  again(): void
  /** Leaves a guide run again, for the main view. */
  leave(): void
  /** Ends the guide: in an installation's guide `done` is kept; then the main view. */
  finish(): Promise<void>
}

export function isPage(value: string | null | undefined): value is Page {
  return (PAGES as readonly string[]).includes(value ?? '')
}

/** The page after `page`, or `page` itself on the last. */
export function after(page: Page): Page {
  return PAGES[Math.min(PAGES.indexOf(page) + 1, PAGES.length - 1)]
}

/** The page before `page`, or `page` itself on the first. */
export function before(page: Page): Page {
  return PAGES[Math.max(PAGES.indexOf(page) - 1, 0)]
}

/**
 * Where the guide shows, from what `guide.step` says and the application's state: a page, or null
 * for the main view; `done` when the window is to keep that the guide's work is done.
 */
export function placeOf(step: string | undefined, state: string): Page | null | typeof DONE {
  if (!isPage(step)) return null
  if (state === 'not-installed' || state === 'provisioning') {
    // Done waits for an installation: one that was removed since starts the Installing page again.
    return step === 'finish' ? 'install' : step
  }
  if (state === 'stopped' && (step === 'install' || step === 'finish')) return 'finish'
  return state === 'stopped' || state === 'running' ? DONE : null
}

const guides = new WeakMap<Adapter, Guide>()

/** The guide of `adapter`'s ya-line: one for the window's life, the window's and the settings'. */
export function guideFor(adapter: Adapter): Guide {
  let guide = guides.get(adapter)
  if (!guide) {
    guide = createGuide(adapter)
    guides.set(adapter, guide)
  }
  return guide
}

export function createGuide(adapter: Adapter): Guide {
  const step = createSetting(adapter, STEP_SETTING)
  const state = reactive<GuideState>({
    shown: false,
    mode: 'first',
    page: 'welcome',
    decided: false,
    failure: null,
  })
  let read = false
  let readings = 0

  async function keep(value: string): Promise<void> {
    if (await step.change(value)) {
      state.failure = null
    } else {
      state.failure = step.state.failure
    }
  }

  async function go(page: Page): Promise<void> {
    state.page = page
    if (state.mode === 'first') await keep(page)
  }

  return {
    state,
    async load() {
      const reading = ++readings
      read = false
      state.decided = false
      await step.load()
      if (reading === readings) read = true
    },
    decide(status) {
      if (state.decided || !read || (state.shown && state.mode === 'again')) return
      const said = status.state
      if (said === undefined || said === 'unknown') return
      state.decided = true
      const place = placeOf(step.state.value, said)
      state.shown = isPage(place)
      if (isPage(place)) {
        state.mode = 'first'
        state.page = place
      } else if (place === DONE) {
        void keep(DONE)
      }
    },
    go,
    next: () => go(after(state.page)),
    back: () => go(before(state.page)),
    again() {
      state.mode = 'again'
      state.page = 'welcome'
      state.failure = null
      state.shown = true
    },
    leave() {
      if (state.mode === 'again') state.shown = false
    },
    async finish() {
      if (state.mode === 'first') await keep(DONE)
      state.shown = false
    },
  }
}
