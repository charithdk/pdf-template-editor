import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { expect, test, type Page } from '@playwright/test'
import { loadTemplate, type ImageBlock, type Input, type Paragraph, type PdfPage } from 'pdf-template-editor/generate'
import {
  addInput,
  button,
  caret,
  choosePdf,
  download,
  drag,
  dropFile,
  focusDocument,
  inputDetails,
  openEmptyPage,
  openPdf,
  openTab,
  openTemplate,
  parityUrl,
  pick,
  readPdf,
  savedDocument,
  saveAndReopen,
  sheet,
  text,
  textOf,
  titleField,
} from './tools.js'

// PDFs that somebody else made, opened and changed in the demo.

/** Clicks on a place on a page, in points from its top left corner. */
const click = (page: Page, x: number, y: number, number = 1) =>
  sheet(page, number).click({ position: { x: (x * 4) / 3, y: (y * 4) / 3 } })

/** Makes an input from the whole line at a place. */
async function makeInput(page: Page, x: number, y: number, name: string): Promise<void> {
  await click(page, x, y)
  await page.keyboard.press('Home')
  await page.keyboard.press('Shift+End')
  await button(page, 'Make the selected text an input').click()
  await page.keyboard.type(name)
  await page.keyboard.press('Enter')
}

test('makes a template from an invoice', async ({ page }) => {
  const { keyboard } = page
  const date = '2026-12-24T09:00:00Z'
  await page.clock.setFixedTime(date)
  await page.goto('/')
  await page.getByLabel('Open a sample').selectOption('Invoice (PDF)')
  await expect(button(page, 'Page')).toBeVisible()
  await makeInput(page, 545, 176, 'invoice.number')
  await makeInput(page, 100, 188, 'customer.name')
  await click(page, 100, 390)
  await button(page, 'Make a list').click()

  // The paragraph gets two more lines, and everything below moves down.
  await click(page, 100, 271)
  await keyboard.press('End')
  const { y } = await caret(page)
  await keyboard.type(' Our people were in your shop on two days, and everything went as we had planned it together.')
  const after = await caret(page)
  expect(after.y).toBeGreaterThan(y + 20)
  await keyboard.press('ControlOrMeta+z')
  await keyboard.press('ControlOrMeta+Shift+z')
  expect(await caret(page)).toEqual(after)

  await button(page, 'Insert a text box').click()
  await keyboard.type('Copy for our files')
  await drag(page, page.locator('.pte-frame'), 160, -340, [0.25, 0])
  await pick(page, 'Fill', 'Very light yellow')
  await keyboard.press('Escape')
  const template = await saveAndReopen(page)
  expect(JSON.stringify(template.document, null, 2)).toMatchSnapshot('invoice-from-pdf.json')

  const items = Array.from({ length: 25 }, (_, i) => ({ description: `Shelf ${i + 1}`, quantity: '1', price: '86.00', amount: '86.00' }))
  const data = { invoice: { number: '2027-001' }, customer: { name: 'Tern Coffee' }, items }
  await button(page, 'Generate').click()
  await button(page, 'JSON').click()
  await page.locator('.data textarea').fill(JSON.stringify(data))
  const expected = Buffer.from(await template.render(data, { date: new Date(date) }))
  const hash = (file: Uint8Array) => createHash('sha256').update(file).digest('hex')
  await expect.poll(async () => hash((await download(page, 'Download PDF')).content)).toBe(hash(expected))
  const pages = await textOf(expected)
  expect(pages).toHaveLength(2)
  for (const text of ['Tern Coffee 2027-001', 'Shelf 16 1 86.00 86.00', 'registered in England']) expect(pages[0]).toContain(text)
  for (const text of ['Description Quantity', 'Shelf 25 1 86.00 86.00', 'registered in England']) expect(pages[1]).toContain(text)
})

