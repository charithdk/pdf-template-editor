import { readFileSync } from 'node:fs'
import { expect, test, type Page } from '@playwright/test'
import { getDocument } from 'pdfjs-dist/legacy/build/pdf.mjs'
import {
  addInput,
  addToField,
  button,
  insertInput,
  openEmptyPage,
  openPdf,
  openTab,
  parityUrl,
  saveAndReopen,
  savedTemplate,
  setStyle,
  sheet,
  text,
} from './tools.js'

// Forms that people fill in in the PDF, and what comes with its pages. Everything here is done as people do it.

type Kind = 'Text' | 'Long text' | 'Check box' | 'Radio button' | 'Dropdown' | 'Signature'

/** Inserts a field at the cursor. The window with its settings opens by itself. */
async function insertField(page: Page, kind: Kind): Promise<void> {
  await button(page, 'Insert a form field').click()
  await page.getByRole('menu', { name: 'Kinds of fields' }).getByRole('menuitem', { name: new RegExp(`^${kind}`) }).click()
  await expect(settings(page)).toBeVisible()
}

/** The window that is open below the toolbar. */
const settings = (page: Page) => page.locator(':popover-open')

/** The fields of a PDF in the order of its pages, as somebody else's software sees them. */
async function fieldsIn(pdf: Uint8Array) {
  const { numPages, getPage } = await open(pdf)
  const pages = await Promise.all(Array.from({ length: numPages }, async (_, i) => (await getPage(i + 1)).getAnnotations()))
  return pages.flat().filter(({ subtype }) => subtype === 'Widget')
}

async function open(file: Uint8Array) {
  const pdf = await getDocument({ data: new Uint8Array(file), verbosity: 0 }).promise
  return {
    numPages: pdf.numPages,
    getPage: (number: number) => pdf.getPage(number),
    info: (await pdf.getMetadata()).info as Record<string, unknown>,
    outline: await pdf.getOutline(),
    files: await Promise.all(
      [...((await pdf.getAttachments()) ?? [])].map(async ([id, { filename, description }]) => {
        const content = (await pdf.getAttachmentContent(id)) as Uint8Array
        return { filename, description, content: Buffer.from(content).toString() }
      }),
    ),
  }
}

test('makes a form from an empty page', async ({ page }) => {
  const { keyboard } = page
  await openEmptyPage(page)

  await keyboard.type('Your name: ')
  await insertField(page, 'Text')
  await settings(page).getByLabel('Has to be filled in').check()
  await keyboard.press('Escape')
  // Typing goes on behind the field.
  await keyboard.press('Enter')

  await keyboard.type('Do you sail?   ')
  await insertField(page, 'Radio button')
  await keyboard.type('Yes')
  await keyboard.press('Enter')
  await keyboard.press('Escape')
  await insertField(page, 'Radio button')
  await expect(settings(page)).toContainText('There are 2.')
  await keyboard.type('Yes')
  await keyboard.press('Enter')
  await expect(settings(page)).toContainText('There is already a button for “Yes”.')
  await settings(page).getByLabel('The answer that this button stands for').fill('No')
  await keyboard.press('Enter')
  await keyboard.press('Escape')
  await keyboard.press('Enter')

  await keyboard.type('Country: ')
  await insertField(page, 'Dropdown')
  await keyboard.type('Ireland = IE\nFrance = FR\nItaly')
  await keyboard.press('Tab')
  await settings(page).getByLabel('Chosen at first').selectOption('France')
  await keyboard.press('Escape')
  await keyboard.press('Enter')

  await insertField(page, 'Check box')
  await expect(settings(page)).toContainText('People who can’t see the form need this.')
  await keyboard.type('Send me the newsletter')
  await keyboard.press('Enter')
  await keyboard.press('Escape')
  await keyboard.press('Enter')

  await keyboard.type('Anything else? ')
  await insertField(page, 'Long text')
  await settings(page).getByLabel('Characters at most').fill('500')
  await keyboard.press('Enter')
  await keyboard.press('Escape')
  await keyboard.press('Enter')
  await keyboard.type('Signature of the member:')
  await keyboard.press('Enter')
  await insertField(page, 'Signature')
  await keyboard.press('Escape')

  // What a box or button stands for is written behind it.
  expect(await text(page)).toEqual([
    'Your name: __________',
    'Do you sail?   ○  Yes   ○  No',
    'Country: FR',
    '☐  Send me the newsletter',
    'Anything else? __________',
    'Signature of the member:',
    '__________',
  ])
  await openTab(page, 'Document')
  await page.getByLabel('Title', { exact: true }).fill('Membership')
  await keyboard.press('Enter')

  const template = await saveAndReopen(page)
  const pdf = await template.render({}, { standards: ['PDF/A-3a', 'PDF/UA-1'] })
  const fields = await fieldsIn(pdf)
  expect(fields.map(({ fieldName, alternativeText, fieldType }) => [fieldName, alternativeText, fieldType])).toEqual([
    ['your_name', 'Your name', 'Tx'],
    ['do_you_sail', 'Do you sail? Yes', 'Btn'],
    ['do_you_sail', 'Do you sail? No', 'Btn'],
    ['country', 'Country', 'Ch'],
    ['send_me_the_newsletter', 'Send me the newsletter', 'Btn'],
    ['anything_else', 'Anything else?', 'Tx'],
    ['signature_of_the_member', 'Signature of the member', 'Sig'],
  ])
  const [name, yes, no, country, newsletter, notes] = fields
  expect(name).toMatchObject({ required: true, multiLine: false })
  expect([yes!.buttonValue, no!.buttonValue, yes!.radioButton]).toEqual(['Yes', 'No', true])
  expect(country).toMatchObject({
    combo: true,
    fieldValue: ['FR'],
    options: [
      { exportValue: 'IE', displayValue: 'Ireland' },
      { exportValue: 'FR', displayValue: 'France' },
      { exportValue: 'Italy', displayValue: 'Italy' },
    ],
  })
  expect(newsletter).toMatchObject({ checkBox: true, required: false })
  expect(notes).toMatchObject({ multiLine: true, maxLen: 500 })
})

