import { expect, test, type Locator, type Page } from '@playwright/test'
import {
  addInput,
  button,
  caret,
  describeInput,
  drag,
  dragFrom,
  inputDetails,
  insertInput,
  openEmptyPage,
  openTab,
  parityUrl,
  pick,
  saveAndReopen,
  select,
  setStyle,
  setValue,
  setWrap,
  sheet,
  titleField,
} from './tools.js'

// Everything here is done as people do it: with the mouse, the keyboard and the buttons.

async function addImage(page: Page, name: string): Promise<Locator> {
  const [chooser] = await Promise.all([page.waitForEvent('filechooser'), button(page, 'Insert an image').click()])
  const images = page.locator('.pte-page image')
  const count = await images.count()
  await chooser.setFiles(parityUrl(`images/${name}`).pathname)
  await expect(images).toHaveCount(count + 1)
  return images
}

/** The document after saving and opening it. It has to make a PDF. */
async function finish(page: Page): Promise<string> {
  const template = await saveAndReopen(page)
  // This refuses a document in which something is missing for these standards, such as the description of an image.
  await template.render(template.sample, { standards: ['PDF/A-4', 'PDF/UA-2'] })
  return JSON.stringify(template.document, null, 2)
}

test('a letter of two pages', async ({ page }) => {
  const { keyboard } = page
  const type = (text: string) => keyboard.type(text)
  await openEmptyPage(page)
  await openTab(page, 'Document')
  await titleField(page).fill('Offer')
  await page.getByLabel('Different on the first page').check()
  await openTab(page, 'Inputs')
  await addInput(page, 'recipient.name', { sample: 'Aoife Brennan', required: true })
  await addInput(page, 'recipient.address', { sample: 'Harbour Festival\n2 Pier Road, Kinsale' })
  await addInput(page, 'date', { sample: '23 December 2026', required: true })
  await addInput(page, 'offers', { type: 'List' })
  await button(page, 'name').click()
  await inputDetails(page).getByLabel('Name').fill('what')
  await keyboard.press('Enter')
  await describeInput(page, { sample: 'Posters' })
  await addInput(page, 'price', { type: 'Number', sample: '412.50', list: 'offers' })

  await setStyle(page, 'No spacing')
  await insertInput(page, 'recipient.name')
  await keyboard.press('Enter')
  await insertInput(page, 'recipient.address')
  await keyboard.press('Enter')
  await button(page, 'Align at the end').click()
  await type('Cork, ')
  await insertInput(page, 'date')
  await keyboard.press('Enter')
  await setStyle(page, 'Heading 1')
  await button(page, 'Align at the start').click()
  await type('Our offer')
  await keyboard.press('Enter')
  await type('Dear ')
  await insertInput(page, 'recipient.name')
  await type(',')
  await keyboard.press('Enter')

  const images = await addImage(page, 'hills.jpg')
  await setWrap(page, 'Text beside it')
  await setValue(page, 'Size and spacing', 'Width', '5')
  await drag(page, images.last(), 413, 0)
  await setValue(page, 'Description', /^What the image shows/, 'Green hills under a pale sun')
  await keyboard.press('Escape')
  await keyboard.insertText(paragraphs[0]!)
  await keyboard.press('Enter')
  await keyboard.insertText(paragraphs[1]!)
  await keyboard.press('Enter')

  // Lists begin as in Word: with a bullet or number at the start of a line.
  await setStyle(page, 'Heading 2')
  await type('What we suggest')
  await keyboard.press('Enter')
  await type('* ')
  await keyboard.press('ControlOrMeta+b')
  await type('Posters')
  await keyboard.press('ControlOrMeta+b')
  await type(' for shop windows')
  await keyboard.press('Enter')
  await type('A programme with')
  await keyboard.press('Enter')
  await keyboard.press('Tab')
  await type('a map and')
  await keyboard.press('Enter')
  await type('all concerts')
  await keyboard.press('Enter')
  await keyboard.press('Shift+Tab')
  await type('Banners')
  await keyboard.press('Enter')
  await keyboard.press('Enter')

  await setStyle(page, 'Heading 2')
  await type('What it costs')
  await keyboard.press('Enter')
  await button(page, 'Insert table for offers').click()
  await keyboard.press('ControlOrMeta+End')
  for (const paragraph of paragraphs.slice(2)) {
    await keyboard.insertText(paragraph)
    await keyboard.press('Enter')
  }
  await button(page, 'Insert a text box').click()
  await keyboard.press('ControlOrMeta+b')
  await type('Any questions?')
  await keyboard.press('ControlOrMeta+b')
  await keyboard.press('Enter')
  await type('Call 021 555 0142.')
  await pick(page, 'Fill', 'Very light yellow')
  // A click inside of it would go to its text, so it's moved by its edge.
  await drag(page, page.locator('.pte-frame'), -20, 12, [0.25, 0])
  await keyboard.press('Escape')
  await type('1. You send us your changes.')
  await keyboard.press('Enter')
  await type('We print.')
  await keyboard.press('Enter')
  await keyboard.press('Enter')
  await type('Kind regards,')
  await expect(page.locator('.pte-page')).toHaveCount(2)

  // The first page has a header of its own, and the second one a page number.
  await keyboard.press('ControlOrMeta+Home')
  await button(page, 'Header').click()
  await addImage(page, 'logo.png')
  await setWrap(page, 'Text beside it')
  await setValue(page, 'Size and spacing', 'Width', '1.4')
  await keyboard.press('Escape')
  await type('Lantern Print Studio')
  await keyboard.press('Shift+Home')
  await button(page, 'Bold').click()
  await page.getByLabel('Font size', { exact: true }).fill('16')
  await keyboard.press('Enter')
  await pick(page, 'Text colour', 'Dark blue')
  await keyboard.press('End')
  await keyboard.press('Enter')
  await type('3 Mill Lane, Cork')
  await keyboard.press('Enter')
  await keyboard.press('Enter')
  await keyboard.press('Escape')
  await sheet(page, 2).scrollIntoViewIfNeeded()
  const { width } = (await sheet(page, 2).boundingBox())!
  await sheet(page, 2).dblclick({ position: { x: width / 2, y: 60 } })
  await button(page, 'Center').click()
  await type('Page ')
  await button(page, 'Page number').click()
  await type(' of ')
  await button(page, 'Number of pages').click()
  await keyboard.press('Escape')
  expect(await finish(page)).toMatchSnapshot('letter.json')
})

