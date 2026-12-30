import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { expect, test, type Locator, type Page } from '@playwright/test'
import type { TemplateDocument } from 'pdf-template-editor/generate'
import { getDocument } from 'pdfjs-dist/legacy/build/pdf.mjs'
import { printAsShown } from './looks.js'
import {
  button,
  focusDocument,
  openEmptyPage,
  openTab,
  openTemplate,
  parityUrl,
  readJson,
  savedDocument,
  savedTemplate,
  sheet,
  text,
} from './tools.js'

// The part of the panel that says what is wrong with a template, and helps to put it right.

const count = (page: Page) => page.locator('.pte-found-count')
const problems = (page: Page) => page.locator('.pte-panel ul .pte-found-name')
const details = (page: Page) => page.locator('.pte-panel .pte-details')
const image = (name: string) => fileURLToPath(parityUrl(`images/${name}`))

/** Opens the first problem with this name. */
async function look(page: Page, name: string | RegExp): Promise<Locator> {
  await problems(page).filter({ hasText: name }).first().click()
  return details(page)
}

async function expectCount(page: Page, number: number): Promise<void> {
  const text = number === 0 ? 'There’s nothing to repair.' : number === 1 ? 'There’s one thing to look at.' : `There are ${number} things to look at.`
  await expect(count(page)).toHaveText(text)
}

test('helps to repair everything that is wrong', async ({ page }) => {
  const { keyboard } = page
  await openTemplate(page, 'faults')
  await openTab(page, 'Checks')
  await expectCount(page, 17)
  const standards = page.locator('.pte-standards')
  await expect(standards).toContainText('(PDF/A)Possible')
  await expect(standards).toContainText('(PDF/UA)3 things are missing')

  await (await look(page, 'No title')).getByLabel('Title').fill('Open day')
  await keyboard.press('Enter')
  await expectCount(page, 16)
  // What was repaired had the focus. Now it's on what comes next.
  await expect(problems(page).first()).toBeFocused()

  // The place of a problem is selected, and the panel keeps the focus.
  await (await look(page, 'No description')).getByLabel(/^What the image shows/).fill('Green hills under a pale sun')
  await expect(page.locator('.pte-frame')).toBeVisible()
  await keyboard.press('Enter')
  await expectCount(page, 15)
  await (await look(page, 'No description')).getByLabel('It’s only decoration').click()
  await expectCount(page, 14)
  await expect(standards).toContainText('(PDF/UA)Possible, but not with all data')
  await (await look(page, 'The description can be empty')).getByRole('button', { name: 'Make caption required' }).click()
  await expectCount(page, 12)
  await expect(standards).toContainText(/\(PDF\/UA\)Possible$/)

  await (await look(page, 'Table without headings')).getByRole('button', { name: 'The first row is a heading' }).click()
  await expectCount(page, 11)
  for (const left of [10, 9]) {
    await (await look(page, 'Hard to scan')).getByRole('button', { name: 'Make it black' }).click()
    await expectCount(page, left)
  }
  for (const [left, name] of [[8, 'Open day'], [7, 'Tickets'], [6, 'Tour'], [5, 'See you there']] as const) {
    await (await look(page, `“${name}`)).getByRole('button', { name: 'Use this colour' }).click()
    await expectCount(page, left)
  }
  await (await look(page, 'Style “Note”')).getByRole('button', { name: 'Give the style this colour' }).click()
  await expectCount(page, 4)

  // The window of the barcode opens, as if it had been selected on the page.
  await (await look(page, 'A barcode that doesn’t work')).getByRole('button', { name: 'Change its content…' }).click()
  await page.locator(':popover-open').getByLabel(/^Content/).fill('4006381333931')
  await keyboard.press('Enter')
  await keyboard.press('Escape')
  await expectCount(page, 3)

  // The font doesn't have the sign that is missing, but the sample can do without it.
  const chooser = page.waitForEvent('filechooser')
  await (await look(page, 'Letters that no font has')).getByRole('button', { name: 'Add a font…' }).click()
  await (await chooser).setFiles(fileURLToPath(parityUrl('fonts/Tajawal-Regular.ttf')))
  await expect(details(page)).toContainText('Tajawal doesn’t have all of them.')
  await openTab(page, 'Inputs')
  await page.locator('.pte-input-name').filter({ hasText: 'guide' }).click()
  await page.getByLabel('Sample', { exact: true }).fill('Marín Ó Súilleabháin')
  await keyboard.press('Enter')
  await openTab(page, 'Styles')
  await button(page, 'Change Title').click()
  await page.getByLabel('What it is').selectOption('Heading, level 1')
  await openTab(page, 'Checks')
  await expectCount(page, 1)
  await look(page, 'Signs without a meaning')
  await focusDocument(page)
  await keyboard.press('Delete')
  await expectCount(page, 0)

  const template = await savedTemplate(page)
  expect(await template.review()).toEqual({ standards: ['PDF/A-3a', 'PDF/A-4', 'PDF/A-4f', 'PDF/UA-1', 'PDF/UA-2'], findings: [] })
  const data = { ...template.sample, caption: 'The harbour' }
  await expect(template.render(data, { standards: ['PDF/A-4', 'PDF/UA-2'] })).resolves.toBeInstanceOf(Uint8Array)
})

