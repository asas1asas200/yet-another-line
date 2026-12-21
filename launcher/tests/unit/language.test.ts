import { expect, it, vi } from 'vitest'
import { createApp } from 'vue'
import { FakeAdapter } from '../../src/adapter/fake'
import { i18n, setLocale } from '../../src/i18n'
import LanguageSetting from '../../src/settings/sections/LanguageSetting.vue'

it('the window takes the language ya-line reports as the setting is read again', async () => {
  const adapter = new FakeAdapter({
    responses: {
      'config get general.language': {
        lines: ['@@config key=general.language value=ja default=system set=yes restart=no'],
      },
    },
  })
  setLocale('en')
  const app = createApp(LanguageSetting, { adapter, summary: true }).use(i18n)
  app.mount(document.createElement('div'))
  await vi.waitFor(() => expect(i18n.global.locale.value).toBe('ja'))
  app.unmount()
})
