import { describe, expect, it } from 'vitest'
import { FakeAdapter, type FakeEvent, type FakeResponse } from '../../src/adapter/fake'
import { createFonts } from '../../src/composables/fonts'

/** `ya-line fonts`, with whether a font covers emoji in colour. */
const list = (covered: string): string[] => [
  `@@font language=emoji-colour covered=${covered} offer=twemoji`,
  '@@font-offer id=twemoji name="Twemoji Mozilla" size=1400000 licence=CC-BY-4.0 downloaded=no',
]
const DOWNLOAD = 'fonts download twemoji'
/** A download that waits for the test, then says `last` and fails. */
const failing = (...last: string[]): FakeResponse => ({
  script: [
    { hold: 'download' },
    ...last.map((line): FakeEvent => ({ out: line })),
    { out: '@@error code=fonts/download-failed message="The font could not be downloaded."' },
  ],
  exitCode: 1,
})

function setup(download: FakeResponse) {
  const adapter = new FakeAdapter({
    responses: {
      fonts: [{ lines: list('no') }, { lines: list('unavailable') }],
      [DOWNLOAD]: download,
    },
  })
  const asked = () => adapter.calls.filter((args) => args.join(' ') === 'fonts').length
  return { adapter, fonts: createFonts(adapter), asked }
}

describe('the fonts after a download that failed', () => {
  it('are asked for again when another part of the window asked for them meanwhile', async () => {
    const { adapter, fonts, asked } = setup(failing())
    await fonts.load()
    const download = fonts.download('twemoji')
    // As when another Runtime is selected, which cannot draw emoji in colour.
    await fonts.load()
    expect(asked()).toBe(1)
    adapter.release('download')
    expect(await download).toBe(false)
    expect(asked()).toBe(2)
    expect(fonts.state.emojiColour?.covered).toBe('unavailable')
    expect(fonts.state.downloadFailure?.offer).toBe('twemoji')
    expect(fonts.state.loading).toBe(false)
  })

  it('are asked for again when the font came all the same', async () => {
    const { adapter, fonts, asked } = setup(failing('@@font-downloaded id=twemoji'))
    await fonts.load()
    const download = fonts.download('twemoji')
    adapter.release('download')
    expect(await download).toBe(false)
    expect(asked()).toBe(2)
  })

  it('stay as they are when nothing asked for them, so that the failure shows at once', async () => {
    const { adapter, fonts, asked } = setup(failing())
    await fonts.load()
    const download = fonts.download('twemoji')
    adapter.release('download')
    expect(await download).toBe(false)
    expect(asked()).toBe(1)
    expect(fonts.state.emojiColour?.covered).toBe('no')
    expect(fonts.state.downloadFailure?.offer).toBe('twemoji')
  })
})