test('an invoice', async ({ page }) => {
  const { keyboard } = page
  const type = (text: string) => keyboard.type(text)
  await openEmptyPage(page)
  await addInput(page, 'invoice.number', { sample: '2026-0142', required: true })
  await addInput(page, 'invoice.date', { sample: '22 December 2026', required: true })
  await addInput(page, 'customer.name', { sample: 'Harbour Books Ltd', required: true })
  await addInput(page, 'items', { type: 'List', required: true })
  await button(page, 'name').click()
  await describeInput(page, { sample: 'Poster, A2', required: true })
  await addInput(page, 'quantity', { type: 'Number', sample: '12', list: 'items' })
  await addInput(page, 'amount', { type: 'Number', sample: '114.00', list: 'items' })
  await addInput(page, 'total', { type: 'Number', sample: '114.00', required: true })

  // A header with something on both sides, which is a table without lines.
  await button(page, 'Header').click()
  await button(page, 'Insert a table').click()
  await button(page, '1 row, 2 columns').click()
  await button(page, 'Layout').click()
  await page.getByLabel('Lines', { exact: true }).selectOption('None')
  await keyboard.press('Escape')
  await keyboard.press('ControlOrMeta+b')
  await type('Lantern Print Studio')
  await keyboard.press('Tab')
  await button(page, 'Align at the end').click()
  await type('hello@lanternprint.example ')
  await keyboard.press('Escape')

  await setStyle(page, 'Title')
  await type('Invoice ')
  await insertInput(page, 'invoice.number')
  await keyboard.press('Enter')
  await insertInput(page, 'customer.name')
  await keyboard.press('Enter')
  await insertInput(page, 'invoice.date')
  await keyboard.press('Enter')

  // Tab selects what is in the next cell, and the arrow puts the cursor behind it.
  await button(page, 'Insert table for items').click()
  const name = await caret(page)
  await keyboard.press('Tab')
  await keyboard.press('Tab')
  await keyboard.press('ArrowRight')
  const amount = await caret(page)
  await select(page, name, amount)
  await pick(page, 'Shading', 'Dark blue')
  await pick(page, 'Text colour', 'White')

  // The first column is half as wide as the text, and gets wider when its border is dragged.
  const paper = (await sheet(page, 1).boundingBox())!
  const margin = 96
  await dragFrom(page, paper.x + paper.width / 2, amount.y, (paper.width / 2 - margin) / 5, 0)

  // A row for the total, with two cells merged
  await keyboard.press('ArrowRight')
  await keyboard.press('ArrowDown')
  await button(page, 'Add row below').click()
  const start = await caret(page)
  await keyboard.press('Tab')
  const middle = await caret(page)
  await keyboard.press('Tab')
  const end = await caret(page)
  await select(page, start, middle)
  await button(page, 'Merge cells').click()
  await button(page, 'Align at the end').click()
  await type('Total')
  await keyboard.press('Tab')
  await insertInput(page, 'total')
  await select(page, start, end)
  await button(page, 'Bold').click()
  await button(page, 'Borders').click()
  await page.getByLabel('Line width').selectOption('1.5 pt')
  await page.getByRole('menuitem', { name: 'Top border' }).click()
  await pick(page, 'Shading', 'Very light blue')

  await keyboard.press('ControlOrMeta+End')
  await type('Please pay within 14 days, or pay online.')
  for (let i = 0; i < 'online.'.length; i++) await keyboard.press('ArrowLeft')
  await keyboard.press('ControlOrMeta+Shift+ArrowRight')
  await button(page, 'Link').click()
  await page.getByLabel('Web or mail address').fill('pay.lanternprint.example/2026-0142')
  await button(page, 'Apply').click()
  await button(page, 'Footer').click()
  await button(page, 'Center').click()
  await type('Lantern Print Studio, 3 Mill Lane, Cork. Page ')
  await button(page, 'Page number').click()
  await keyboard.press('Escape')
  expect(await finish(page)).toMatchSnapshot('invoice.json')
})

