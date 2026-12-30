import { expect, test, type Locator, type Page } from '@playwright/test'
import {
  button,
  caret,
  openEmptyPage,
  openPdf,
  openTab,
  openTemplate,
  pick,
  readPdf,
  savedDocument,
  savedTemplate,
  sheet,
  text,
  textOf,
} from './tools.js'

// Headers and footers are edited on the page, as in Word.

const pages = (page: Page) => page.locator('.pte-page')
const close = (page: Page) => button(page, 'Close header and footer')
/** The names at the edges of the headers or footers that can be seen, with what to do to get there. */
const edge = (page: Page | Locator) => page.locator('.pte-edge-name:visible')
/** What a screen reader was told last. */
const said = (page: Page) => page.locator('.pte-scroller [role=log] > *').last()
const header = (page: Page) => page.locator('.ProseMirror header')
const footer = (page: Page) => page.locator('.ProseMirror footer')
/** The places without text on the line with the cursor. */
const free = (page: Page) => page.locator('.pte-slot:visible')
/** The window for page numbers, if it's open. */
const numbers = (page: Page) => page.locator('.pte-popover:popover-open')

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

test('takes back what was written in a header, and nothing if that was nothing', async ({ page }) => {
  const { keyboard } = page
  const [undo, redo] = [button(page, 'Undo'), button(page, 'Redo')]
  await openEmptyPage(page)
  await button(page, 'Header').click()
  await expect(close(page)).toBeVisible()
  await keyboard.press('Escape')
  await expect(close(page)).toBeHidden()
  await expect(undo).toBeDisabled()

  await keyboard.type('Hello')
  await button(page, 'Header').click()
  await keyboard.type('Draft')
  await keyboard.press('Escape')
  await expect(close(page)).toBeHidden()
  // It shows what it takes back.
  await undo.click()
  await expect(close(page)).toBeVisible()
  await expect(header(page)).toHaveText('')
  expect(await text(page)).toEqual(['Hello'])
  await undo.click()
  await expect(close(page)).toBeHidden()
  expect(await text(page)).toEqual([''])
  await expect(undo).toBeDisabled()

  await redo.click()
  await redo.click()
  await expect(header(page)).toHaveText('Draft')
  expect(await text(page)).toEqual(['Hello'])
  await expect(redo).toBeDisabled()
})

test('takes back the right things after a look into a header', async ({ page }) => {
  const { keyboard } = page
  const [undo, redo] = [button(page, 'Undo'), button(page, 'Redo')]
  await openEmptyPage(page)
  await keyboard.type('one')
  await button(page, 'Bold').click()
  await keyboard.press('Enter')
  await keyboard.type('two')
  await undo.click()
  expect(await text(page)).toEqual(['one'])

  // The line for the cursor there belongs to no template, because nobody has written in it.
  await button(page, 'Header').click()
  await expect(close(page)).toBeVisible()
  expect((await savedDocument(page)).header ?? []).toEqual([])
  await undo.click()
  await expect(close(page)).toBeHidden()
  expect(await text(page)).toEqual([''])
  await expect(undo).toBeDisabled()

  await button(page, 'Footer').click()
  await redo.click()
  expect(await text(page)).toEqual(['one'])
  await button(page, 'Header').click()
  await redo.click()
  expect(await text(page)).toEqual(['one', 'two'])
  await expect(redo).toBeDisabled()
})

