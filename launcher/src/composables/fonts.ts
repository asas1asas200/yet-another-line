import { reactive } from 'vue'
import type { Adapter } from '../adapter/types'
import { get, type YaLineRecord } from '../adapter/records'
import { runCommand } from './ya-line'
import type { Failure, ProgressView } from './flow'
import { noteChangeAwaitingRestart } from './setting'

/**
 * The fonts as `ya-line fonts` reports them (`docs/fonts.md`): for each language the application
 * shows, for emoji in one colour and for emoji in colour, whether a font covers it and which one
 * stands in for Windows' fonts, and the open-licence fonts ya-line offers to download into the
 * Environment.
 */
export interface LanguageFont {
  /** The language's tag (`zh-tw`, `zh-cn`, `ja`, `ko`, `th`), `emoji`, or `emoji-colour`. */
  language: string
  /**
   * `yes`, `no`, or `unknown` when fontconfig gave nothing; for `emoji-colour`, `unavailable` when
   * the selected Runtime cannot draw emoji in colour.
   */
  covered: string
  /** The family that stands in, when one covers it. */
  family: string | undefined
  /** The offer that covers it. */
  offer: string | undefined
}

export interface FontOffer {
  id: string
  name: string
  /** Its size in bytes; undefined when the record carried no number. */
  size: number | undefined
  licence: string
  /** The credit its licence asks for, with what ya-line changes; empty when it asks for none. */
  attribution: string
  /** Whether it is in the Environment already. */
  downloaded: boolean
}

export interface FontsState {
  /** The languages, in ya-line's order; empty until ya-line has reported them. */
  languages: LanguageFont[]
  /** Emoji in one colour; undefined until ya-line has reported it. */
  emoji: LanguageFont | undefined
  /** Emoji in colour; undefined until ya-line has reported it. */
  emojiColour: LanguageFont | undefined
  offers: FontOffer[]
  /** True while `ya-line fonts` runs. */
  loading: boolean
  /** Why `ya-line fonts` failed; null when it did not. */
  failure: Omit<Failure, 'activity'> | null
  /** The offer being downloaded now, if any. */
  downloading: string | null
  /** The download's progress, once it has reported any. */
  progress: ProgressView | null
  /** The offer whose download failed last, with why. */
  downloadFailure: { offer: string; failure: Omit<Failure, 'activity'> } | null
}

/**
 * The offers for what no font covers, languages and emoji, each once, in the order the languages
 * come, with the tags of what each would cover: what the Display tab offers, and what installing
 * downloads while `fonts.download` is on (`docs/fonts.md`).
 */
export function neededOffers(state: FontsState): { offer: FontOffer; covers: string[] }[] {
  const byId = new Map(state.offers.map((offer) => [offer.id, offer]))
  const wanted = new Map<string, { offer: FontOffer; covers: string[] }>()
  const rows = [
    ...state.languages,
    ...(state.emoji ? [state.emoji] : []),
    ...(state.emojiColour ? [state.emojiColour] : []),
  ]
  for (const font of rows) {
    if (font.covered !== 'no' || font.offer === undefined) continue
    const offer = byId.get(font.offer)
    if (offer === undefined) continue
    const entry = wanted.get(offer.id) ?? { offer, covers: [] }
    entry.covers.push(font.language)
    wanted.set(offer.id, entry)
  }
  return [...wanted.values()]
}

/** The key under which a downloaded offer waits for the application to restart. */
export function restartKey(offer: string): string {
  return `fonts.${offer}`
}

function languageOf(record: YaLineRecord): LanguageFont {
  return {
    language: get(record, 'language') ?? '',
    covered: get(record, 'covered') ?? 'unknown',
    family: get(record, 'family'),
    offer: get(record, 'offer'),
  }
}

function offerOf(record: YaLineRecord): FontOffer {
  const size = Number(get(record, 'size') ?? '')
  return {
    id: get(record, 'id') ?? '',
    name: get(record, 'name') ?? '',
    size: Number.isFinite(size) && size > 0 ? size : undefined,
    licence: get(record, 'licence') ?? '',
    attribution: get(record, 'attribution') ?? '',
    downloaded: get(record, 'downloaded') === 'yes',
  }
}

