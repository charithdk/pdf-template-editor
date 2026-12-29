import { readFileSync } from 'node:fs'
import { createCanvas, loadImage } from '@napi-rs/canvas'
import { expect, test, type Page } from '@playwright/test'
import { unzip } from '../../packages/pdf-template-editor/test/unzip.js'
import {
  addToField,
  button,
  caret,
  drag,
  dragFrom,
  dropFile,
  openEmptyPage,
  openTab,
  openTemplate,
  parityUrl,
  pick,
  savedDocument,
  savedTemplate,
  select,
  setStyle,
  setValue,
  setWrap,
  sheet,
  text,
  titleField,
} from './tools.js'

test.beforeEach(({ page }) => openEmptyPage(page))

const paragraphs = async (page: Page) => (await savedDocument(page)).body
const file = (path: string) => parityUrl(path).pathname

test('finds and replaces', async ({ page }) => {
  const { keyboard } = page
  const search = page.getByRole('search')
  const count = search.locator('.pte-find-count')
  await keyboard.type('Total: the total of all totals.')
  await keyboard.press('ControlOrMeta+f')
  await keyboard.type('total')
  await expect(page.locator('.pte-found')).toHaveCount(3)
  await expect(count).toHaveText('1 of 3')
  await keyboard.press('Enter')
  await expect(count).toHaveText('2 of 3')
  await keyboard.press('Shift+Enter')
  await expect(count).toHaveText('1 of 3')
  await button(page, 'Match case').click()
  await expect(count).toHaveText(/ of 2$/)
  await button(page, 'Whole words').click()
  await expect(count).toHaveText(/ of 1$/)
  await button(page, 'Replace…').click()
  await search.getByLabel('Replace with').fill('sum')
  await keyboard.press('Enter')
  expect(await text(page)).toEqual(['Total: the sum of all totals.'])
  await expect(count).toHaveText('Not found')
  await button(page, 'Match case').click()
  await button(page, 'Whole words').click()
  await button(page, 'Replace all').click()
  expect(await text(page)).toEqual(['sum: the sum of all sums.'])
  await search.getByLabel('Find').press('Escape')
  await expect(search).toHaveCount(0)
  await expect(page.locator('.pte-found')).toHaveCount(0)
  await keyboard.press('ControlOrMeta+z')
  expect(await text(page)).toEqual(['Total: the sum of all totals.'])
})

test('formats paragraphs', async ({ page }) => {
  const { keyboard } = page
  await keyboard.type('One')
  await keyboard.press('ControlOrMeta+a')
  for (const name of ['Bold', 'Underline', 'Superscript', 'Justify']) await button(page, name).click()
  await setValue(page, 'Spacing and indents', 'Space after', '12')
  await setValue(page, 'Spacing and indents', 'Indent at the start', '1 cm')
  await setValue(page, 'Spacing and indents', 'Indent of the first line', '-0.5')
  await button(page, 'Spacing and indents').click()
  await page.getByLabel('Line spacing', { exact: true }).selectOption('Double')
  await keyboard.press('Escape')
  const look = { bold: true, underline: true, position: 'superscript' }
  const format = { align: 'justify', lineSpacing: 2, spaceAfter: 12, indent: { start: 28.35, end: 0, firstLine: -14.17 } }
  expect(await paragraphs(page)).toEqual([{ type: 'paragraph', ...format, content: [{ text: 'One', ...look }] }])

  await button(page, 'Clear formatting').click()
  expect(await paragraphs(page)).toEqual([{ type: 'paragraph', content: [{ text: 'One' }] }])

  await keyboard.press('ArrowRight')
  await keyboard.press('Enter')
  await pick(page, 'Kinds of numbers', '1.  1.1.  1.1.1.')
  await keyboard.type('a')
  await keyboard.press('Enter')
  await button(page, 'Move in').click()
  await keyboard.type('b')
  await keyboard.press('Enter')
  await button(page, 'Move out').click()
  await keyboard.type('c')
  const list = { type: 'number', label: '1.1.' }
  expect((await paragraphs(page)).slice(1)).toMatchObject([{ list }, { list: { ...list, level: 1 } }, { list }])
  await pick(page, 'Kinds of numbers', 'Start again at 1')
  expect((await paragraphs(page)).at(-1)).toMatchObject({ list: { ...list, start: 1 } })
  await button(page, 'Kinds of numbers').click()
  await page.getByLabel('Start at').fill('5')
  await keyboard.press('Enter')
  await keyboard.press('Escape')
  expect((await paragraphs(page)).at(-1)).toMatchObject({ list: { ...list, start: 5 } })
  await button(page, 'Numbered list').click()
  expect((await paragraphs(page)).at(-1)).toEqual({ type: 'paragraph', content: [{ text: 'c' }] })
})