test('makes a template for many invoices from one', async ({ page }) => {
  const { keyboard } = page
  const form = page.locator(':popover-open')
  const input = (name: string) => page.locator('.pte-inputs').getByRole('button', { name, exact: true })
  await openPdf(page, 'invoice')
  await addInput(page, 'invoices', { type: 'List' })
  await click(page, 100, 188)
  await button(page, 'Repeat').click()
  await form.getByLabel('The whole page repeats for each of').selectOption('invoices')
  await keyboard.press('Escape')
  await expect(page.locator('.pte-mark-name')).toHaveText('↻ invoices')

  // What becomes an input now belongs to each invoice, and so do its entries.
  await makeInput(page, 545, 176, 'number')
  await makeInput(page, 100, 188, 'customer')
  await click(page, 100, 390)
  await button(page, 'Make a list').click()
  await input('name').click()
  await inputDetails(page).getByRole('button', { name: 'Delete' }).click()
  const template = await saveAndReopen(page)
  const names = ({ name, fields }: Input): unknown => (fields ? { [name]: fields.map(names) } : name)
  expect(template.document.inputs!.map(names)).toEqual([
    { invoices: ['number', 'customer', { items: ['description', 'quantity', 'price', 'amount'] }] },
  ])

  // Each invoice starts on a new page, and the long one goes on there.
  const items = Array.from({ length: 25 }, (_, i) => ({ description: `Shelf ${i + 1}`, quantity: '1', price: 86, amount: 1086 }))
  const invoices = [{ number: 'A-1', customer: 'Tern Coffee', items }, { number: 'A-2', customer: 'Harbour Books', items: items.slice(0, 1) }]
  const pages = await textOf(await template.render({ invoices }))
  expect(pages).toHaveLength(3)
  for (const text of ['Tern Coffee A-1', 'Shelf 1 1 86.00 1,086.00']) expect(pages[0]).toContain(text)
  expect(pages[1]).toContain('Shelf 25 1 86.00 1,086.00')
  for (const text of ['Harbour Books A-2', 'Shelf 1 1 86.00 1,086.00']) expect(pages[2]).toContain(text)
  expect(pages[2]).not.toContain('Shelf 2')
})

test('asks for the password of a locked PDF', async ({ page }) => {
  await openEmptyPage(page)
  await openTab(page, 'Document')
  await choosePdf(page, 'locked')
  const dialog = page.getByRole('dialog', { name: 'Locked PDF' })
  await expect(dialog).toContainText('To open it, enter its password.')
  await dialog.getByRole('button', { name: 'Cancel' }).click()
  await expect(dialog).toBeHidden()
  await expect(titleField(page)).toHaveValue('Untitled')

  await choosePdf(page, 'locked')
  await expect(dialog).toBeVisible()
  const field = dialog.getByLabel('Password')
  for (const wrong of ['wrong', 'as wrong']) {
    await page.keyboard.type(wrong)
    await page.keyboard.press('Enter')
    // It's selected afterwards, so that the next one replaces it.
    await expect.poll(() => field.evaluate((input: HTMLInputElement) => input.selectionEnd! - input.selectionStart!)).toBe(wrong.length)
    await expect(dialog).toContainText("That isn't the password of this PDF.")
  }
  await page.keyboard.type('secret')
  await page.keyboard.press('Enter')
  await expect(titleField(page)).toHaveValue('Contract')
  await expect(dialog).toBeHidden()
})

test('opens the template inside a PDF', async ({ page }) => {
  await openTemplate(page, 'letter')
  const written = await text(page)
  const document = await savedDocument(page)
  await button(page, 'Generate').click()
  await page.getByLabel('Include the template').check()
  let pdf = new Uint8Array()
  // At first, there's still the one without it.
  const inside = async () => {
    pdf = new Uint8Array((await download(page, 'Download PDF')).content)
    return (await loadTemplate(pdf)).document
  }
  await expect.poll(inside).toEqual(document)
  await button(page, 'Design').click()
  await button(page, 'Blank page').click()
  await expect.poll(() => text(page)).toEqual([''])
  await page.setInputFiles('.actions input[type=file]', { name: 'letter.pdf', mimeType: 'application/pdf', buffer: Buffer.from(pdf) })
  await expect.poll(() => text(page)).toEqual(written)
  expect(await savedDocument(page)).toEqual(document)
})

