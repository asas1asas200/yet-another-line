import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'vite'
import vuetify from 'vite-plugin-vuetify'
import { bundledPackages } from './bundled-packages.ts'

export default defineConfig({
  plugins: [vue(), vuetify({ autoImport: true }), bundledPackages()],
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  build: { outDir: 'dist', target: 'es2022', chunkSizeWarningLimit: 2048 },
})