test('changes styles, and adds and removes them', async ({ page }) => {
  const { keyboard } = page
  const details = page.locator('.pte-details')
  await setStyle(page, 'Heading 1')
  await keyboard.type('Title')
  const { height } = await caret(page)
  await openTab(page, 'Styles')
  await button(page, 'Change Heading 1').click()
  await details.getByLabel('Size').fill('32')
  await keyboard.press('Enter')
  await details.getByLabel('Alignment').selectOption('Centered')
  expect((await savedDocument(page)).styles.heading1).toMatchObject({ size: 32, align: 'center' })
  expect((await caret(page)).height).toBeGreaterThan(height * 1.5)

  // A new style looks like the text with the cursor, which gets it.
  await keyboard.press('ControlOrMeta+End')
  await keyboard.press('Enter')
  await keyboard.type('Quote')
  await keyboard.press('Shift+Home')
  await page.getByRole('toolbar').getByRole('button', { name: 'Italic' }).click()
  await button(page, 'New style from the selected text').click()
  await details.getByLabel('Name').fill('Quote')
  await keyboard.press('Enter')
  const { styles, body } = await savedDocument(page)
  const [key, style] = Object.entries(styles).find(([, { name }]) => name === 'Quote')!
  expect(style).toMatchObject({ italic: true, font: styles.normal!.font })
  expect(body[1]).toEqual({ type: 'paragraph', style: key, content: [{ text: 'Quote' }] })

  await details.getByRole('button', { name: 'Delete' }).click()
  const after = await savedDocument(page)
  expect(Object.keys(after.styles)).not.toContain(key)
  expect(after.body[1]).not.toHaveProperty('style')
})

test('changes the pages', async ({ page }) => {
  const { keyboard } = page
  const panel = page.getByRole('complementary', { name: 'Template' })
  const set = async (label: string, value: string) => {
    await panel.getByLabel(label, { exact: true }).fill(value)
    await keyboard.press('Enter')
  }
  await openTab(page, 'Document')
  await panel.getByLabel('Paper').selectOption('A5')
  await panel.getByLabel('Orientation').selectOption('Landscape')
  await set('Left', '1 in')
  await set('Right', '20')
  await expect(panel.getByRole('alert')).toBeVisible()
  await set('Right', '36pt')
  await expect(panel.getByRole('alert')).toHaveCount(0)
  await panel.getByLabel('Language of the text').selectOption('Irish')
  const { language, page: setup } = await savedDocument(page)
  expect(language).toBe('ga')
  // Screen readers have to know it, too. All else in the editor is in English.
  await expect(page.locator('.ProseMirror [data-body]')).toHaveAttribute('lang', 'ga')
  await expect(page.locator('.pte-root')).toHaveAttribute('lang', 'en')
  expect(setup!.margins).toMatchObject({ left: 72, right: 36 })
  expect(setup!.width).toBeCloseTo(595.28, 1)
  expect(setup!.height).toBeCloseTo(419.53, 1)

  const zoom = page.locator('.pte-zoom')
  const width = async () => Math.round((await sheet(page, 1).boundingBox())!.width)
  await zoom.click()
  await page.getByRole('menuitemradio', { name: '100%' }).click()
  await expect.poll(width).toBe(794)
  await button(page, 'Zoom in').click()
  await expect(zoom).toHaveText('110%')
  await expect.poll(width).toBe(873)
  await button(page, 'Zoom out').click()
  await button(page, 'Zoom out').click()
  await expect(zoom).toHaveText('90%')
  await button(page, 'Insert a page break').click()
  await expect(page.locator('.pte-page')).toHaveCount(2)
  // The first page keeps a line, so that people can go back and write there.
  expect(await text(page)).toEqual(['', '(page break)', ''])
  await sheet(page, 1).click()
  await keyboard.type('First')
  expect(await text(page)).toEqual(['First', '(page break)', ''])
})