export interface Fonts {
  readonly state: FontsState
  /**
   * Asks ya-line again; while a download runs, once it has ended, as one that went well ends with
   * the same report.
   */
  load(): Promise<void>
  /** Downloads an offer into the Environment; resolves to whether it was downloaded. */
  download(offer: string): Promise<boolean>
}

const kept = new WeakMap<Adapter, Fonts>()

/**
 * The window's fonts of `adapter`: one for the window's life, so that a download goes on, and is
 * shown, when the Settings or the guide's page are closed and opened again.
 */
export function fontsFor(adapter: Adapter): Fonts {
  let fonts = kept.get(adapter)
  if (!fonts) {
    fonts = createFonts(adapter)
    kept.set(adapter, fonts)
  }
  return fonts
}

export function createFonts(adapter: Adapter): Fonts {
  const state = reactive<FontsState>({
    languages: [],
    emoji: undefined,
    emojiColour: undefined,
    offers: [],
    loading: false,
    failure: null,
    downloading: null,
    progress: null,
    downloadFailure: null,
  })

  /** Takes in the `font` and `font-offer` records of one report, replacing the last. */
  function collector(): { take(record: YaLineRecord): void; done(): void } {
    const languages: LanguageFont[] = []
    const offers: FontOffer[] = []
    let emoji: LanguageFont | undefined
    let emojiColour: LanguageFont | undefined
    return {
      take(record) {
        if (record.kind === 'font') {
          const font = languageOf(record)
          if (font.language === 'emoji') emoji = font
          else if (font.language === 'emoji-colour') emojiColour = font
          else languages.push(font)
        } else if (record.kind === 'font-offer') {
          offers.push(offerOf(record))
        }
      },
      done() {
        state.languages = languages
        state.emoji = emoji
        state.emojiColour = emojiColour
        state.offers = offers
      },
    }
  }

  function forget(): void {
    state.languages = []
    state.emoji = undefined
    state.emojiColour = undefined
    state.offers = []
  }

  /** Whether a load was asked for while a download ran. */
  let asked = false

  async function load(): Promise<void> {
    if (state.downloading) {
      asked = true
      return
    }
    state.loading = true
    state.failure = null
    const report = collector()
    try {
      const { exitCode, error } = await runCommand(adapter, ['fonts'], report.take)
      if (error || exitCode !== 0) {
        state.failure = { error, exitCode }
        forget()
      } else {
        report.done()
      }
    } catch {
      state.failure = { error: null, exitCode: null }
      forget()
    }
    state.loading = false
  }

  return {
    state,
    load,
    async download(offer) {
      state.downloading = offer
      state.progress = null
      state.downloadFailure = null
      asked = false
      const report = collector()
      let downloaded = false
      try {
        const { exitCode, error } = await runCommand(
          adapter,
          ['fonts', 'download', offer],
          (record) => {
            if (record.kind === 'progress') {
              const done = Number(get(record, 'done'))
              const total = Number(get(record, 'total'))
              state.progress = {
                step: get(record, 'step') ?? 'download',
                done: Number.isFinite(done) ? done : undefined,
                total: Number.isFinite(total) && total > 0 ? total : undefined,
              }
            } else if (record.kind === 'font-downloaded') {
              downloaded = true
            } else {
              report.take(record)
            }
          },
        )
        if (error || exitCode !== 0 || !downloaded) {
          state.downloadFailure = { offer, failure: { error, exitCode } }
        } else {
          report.done()
          noteChangeAwaitingRestart(restartKey(offer))
        }
      } catch {
        state.downloadFailure = { offer, failure: { error: null, exitCode: null } }
      }
      state.downloading = null
      state.progress = null
      const failed = state.downloadFailure !== null
      // No report ended it, and the fonts may be others by now: a load waited for it, or the font
      // came all the same.
      if (failed && (asked || downloaded)) await load()
      return !failed
    },
  }
}