const paragraphs = [
  'thank you for visiting our workshop last week. This letter says what we suggest, what it costs, and what happens next.',
  'You also find a first draft of the poster here. It is only meant to show the mood: the hills behind the harbour in the early morning, in quiet colours, with enough room in the sky for the name of the festival and its dates. Our designers are looking forward to hearing what you think of it.',
  'These prices are for the numbers that we talked about. If you need more, each further poster costs 0.90 EUR, as long as you tell us before we start to print. The offer is good until the end of January.',
  'We are a small company with nine people. Everything is printed in our own workshop, so we see every sheet before it leaves the house. If something isn’t right, we print it again without asking for more money.',
  'The paper comes from forests that are looked after well, and the inks are made from vegetable oil. Since last spring, our machines have been running on electricity from the panels on our own roof whenever the sun shines, and yes, that happens in Cork as well.',
  'We have printed for the harbour before: the boards on the new pier, the maps for visitors and the menus of three restaurants. You can see all of it in our workshop, together with the paper that we would use for the festival.',
  'If you like, we also take care of putting up the posters. Two of us go through the town with a ladder and glue, ask in the shops, and send you a list of all places afterwards. That takes a day and costs 180 EUR.',
  'For the banners, we need your permission to use the lamp posts at both ends of the quay. The harbour office usually answers within a week, so it would be good to ask soon. We can also write to them for you.',
  'Here is what happens next:',
]
