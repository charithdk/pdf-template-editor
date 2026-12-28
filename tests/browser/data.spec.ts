import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { expect, test, type Page } from '@playwright/test'
import type { Table } from 'pdf-template-editor/generate'
import {
  addInput,
  button,
  describeInput,
  inputDetails,
  insertInput,
  openEmptyPage,
  openTab,
  openTemplate,
  parityUrl,
  saveAndReopen,
  savedDocument,
  setStyle,
  textOf,
  titleField,
} from './tools.js'

// What the data decides: how often something is there, whether it's there at all, and how a value is written.

/** The names beside what repeats and what has a condition, from the top of the document to its end. */
const marks = (page: Page) => page.locator('.pte-mark-name')

test('writes an overview with a part for each order', async ({ page }) => {
  const { keyboard } = page
  const type = (text: string) => keyboard.type(text)
  await openEmptyPage(page)
  await openTab(page, 'Document')
  await titleField(page).fill('Your orders')
  await openTab(page, 'Inputs')
  await addInput(page, 'date', { type: 'Date', sample: '2026-12-24', required: true })
  await addInput(page, 'member', { type: 'Yes or no', sample: 'Yes' })
  await addInput(page, 'orders', { type: 'List' })
  await button(page, 'name').click()
  await inputDetails(page).getByLabel('Name').fill('number')
  await keyboard.press('Enter')
  await describeInput(page, { sample: 'A-1' })
  await addInput(page, 'total', { type: 'Number', sample: '1290.5', list: 'orders' })
  await addInput(page, 'sent', { type: 'Date', sample: '2026-12-21', list: 'orders' })
  await addInput(page, 'items', { type: 'List', list: 'orders' })
  await button(page, 'name').click()
  await describeInput(page, { sample: 'Poster' })

  await setStyle(page, 'Title')
  await type('Your orders until ')
  await insertInput(page, 'date')
  await keyboard.press('Enter')
  await type('Thank you for being a member.')
  await button(page, 'Show if').click()
  await page.getByLabel('Input', { exact: true }).selectOption('member')
  await expect(page.getByLabel('Comparison')).toHaveValue('yes')
  await keyboard.press('Escape')
  // The condition goes on below, until there's an empty line.
  await keyboard.press('Enter')
  await keyboard.press('Enter')
  await setStyle(page, 'Heading 1')
  await type('Order ')
  await button(page, 'Repeat').click()
  await page.getByLabel('This paragraph repeats for each of').selectOption('orders')
  await keyboard.press('Escape')
  await insertInput(page, 'orders.number')
  await type(': ')
  await insertInput(page, 'orders.total')
  await expect(marks(page)).toHaveText(['if member is yes', '↻ orders'])
  // The amount is what is in front of the cursor.
  await keyboard.press('Shift+ArrowLeft')
  await button(page, 'Format').click()
  await page.getByLabel('Currency').selectOption('EUR')
  await page.getByRole('menuitemradio', { name: /^€1,290.50 ?Money$/ }).click()
  await keyboard.press('ArrowRight')
  await keyboard.press('Enter')

  await type('This was ordered in our shop. Sent on ')
  await insertInput(page, 'orders.sent')
  await type('.')
  for (let i = 0; i < 'Sent on ..'.length; i++) await keyboard.press('Shift+ArrowLeft')
  await button(page, 'Show if').click()
  await page.getByLabel('Input', { exact: true }).selectOption('orders.sent')
  await expect(page.getByLabel('Comparison')).toHaveValue('given')
  await keyboard.press('Escape')
  await keyboard.press('ArrowRight')
  await keyboard.press('Enter')
  await button(page, 'Insert table for orders.items').click()
  await keyboard.press('ArrowDown')
  await expect(marks(page)).toHaveText(['if member is yes', '↻ orders', '↻ orders.items'])

  // A mark leads to what it's about.
  await marks(page).nth(1).click()
  await expect(page.getByLabel('What', { exact: true }).locator('option:checked')).toHaveText('The part for each of orders')
  await page.getByLabel('Start each one on a new page').check()
  await keyboard.press('Escape')
  // Below everything that repeats
  await keyboard.press('ControlOrMeta+End')
  await type('Something is wrong? Write to orders@example.com.')
  const template = await saveAndReopen(page)
  expect(JSON.stringify(template.document, null, 2)).toMatchSnapshot('orders.json')

  const orders = [
    { number: 'A-1', total: 1290.5, sent: '2026-12-21', items: [{ name: 'Poster' }, { name: 'Lamp' }] },
    { number: 'A-2', total: '20', items: [{ name: 'Pen' }] },
    { number: 'A-3', total: -5, sent: new Date(2026, 11, 23, 18, 30), items: [] },
  ]
  const words = async (data: Record<string, unknown>) => textOf(await template.render(data))
  const end = 'Something is wrong? Write to orders@example.com.'
  expect(await words({ date: '2027-01-04', member: false, orders })).toEqual([
    'Your orders until January 4, 2027 Order A-1: €1,290.50 This was ordered in our shop. Sent on December 21, 2026. Name Poster Lamp',
    'Order A-2: €20.00 This was ordered in our shop. Name Pen',
    `Order A-3: -€5.00 This was ordered in our shop. Sent on December 23, 2026. Name ${end}`,
  ])
  expect(await words({ date: '2027-01-04', member: true })).toEqual([
    `Your orders until January 4, 2027 Thank you for being a member. ${end}`,
  ])
})