test('finds the places of mistakes, and puts other files there', async ({ page }) => {
  await openTemplate(page, 'mistakes')
  await openTab(page, 'Checks')
  await expectCount(page, 5)
  await expect(page.locator('.pte-standards')).toContainText('(PDF/A)Not before the template is repaired')

  // The first place is an image with a line of its own. The second one is part of the text.
  const found = await look(page, 'Damaged image')
  const placement = page.getByRole('button', { name: 'Text around it' })
  await expect(page.locator('.pte-frame')).toBeVisible()
  await expect(placement).toHaveText('In a line of its own')
  await found.getByRole('button', { name: 'Next place (1 of 2)' }).click()
  await expect(found.getByRole('button', { name: 'Next place (2 of 2)' })).toBeVisible()
  await expect(page.locator('.pte-frame')).toBeVisible()
  await expect(placement).toHaveText('In a line of text')

  // Both get the new image, and it keeps its proportions.
  const chooser = page.waitForEvent('filechooser')
  await found.getByRole('button', { name: 'Choose another image…' }).click()
  await (await chooser).setFiles(image('logo.png'))
  await expectCount(page, 4)
  await (await look(page, 'The title can be empty')).getByLabel('Title of each PDF', { exact: true }).fill('Open day')
  await page.keyboard.press('Enter')
  await expectCount(page, 3)

  // Typing solves problems, too. The panel notices it a moment later.
  await look(page, 'Letters that no font has')
  await focusDocument(page)
  await page.keyboard.type('Welcome')
  await expect(problems(page).filter({ hasText: 'Letters' })).toContainText('“欢”')

  const { body, details } = await savedDocument(page)
  const isLogo = ({ width, height, source }: { width: number; height: number; source?: string }) => source !== 'images/broken.png' && Math.abs(width - height) < 0.1
  const [, own, line] = body as [unknown, never, { content: [{ image: never }] }]
  expect([isLogo(own), isLogo(line.content[0].image), details]).toEqual([true, true, { title: 'Open day' }])
})

test('goes along with what people do', async ({ page }) => {
  await openEmptyPage(page)
  await openTab(page, 'Checks')
  // The title of a new template is "Untitled", so there's nothing to find.
  await expectCount(page, 0)
  await focusDocument(page)
  await page.setInputFiles('.pte-toolbar input[type=file]', image('hills.jpg'))
  await expectCount(page, 1)
  await focusDocument(page)
  await page.keyboard.press('Control+z')
  await expectCount(page, 0)
})

/** What a PDF says to screen readers, with the descriptions of its images and fields. */
async function spokenIn(file: Uint8Array): Promise<string> {
  const pdf = await getDocument({ data: new Uint8Array(file), verbosity: 0 }).promise
  type Tag = { role?: string; alt?: string; id?: string; children?: Tag[] }
  const pages = Array.from({ length: pdf.numPages }, async (_, i) => {
    const page = await pdf.getPage(i + 1)
    const texts = new Map<string, string>()
    for (const { id, alternativeText } of await page.getAnnotations()) texts.set(`pdfjs_internal_id_${id}`, alternativeText ?? '')
    // Parts of the page can be inside others. Those that have no number belong to the one around them.
    const parts: string[] = []
    for (const item of (await page.getTextContent({ includeMarkedContent: true })).items) {
      const part = parts.at(-1) ?? ''
      if ('str' in item) texts.set(part, (texts.get(part) ?? '') + item.str)
      else if (item.type === 'endMarkedContent') parts.pop()
      else parts.push(item.id ?? part)
    }
    // The panel doesn't have the numbers and bullets of lists. Text from right to left has its words in `alt`, too.
    const read = ({ role, alt, id = '', children = [] }: Tag): string => {
      return role === 'Lbl' ? '' : (alt ?? (texts.get(id) ?? '') + children.map(read).join(''))
    }
    texts.delete('')
    return read((await page.getStructTree()) as Tag)
  })
  return (await Promise.all(pages)).join('')
}

