import { expect, test, type Locator, type Page } from '@playwright/test'
import { button, caret, openEmptyPage, openPdf, openTemplate, pick, savedDocument, savedTemplate, sheet, text, textOf } from './tools.js'

// Headers and footers are edited on the page, as in Word.

const pages = (page: Page) => page.locator('.pte-page')
const close = (page: Page) => button(page, 'Close header and footer')
/** The names at the edges of the headers or footers that can be seen, with what to do to get there. */
const edge = (page: Page | Locator) => page.locator('.pte-edge-name:visible')
/** What a screen reader was told last. */
const said = (page: Page) => page.locator('.pte-scroller [role=log] > *').last()
const header = (page: Page) => page.locator('.ProseMirror header')

/** Where a page starts in the window. */
const topOf = async (page: Page, number = 1): Promise<number> => (await sheet(page, number).boundingBox())!.y

/** Writes some lines with their number, such as "line 7". The function finds the end of one of them in the window. */
async function writeLines(page: Page, count: number): Promise<(line: number) => Promise<{ x: number; y: number }>> {
  const spots: { x: number; y: number }[] = []
  for (let i = 1; i <= count; i++) {
    if (i > 1) await page.keyboard.press('Enter')
    await page.keyboard.type(`line ${i}`)
    const [{ x, y, height }, top] = [await caret(page), await topOf(page)]
    spots.push({ x, y: y + height / 2 - top })
  }
  return async (line) => ({ x: spots[line - 1]!.x, y: spots[line - 1]!.y + (await topOf(page)) })
}

test('opens a header with a double-click, and goes back with a click', async ({ page }) => {
  const { keyboard, mouse } = page
  await openEmptyPage(page)
  const endOf = await writeLines(page, 12)
  const top = await topOf(page)
  const { x, width } = (await sheet(page, 1).boundingBox())!

  // The pages stay where they are, although the tools for the header take some of their room.
  await mouse.dblclick(x + width / 2, top + 60)
  await expect(close(page)).toBeVisible()
  await expect(edge(page)).toHaveText('Header', { useInnerText: true })
  expect(await topOf(page)).toBeCloseTo(top, 0)
  await keyboard.type('Lantern')
  await expect(header(page)).toHaveText('Lantern')

  const end = await endOf(8)
  await mouse.click(end.x, end.y)
  await expect(close(page)).toBeHidden()
  await expect(edge(page)).toHaveCount(0)
  expect(await topOf(page)).toBeCloseTo(top, 0)
  await keyboard.type('!')
  expect((await text(page)).slice(6, 9)).toEqual(['line 7', 'line 8!', 'line 9'])
})

test('goes to the text that somebody clicks on, wherever the cursor was before', async ({ page }) => {
  const { keyboard, mouse } = page
  await openEmptyPage(page)
  const endOf = await writeLines(page, 25)
  await expect(pages(page)).toHaveCount(1)
  const scroller = page.locator('.pte-scroller')
  await scroller.evaluate((scroller) => scroller.scrollTo(0, 0))
  await button(page, 'Header').click()
  await expect(close(page)).toBeVisible()
  const end = await endOf(3)
  await mouse.click(end.x, end.y)
  await keyboard.type('!')
  expect((await text(page)).slice(1, 4)).toEqual(['line 2', 'line 3!', 'line 4'])
  expect((await endOf(3)).y).toBeCloseTo(end.y, 0)

  // The button leads to the top of the page if the header can't be seen, and back to where the cursor was.
  await keyboard.press('ControlOrMeta+End')
  await expect.poll(() => scroller.evaluate((scroller) => scroller.scrollTop)).toBeGreaterThan(200)
  await button(page, 'Header').click()
  const window = (await scroller.boundingBox())!
  expect(await topOf(page)).toBeGreaterThan(window.y)
  expect(await topOf(page)).toBeLessThan(window.y + 24)
  await button(page, 'Header').click()
  await expect(close(page)).toBeHidden()
  await keyboard.type('!')
  expect((await text(page)).at(-1)).toBe('line 25!')
})

test('selects what somebody drags over from a header to the text', async ({ page }) => {
  await openEmptyPage(page)
  const endOf = await writeLines(page, 12)
  await button(page, 'Header').click()
  await expect(close(page)).toBeVisible()
  const [from, to] = [await endOf(4), await endOf(7)]
  await page.mouse.move(from.x, from.y)
  await page.mouse.down()
  // If the tools went away now, the pages would move under the mouse.
  await expect(page.locator('.pte-scroller')).toHaveAttribute('data-editing', 'body')
  await expect(close(page)).toBeVisible()
  await page.mouse.move(to.x, to.y, { steps: 4 })
  await page.mouse.up()
  await expect(close(page)).toBeHidden()
  await page.keyboard.type('!')
  expect((await text(page)).slice(2, 5)).toEqual(['line 3', 'line 4!', 'line 8'])
})

