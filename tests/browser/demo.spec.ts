import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { expect, test, type Page } from '@playwright/test'
import { loadTemplate } from 'pdf-template-editor/generate'
import { getDocument, PermissionFlag } from 'pdfjs-dist/legacy/build/pdf.mjs'
import {
  button,
  download,
  openEmptyPage,
  openTab,
  openTemplate,
  parityUrl,
  readJson,
  readPdf,
  setStyle,
  sheet,
  text,
  textOf,
  titleField,
} from './tools.js'

const field = (page: Page, name: string) => page.locator('.form').getByLabel(name, { exact: true })

test('writes an invoice, fills it in and makes the PDF', async ({ page }) => {
  const { keyboard } = page
  const details = page.locator('.pte-details')
  await openEmptyPage(page)
  await setStyle(page, 'Title')
  await keyboard.type('Invoice')
  await keyboard.press('Enter')
  await keyboard.type('For ')

  // An input for the customer's name
  await button(page, 'Add input').click()
  await keyboard.type('customer name')
  await keyboard.press('Enter')
  await details.getByLabel('Sample').fill('Ada Lovelace')
  await details.getByLabel('Required').check()
  await button(page, 'Insert customer_name').click()
  await keyboard.press('Enter')

  // A list, and a table with a row for each of its entries
  await button(page, 'Add input').click()
  await keyboard.type('items')
  await keyboard.press('Enter')
  await details.getByLabel('Type').selectOption('List')
  await button(page, 'Add field to items').click()
  await keyboard.type('price')
  await keyboard.press('Enter')
  await details.getByLabel('Type').selectOption('Number')
  await button(page, 'Insert table for items').click()
  const [title, customer, table] = await text(page)
  expect([title, customer]).toEqual(['Invoice', 'For {customer_name}'])
  expect(table).toHaveLength(2)

  await button(page, 'Generate').click()
  await field(page, 'Customer name *').fill('')
  await expect(page.locator('.problems')).toContainText('customer_name is missing')
  await expect(button(page, 'Download PDF')).toBeDisabled()
  await field(page, 'Customer name *').fill('Zoë & Söhne')
  const items = page.locator('fieldset')
  while ((await items.locator('.entry').count()) < 2) await button(page, 'Add an entry to Items').click()
  for (const [i, [name, price]] of [['Pen', '12.50'], ['Ink', '7']].entries()) {
    const entry = items.locator('.entry').nth(i)
    await entry.getByLabel('Name').fill(name!)
    await entry.getByLabel('Price').fill(price!)
  }
  const words = async () => textOf((await download(page, 'Download PDF')).content)
  expect(await words()).toEqual(['Invoice For Zoë & Söhne Name Price Pen 12.50 Ink 7'])
  // The page still shows the last PDF for a moment. The new one is what people get.
  await items.getByLabel('Name').first().fill('Pencil')
  expect(await words()).toEqual(['Invoice For Zoë & Söhne Name Price Pencil 12.50 Ink 7'])
})

const hash = (file: Uint8Array) => createHash('sha256').update(file).digest('hex')
const hashOfPdf = async (page: Page): Promise<string> => hash((await download(page, 'Download PDF')).content)