test('writes below a logo that is alone in a header', async ({ page }) => {
  await openTemplate(page, 'sales')
  const [logo, ...others] = (await savedDocument(page)).header!
  expect([logo!.type, others]).toEqual(['image', []])
  await button(page, 'Header').click()
  await expect(button(page, 'Undo')).toBeDisabled()
  expect((await savedDocument(page)).header).toEqual([logo])
  await page.keyboard.type('Since 1987')
  const line = { type: 'paragraph', style: 'headerFooter', content: [{ text: 'Since 1987' }] }
  expect((await savedDocument(page)).header).toEqual([logo, line])
  await button(page, 'Undo').click()
  expect((await savedDocument(page)).header).toEqual([logo])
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
  await expect(sheet(page, 2)).toContainText('This page is only here to show its header and footer.')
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

test('has other headers on odd and even pages', async ({ page }) => {
  const { keyboard } = page
  await openEmptyPage(page)
  await keyboard.type('one')
  await button(page, 'Header').click()
  await keyboard.type('Odd')
  await button(page, 'Different odd and even pages').click()
  await expect(edge(page)).toHaveText('Header of the odd pages', { useInnerText: true })
  await keyboard.type(' pages')
  await button(page, 'Even pages').click()
  await expect(pages(page)).toHaveCount(2)
  await expect(said(page)).toHaveText('Header of the even pages.')
  await expect(edge(sheet(page, 2))).toHaveText('Header of the even pages', { useInnerText: true })
  await keyboard.type('Even pages')

  // The first page isn't one of the odd ones any more, so there's only one of them after the next page.
  await button(page, 'Different first page').click()
  await expect(edge(sheet(page, 2))).toHaveText('Header of the even pages', { useInnerText: true })
  await button(page, 'Odd pages').click()
  await expect(pages(page)).toHaveCount(3)
  await expect(edge(sheet(page, 3))).toHaveText('Header of the odd pages', { useInnerText: true })
  await pick(page, 'Options for the footer', 'Edit the footer of the first page')
  await expect(pages(page)).toHaveCount(1)
  await keyboard.type('First')
  await close(page).click()

  for (const text of ['two', 'three', 'four']) {
    await keyboard.press('ControlOrMeta+End')
    await keyboard.press('ControlOrMeta+Enter')
    await keyboard.type(text)
  }
  const template = await savedTemplate(page)
  expect(await textOf(await template.render({}))).toEqual(['First one', 'Even pages two', 'Odd pages three', 'Even pages four'])

  // A double-click leads to the header that a page has. Without its own, it's the usual one.
  await sheet(page, 4).dblclick({ position: { x: 300, y: 60 } })
  await expect(edge(sheet(page, 4))).toHaveText('Header of the even pages', { useInnerText: true })
  await openTab(page, 'Document')
  await page.getByLabel('Different on odd and even pages').uncheck()
  await expect(edge(sheet(page, 4))).toHaveText('Header of the other pages', { useInnerText: true })
  expect(await savedDocument(page)).not.toHaveProperty('evenPages')
})

test('writes at the left, in the middle and at the right of one line', async ({ page }) => {
  const { keyboard } = page
  await openEmptyPage(page)
  await keyboard.type('Hello')
  await button(page, 'Header').click()
  // The cursor is at the left. The other places say what they are for, and a click leads there.
  await expect(free(page)).toHaveText(['Write here', 'Write here'], { useInnerText: true })
  await keyboard.type('Lantern Works')
  await free(page).first().click()
  await expect(said(page)).toContainText('Middle of the line.')
  await keyboard.type('Report')
  // So does the Tab key, as in Word.
  await keyboard.press('Tab')
  await expect(said(page)).toContainText('End of the line.')
  await expect(free(page)).toHaveCount(0)
  await keyboard.type('Page ')
  await button(page, 'Page number').click()
  const { x, width } = (await sheet(page, 1).boundingBox())!
  const margin = (72 / 595.28) * width
  expect(Math.abs((await caret(page)).x - (x + width - margin))).toBeLessThan(2)

  // The tools for the alignment move the text to another place on the line.
  await keyboard.press('Shift+Tab')
  await expect(button(page, 'Center')).toHaveAttribute('aria-pressed', 'true')
  await button(page, 'Align at the start').click()
  await expect(header(page)).toHaveText(/^Report\tLantern Works\tPage 1/)
  await keyboard.press('ControlOrMeta+z')
  await expect(header(page)).toHaveText(/^Lantern Works\tReport\tPage 1/)
  await keyboard.press('Escape')
  await expect(free(page)).toHaveCount(0)

  const template = await savedTemplate(page)
  expect(template.document.header).toMatchObject([{ content: [{ text: 'Lantern Works\tReport\tPage ' }, { field: 'page-number' }] }])
  const [first] = await readPdf(await template.render({}))
  const edgesOf = (text: RegExp) => {
    const { transform, width } = first!.items.filter(({ str }) => text.test(str)).at(-1)!
    return [transform[4], transform[4] + width] as [number, number]
  }
  const [start, end] = edgesOf(/Report/)
  expect(edgesOf(/Lantern/)[0]).toBeCloseTo(72, 0)
  expect((start + end) / 2).toBeCloseTo(595.28 / 2, 0)
  expect(edgesOf(/1$/)[1]).toBeCloseTo(595.28 - 72, 0)
})

test('has the places the other way round for text from right to left', async ({ page }) => {
  const { keyboard } = page
  await openTemplate(page, 'languages')
  await button(page, 'Header').click()
  await keyboard.type('دليل')
  await expect(free(page)).toHaveCount(2)
  const [middle, end] = [await free(page).first().boundingBox(), await free(page).last().boundingBox()]
  expect(end!.x).toBeLessThan(middle!.x)
  await free(page).last().click()
  await keyboard.type('7')
  const { x, width } = (await sheet(page, 1).boundingBox())!
  const start = x + (72 / 595.28) * width
  expect((await caret(page)).x).toBeGreaterThan(start)
  expect((await caret(page)).x).toBeLessThan(start + 12)
  // A double-click also leads to such a place, and doesn't select anything.
  await free(page).dblclick()
  await keyboard.type('1')
  await expect(header(page)).toHaveText('دليل\t1\t7')
})

test('puts page numbers at one of six places', async ({ page }) => {
  const { keyboard } = page
  await openEmptyPage(page)
  await keyboard.type('one')
  await keyboard.press('ControlOrMeta+Enter')
  await keyboard.type('two')
  await expect(pages(page)).toHaveCount(2)
  const { header: noHeader, footer: noFooter } = await savedDocument(page)
  const pressed = numbers(page).getByRole('button', { pressed: true })

  await button(page, 'Page numbers').click()
  await expect(numbers(page).getByRole('button', { name: 'Remove page numbers' })).toBeDisabled()
  await numbers(page).getByRole('button', { name: 'Page 1 of 3' }).click()
  await expect(pressed).toHaveText('Page 1 of 3')
  await numbers(page).getByRole('button', { name: 'Bottom center' }).click()
  // The cursor is behind the new number, so that people can go on there.
  await expect(numbers(page)).toHaveCount(0)
  await expect(said(page)).toHaveText('Footer.')
  await expect(footer(page)).toHaveText('Page 1 of 2')
  await keyboard.type('!')
  await expect(footer(page)).toHaveText('Page 1 of 2!')
  await keyboard.press('Backspace')
  expect(await textOf(await (await savedTemplate(page)).render({}))).toEqual(['Page 1 of 2 one', 'Page 2 of 2 two'])

  // The window shows how it is now. What the numbers look like changes at once.
  await button(page, 'Page numbers').click()
  await expect(pressed).toHaveCount(2)
  await expect(pressed.last()).toHaveAccessibleName('Bottom center')
  await numbers(page).getByRole('button', { name: '1 / 3' }).click()
  await expect(footer(page)).toHaveText('1 / 2')
  await numbers(page).getByLabel('On the first page, too').uncheck()
  await expect(edge(sheet(page, 2))).toHaveText('Footer of the other pages', { useInnerText: true })
  await numbers(page).getByRole('button', { name: 'Top right' }).click()
  await expect(said(page)).toHaveText('Header of the other pages.')
  await expect(edge(sheet(page, 2))).toHaveText('Header of the other pages', { useInnerText: true })
  expect(await textOf(await (await savedTemplate(page)).render({}))).toEqual(['one', '2 / 2 two'])

  // Everything is as before without them, and each step can be taken back on its own.
  await pick(page, 'Page numbers', 'Remove page numbers')
  await expect(said(page)).toContainText('Page numbers removed.')
  await keyboard.press('Escape')
  const empty = await savedDocument(page)
  expect(empty).not.toHaveProperty('firstPage')
  expect([empty.header, empty.footer]).toEqual([noHeader, noFooter])
  await keyboard.press('ControlOrMeta+z')
  await expect(header(page).first()).toHaveText('1 / 2')
  await keyboard.press('ControlOrMeta+z')
  await expect(footer(page).first()).toHaveText('1 / 2')
  await expect(footer(page)).toHaveCount(2)
  await keyboard.press('ControlOrMeta+z')
  await expect(footer(page)).toHaveCount(1)
})

test('counts pages in other ways, and has the numbers of even pages at the other side', async ({ page }) => {
  const { keyboard } = page
  await openEmptyPage(page)
  await keyboard.type('one')
  for (const text of ['two', 'three']) {
    await keyboard.press('ControlOrMeta+Enter')
    await keyboard.type(text)
  }
  const mirrored = numbers(page).getByLabel('On even pages at the other side')
  const start = numbers(page).getByLabel('Start at')
  const printed = async () => textOf(await (await savedTemplate(page)).render({}))
  await button(page, 'Page numbers').click()
  await numbers(page).getByLabel('Number format').selectOption('i, ii, iii')
  await numbers(page).getByRole('button', { name: 'Page i of 3' }).click()
  await mirrored.check()
  await numbers(page).getByRole('button', { name: 'Bottom right' }).click()
  await expect(said(page)).toHaveText('Footer of the odd pages.')
  expect(await printed()).toEqual(['Page i of 3 one', 'Page ii of 3 two', 'Page iii of 3 three'])
  const sides = async () => {
    const { footer, evenPages } = await savedDocument(page)
    return [footer, evenPages?.footer].map((lines) => (lines?.[0] && 'align' in lines[0] ? lines[0].align : 'start'))
  }
  expect(await sides()).toEqual(['end', 'start'])

  // The number of the first page says which ones are even. The cursor stays on its page.
  await button(page, 'Page numbers').click()
  await expect(mirrored).toBeChecked()
  await start.fill('0')
  await keyboard.press('Enter')
  await expect(start).toHaveValue('1')
  await start.fill('4')
  await keyboard.press('Enter')
  await expect(edge(sheet(page, 3))).toHaveText('Footer of the even pages', { useInnerText: true })
  expect(await printed()).toEqual(['Page iv of 3 one', 'Page v of 3 two', 'Page vi of 3 three'])

  await button(page, 'Page numbers').click()
  await mirrored.uncheck()
  await expect(edge(sheet(page, 3))).toHaveText('Footer', { useInnerText: true })
  expect(await sides()).toEqual(['end', 'start'])
  expect(await savedDocument(page)).not.toHaveProperty('evenPages')
  await pick(page, 'Page numbers', 'Bottom center')
  await button(page, 'Page numbers').click()
  await expect(mirrored).toBeDisabled()
})

test('knows the page numbers of a document, and needs no mouse for them', async ({ page }) => {
  const { keyboard } = page
  await openTemplate(page, 'letter')
  const focused = page.locator(':focus')
  const pressed = numbers(page).getByRole('button', { pressed: true })
  await button(page, 'Page numbers').press('Enter')
  await expect(focused).toHaveText('Page 1 of 3')
  await expect(pressed.last()).toHaveAccessibleName('Bottom center')
  await expect(numbers(page).getByLabel('On the first page, too')).not.toBeChecked()
  await keyboard.press('ArrowLeft')
  await expect(focused).toHaveText('Page 1')
  await keyboard.press('Enter')
  for (const next of ['Number format', 'Start at', 'Bottom center']) {
    await keyboard.press('Tab')
    await expect(focused).toHaveAccessibleName(next)
  }
  await keyboard.press('ArrowLeft')
  await keyboard.press('Enter')
  await expect(numbers(page)).toHaveCount(0)
  const { footer: lines, firstPage } = await savedDocument(page)
  expect(lines).toMatchObject([{ content: [{ text: 'Page ' }, { field: 'page-number' }] }])
  expect(lines![0]).not.toHaveProperty('align', 'center')
  expect(JSON.stringify(firstPage)).not.toContain('page-number')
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
