import { fileURLToPath } from 'node:url'
import { expect, test, type Page } from '@playwright/test'
import { button, openEmptyPage, openPdf, parityUrl, pick, sheet } from './tools.js'

// All tools have to be in sight, whatever is selected and however large the window is.

const widths = [1280, 1366, 1440, 1536, 1680, 1920]

// The letters are wider on some systems than on others. With a bit of space between them, they are wide everywhere.
test.beforeEach(({ page }) =>
  page.addInitScript(() => {
    const style = new CSSStyleSheet()
    style.replaceSync('.pte-root * { letter-spacing: 0.6px !important }')
    document.adoptedStyleSheets = [style]
  }),
)

/** How much of each row can only be seen after scrolling, by the width of the window. */
async function hidden(page: Page): Promise<Record<number, number[]>> {
  const found: Record<number, number[]> = {}
  for (const width of widths) {
    await page.setViewportSize({ width, height: 900 })
    const [count, rows] = await page.evaluate(async () => {
      // The rows find out how much room there is before the next picture is drawn.
      await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)))
      const rows = [...document.querySelectorAll('.pte-tools')].map((row) => row.scrollWidth - row.clientWidth)
      // There's one more while people edit a header or footer.
      return [document.querySelector<HTMLElement>('.pte-scroller')!.dataset.editing === 'body' ? 2 : 3, rows] as const
    })
    if (rows.length !== count || rows.some((pixels) => pixels > 0)) found[width] = rows
  }
  return found
}

type Step = (page: Page) => Promise<void>

const insertShape = (name: string): Step => (page) => pick(page, 'Insert a shape', name)
const insertTable: Step = (page) => pick(page, 'Insert a table', '2 rows, 2 columns')
const insertField: Step = async (page) => {
  await button(page, 'Insert a form field').click()
  await page.getByRole('menuitem', { name: /^Text/ }).click()
  await page.keyboard.press('Escape')
}
const openHeader: Step = (page) => button(page, 'Header').click()

const steps: [name: string, ...steps: Step[]][] = [
  ['text'],
  ['a header', openHeader],
  [
    'headers of all pages',
    openHeader,
    (page) => button(page, 'Different first page').click(),
    (page) => button(page, 'Different odd and even pages').click(),
  ],
  ['a table', insertTable],
  ['a table in a header', openHeader, insertTable],
  ['a shape', insertShape('Ellipse')],
  ['a shape in a header', openHeader, insertShape('Ellipse')],
  ['an arrow', insertShape('Arrow')],
  ['a text box', (page) => button(page, 'Insert a text box').click()],
  ['a field', insertField],
  ['an image', (page) => page.setInputFiles('.pte-toolbar input[type=file]', fileURLToPath(parityUrl('images/hills.jpg')))],
]

for (const [name, ...all] of steps) {
  test(`all tools can be seen for ${name}`, async ({ page }) => {
    await openEmptyPage(page)
    for (const step of all) await step(page)
    expect(await hidden(page)).toEqual({})
  })
}

test('all tools can be seen on pages of a PDF', async ({ page }) => {
  await openPdf(page, 'invoice')
  expect(await hidden(page)).toEqual({})
  await sheet(page, 1).click({ position: { x: 133, y: 520 } })
  await expect(page.getByRole('group', { name: 'Table' })).toBeVisible()
  expect(await hidden(page)).toEqual({})
  await insertShape('Ellipse')(page)
  expect(await hidden(page)).toEqual({})
})

test('the window of a new barcode opens below its button', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 })
  await openEmptyPage(page)
  await button(page, 'Insert a QR code or barcode').click()
  await page.getByRole('menuitem', { name: /^QR code/ }).click()
  // Its tools take the room of the words beside the others, so all buttons move at that moment.
  const window = page.locator(':popover-open')
  await expect(window).toBeVisible()
  const [box, below] = [await window.boundingBox(), await button(page, 'Content').boundingBox()]
  expect(Math.abs(box!.x - below!.x)).toBeLessThan(2)
})

test('"Header" stays where it is when somebody clicks on it', async ({ page }) => {
  await page.setViewportSize({ width: 1366, height: 900 })
  await openEmptyPage(page)
  const before = await button(page, 'Header').boundingBox()
  await button(page, 'Header').click()
  await expect(button(page, 'Page number')).toBeVisible()
  expect(await button(page, 'Header').boundingBox()).toEqual(before)
})