/** Between the cells of a table, there are commas in the panel, and fields are in brackets. */
const plain = (text: string) => text.replace(/[\s,[\]]/g, '')

for (const name of ['letter', 'features', 'manual', 'report', 'sales', 'form', 'programme']) {
  test(`shows the reading order of the PDF: ${name}`, async ({ page }) => {
    let rest = plain(await spokenIn(await printAsShown(readFileSync(parityUrl(`out/${name}.pdftemplate`)))))
    await openTemplate(page, name)
    await openTab(page, 'Checks')
    const order = page.getByRole('button', { name: /^Reading order/ })
    await order.click()
    const entries: string[] = []
    const pages = Number((await page.locator('.pte-page-number').innerText()).split(' of ')[1])
    for (let number = 1; number <= pages; number++) {
      await sheet(page, number).evaluate((sheet) => sheet.scrollIntoView({ block: 'center' }))
      if (pages > 1) await expect(order).toHaveText(`Reading order of page ${number}`)
      const shown = await page.locator('.pte-reading li:not(.pte-skipped) .pte-reading-text > :last-child').allInnerTexts()
      // A paragraph that goes on on this page was already there on the one before.
      entries.push(...(shown[0] === entries.at(-1) ? shown.slice(1) : shown))
    }
    // Inputs have their names in the panel, and long texts are cut off there. Anything can be in the PDF instead.
    const unknown = /(\{[^}]+\}|…$)/
    let isOpen = false
    for (const [i, part] of entries.flatMap((entry) => entry.split(unknown).filter(Boolean)).entries()) {
      const wanted = plain(part)
      // A single sign can also be a part of the value in front of it.
      if (unknown.test(part) || (isOpen && wanted.length < 4)) {
        isOpen = true
        continue
      }
      const start = isOpen ? rest.indexOf(wanted) : 0
      expect([i, start < 0 ? rest.slice(0, 200) : rest.slice(start, start + wanted.length)]).toEqual([i, wanted])
      rest = rest.slice(start + wanted.length)
      isOpen = false
    }
    expect(isOpen ? '' : rest).toBe('')
    expect(entries.length).toBeGreaterThan(8)
  })
}

test('an image can be read earlier and stays in its place', async ({ page }) => {
  await openTemplate(page, 'letter')
  await openTab(page, 'Checks')
  await button(page, 'Reading order of page 1').click()
  const entry = page.locator('.pte-reading li').filter({ has: page.getByRole('button', { name: /^Image: First draft of the poster/ }) })
  await entry.locator('.pte-reading-text').click()
  const frame = page.locator('.pte-frame')
  const place = await frame.boundingBox()
  // The image itself has no text.
  const paragraphs = async () => (await text(page)).filter((text) => text !== '')
  const before = await paragraphs()
  const earlier = entry.getByRole('button', { name: 'Read it earlier' })
  await earlier.click()
  await expect(earlier).toBeFocused()
  expect(await frame.boundingBox()).toEqual(place)
  await page.keyboard.press('Enter')
  await expect(entry.locator('xpath=preceding-sibling::li')).toHaveCount(4)
  expect(await frame.boundingBox()).toEqual(place)
  expect(await paragraphs()).toEqual(before)
  const isImage = ({ type }: TemplateDocument['body'][number]) => type === 'image'
  const [old, now] = [readJson('templates/letter.json'), await savedDocument(page)].map(({ body }) => body.findIndex(isImage))
  expect(now).toBe(old! - 2)
  // One step back for each click.
  await page.keyboard.press('Control+z')
  await expect(entry.locator('xpath=preceding-sibling::li')).toHaveCount(5)
})