test('fills in dates, answers, photos and lists in lists', async ({ page }) => {
  const date = '2026-12-24T09:00:00Z'
  await page.clock.setFixedTime(date)
  await openTemplate(page, 'orders')
  await button(page, 'Generate').click()
  await button(page, 'Clear').click()
  const problems = page.locator('.problems li')
  await expect(problems).toHaveText(['customer.name is missing', 'from is missing', 'to is missing', 'orders needs at least one entry'])

  await field(page, 'Customer name *').fill('Ada')
  await field(page, 'Customer member').selectOption('No')
  await field(page, 'From *').fill('2026-10-01')
  await field(page, 'To *').fill('2026-12-24')
  await button(page, 'Add an entry to Orders').click()
  await field(page, 'Number *').fill('A-1')
  await field(page, 'Date *').fill('2026-12-03')
  await field(page, 'Total *').fill('24.60')
  await field(page, 'Gift').selectOption('Yes')
  await expect(problems).toHaveText(['orders[0].items needs at least one entry'])
  const add = button(page, 'Add an entry to Items')
  for (let i = 0; i < 3; i++) await add.click()
  await button(page, 'Remove entry 2 of Items').click()
  for (const [i, name] of ['Poster', 'Lamp'].entries()) {
    await field(page, 'Name *').nth(i).fill(name)
    await field(page, 'Quantity *').nth(i).fill('1')
    for (const amount of ['Price *', 'Amount *']) await field(page, amount).nth(i).fill('12.30')
  }
  const [photo, other] = [0, 1].map((i) => field(page, 'Photo').nth(i))
  // Only the form scrolls, and not the whole page.
  await other!.focus()
  expect(await page.evaluate(() => document.scrollingElement!.scrollTop)).toBe(0)
  await photo!.setInputFiles(fileURLToPath(parityUrl('images/hills.jpg')))
  await other!.setInputFiles(fileURLToPath(parityUrl('images/logo.png')))
  // Otherwise, browsers wouldn't notice when somebody chooses the same file again.
  await expect(other!).toHaveValue('')
  await button(page, 'Remove the image').nth(1).click()

  const image = readFileSync(parityUrl('images/hills.jpg')).toString('base64')
  const amounts = { quantity: '1', price: '12.30', amount: '12.30' }
  const items = [{ name: 'Poster', ...amounts, photo: `data:image/jpeg;base64,${image}` }, { name: 'Lamp', ...amounts }]
  const orders = [{ number: 'A-1', date: '2026-12-03', total: '24.60', gift: true, items }]
  const data = { customer: { name: 'Ada', member: false }, from: '2026-10-01', to: '2026-12-24', orders }
  const template = await loadTemplate(readFileSync(parityUrl('out/orders.pdftemplate')))
  const expected = hash(await template.render(data, { date: new Date(date) }))
  expect(await hashOfPdf(page)).toBe(expected)
  await button(page, 'JSON').click()
  expect(JSON.parse(await page.getByLabel('Data as JSON').inputValue())).toEqual(data)
})

test('makes exactly the same PDFs as all other libraries', async ({ page }) => {
  const expected = readJson('expected.json')
  await page.clock.setFixedTime(readJson('cases.json').date)
  await page.goto('/')
  await button(page, 'Generate').click()
  const version = page.getByLabel('PDF version')
  const options = ['Archivable (PDF/A)', 'Accessible (PDF/UA)', 'Include the template'].map((name) => page.getByLabel(name))
  const [archivable, accessible, hasTemplate] = options
  const expectPdf = async (name: string) => expect(await hashOfPdf(page), name).toBe(expected[name].sha256)
  await expectPdf('invoice')
  await version.selectOption('PDF 2.0')
  await expectPdf('pdf-2.0')
  await archivable!.check()
  await accessible!.check()
  await expectPdf('invoice-a4-ua2')
  await hasTemplate!.check()
  await expectPdf('invoice-a4f-ua2')
  await version.selectOption('PDF 1.7')
  await expectPdf('invoice-a3a-ua1')

  // An invoice that fills many pages
  for (const option of options) await option.uncheck()
  await button(page, 'JSON').click()
  await page.getByLabel('Data as JSON').fill(readFileSync(parityUrl('out/1000-rows.json'), 'utf8'))
  await expectPdf('invoice-1000-rows')
  // These have images, fields, attached files, and fonts that the first template doesn't use.
  const samples = {
    Orders: 'orders',
    Letter: 'letter',
    Certificate: 'certificate',
    'Membership form': 'form',
    'Sales report': 'sales',
    'Care guide': 'manual',
  }
  for (const [sample, name] of Object.entries(samples)) {
    await page.getByLabel('Open a sample').selectOption(sample)
    // It takes a moment to open.
    await expect(() => expectPdf(name)).toPass({ timeout: 10_000 })
  }
})

