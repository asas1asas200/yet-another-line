import { defineConfig } from '@playwright/test'
import tests from './playwright.config.ts'

/**
 * The README's screenshots of the Launcher window (`scripts/readme-screenshots`): the browser
 * tests' server and browser, another folder of specs, which the browser tests do not run.
 */
export default defineConfig({
  ...tests,
  testDir: 'tests/screenshots',
  fullyParallel: false,
})