test('starts Arabic and Hebrew texts at the right side, also in fields', async ({ page }) => {
  await openTab(page, 'Document')
  const title = titleField(page)
  await title.fill('فاتورة 1042')
  await expect(title).toHaveCSS('direction', 'rtl')
  await title.fill('Invoice 1042')
  await expect(title).toHaveCSS('direction', 'ltr')
  await button(page, 'Find and replace').click()
  const find = page.getByRole('textbox', { name: 'Find', exact: true })
  await find.fill('שלום')
  await expect(find).toHaveCSS('direction', 'rtl')
})

test('goes on with a header when the text gets too short for its page', async ({ page }) => {
  const { keyboard } = page
  const paper = page.getByLabel('Paper')
  const differs = page.getByRole('checkbox', { name: 'Different on the first page' })
  const header = page.locator('.ProseMirror header')
  for (let i = 0; i < 15; i++) {
    await keyboard.type('one ')
    await keyboard.press('Enter')
  }
  await openTab(page, 'Document')
  await differs.check()
  await paper.selectOption('A6')
  await expect(page.locator('.pte-page')).toHaveCount(2)
  await keyboard.press('Escape')
  await keyboard.press('ControlOrMeta+End')
  await button(page, 'Header').click()
  await keyboard.type('Page one')
  await expect(header.first()).toHaveText('Page one')

  // All of the text fits on the first page then, which has a header of its own. So there's an empty page for the other one.
  await paper.selectOption('A4')
  await expect(page.locator('.pte-note')).toBeVisible()
  await expect(page.locator('.pte-page')).toHaveCount(2)
  await keyboard.press('Escape')
  await keyboard.type(' ')
  await expect(header.first()).toHaveText('Page one ')
  await keyboard.press('Backspace')
  await keyboard.press('Escape')
  await expect(page.locator('.pte-page')).toHaveCount(1)
  await keyboard.type('end')
  expect((await text(page)).at(-1)).toBe('end')
  await keyboard.press('ControlOrMeta+f')
  await keyboard.type('one')
  await expect(page.locator('.pte-find-count')).toHaveText(/ of 16$/)
  await button(page, 'Replace…').click()
  await page.getByLabel('Replace with').fill('two')
  await button(page, 'Replace all').click()
  await expect(header.first()).toHaveText('Page two')

  // The header that is being edited can also become that of the other pages, with something selected in it.
  await button(page, 'Close header and footer').click()
  await differs.uncheck()
  await button(page, 'Header').click()
  await pick(page, 'Insert a shape', 'Ellipse')
  await button(page, 'Different first page').click()
  await keyboard.type('First')
  const { header: others, firstPage } = await savedDocument(page)
  expect(others).toMatchObject([{ type: 'shape' }, { content: [{ text: 'Page two' }] }])
  expect(firstPage!.header).toMatchObject([{ content: [{ text: 'First' }] }])
})

test('adds fonts from files', async ({ page }) => {
  const { keyboard } = page
  const add = async (...names: string[]) => {
    await page.getByRole('button', { name: /^Font: / }).click()
    const button = page.getByRole('button', { name: 'Add font files (TTF or OTF)…' })
    const [chooser] = await Promise.all([page.waitForEvent('filechooser'), button.click()])
    await chooser.setFiles(names.map(file))
  }
  await add('fonts/SourceSansPro-Regular.otf', 'fonts/Tajawal-Regular.ttf')
  // The cursor stays where it was.
  await page.getByRole('button', { name: /^Font: / }).click()
  await page.getByRole('menuitemradio', { name: 'Source Sans Pro' }).click()
  await keyboard.type('Source')
  await expect(page.getByRole('button', { name: 'Font: Source Sans Pro' })).toBeVisible()
  await page.getByRole('button', { name: /^Font: / }).click()
  await page.getByRole('menuitemradio', { name: 'Tajawal' }).click()
  await keyboard.type(' مرحبا')
  const template = await savedTemplate(page)
  expect(template.document.body).toEqual([
    { type: 'paragraph', content: [{ text: 'Source', font: 'Source Sans Pro' }, { text: ' مرحبا', font: 'Tajawal' }] },
  ])
  // The file has the fonts too, so it makes a PDF everywhere.
  const names = Buffer.from(await template.toFile()).toString('latin1').match(/fonts\/[\w-]+\.[ot]tf/g)
  expect(names).toEqual(expect.arrayContaining(['fonts/SourceSansPro-Regular.otf', 'fonts/Tajawal-Regular.ttf']))
  await template.render({})

  await add('images/logo.png')
  await expect(page.locator('.pte-notice')).toContainText('logo.png')
})