test('changes when something is shown, and what repeats', async ({ page }) => {
  const { keyboard } = page
  const form = page.locator(':popover-open')
  await openTemplate(page, 'orders')
  const names = ['if customer.member is yes', '↻ orders', '↻ orders.items', 'if delivery is more than 0', 'if gift is yes', '↻ orders', 'if sent is missing']
  await expect(marks(page)).toHaveText(names)
  /** The row for the delivery. */
  const row = async () => {
    const [table] = (await savedDocument(page)).body.flatMap((block) => (block.type === 'section' ? (block.content ?? []) : [])).filter(({ type }) => type === 'table')
    return (table as Table).rows[2]!
  }

  // Only one of two conditions has to be true.
  await marks(page).nth(3).click()
  await expect(form).toContainText('It is only there if this is true:')
  const value = form.getByLabel('Value')
  await expect(value).toHaveValue('0')
  await value.fill('ten')
  await keyboard.press('Enter')
  await expect(form.getByRole('alert')).toHaveText('Write a number like 1234.5.')
  await value.fill('10')
  await form.getByRole('button', { name: 'Add another' }).click()
  await form.getByLabel('How many have to be true').selectOption('one of these is true:')
  const second = form.locator('.pte-test').nth(1)
  await second.getByLabel('Input').selectOption('orders.gift')
  await keyboard.press('Escape')
  const gift = { input: 'orders.gift', is: 'yes' }
  expect((await row()).when).toEqual({ any: [{ input: 'orders.delivery', is: 'more-than', value: 10 }, gift] })
  names[3] = 'if delivery is more than 10 or gift is yes'
  await expect(marks(page)).toHaveText(names)

  // Without the first one, there's only one left, and then none.
  await marks(page).nth(3).click()
  await form.getByRole('button', { name: 'Remove this' }).first().click()
  await form.getByRole('button', { name: 'Remove this' }).click()
  await expect(form).toHaveCount(0)
  expect((await row()).when).toBeUndefined()
  await expect(marks(page)).toHaveCount(names.length - 1)
  await keyboard.press('ControlOrMeta+z')
  expect((await row()).when).toEqual({ any: [gift] })

  // What shows fields of a list has to repeat for it.
  await marks(page).nth(1).click()
  await form.getByLabel(/repeats for each of$/i).selectOption('Nothing. It’s there once.')
  await expect(form.getByRole('alert')).toHaveText('It uses fields of orders, so it has to repeat for orders.')
  await keyboard.press('Escape')

  // Inputs in conditions are in use.
  await openTab(page, 'Inputs')
  await button(page, 'customer.member').click()
  await inputDetails(page).getByLabel('Type').selectOption('Text')
  await expect(inputDetails(page).getByRole('alert')).toContainText('customer.member is used in a condition, and that doesn’t work with this type.')
  await inputDetails(page).getByRole('button', { name: 'Delete' }).click()
  await expect(inputDetails(page).getByRole('alert')).toHaveText('customer.member is used once in the document. Remove it there first.')
})

