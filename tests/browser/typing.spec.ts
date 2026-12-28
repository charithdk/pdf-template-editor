import { expect, test, type Page } from '@playwright/test'
import { handsOn } from './hands.js'
import { openEmptyPage, openPdf, openTemplate, pick, sheet, text } from './tools.js'
import { checks } from './typing.js'

for (const [name, check] of Object.entries(checks)) {
  test(name, async ({ page }) => {
    await openEmptyPage(page)
    await check(handsOn(page))
  })
}

// As people write Japanese, for example. The letters change until the word is ready.
test('puts letters together at the ends of a line and in the middle', async ({ page, browserName }) => {
  test.skip(browserName !== 'chromium', 'Playwright can’t do that in other browsers.')
  await openEmptyPage(page)
  await page.keyboard.type('Many words are on this line. '.repeat(5))
  const keyboard = await page.context().newCDPSession(page)
  const compose = async (text: string) => {
    await keyboard.send('Input.imeSetComposition', { text, selectionStart: text.length, selectionEnd: text.length })
  }
  for (const keys of [['Home'], ['ArrowUp', 'End'], ['ArrowUp', 'Home', 'ArrowRight']]) {
    for (const key of ['Control+End', ...keys]) await page.keyboard.press(key)
    const [before] = await text(page)
    const place = await page.evaluate(() => {
      const range = getSelection()!.getRangeAt(0).cloneRange()
      range.setStart(document.querySelector('.ProseMirror [data-body]')!, 0)
      return range.toString().length
    })
    for (const letters of ['n', 'に', 'にh', 'にほ', 'にほん']) await compose(letters)
    await keyboard.send('Input.insertText', { text: '日本' })
    await page.keyboard.type('!')
    const word = '日本!'
    expect(await text(page)).toEqual([(before!.slice(0, place) + word + before!.slice(place)).trim()])
  }
})

const documents: Record<string, (page: Page) => Promise<void>> = {
  'a page with tables, shapes and images': (page) => openTemplate(page, 'features'),
  // The page before it makes new page numbers necessary.
  'a page of a PDF': async (page) => {
    await openPdf(page, 'statement')
    await pick(page, 'Page', 'Add an empty page before')
  },
}

// What changes on a page has to be painted again. That's what takes most of the time of a key press.
for (const [name, open] of Object.entries(documents)) {
  test(`draws only the line again that somebody types in on ${name}`, async ({ page }) => {
    await open(page)
    // This is in a table on both.
    await sheet(page, 2).click({ position: { x: 200, y: 776 } })
    await page.keyboard.type('a')
    const changes = await page.evaluateHandle(() => {
      const found: string[] = []
      const watcher = new MutationObserver((records) => {
        for (const { type, target, removedNodes, addedNodes } of records) {
          found.push(`${type} of ${target.nodeName}: ${removedNodes.length} old, ${addedNodes.length} new`)
        }
      })
      for (const sheet of document.querySelectorAll('.pte-page')) {
        watcher.observe(sheet, { subtree: true, childList: true, attributes: true, characterData: true })
      }
      return found
    })
    await page.keyboard.type('b')
    await expect.poll(() => changes.jsonValue()).toEqual(['childList of g: 1 old, 0 new', 'childList of g: 0 old, 1 new'])
  })
}
