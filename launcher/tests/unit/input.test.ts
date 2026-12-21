import { expect, it } from 'vitest'
import { FakeAdapter, type FakeResponse } from '../../src/adapter/fake'
import { inputFor } from '../../src/composables/input'

const report = (method: string, xim: string): FakeResponse => ({
  lines: [
    `@@input found=fcitx5 method=${method} xim=${xim} style=over-the-spot style.default=over-the-spot`,
  ],
})

it('whether Wine can use the input method is what ya-line reported last, wherever it was asked', async () => {
  const adapter = new FakeAdapter({
    responses: { input: [report('fcitx5', 'no'), report('none', 'none')] },
  })
  const page = inputFor(adapter)
  await page.load()
  expect(page.state.xim).toBe('no')
  // The Input tab asks again once another input method is chosen there.
  await inputFor(adapter).load()
  expect(page.state.xim).toBe('none')
})