test('fills in fields from the data', async ({ page }) => {
  const { keyboard } = page
  await openEmptyPage(page)
  await addInput(page, 'member', { sample: 'Niamh Byrne' })
  await addInput(page, 'plan', { sample: 'family' })
  await addInput(page, 'newsletter', { type: 'Yes or no', sample: 'Yes' })
  await sheet(page, 1).click({ position: { x: 300, y: 300 } })

  await keyboard.type('Name: ')
  await insertField(page, 'Text')
  await keyboard.press('Escape')
  // While a field is selected, an input goes into it.
  await insertInput(page, 'member')
  await button(page, 'Settings of the field').click()
  const value = settings(page).getByLabel('What’s already in it', { exact: true })
  await expect(value).toHaveValue('{member}')
  await addToField(page, 'What’s already in it', 'plan')
  await keyboard.type(' plan')
  await keyboard.press('Enter')
  await expect(value).toHaveValue('{member} {plan} plan')
  await value.fill('{membre}')
  await keyboard.press('Enter')
  await expect(settings(page)).toContainText('There is no input called membre.')
  await keyboard.press('Escape')
  await expect(value).toHaveValue('{member} {plan} plan')
  await keyboard.press('Escape')
  await keyboard.press('Enter')

  await keyboard.type('Plan:   ')
  for (const answer of ['single', 'family']) {
    await insertField(page, 'Radio button')
    await keyboard.type(answer)
    await keyboard.press('Enter')
    await keyboard.press('Escape')
  }
  // For radio buttons, the input decides which one is on.
  await insertInput(page, 'plan')
  await button(page, 'Settings of the field').click()
  await expect(settings(page).getByLabel('Is it on at first?').locator('option:checked')).toHaveText('If plan is “family”')
  await keyboard.press('Escape')
  await keyboard.press('Enter')

  await insertField(page, 'Check box')
  await keyboard.type('Newsletter')
  await keyboard.press('Enter')
  await settings(page).getByLabel('Is it ticked at first?').selectOption('If newsletter is yes')
  await keyboard.press('Escape')

  const template = await saveAndReopen(page)
  const filled = async (data: Record<string, unknown>) =>
    (await fieldsIn(await template.render(data))).map(({ fieldValue, radioButton, buttonValue }) =>
      radioButton ? fieldValue === buttonValue : fieldValue,
    )
  expect(await filled(template.sample)).toEqual(['Niamh Byrne family plan', false, true, expect.not.stringMatching(/^Off$/)])
  expect(await filled({ member: 'Tom', plan: 'single', newsletter: false })).toEqual(['Tom single plan', true, false, 'Off'])
})

test('copies of a field are fields of their own', async ({ page, browserName }) => {
  test.skip(browserName !== 'chromium', 'Only Chromium lets tests use the clipboard.')
  const { keyboard } = page
  await page.context().grantPermissions(['clipboard-read', 'clipboard-write'])
  await openEmptyPage(page)
  await keyboard.type('Name: ')
  await insertField(page, 'Text')
  await keyboard.press('Escape')
  await keyboard.press('ControlOrMeta+a')
  await keyboard.press('ControlOrMeta+c')
  await keyboard.press('ArrowRight')
  await keyboard.press('Enter')
  await keyboard.press('ControlOrMeta+v')
  const names = async () => (await fieldsIn(await (await savedTemplate(page)).render({}))).map(({ fieldName }) => fieldName)
  expect(await names()).toEqual(['name', 'name2'])

  // What is on every page can't have fields.
  await button(page, 'Header').click()
  await keyboard.press('ControlOrMeta+v')
  await expect(page.locator('.pte-notice')).toContainText('Fields to fill in only work in the text of the pages')
  // With wide letters, there's no room for tools that can't be used.
  await expect(page.getByRole('button', { name: 'Insert a form field', includeHidden: true })).toBeDisabled()
  expect(await names()).toEqual(['name', 'name2'])
})

