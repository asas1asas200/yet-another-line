import vue from '@vitejs/plugin-vue'
import vuetify from 'vite-plugin-vuetify'
import { defineConfig } from 'vitest/config'

export default defineConfig({
  plugins: [vue(), vuetify({ autoImport: true })],
  test: {
    environment: 'jsdom',
    include: ['tests/unit/**/*.test.ts'],
    // One left behind would have the others not run, and the run pass.
    allowOnly: false,
    server: { deps: { inline: ['vuetify'] } },
  },
})
