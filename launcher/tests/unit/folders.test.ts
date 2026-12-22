import { describe, expect, it } from 'vitest'
import { FakeAdapter, type FakeResponse } from '../../src/adapter/fake'
import { createFolders } from '../../src/composables/folders'

const downloads = (shared: string): FakeResponse => ({
  lines: [
    `@@folder kind=downloads windows=Downloads shared=${shared} host=/home/someone/Downloads exists=yes prefix=link`,
  ],
})

describe('a Shared folder ya-line reported', () => {
  it('answered unless ya-line says it gave no answer', async () => {
    const drive = (letter: string, more: string): string =>
      `@@folder kind=drive letter=${letter} shared=yes host=/srv/${letter} exists=no${more}`
    const folders = createFolders(
      new FakeAdapter({
        responses: {
          folders: {
            lines: [drive('d', ' answers=no'), drive('e', ' answers=yes'), drive('f', '')],
          },
        },
      }),
    )
    await folders.load()
    expect(folders.state.folders?.map((folder) => folder.answers)).toEqual([false, true, true])
  })
})

describe('the Shared folders two parts of the window show', () => {
  it('are the ones ya-line reported last at both, and a report that failed hides them where it was asked for', async () => {
    const adapter = new FakeAdapter({
      responses: {
        folders: [downloads('yes'), downloads('yes'), downloads('no'), { exitCode: 1 }],
        'config set folders.downloads false': {},
      },
    })
    const tab = createFolders(adapter)
    const page = createFolders(adapter)
    await tab.load()
    expect(page.state.folders).toBeUndefined()
    await page.load()
    expect(page.state.folders?.map((folder) => folder.shared)).toEqual([true])
    await tab.share('downloads', false)
    expect(page.state.folders?.map((folder) => folder.shared)).toEqual([false])
    await tab.load()
    expect(tab.state.folders).toBeUndefined()
    expect(tab.state.failure).not.toBeNull()
    expect(page.state.folders?.map((folder) => folder.shared)).toEqual([false])
    expect(page.state.failure).toBeNull()
  })
})