test('takes images that are dropped on the page', async ({ page }) => {
  await page.keyboard.type('Here: ')
  const { x, y } = (await sheet(page, 1).boundingBox())!
  await dropFile(page, x + 300, y + 300, 'logo.png', 'image/png', readFileSync(parityUrl('images/logo.png')))
  await expect(page.locator('.pte-page image')).toHaveCount(1)
  await dropFile(page, x + 300, y + 300, 'broken.png', 'image/png', Buffer.from('not an image'))
  await expect(page.locator('.pte-notice')).toContainText('broken.png')
  await expect(page.locator('.pte-page image')).toHaveCount(1)
})

test('takes drawings, and lets the browser draw what PDFs can’t have', async ({ page }) => {
  const drawing = (name: string, content: string) => {
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 100">${content}</svg>`
    return { name: `${name}.svg`, mimeType: 'image/svg+xml', buffer: Buffer.from(svg) }
  }
  const insert = async (...files: ReturnType<typeof drawing>[]) => {
    const [chooser] = await Promise.all([page.waitForEvent('filechooser'), button(page, 'Insert an image').click()])
    await chooser.setFiles(files)
  }
  const shape = '<path d="M0 0h200v100H0z" fill="#dce9fb"/>'
  const html = '<foreignObject width="200" height="100"><p xmlns="http://www.w3.org/1999/xhtml">HTML</p></foreignObject>'
  await insert(
    drawing('plain', `${shape}<text x="20" y="50" font-family="Courier New">Plain</text>`),
    drawing('shadow', `<filter id="s"><feDropShadow/></filter>${shape}<path d="M9 9h50v50z" filter="url(#s)"/>`),
    drawing('html', shape + html),
  )
  const images = page.locator('.pte-page image')
  await expect(images).toHaveCount(3)
  const notice = page.locator('.pte-notice')
  await expect(notice).toHaveText('')
  await insert(drawing('link', `${shape}<image href="https://example.com/a.png" width="50" height="50"/>`))
  await expect(images).toHaveCount(4)
  await expect(notice).toHaveText('link.svg can’t be shown completely. It has a picture that isn’t in the file itself.')

  const template = await savedTemplate(page)
  const [paragraph] = template.document.body as { content: { image: { source: string; width: number; height: number } }[] }[]
  const inserted = paragraph!.content.map(({ image }) => image)
  expect(inserted.map(({ source }) => source.split('.').pop())).toEqual(['svg', 'png', 'png', 'svg'])
  expect(inserted.map(({ width, height }) => [width, height])).toEqual(Array(4).fill([150, 75]))
  // Text is outlines now, and the browser has drawn that in HTML.
  const files = unzip(await template.toFile())
  expect(files.get(inserted[0]!.source)!.toString()).not.toContain('<text')
  const picture = await loadImage(files.get(inserted[2]!.source)!)
  const canvas = createCanvas(picture.width, picture.height)
  canvas.getContext('2d').drawImage(picture, 0, 0)
  const { data } = canvas.getContext('2d').getImageData(0, 0, picture.width, picture.height)
  expect([picture.width, picture.height]).toEqual([600, 300])
  expect(data.filter((value, i) => i % 4 === 0 && value < 100).length, 'dark pixels').toBeGreaterThan(500)
})

test('shows the same pages when the Tab key leads back to the document', async ({ page }) => {
  await openTemplate(page, 'report')
  const scroller = page.locator('.pte-scroller')
  const top = () => scroller.evaluate(({ scrollTop }) => Math.round(scrollTop))
  await scroller.evaluate((element) => (element.scrollTop = element.scrollHeight))
  await expect(page.locator('.pte-page-number')).toHaveText('Page 4 of 4')
  const before = await top()
  expect(before).toBeGreaterThan(1000)
  await button(page, 'Keyboard shortcuts').focus()
  await page.keyboard.press('Shift+Tab')
  await expect(page.locator('.ProseMirror')).toBeFocused()
  await page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))))
  expect(await top()).toBe(before)
})

