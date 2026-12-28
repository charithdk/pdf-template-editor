import { defineConfig } from '@playwright/test'
import config from './playwright.config.js'

// All workers have to agree on the numbers.
process.env.SEED ??= String(Date.now() % 1_000_000)

/** Does random things in the editor: `pnpm test:random`. With `SEED=123`, it repeats the runs from that number on. */
export default defineConfig({ ...config, testIgnore: [], testMatch: 'random.spec.ts', timeout: 180_000 })
