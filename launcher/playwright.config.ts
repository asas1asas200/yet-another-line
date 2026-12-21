import { execFileSync } from 'node:child_process'
import { defineConfig, devices } from '@playwright/test'

/**
 * The port the test build is served on: a free one, so that two runs on one machine never meet. The
 * first process to read this file asks for it, and the workers it starts inherit it.
 */
function freePort(): string {
  const ask = `const server = require('node:net').createServer()
    server.listen(0, 'localhost', () => {
      console.log(server.address().port)
      server.close()
    })`
  return execFileSync(process.execPath, ['-e', ask], { encoding: 'utf8' }).trim()
}
process.env.YA_LINE_E2E_PORT ??= freePort()
const url = `http://localhost:${process.env.YA_LINE_E2E_PORT}`

/** The frontend in a browser against the fake adapter, from a test build that contains it. */
export default defineConfig({
  testDir: 'tests/e2e',
  fullyParallel: true,
  forbidOnly: true,
  reporter: [['list']],
  use: { baseURL: url, trace: 'off' },
  webServer: {
    command: `npm run build:test && npm run preview -- --port ${process.env.YA_LINE_E2E_PORT}`,
    url,
    reuseExistingServer: false,
    timeout: 120_000,
  },
  projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'] } }],
})