test('writes on a scanned page', async ({ page }) => {
  await openPdf(page, 'scan')
  await click(page, 300, 700)
  await page.keyboard.type('Paid on 6 May')
  const { document } = await saveAndReopen(page)
  const [{ objects, ...scan }] = document.body as [PdfPage]
  expect(scan).toEqual({ type: 'pdf-page', source: expect.stringMatching(/^pdf\//), page: 0, width: 595.28, height: 841.89 })
  expect(objects).toMatchObject([{ type: 'shape', content: [{ content: [{ text: 'Paid on 6 May' }] }], placement: { wrap: 'front' } }])
  await expect(page.locator('.pte-page image')).toHaveCount(1)
})

test('keeps the picture of a scanned page', async ({ page }) => {
  const { keyboard } = page
  const problems: string[] = []
  page.on('console', (message) => message.type() === 'error' && problems.push(message.text()))
  const picture = (number: number) => sheet(page, number).locator('image')
  const position = page.locator('.pte-page-number')
  const goToEnd = () => page.locator('.pte-scroller').evaluate((scroller) => scroller.scrollTo(0, scroller.scrollHeight))
  await openPdf(page, 'scan')
  // Another one would have to be loaded first, and the page would be white until then.
  const shown = await picture(1).elementHandle()
  await button(page, 'Zoom in').click()
  await button(page, 'Zoom out').click()
  expect(await shown!.evaluate(({ isConnected }) => isConnected)).toBe(true)

  await pick(page, 'Page', 'Add an empty page before')
  for (let i = 0; i < 2; i++) await keyboard.press('ControlOrMeta+Enter')
  await sheet(page, 4).click()
  await pick(page, 'Page', 'Add an empty page after')
  await expect(position).toHaveText('Page 5 of 5')
  await keyboard.press('ControlOrMeta+Home')
  await goToEnd()
  await expect(picture(4)).toHaveCount(1)
  // With another page at the start, the scanned one becomes the fifth. It's drawn there, but only for a moment, because
  // the view goes back to the cursor.
  await keyboard.press('ControlOrMeta+Enter')
  await expect(position).toHaveText('Page 2 of 6')
  await goToEnd()
  await expect(picture(5)).toHaveCount(1)
  expect(problems).toEqual([])
})

test('replaces several paragraphs at once', async ({ page }) => {
  const { keyboard } = page
  await openPdf(page, 'variable-font')
  await focusDocument(page)
  await keyboard.press('ControlOrMeta+Home')
  for (let i = 0; i < 3; i++) await keyboard.press('ArrowRight')
  await keyboard.press('Shift+ArrowDown')
  // The window with emojis does that without a key.
  await keyboard.insertText('😀')
  await expect.poll(() => text(page)).toEqual(['Clo😀rkshop is closed on Monday. Orders are sent on Tuesday.'])
  await saveAndReopen(page)
})

test('adds a page to a statement whose font isn’t in the file', async ({ page }) => {
  const { keyboard } = page
  const position = page.locator('.pte-page-number')
  await openPdf(page, 'statement')
  await click(page, 100, 150)
  await keyboard.press('End')
  await keyboard.type(' for November')
  await pick(page, 'Page', 'Add an empty page before')
  await keyboard.type('Dear customer,')
  await expect(position).toHaveText('Page 1 of 3')
  for (let i = 0; i < 3; i++) await keyboard.press('ControlOrMeta+z')
  await expect(button(page, 'Undo')).toBeDisabled()
  await expect(position).toHaveText('Page 1 of 2')
  for (let i = 0; i < 3; i++) await keyboard.press('ControlOrMeta+Shift+z')
  await expect(button(page, 'Redo')).toBeDisabled()
  await saveAndReopen(page)
  await button(page, 'Generate').click()
  await expect(button(page, 'Download PDF')).toBeEnabled()
  const [first, second, third] = await textOf((await download(page, 'Download PDF')).content)
  expect(first).toBe('Dear customer,')
  expect(second).toContain('for November')
  expect(second).toMatch(/Page 2 of 3/)
  expect(third).toMatch(/Page 3 of 3/)
})

test('copies a table from a PDF into another template', async ({ page }) => {
  const { keyboard } = page
  await openPdf(page, 'invoice')
  await click(page, 100, 340)
  await keyboard.press('ControlOrMeta+a')
  await keyboard.press('ControlOrMeta+a')
  await keyboard.press('ControlOrMeta+c')
  await button(page, 'Blank page').click()
  await expect.poll(() => text(page)).toEqual([''])
  await sheet(page, 1).click()
  await keyboard.press('ControlOrMeta+v')
  const { body } = await savedDocument(page)
  // The PDF's own font and the dark colour behind the heading aren't there.
  expect(JSON.stringify(body)).not.toContain('(from PDF)')
  const tables = body.filter((block) => block.type === 'table')
  const [heading, first] = tables[1]!.rows.map((row) => row.cells.map((cell) => (cell.content![0] as Paragraph).content))
  expect(heading![0]).toEqual([{ text: 'Description', size: 10, bold: true }])
  expect(first![0]).toEqual([{ text: 'Oak shelves, oiled, 240 × 30 cm', size: 10, color: '#28323C' }])
})

/** A PDF with a page that somebody has signed. */
/** Puts a small PDF together. Its first object says what it consists of. */
function pdfOf(objects: string[]): Buffer {
  let file = '%PDF-1.7\n'
  const places = objects.map((object, i) => {
    const place = file.length
    file += `${i + 1} 0 obj\n${object}\nendobj\n`
    return `${String(place).padStart(10, '0')} 00000 n \n`
  })
  const start = file.length
  const table = `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n${places.join('')}`
  return Buffer.from(`${file}${table}trailer << /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${start}\n%%EOF\n`)
}

/** A page with one line of text at its top, and what else belongs to it. */
const pageOf = (content: number, size: string, annotations = '', resources = '') =>
  `<< /Type /Page /Parent 2 0 R /MediaBox [${size}] /Contents ${content} 0 R /Annots [${annotations}]
    /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Courier >> >> ${resources} >> >>`

const streamOf = (content: string, entries = '') =>
  `<< ${entries} /Length ${content.length} >>\nstream\n${content}\nendstream`

const lineOf = (text: string, y: number) => streamOf(`BT /F1 10 Tf 30 ${y} Td (${text}) Tj ET`)

async function openMade(page: Page, objects: string[]): Promise<void> {
  await openEmptyPage(page)
  const file = { name: 'a.pdf', mimeType: 'application/pdf', buffer: pdfOf(objects) }
  await page.setInputFiles('.actions input[type=file]', file)
  await expect(button(page, 'Page')).toBeVisible()
}

test('follows and changes the links in a PDF', async ({ page }) => {
  // Each letter is 6 points wide.
  const link = (from: number, to: number, target: string) =>
    `<< /Type /Annot /Subtype /Link /Border [0 0 0] /Rect [${30 + from * 6} 960 ${30 + to * 6} 975] ${target} >>`
  await openMade(page, [
    '<< /Type /Catalog /Pages 2 0 R >>',
    '<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>',
    pageOf(5, '0 0 300 1000', '7 0 R 8 0 R'),
    pageOf(6, '0 0 300 1000'),
    lineOf('More on the next page and on example.com', 963),
    lineOf('The next page', 963),
    link(8, 21, '/Dest [4 0 R /Fit]'),
    link(29, 40, '/A << /S /URI /URI (https://example.com/) >>'),
  ])
  const follow = (letter: number) =>
    sheet(page, 1).click({ position: { x: 40 + letter * 8, y: 46 }, modifiers: ['ControlOrMeta'] })
  await follow(12)
  await expect(page.locator('.pte-page-number')).toHaveText('Page 2 of 2')
  await page.context().route('https://example.com/', (route) => route.fulfill({ body: 'An example' }))
  const [opened] = await Promise.all([page.waitForEvent('popup'), follow(33)])
  await expect.poll(() => opened.url()).toBe('https://example.com/')
  await opened.close()

  await click(page, 30 + 33 * 6, 35)
  await button(page, 'Link').click()
  const address = page.getByLabel('Web or mail address')
  await expect(address).toHaveValue('https://example.com/')
  await address.fill('https://example.org/')
  await button(page, 'Apply').click()
  await saveAndReopen(page)
  await button(page, 'Generate').click()
  const pages = await readPdf((await download(page, 'Download PDF')).content)
  expect(pages.map(({ links }) => links)).toEqual([['#page=2', 'https://example.org/'], []])
})

test('takes images that are dropped on a page of a PDF', async ({ page }) => {
  await openPdf(page, 'invoice')
  const drop = async (x: number, y: number) => {
    const box = (await sheet(page, 1).boundingBox())!
    const place = [box.x + (x * 4) / 3, box.y + (y * 4) / 3] as const
    await dropFile(page, ...place, 'logo.png', 'image/png', readFileSync(parityUrl('images/logo.png')))
  }
  const images = async () => ((await savedDocument(page)).body[0] as PdfPage).objects ?? []
  // Once where the page is empty, and once on a text. The text stays as it is.
  const before = await text(page)
  await drop(150, 450)
  await expect.poll(async () => (await images()).length).toBe(1)
  await drop(100, 271)
  await expect.poll(async () => (await images()).length).toBe(2)
  for (const [i, [x, y]] of ([[150, 450], [100, 271]] as const).entries()) {
    const { width, height, placement } = (await images())[i] as ImageBlock
    expect(placement!.x! + width / 2).toBeCloseTo(x, -0.5)
    expect(placement!.y! + height / 2).toBeCloseTo(y, -0.5)
  }
  expect(await text(page)).toEqual(before)
})

test('goes to the place of a click as soon as a page is ready', async ({ page }) => {
  // Another font has to be loaded for the last page, which can take a while.
  let release = () => {}
  const isReleased = new Promise<void>((resolve) => (release = resolve))
  await page.route(/LiberationSerif/, async (route) => {
    await isReleased
    await route.continue()
  })
  await openMade(page, [
    '<< /Type /Catalog /Pages 2 0 R >>',
    '<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>',
    pageOf(6, '0 0 300 1000'),
    pageOf(7, '0 0 300 1000'),
    pageOf(8, '0 0 300 1000').replace('Courier', 'Times-Roman'),
    lineOf('the first page', 963),
    lineOf('the second page', 963),
    lineOf('another font', 963),
  ])
  await page.locator('.pte-scroller').evaluate((scroller) => scroller.scrollTo(0, scroller.scrollHeight))
  await click(page, 60, 34, 3)
  await page.keyboard.type('x')
  await expect(page.locator('.pte-notice')).toContainText('This page isn’t ready yet.')
  expect(await text(page)).toEqual(['the first page', 'the second page', ''])
  release()
  await expect.poll(() => text(page)).toEqual(['the first page', 'the second page', 'another font'])
  await page.keyboard.type('!')
  expect(await text(page)).toEqual(['the first page', 'the second page', 'another! font'])
})

test('goes on if a page has far too much on it', async ({ page }) => {
  // Drawings in drawings, each of them ten times.
  const names = Array.from({ length: 9 }, (_, i) => `/D${i}`)
  const drawings = names.map((_, i) => {
    return streamOf(i < names.length - 1 ? `${names[i + 1]} Do `.repeat(10) : '0 0 1 1 re f', '/Subtype /Form /BBox [0 0 400 400]')
  })
  await openMade(page, [
    '<< /Type /Catalog /Pages 2 0 R >>',
    '<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>',
    pageOf(6, '0 0 300 400'),
    pageOf(7, '0 0 400 400', '', `/XObject << ${names.map((name, i) => `${name} ${9 + i} 0 R`).join(' ')} >>`),
    pageOf(8, '0 0 300 400'),
    lineOf('the first page', 363),
    streamOf('/D0 Do'),
    lineOf('the last page', 363),
    ...drawings,
  ])
  await expect(sheet(page, 2)).toHaveText('This page can’t be shown here, but it will be in the PDF.')
  // After such a page, the others need a moment, and their font has to be loaded.
  await expect.poll(() => text(page)).toEqual(['the first page', '', 'the last page'])
  for (const number of [3, 1]) {
    await click(page, 35, 35, number)
    await page.keyboard.press('Home')
    await page.keyboard.type(`${number} is `)
  }
  expect(await text(page)).toEqual(['1 is the first page', '', '3 is the last page'])
  await saveAndReopen(page)
  await button(page, 'Generate').click()
  const { content } = await download(page, 'Download PDF')
  expect(await textOf(content)).toEqual(['1 is the first page', '', '3 is the last page'])
  const kept = Buffer.from(content).toString('latin1').match(/\/Subtype\s*\/Form/g)
  expect(kept!.length).toBeGreaterThanOrEqual(names.length)
})

test('warns that changes break the signature of a PDF', async ({ page }) => {
  await openMade(page, [
    '<< /Type /Catalog /Pages 2 0 R /AcroForm << /SigFlags 3 /Fields [5 0 R] >> >>',
    '<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
    pageOf(4, '0 0 300 200', '5 0 R'),
    lineOf('I agree', 150),
    `<< /Type /Annot /Subtype /Widget /FT /Sig /T (Signature) /Rect [0 0 0 0]
      /V << /Type /Sig /Filter /Adobe.PPKLite /ByteRange [0 0 0 0] /Contents <00> >> >>`,
  ])
  const warning = page.getByText('signed')
  await expect(warning).toBeVisible()
  await button(page, 'Hide this message').click()
  await expect(warning).toBeHidden()
})

test('closed templates leave the memory', async ({ page, browserName }) => {
  test.skip(browserName !== 'chromium', 'Other browsers don’t say what is in their memory.')
  const session = await page.context().newCDPSession(page)
  /** How many memories for WebAssembly there are. Every engine and every open PDF has one. */
  const count = async () => {
    const group = { objectGroup: 'memories' }
    await session.send('HeapProfiler.collectGarbage')
    const { result: memory } = await session.send('Runtime.evaluate', { expression: 'WebAssembly.Memory.prototype', ...group })
    const { objects } = await session.send('Runtime.queryObjects', { prototypeObjectId: memory.objectId!, ...group })
    const functionDeclaration = 'function () { return this.length }'
    const { result } = await session.send('Runtime.callFunctionOn', { objectId: objects.objectId!, functionDeclaration })
    await session.send('Runtime.releaseObjectGroup', group)
    return result.value as number
  }
  await openPdf(page, 'statement')
  const before = await count()
  for (const name of ['invoice', 'scan', 'invoice', 'statement']) {
    await openPdf(page, name)
    await click(page, 100, 190)
    await page.keyboard.type('x')
  }
  await expect.poll(count).toBeLessThanOrEqual(before)
})