test('locks a PDF, attaches the data, and shows code that does the same', async ({ page }, testInfo) => {
  await openTemplate(page, 'form')
  await button(page, 'Generate').click()
  // The page has a PDF now, without a password. People must not get this one later.
  await expect(button(page, 'Download PDF')).toBeEnabled()
  const archivable = page.getByLabel('Archivable (PDF/A)')
  await archivable.check()
  await page.getByLabel('Attach the data').check()
  await page.getByLabel('Password').fill('secret')
  await page.getByLabel('What people can do with the PDF').selectOption('Only printing and filling in')
  await expect(archivable).toBeDisabled()
  await expect(archivable).not.toBeChecked()
  await expect(page.locator('.note')).toContainText('can’t be archivable')
  await field(page, 'Member name *').fill('Ada Lovelace')

  /** What pdf.js reads from a PDF. */
  const read = async (content: Uint8Array) => {
    const pdf = await getDocument({ data: new Uint8Array(content), password: 'secret', verbosity: 0 }).promise
    const { items } = await (await pdf.getPage(1)).getTextContent()
    const [id] = (await pdf.getAttachments())!.keys()
    const data = JSON.parse(new TextDecoder().decode((await pdf.getAttachmentContent(id!))!))
    return { text: items.map((item) => ('str' in item ? item.str : '')).join(' '), data, rights: await pdf.getPermissions() }
  }
  const file = await download(page, 'Download PDF')
  expect(file.name).toBe('membership-form.pdf')
  const made = await read(file.content)
  expect(made.text).toContain('Ada Lovelace')
  expect(made.data.member.name).toBe('Ada Lovelace')
  expect(made.rights).toContain(PermissionFlag.FILL_INTERACTIVE_FORMS)
  expect(made.rights).not.toContain(PermissionFlag.COPY)

  await button(page, 'Use elsewhere').click()
  for (const name of ['membership-form.pdftemplate', 'membership-form.json']) {
    writeFileSync(testInfo.outputPath(name), (await download(page, name)).content)
  }
  const code = await page.locator('figure pre').innerText()
  const env = { ...process.env, PDF_PASSWORD: 'secret' }
  execFileSync(process.execPath, ['--input-type=module', '--eval', code], { cwd: testInfo.outputDir, env })
  expect(await read(readFileSync(testInfo.outputPath('membership-form.pdf')))).toEqual(made)
})

test('shows code that makes the same file', async ({ page }, testInfo) => {
  await openTemplate(page, 'letter')
  await button(page, 'Generate').click()
  await page.getByLabel('PDF version').selectOption('PDF 2.0')
  await page.getByLabel('Accessible (PDF/UA)').check()
  await page.getByLabel('Attach the data').check()
  await button(page, 'Use elsewhere').click()
  const code = page.locator('figure pre')
  const names = { Java: '.withStandards(Standard.PDF_UA_2)', Python: 'standards=["PDF/UA-2"]', 'C#': '[Standard.PdfUA2]', Go: '(pdftemplate.PDFUA2)' }
  for (const [language, line] of Object.entries(names)) {
    await button(page, language).click()
    await expect(code).toContainText(line)
  }
  await button(page, 'Design').click()
  await button(page, 'Use elsewhere').click()
  await expect(button(page, 'Go')).toHaveAttribute('aria-pressed', 'true')

  await button(page, 'JavaScript').click()
  await page.getByLabel('Compare the file with the one from this page').check()
  const sum = await page.locator('code', { hasText: /^[\da-f]{64}$/ }).innerText()
  const files = await page.getByRole('button', { name: /^offer\./ }).allInnerTexts()
  for (const name of files) writeFileSync(testInfo.outputPath(name), (await download(page, name)).content)
  execFileSync(process.execPath, ['--input-type=module', '--eval', await code.innerText()], { cwd: testInfo.outputDir })
  expect(hash(readFileSync(testInfo.outputPath('offer.pdf')))).toBe(sum)
})

test('only offers PDFs that the template can make', async ({ page }) => {
  const archivable = page.getByLabel('Archivable (PDF/A)')
  const accessible = page.getByLabel('Accessible (PDF/UA)')
  await openTemplate(page, 'faults')
  await button(page, 'Generate').click()
  await expect(accessible).toBeDisabled()
  await expect(archivable).toBeEnabled()
  await expect(page.locator('.note')).toContainText('The tab “Checks” on the Design page helps')
  await page.getByLabel('Open a sample').selectOption('Invoice (PDF)')
  await expect(archivable).toBeDisabled()
  await expect(page.locator('.note')).toContainText('With pages of an existing PDF')
  await page.getByLabel('Open a sample').selectOption('Invoice')
  await expect(archivable).toBeEnabled()
  await expect(accessible).toBeEnabled()
  await expect(page.locator('.note')).toHaveCount(0)
})

