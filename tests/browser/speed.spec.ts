import { test } from '@playwright/test'
import { handsOn } from './hands.js'
import { speedChecks } from './speed.js'
import { openEmptyPage } from './tools.js'

for (const [name, check] of Object.entries(speedChecks)) {
  test(name, async ({ page }) => {
    await openEmptyPage(page)
    await check(handsOn(page))
  })
}
