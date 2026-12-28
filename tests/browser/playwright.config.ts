import { defineConfig } from '@playwright/test'

const url = 'http://localhost:4173'

/** Tests the demo app, and with it the whole package. It has to be built first. */
export default defineConfig({
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  // These have a configuration of their own.
  testIgnore: ['random.spec.ts', 'safari.spec.ts', 'speed.spec.ts'],
  // All browsers have to come to the same result.
  snapshotPathTemplate: '{testDir}/expected/{arg}{ext}',
  reporter: process.env.CI ? [['github'], ['list']] : 'list',
  use: { baseURL: url, viewport: { width: 1280, height: 860 }, actionTimeout: 8000 },
  projects: (['chromium', 'firefox', 'webkit'] as const).map((browserName) => ({ name: browserName, use: { browserName } })),
  webServer: {
    // In a folder, like on GitHub Pages. The address without it leads there.
    // Without the lock, because in some containers a server that has ended seems to run for a while.
    command: 'pnpm --filter demo preview --base /pdf-template-editor/ --port 4173 --strictPort --bypass-lock',
    url,
    reuseExistingServer: !process.env.CI,
  },
})
