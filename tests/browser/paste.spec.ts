import { readdirSync, readFileSync } from 'node:fs'
import { expect, test, type Page } from '@playwright/test'
import { button, focusDocument, openEmptyPage, openTemplate, parityUrl, savedDocument, setWrap, sheet, text } from './tools.js'

const samples = new URL('clipboard/', import.meta.url)
const picture = readFileSync(parityUrl('images/logo.png')).toString('base64')

/** Pastes something that isn't on the clipboard, because browsers let only people put everything there. */
const paste = (page: Page, content: Record<string, string>, files: string[] = []) =>
  page.evaluate(
    ([content, files]) => {
      const clipboardData = new DataTransfer()
      for (const [type, value] of Object.entries(content)) clipboardData.setData(type, value)
      for (const file of files) {
        const bytes = Uint8Array.from(atob(file), (letter) => letter.charCodeAt(0))
        clipboardData.items.add(new File([bytes], 'image.png', { type: 'image/png' }))
      }
      const event = new Event('paste', { bubbles: true, cancelable: true })
      Object.defineProperty(event, 'clipboardData', { value: clipboardData })
      document.querySelector('.ProseMirror')!.dispatchEvent(event)
    },
    [content, files] as const,
  )

for (const file of readdirSync(samples)) {
  const name = file.replace('.html', '')
  test(`pastes from ${name}`, async ({ page }) => {
    await openEmptyPage(page)
    await paste(page, { 'text/html': readFileSync(new URL(file, samples), 'utf8'), 'text/plain': 'not used' })
    await expect.poll(() => text(page)).not.toEqual([''])
    const { body } = await savedDocument(page)
    expect(JSON.stringify(body, null, 2)).toMatchSnapshot(`pasted-${name}.json`)
  })
}

test('pastes text, images and tables where the cursor is', async ({ page }) => {
  const { keyboard } = page
  await openEmptyPage(page)
  await keyboard.press('ControlOrMeta+b')
  await keyboard.type('ab')
  await keyboard.press('ArrowLeft')
  await paste(page, { 'text/plain': 'one' })
  await paste(page, { 'text/html': '<i>two</i> ' })
  expect(await text(page)).toEqual(['aonetwo b'])
  await expect(page.locator('.ProseMirror em')).toHaveText('two')
  await paste(page, { 'text/plain': '1\n2\n' })
  expect(await text(page)).toEqual(['aonetwo 1', '2b'])
  // Text without formatting looks like the letter before it, which wasn't bold.
  await expect(page.locator('.ProseMirror p:last-child strong')).toHaveText('b')

  await paste(page, {}, [picture])
  await expect(page.locator('.pte-page image')).toHaveCount(1)
  await keyboard.press('ControlOrMeta+End')
  await keyboard.press('Enter')
  await button(page, 'Insert a table').click()
  await button(page, '2 rows, 2 columns').click()
  await keyboard.press('Tab')
  // Its cells go into those of the table, which gets another row and column.
  await paste(page, { 'text/html': '<table><tr><td>1<td>2<tr><td>3<td>4<tr><td>5<td>6</table>' })
  expect((await text(page)).at(-2)).toEqual([
    ['', '1', '2'],
    ['', '3', '4'],
    ['', '5', '6'],
  ])
})

test('keeps the document if something can’t be pasted', async ({ page }) => {
  await openEmptyPage(page)
  await page.keyboard.type('ab')
  // It pretends to come from this editor.
  await paste(page, { 'text/html': '<p data-pm-slice="0 0 []" data-template=\'{"align": 5}\'>text</p>' })
  await expect(page.getByRole('alert')).toContainText('the last change wasn’t applied')
  await button(page, 'Try again').click()
  await expect(page.getByRole('alert')).toHaveCount(0)
  await focusDocument(page)
  await page.keyboard.type('c')
  expect(await text(page)).toEqual(['abc'])
})