test('shows every letter where it is in the PDF', async ({ page }) => {
  await openTemplate(page, 'languages')

  /** Where the glyphs start, in points from the top left corner. */
  const drawn = await page.evaluate(() =>
    [...document.querySelectorAll<SVGPathElement>('.pte-page path[transform]')].flatMap((path) => {
      const line = path.parentElement as unknown as SVGGElement
      const matrix = line.transform.baseVal.consolidate()!.matrix.multiply(path.transform.baseVal.consolidate()!.matrix)
      return [...path.getAttribute('d')!.matchAll(/M(\S+) (-?[\d.]+)/g)].map(([, x, y]) => {
        const point = new DOMPoint(Number(x), Number(y)).matrixTransform(matrix)
        return [point.x, point.y] as const
      })
    }),
  )
  await button(page, 'Generate').click()
  await expect(button(page, 'Download PDF')).toBeEnabled()
  const [pdf] = await readPdf((await download(page, 'Download PDF')).content)
  const pieces = pdf!.items.filter((item) => item.str.trim())
  expect(pieces.length).toBeGreaterThan(50)
  const height = pdf!.view[3]!
  const missing = pieces.filter(({ transform: [, , , , x, y] }) =>
    drawn.every(([left, top]) => Math.hypot(left - x, top - (height - y)) > 0.1),
  )
  expect(missing.map((item) => item.str)).toEqual([])
})

test('opens saved templates and refuses other files', async ({ page }) => {
  await openEmptyPage(page)
  await page.keyboard.type('Kept')
  await openTab(page, 'Document')
  await titleField(page).fill('My letter')
  const file = await download(page, 'Save file')
  expect(file.name).toBe('my-letter.pdftemplate')

  await page.getByLabel('Open a sample').selectOption('Invoice')
  await expect(titleField(page)).toHaveValue('Invoice')
  const open = (content: Uint8Array) =>
    page.setInputFiles('.actions input[type=file]', { name: 'a.pdftemplate', mimeType: '', buffer: Buffer.from(content) })
  await open(file.content)
  await expect(titleField(page)).toHaveValue('My letter')
  expect(await text(page)).toEqual(['Kept'])

  await open(new Uint8Array([110, 111]))
  await expect(page.getByRole('alert')).toContainText('This file can\'t be opened.')
  expect(await text(page)).toEqual(['Kept'])
})

test('says what helps if the site has changed since the page was opened', async ({ page }) => {
  await openEmptyPage(page)
  await page.keyboard.type('Kept')
  // Nothing that the page still has to load is there any more.
  await page.route('**/assets/*', (route) => route.fulfill({ status: 404 }))
  page.on('dialog', (dialog) => dialog.accept())
  const advice = 'can\'t be opened right now. If you have changed something, save your file. Then reload the page and try again.'
  for (const sample of ['Certificate', 'Invoice (PDF)']) {
    await page.getByLabel('Open a sample').selectOption(sample)
    await expect(page.getByRole('alert')).toHaveText(`This sample ${advice}`)
    expect(await text(page)).toEqual(['Kept'])
    await download(page, 'Save file')
    await expect(page.getByRole('alert')).toBeHidden()
  }
  await page.setInputFiles('.actions input[type=file]', fileURLToPath(new URL('../pdfs/invoice.pdf', import.meta.url)))
  await expect(page.getByRole('alert')).toHaveText(`This file ${advice}`)
  expect(await text(page)).toEqual(['Kept'])

  // A file has all of its fonts inside, so it can't be saved without one of them.
  await page.getByRole('button', { name: /^Font: / }).click()
  await page.getByRole('menuitemradio', { name: 'Liberation Mono' }).click()
  await expect(page.locator('.pte-notice')).toContainText('A font could not be loaded.')
  await page.keyboard.type(' too')
  await button(page, 'Save file').click()
  await expect(page.getByRole('alert')).toHaveText('This template can\'t be saved. The font Liberation Mono could not be loaded.')
  await sheet(page, 1).click()
  await page.keyboard.press('ControlOrMeta+z')
  expect(await text(page)).toEqual(['Kept'])
  await download(page, 'Save file')
})

test('has the licences of everything in it', async ({ page }) => {
  await page.goto('/')
  await button(page, 'Use elsewhere').click()
  const link = page.getByRole('link', { name: 'their own licences' })
  const [licences] = await Promise.all([page.waitForEvent('popup'), link.click()])
  // The interface, the editor's text, the engine, the reader and the fonts
  for (const name of ['react-dom', 'prosemirror-view', 'skrifa', 'hayro-syntax', 'Carlito']) {
    await expect(licences.locator('body')).toContainText(name)
  }
})