test('takes a photo from the data', async ({ page }) => {
  const { keyboard } = page
  const hills = readFileSync(parityUrl('images/hills.jpg'))
  await openEmptyPage(page)
  await keyboard.type('Photo: ')
  const [chooser] = await Promise.all([page.waitForEvent('filechooser'), button(page, 'Insert an image').click()])
  await chooser.setFiles(fileURLToPath(parityUrl('images/logo.png')))
  await expect(page.locator('.pte-page image')).toHaveCount(1)
  await button(page, 'Make the selected image an input').click()
  await keyboard.type('photo')
  await keyboard.press('Enter')
  await expect(inputDetails(page).getByRole('img', { name: 'Sample of photo' })).toBeVisible()
  await page.getByTitle('Another image, or one from the data').click()
  await page.getByLabel('If it has other proportions').selectOption('Fill the room, and cut off the rest')
  await page.getByLabel('What always stays').selectOption('Top')
  await keyboard.press('Escape')
  const template = await saveAndReopen(page)
  const image = { variable: 'photo', width: 60, height: 60, fit: 'cover', anchor: 'top' }
  expect(template.document.body).toEqual([{ type: 'paragraph', content: [{ text: 'Photo: ' }, { image }] }])
  const has = async (photo?: unknown) => Buffer.from(await template.render({ photo })).includes(hills)
  expect(await has(hills)).toBe(true)
  expect(await has(`data:image/jpeg;base64,${hills.toString('base64')}`)).toBe(true)
  // The logo is only the sample.
  expect(await has(template.sample.photo)).toBe(false)
  expect(await has()).toBe(false)
})

test('writes numbers, dates and answers in formats of their own', async ({ page }) => {
  const { keyboard } = page
  const form = page.locator(':popover-open')
  const now = form.locator('.pte-now')
  /** Inserts an input, and opens the window for its format. */
  const start = async (name: string) => {
    await insertInput(page, name)
    await keyboard.press('Shift+ArrowLeft')
    await button(page, 'Format').click()
    await form.getByRole('button', { name: 'Your own format' }).click()
  }
  const finish = async () => {
    await keyboard.press('Escape')
    await keyboard.press('ArrowRight')
    await keyboard.press('Enter')
  }
  await openEmptyPage(page)
  await addInput(page, 'balance', { type: 'Number', sample: '-1234.5' })
  await addInput(page, 'day', { type: 'Date', sample: '2026-12-24' })
  await addInput(page, 'paid', { type: 'Yes or no', sample: 'Yes' })

  await start('balance')
  await expect(now).toHaveText('Now: -1234.5')
  await form.getByLabel('In front').fill('CHF ')
  await keyboard.press('Enter')
  await form.getByLabel('Decimals').selectOption('3')
  await form.getByLabel('Digits').selectOption('1’234’567.89')
  await form.getByLabel('Below zero').selectOption('(CHF\u00A05.000)')
  await expect(now).toHaveText('Now: (CHF 1’234.500)')
  await form.getByLabel('No zeros at the end').check()
  await expect(now).toHaveText('Now: (CHF 1’234.5)')
  await finish()

  await start('day')
  await expect(now).toHaveText('Now: December 24, 2026')
  const pattern = form.getByLabel('Pattern')
  await pattern.fill('EEE d.M.yyyy at noon')
  await keyboard.press('Enter')
  await expect(form.getByRole('alert')).toContainText('has t in it, which means nothing')
  await pattern.fill("EEE d.M.yyyy 'at noon'")
  await keyboard.press('Enter')
  await expect(now).toHaveText('Now: Thu 24.12.2026 at noon')
  await finish()

  await start('paid')
  await form.getByLabel('For yes').fill('✓ paid')
  await form.getByLabel('For no').fill('')
  await keyboard.press('Enter')
  await finish()
  const template = await saveAndReopen(page)
  expect(await textOf(await template.render(template.sample))).toEqual(['(CHF 1’234.5) Thu 24.12.2026 at noon ✓ paid'])
  expect(await textOf(await template.render({ balance: 7, day: '2027-01-01', paid: false }))).toEqual(['CHF 7 Fri 1.1.2027 at noon'])
})