test('keeps tabs, and says other programs where they are', async ({ page }) => {
  await openEmptyPage(page)
  const tab = '<span class="Apple-tab-span" style="white-space:pre">\t</span>'
  await paste(page, { 'text/html': '<p>Word<span style="mso-tab-count:2">&nbsp;&nbsp;&nbsp; </span>a</p>' })
  await paste(page, { 'text/html': `, Google${tab}b` })
  await paste(page, { 'text/plain': ', Editor\tc' })
  const written = async () => (await savedDocument(page)).body
  expect(await written()).toMatchObject([{ content: [{ text: 'Word\t\ta, Google\tb, Editor\tc' }] }])

  await page.keyboard.press('ControlOrMeta+a')
  const { html, plain } = await page.evaluate(() => {
    const clipboardData = new DataTransfer()
    const event = new Event('copy', { bubbles: true, cancelable: true })
    Object.defineProperty(event, 'clipboardData', { value: clipboardData })
    document.querySelector('.ProseMirror')!.dispatchEvent(event)
    return { html: clipboardData.getData('text/html'), plain: clipboardData.getData('text/plain') }
  })
  expect(plain).toBe('Word\t\ta, Google\tb, Editor\tc')
  expect(html).toContain('Editor<span class="Apple-tab-span" style="white-space: pre;">\t</span>c')
  await page.keyboard.press('ArrowRight')
  await paste(page, { 'text/html': html, 'text/plain': plain })
  expect(await written()).toMatchObject([{ content: [{ text: `${plain}${plain}` }] }])
})

test('copies a barcode into a table', async ({ page }) => {
  const { keyboard } = page
  await openEmptyPage(page)
  await button(page, 'Insert a QR code or barcode').click()
  await page.getByRole('menuitem', { name: 'QR code' }).click()
  await keyboard.type('A-77')
  await keyboard.press('Enter')
  await keyboard.press('Escape')
  await setWrap(page, 'In a line of its own')
  await keyboard.press('ControlOrMeta+c')
  await keyboard.press('ControlOrMeta+End')
  await button(page, 'Insert a table').click()
  await button(page, '1 row, 2 columns').click()
  await keyboard.press('ControlOrMeta+v')
  const { body } = await savedDocument(page)
  const barcode = { kind: 'qr', content: [{ text: 'A-77' }], width: 72, height: 72 }
  expect(body[0]).toMatchObject({ type: 'barcode', ...barcode })
  const table = body.find((block) => block.type === 'table')
  // The paragraph still looks as they do in tables.
  expect(table!.rows[0]!.cells[0]!.content).toEqual([{ type: 'paragraph', style: 'noSpacing', content: [{ barcode }] }])
})

for (const template of ['features', 'codes', 'orders', 'values']) {
  test(`copies the ${template} into another template`, async ({ page }) => {
    const { keyboard } = page
    await openTemplate(page, template)
    await sheet(page, 1).click({ position: { x: 300, y: 300 } })
    await keyboard.type('x')
    await keyboard.press('Backspace')
    await keyboard.press('ControlOrMeta+a')
    await keyboard.press('ControlOrMeta+c')
    const { inputs = [], sample, styles, body } = await savedDocument(page)
    const original = await text(page)
    await button(page, 'Blank page').click()
    await expect.poll(() => text(page)).toEqual([''])
    const { styles: own } = await savedDocument(page)
    await sheet(page, 1).click({ position: { x: 300, y: 300 } })
    await keyboard.press('ControlOrMeta+v')
    await expect.poll(() => text(page)).toEqual(original)
    const copy = await savedDocument(page)
    // The images have other names, and the copy can't have a font that isn't there.
    const isOther = (key: string, value: unknown) => key === 'source' || (key === 'font' && value === 'Tajawal')
    const same = (value: unknown) => JSON.parse(JSON.stringify(value, (key, value) => (isOther(key, value) ? undefined : value)))
    expect(same(copy.body)).toEqual(same(body))
    // Only what the text uses comes along, not what is only in the header.
    expect(copy.inputs).toEqual(inputs.filter(({ name }) => JSON.stringify(body).includes(`"${name}`)))
    expect(sample).toMatchObject(copy.sample!)
    for (const [, style] of JSON.stringify(body).matchAll(/"style":"(.*?)"/g)) {
      // Styles that are there already stay as they are.
      expect(copy.styles[style!]).toEqual(own[style!] ?? styles[style!])
    }
  })
}