test('puts fields on a page of a PDF', async ({ page }) => {
  const { keyboard } = page
  await openPdf(page, 'invoice')
  // The footer will be on all pages that the invoice gets with more rows.
  await sheet(page, 1).click({ position: { x: 500, y: 1000 } })
  await expect(button(page, 'Insert a form field')).toBeDisabled()
  await sheet(page, 1).click({ position: { x: 120, y: 620 } })
  await keyboard.press('End')
  await insertField(page, 'Check box')
  await keyboard.type('Paid')
  await keyboard.press('Enter')
  await keyboard.press('Escape')
  const [paid] = await fieldsIn(await (await savedTemplate(page)).render({}))
  expect(paid).toMatchObject({ fieldName: 'paid', alternativeText: 'Paid', checkBox: true })
  // Moved with the mouse, it's in another place of the page.
  const frame = page.locator('.pte-frame')
  const before = (await frame.boundingBox())!
  await page.mouse.move(before.x + before.width / 2, before.y + before.height / 2)
  await page.mouse.down()
  await page.mouse.move(before.x + 60, before.y - 80, { steps: 5 })
  await page.mouse.up()
  const [moved] = await fieldsIn(await (await savedTemplate(page)).render({}))
  expect(moved!.rect[1]).toBeGreaterThan(paid!.rect[1] + 30)
})

test('says what the document is, and attaches files', async ({ page }) => {
  const { keyboard } = page
  await openEmptyPage(page)
  await addInput(page, 'member', { sample: 'Niamh Byrne' })
  await sheet(page, 1).click({ position: { x: 300, y: 300 } })
  await setStyle(page, 'Title')
  await keyboard.type('Membership')

  await openTab(page, 'Document')
  const panel = page.locator('.pte-settings')
  const field = (name: string) => panel.getByLabel(name, { exact: true })
  await expect(field('Title of each PDF')).toHaveAttribute('placeholder', 'Untitled')
  await field('Title of each PDF').fill('Membership of ')
  await addToField(page, 'Title of each PDF', 'member')
  await field('Author').fill('Harbour Sailing Club')
  await field('Keywords').fill('sailing, membership')
  await keyboard.press('Enter')
  await field('Bookmarks').selectOption('shown')

  const chooseFiles = async (name: string, files: { name: string; content: Buffer }[]) => {
    const [chooser] = await Promise.all([page.waitForEvent('filechooser'), button(page, name).click()])
    await chooser.setFiles(files.map(({ name, content }) => ({ name, mimeType: '', buffer: content })))
  }
  const [terms, prices] = ['declaration.txt', 'parts.csv'].map((name) => ({ name, content: readFileSync(parityUrl(`attachments/${name}`)) }))
  await chooseFiles('Attach files…', [terms!, prices!])
  await expect(panel.locator('.pte-file-name')).toHaveText(['declaration.txt', 'parts.csv'])
  // The same one isn't attached twice, but another one with the same name is.
  await chooseFiles('Attach files…', [terms!])
  await expect(page.locator('.pte-notice')).toHaveText('This file is already attached.')
  await chooseFiles('Attach files…', [{ name: 'parts.csv', content: Buffer.from('a,b\n1,2\n') }])
  await expect(panel.locator('.pte-file-name')).toHaveText(['declaration.txt', 'parts.csv', 'parts (2).csv'])

  await button(page, 'parts (2).csv').click()
  await field('Name in the PDF').fill('parts.csv')
  await keyboard.press('Enter')
  await expect(panel).toContainText('There is already a file with this name.')
  await field('Name in the PDF').fill('prices.csv')
  await keyboard.press('Enter')
  await field('Description').fill('What everything costs')
  await keyboard.press('Enter')
  await field('What it has to do with the document').selectOption('Has the data that it shows')
  await chooseFiles('Another file…', [{ name: 'new.csv', content: Buffer.from('a,b\n3,4\n') }])
  await button(page, 'parts.csv').click()
  await button(page, 'Remove').click()
  await expect(panel.locator('.pte-file-name')).toHaveText(['declaration.txt', 'prices.csv'])

  const template = await saveAndReopen(page)
  await expect(panel.locator('.pte-file-name')).toHaveText(['declaration.txt', 'prices.csv'])
  await expect(field('Title of each PDF')).toHaveValue('Membership of {member}')
  const { info, outline, files } = await open(await template.render(template.sample))
  expect(info).toMatchObject({ Title: 'Membership of Niamh Byrne', Author: 'Harbour Sailing Club', Keywords: 'sailing, membership' })
  expect(outline.map(({ title }) => title)).toEqual(['Membership'])
  expect(files).toEqual([
    // Without a description, pdf.js shows the name.
    { filename: 'declaration.txt', description: 'declaration.txt', content: terms!.content.toString() },
    { filename: 'prices.csv', description: 'What everything costs', content: 'a,b\n3,4\n' },
  ])
})