test('moves, resizes and arranges shapes', async ({ page }) => {
  const { keyboard } = page
  await keyboard.type('Text')
  await pick(page, 'Insert a shape', 'Rectangle')
  const shape = async (index = 0) => (await paragraphs(page)).filter(({ type }) => type === 'shape')[index] as never as {
    width: number
    height: number
    placement: { x: number; y: number; wrap: string }
    fill?: string
  }
  const before = await shape()
  // The handles are at the corners and sides.
  await expect(page.locator('.pte-handle')).toHaveCount(8)
  const frame = page.locator('.pte-frame')
  const zoom = (await sheet(page, 1).boundingBox())!.width / 595.28
  await drag(page, frame, 60, 30)
  const moved = await shape()
  expect(moved.placement.x - before.placement.x).toBeCloseTo(60 / zoom, -0.5)
  expect(moved.placement.y - before.placement.y).toBeCloseTo(30 / zoom, -0.5)
  const { x, y, width, height } = (await frame.boundingBox())!
  await page.mouse.move(x + width, y + height)
  await page.mouse.down()
  await page.mouse.move(x + width + 40, y + height + 20, { steps: 4 })
  await page.mouse.up()
  const resized = await shape()
  expect(resized.width - before.width).toBeCloseTo(40 / zoom, -0.5)
  expect(resized.height - before.height).toBeCloseTo(20 / zoom, -0.5)
  await keyboard.press('ArrowRight')
  expect((await shape()).placement.x).toBeGreaterThan(resized.placement.x)

  await pick(page, 'Fill', 'Red')
  await setWrap(page, 'In front of the text')
  await keyboard.press('Escape')
  await pick(page, 'Insert a shape', 'Ellipse')
  await setWrap(page, 'In front of the text')
  const fills = async () => (await paragraphs(page)).flatMap((block) => (block.type === 'shape' ? [block.shape] : []))
  expect(await fills()).toEqual(['rectangle', 'ellipse'])
  await button(page, 'Send backward').click()
  expect(await fills()).toEqual(['ellipse', 'rectangle'])
  await keyboard.press('Delete')
  expect(await fills()).toEqual(['rectangle'])
  await keyboard.press('ControlOrMeta+z')
  expect(await fills()).toEqual(['ellipse', 'rectangle'])
})