test('shows where the header and footer are while the mouse is there', async ({ page }) => {
  const { mouse } = page
  await openEmptyPage(page)
  await page.keyboard.type('Hello')
  const { x, y, width } = (await sheet(page, 1).boundingBox())!
  const middle = x + width / 2
  await expect(edge(page)).toHaveCount(0)
  await mouse.move(middle, y + 40)
  await expect(edge(page)).toHaveText('Header – double-click to write here', { useInnerText: true })
  await mouse.move(middle, y + 300)
  await expect(edge(page)).toHaveCount(0)
  // One click on the name is enough. A second one doesn't go back to the text.
  await mouse.move(middle, y + 40)
  await edge(page).dblclick()
  await expect(edge(page)).toHaveText('Header', { useInnerText: true })
  await page.keyboard.type('Lantern')
  await expect(header(page)).toHaveText('Lantern')
  await page.keyboard.press('Escape')
  await mouse.move(middle, y + 40)
  await expect(edge(page)).toHaveText('Header – double-click to edit', { useInnerText: true })
  await mouse.move(5, 5)
  await expect(edge(page)).toHaveCount(0)
})

test('removes headers and footers, and brings them back', async ({ page }) => {
  const { keyboard } = page
  await openTemplate(page, 'invoice')
  // What is saved after a change is in the newest version of the format.
  const { version: _, ...before } = await savedDocument(page)
  expect(before.header!.length).toBeGreaterThan(0)
  await pick(page, 'Options for the header', 'Remove the header')
  await expect(said(page)).toHaveText('Header removed.')
  await expect(close(page)).toBeHidden()
  await button(page, 'Options for the header').click()
  await expect(page.getByRole('menuitem', { name: 'Remove the header' })).toBeDisabled()
  await keyboard.press('Escape')
  expect((await savedDocument(page)).header ?? []).toEqual([])
  await keyboard.press('ControlOrMeta+z')
  expect(await savedDocument(page)).toEqual({ ...before, version: expect.any(Number) })

  // Somebody who is in a footer stays there, and can write a new one.
  await button(page, 'Footer').click()
  await pick(page, 'Options for the footer', 'Remove the footer')
  await keyboard.type('New')
  await expect(page.locator('.ProseMirror footer')).toHaveText('New')
  expect((await savedDocument(page)).header).toEqual(before.header)
})

test('edits the header of the other pages while there is only one', async ({ page }) => {
  const { keyboard } = page
  const number = page.locator('.pte-page-number')
  await openEmptyPage(page)
  await keyboard.type('Hello')
  await button(page, 'Options for the header').click()
  await page.getByRole('menuitemcheckbox', { name: 'Different on the first page' }).click()
  await expect(pages(page)).toHaveCount(1)
  await button(page, 'Header').click()
  await expect(edge(sheet(page, 1))).toHaveText('Header of the first page', { useInnerText: true })
  await keyboard.type('First')

  // They come into view on a page that is only there as long as the cursor is in one of them.
  await button(page, 'Other pages').click()
  await expect(pages(page)).toHaveCount(2)
  await expect(sheet(page, 2)).toContainText('This page is only here to show the header and footer of the other pages.')
  await expect(edge(sheet(page, 2))).toHaveText('Header of the other pages', { useInnerText: true })
  await keyboard.type('Page ')
  await button(page, 'Page number').click()
  await expect(number).toHaveText('Page 2 of 2')
  await button(page, 'Footer').click()
  await expect(edge(sheet(page, 2))).toHaveText('Footer of the other pages', { useInnerText: true })
  await keyboard.type('End')
  await button(page, 'First page').click()
  await expect(pages(page)).toHaveCount(1)
  await pick(page, 'Options for the footer', 'Edit the footer of the other pages')
  await expect(pages(page)).toHaveCount(2)
  await close(page).click()
  await expect(pages(page)).toHaveCount(1)
  await expect(number).toHaveText('Page 1 of 1')
  await keyboard.type('!')

  const template = await savedTemplate(page)
  expect(template.document).toMatchObject({
    header: [{ content: [{ text: 'Page ' }, { field: 'page-number' }] }],
    footer: [{ content: [{ text: 'End' }] }],
    firstPage: { header: [{ content: [{ text: 'First' }] }] },
    body: [{ content: [{ text: 'Hello!' }] }],
  })
  expect(await textOf(await template.render({}))).toEqual(['First Hello!'])

  // Searching finds them, too.
  await keyboard.press('ControlOrMeta+f')
  await keyboard.type('End')
  await expect(page.locator('.pte-find-count')).toHaveText('1 of 1')
  await expect(pages(page)).toHaveCount(2)
  await expect(page.locator('.pte-find')).toBeVisible()
})

test('changes how far they are from the edge of the page', async ({ page }) => {
  await openEmptyPage(page)
  await button(page, 'Header').click()
  await page.keyboard.type('Lantern')
  const before = await caret(page)
  const distance = page.getByLabel('Header from top', { exact: true })
  const shown = await distance.inputValue()
  await distance.fill(String(Number(shown) * 2))
  await page.keyboard.press('Enter')
  // The keyboard goes on in the header.
  await page.keyboard.type('!')
  await expect(header(page)).toHaveText('Lantern!')
  expect((await caret(page)).y).toBeGreaterThan(before.y + 30)
  await button(page, 'Footer').click()
  await expect(page.getByLabel('Footer from bottom', { exact: true })).toHaveValue(shown)
  const { page: paper } = await savedDocument(page)
  expect(paper!.headerDistance).toBeCloseTo(2 * 36, 0)
  expect(paper!.footerDistance ?? 36).toBeCloseTo(36, 0)
})

test('has no headers for the pages of a PDF', async ({ page }) => {
  await openPdf(page, 'invoice')
  await expect(button(page, 'Header')).toHaveCount(0)
  await expect(button(page, 'Options for the header')).toHaveCount(0)
})
