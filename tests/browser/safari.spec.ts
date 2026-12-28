import { expect, test as base } from '@playwright/test'
import { Safari } from './safari.js'
import { speedChecks } from './speed.js'
import { text } from './tools.js'
import { checks } from './typing.js'

// Playwright only starts these tests and counts them. It doesn't control Safari.
const test = base.extend<object, { safari: Safari }>({
  safari: [
    async ({}, use) => {
      const safari = await Safari.start()
      await use(safari)
      await safari.stop()
    },
    { scope: 'worker' },
  ],
})

declare global {
  interface Window {
    keysSeen: object[]
  }
}

for (const [name, check] of Object.entries({ ...checks, ...speedChecks })) {
  test(name, async ({ safari, baseURL }) => {
    await safari.open(baseURL!)
    await expect.poll(() => safari.evaluate(() => document.querySelectorAll('.pte-page').length)).toBeGreaterThan(0)
    await safari.evaluate(() => {
      const button = [...document.querySelectorAll('button')].find((button) => button.textContent === 'Blank page')
      button!.click()
    })
    await expect.poll(() => text(safari)).toEqual([''])
    const { x, y } = await safari.evaluate(() => document.querySelector('.pte-page')!.getBoundingClientRect().toJSON() as DOMRect)
    await safari.click(x + 300, y + 300)
    await safari.evaluate(() => {
      window.keysSeen = []
      const note = (event: KeyboardEvent) => {
        const { key, code, keyCode, metaKey, shiftKey } = event
        const seen = { key, code, keyCode, metaKey, shiftKey, isUsed: false }
        window.keysSeen.push(seen)
        setTimeout(() => (seen.isUsed = event.defaultPrevented))
      }
      window.addEventListener('keydown', note, true)
    })
    try {
      await check(safari)
    } catch (error) {
      // Nobody can look at this browser, so say what it did.
      console.log('The last keys:', await safari.evaluate(() => window.keysSeen.slice(-6)))
      throw error
    }
  })
}