test('makes barcodes from the data', async ({ page }) => {
  const { keyboard } = page
  const details = page.locator('.pte-details')
  const form = page.locator(':popover-open')
  const problem = form.locator('.pte-problem')
  const content = form.getByLabel(/^Content: /)
  const insert = async (kind: string) => {
    await button(page, 'Insert a QR code or barcode').click()
    await page.getByRole('menuitem', { name: kind }).click()
  }
  await button(page, 'Add input').click()
  await details.getByLabel('Name').fill('number')
  // What was typed counts, also if the next click is on a button.
  await button(page, 'Add input').click()
  await details.getByLabel('Name').fill('ean')
  await keyboard.press('Enter')
  await details.getByLabel('Sample').fill('4006381333932')
  await keyboard.press('Enter')

  await sheet(page, 1).click({ position: { x: 300, y: 300 } })
  await keyboard.type('a')
  // A new code asks for its content at once.
  await insert('QR code')
  await keyboard.type('https://example.com/{numbre}')
  await keyboard.press('Enter')
  await expect(problem).toHaveText('There is no input called numbre.')
  await content.fill('https://example.com/{number}')
  await keyboard.press('Enter')
  await expect(problem).toHaveCount(0)
  await keyboard.press('Escape')
  // It isn't lost by typing on.
  await keyboard.type('b')
  await insert('EAN-13')
  await content.fill('4006381333932')
  await keyboard.press('Enter')
  await expect(problem).toHaveText('The EAN-13 barcode has the wrong check digit: "4006381333932" should end with 1')
  await content.fill('4006381333931')
  await keyboard.press('Enter')
  await addToField(page, 'Content', 'ean')
  await expect(content).toHaveValue('{ean}')
  await expect(problem).toContainText('With the sample data: The EAN-13 barcode has the wrong check digit')
  await expect(page.locator('.pte-example')).toHaveCount(1)
  await details.getByLabel('Sample').fill('4006381333931')
  await keyboard.press('Enter')
  await expect(page.locator('.pte-example')).toHaveCount(0)

  // QR codes stay squares. The others can also get higher or wider.
  const corner = async (right: number, down: number) => {
    const { x, y, width, height } = (await page.locator('.pte-frame').boundingBox())!
    await dragFrom(page, x + width, y + height, right, down)
  }
  await corner(0, 40)
  const middle = (await page.locator('.pte-frame').boundingBox())!
  await page.mouse.dblclick(middle.x + 20, middle.y + 20)
  await form.getByLabel('Show the content below the bars').uncheck()
  await keyboard.press('Escape')
  const zoom = (await sheet(page, 1).boundingBox())!.width / 595.28
  const [paragraph] = await paragraphs(page)
  const [, qr, , ean] = paragraph?.type === 'paragraph' ? paragraph.content! : []
  const url = [{ text: 'https://example.com/' }, { variable: 'number' }]
  expect(qr).toEqual({ barcode: { kind: 'qr', content: url, width: 72, height: 72 } })
  expect(ean).toEqual({ barcode: { kind: 'ean-13', content: [{ variable: 'ean' }], width: 90, height: expect.closeTo(60 + 40 / zoom, 0) } })
  await page.mouse.click((await sheet(page, 1).boundingBox())!.x + 140 * zoom, middle.y + middle.height - 20)
  await corner(30, 0)
  const { width, height } = (await page.locator('.pte-frame').boundingBox())!
  expect(width / zoom).toBeCloseTo(72 + 30 / zoom, 0)
  expect(height).toBeCloseTo(width, 0)

  // The inputs in codes count as used, and get new names together with them.
  await details.getByLabel('Name').fill('code')
  await keyboard.press('Enter')
  await details.getByRole('button', { name: 'Delete' }).click()
  await expect(details.getByRole('alert')).toBeVisible()
  expect(JSON.stringify(await paragraphs(page))).toContain('{"variable":"code"}')
})

test('changes tables', async ({ page }) => {
  const { keyboard } = page
  await button(page, 'Insert a table').click()
  await button(page, '3 rows, 2 columns').click()
  for (const word of ['Name', 'Price', 'Pen', '2', 'Ink', '7']) {
    await keyboard.type(word)
    await keyboard.press('Tab')
  }
  // Tab in the last cell adds a row.
  expect((await text(page))[0]).toEqual([['Name', 'Price'], ['Pen', '2'], ['Ink', '7'], ['', '']])
  await pick(page, 'Delete', 'Delete row')
  await button(page, 'Add column after').click()
  await keyboard.press('ControlOrMeta+Home')
  await button(page, 'Add row above').click()
  expect((await text(page))[0]).toEqual([['', '', ''], ['Name', '', 'Price'], ['Pen', '', '2'], ['Ink', '', '7']])
  const first = await caret(page)
  await keyboard.press('Tab')
  await keyboard.press('Tab')
  const last = await caret(page)
  await select(page, first, last)
  await button(page, 'Merge cells').click()
  await keyboard.type('List')
  expect((await text(page))[0]?.[0]).toEqual(['List'])
  await button(page, 'Split cell').click()
  expect((await text(page))[0]?.[0]).toEqual(['List', '', ''])

  await button(page, 'Heading row').click()
  await keyboard.press('ControlOrMeta+End')
  await keyboard.press('ArrowUp')
  await button(page, 'Position in the cell').click()
  await page.getByRole('menuitemradio', { name: 'In the middle' }).click()
  for (let i = 0; i < 45; i++) await button(page, 'Add row below').click()
  await expect(page.locator('.pte-page')).toHaveCount(2)
  const [table] = await paragraphs(page)
  expect(table).toMatchObject({ type: 'table', headerRows: 1 })
  expect(table?.type === 'table' && table.rows.at(-1)!.cells[0]).toMatchObject({ verticalAlign: 'middle' })
})
