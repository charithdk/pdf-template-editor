import { test } from '@playwright/test'
import { button, openEmptyPage } from './tools.js'

test('names of downloads', async ({ page, browserName }) => {
  const start = Date.now()
  const log = (text: string) => console.log(`${browserName} ${Date.now() - start} ms: ${text}`)
  page.on('download', (file) => log(`download of ${file.suggestedFilename()} from ${file.url()}`))
  await openEmptyPage(page)
  await button(page, 'Generate').click()
  await page.waitForTimeout(3000)
  log('click')
  await button(page, 'Download PDF').click()
  await page.waitForTimeout(2000)
  log('change')
  await page.getByLabel('PDF version').selectOption('PDF 2.0')
  await page.waitForTimeout(3000)
  log(`preview at ${await page.locator('iframe').getAttribute('src')}`)
})
