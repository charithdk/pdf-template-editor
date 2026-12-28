import { defineConfig } from '@playwright/test'
import config from './playwright.config.js'

/** Measures one browser after the other, and nothing else at the same time. */
export default defineConfig({ ...config, testIgnore: [], testMatch: 'speed.spec.ts', workers: 1 })
