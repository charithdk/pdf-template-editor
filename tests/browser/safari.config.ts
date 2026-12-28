import { defineConfig } from '@playwright/test'
import config from './playwright.config.js'

/** Runs the typing checks in Safari itself, on a Mac: `pnpm test:safari`. */
export default defineConfig({
  ...config,
  testIgnore: [],
  testMatch: ['safari.spec.ts', 'copying.spec.ts'],
  projects: [{ name: 'safari' }],
  workers: 1,
  // Its driver needs some time of its own for every key.
  timeout: 90_000,
})
