import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { expect, type Download, type Locator, type Page } from '@playwright/test'
import { loadTemplate, type PdfTemplate, type TemplateDocument } from 'pdf-template-editor/generate'
import { getDocument } from 'pdfjs-dist/legacy/build/pdf.mjs'
import type { Screen } from './hands.js'

/** The files that all libraries are tested with. */
export const parityUrl = (path: string) => new URL(`../../parity/${path}`, import.meta.url)
export const readJson = (path: string) => JSON.parse(readFileSync(parityUrl(path), 'utf8'))

export const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true })

/** A page of the document, counted from 1. */
export const sheet = (page: Page, number: number) => page.locator(`[data-page="${number}"]`)

/** Opens the demo with an empty page and the cursor in it. */
export async function openEmptyPage(page: Page): Promise<void> {
  await page.goto('/')
  await expect(sheet(page, 1)).toBeVisible()
  await button(page, 'Blank page').click()
  await expect.poll(() => text(page)).toEqual([''])
  await sheet(page, 1).click({ position: { x: 300, y: 300 } })
}

/** Opens a part of the panel on the right, such as "Styles". */
export const openTab = (page: Page, name: string) => page.getByRole('tab', { name }).click()

/** Opens one of the shared templates in the demo. */
export async function openTemplate(page: Page, name: string): Promise<void> {
  const file = fileURLToPath(parityUrl(`out/${name}.pdftemplate`))
  await openEmptyPage(page)
  await openTab(page, 'Document')
  await expect(titleField(page)).toHaveValue('Untitled')
  await page.setInputFiles('.actions input[type=file]', file)
  await expect(titleField(page)).toHaveValue((await loadTemplate(readFileSync(file))).title)
}

/** Chooses a PDF from the folder with these in the demo. */
export const choosePdf = (page: Page, name: string): Promise<void> =>
  page.setInputFiles('.actions input[type=file]', fileURLToPath(new URL(`../pdfs/${name}.pdf`, import.meta.url)))

/** Opens it. The first page is ready when this ends. */
export async function openPdf(page: Page, name: string): Promise<void> {
  await openEmptyPage(page)
  await choosePdf(page, name)
  await expect(button(page, 'Page')).toBeVisible()
}

export interface NewInput {
  type?: 'Text' | 'Number' | 'Date' | 'Yes or no' | 'List'
  /** As people type it, or `Yes` and `No`. */
  sample?: string
  required?: boolean
  /** The list that it's a field of. */
  list?: string
}

/** What the panel shows about one input. */
export const inputDetails = (page: Page) => page.locator('.pte-details')

export async function describeInput(page: Page, { type, sample, required }: NewInput): Promise<void> {
  const details = inputDetails(page)
  if (type) await details.getByLabel('Type').selectOption(type)
  const field = details.getByLabel('Sample')
  if (sample && type === 'Yes or no') await field.selectOption(sample)
  else if (sample && type === 'Date') await field.fill(sample)
  else if (sample) {
    await field.click()
    for (const [i, line] of sample.split('\n').entries()) {
      if (i > 0) await page.keyboard.press('Shift+Enter')
      await page.keyboard.type(line)
    }
    await page.keyboard.press('Enter')
  }
  if (required) await details.getByLabel('Required').check()
}

export async function addInput(page: Page, name: string, { list, ...rest }: NewInput = {}): Promise<void> {
  await button(page, list ? `Add field to ${list}` : 'Add input').click()
  await page.keyboard.type(name)
  await page.keyboard.press('Enter')
  await describeInput(page, rest)
}

export const insertInput = (page: Page, name: string): Promise<void> => button(page, `Insert ${name}`).click()

/** The title of the document, in the part of the panel called "Document". */
export const titleField = (page: Page) => page.getByLabel('Title', { exact: true })

/** The file that a button of the demo makes. */
export async function download(page: Page, name: string): Promise<{ name: string; content: Uint8Array }> {
  // Most browsers of these tests can't show PDFs. They download the one on the page as well, whose address has a "#".
  const isFromButton = (file: Download) => !file.url().includes('#')
  const [file] = await Promise.all([page.waitForEvent('download', isFromButton), button(page, name).click()])
  return { name: file.suggestedFilename(), content: new Uint8Array(readFileSync(await file.path())) }
}

/** The text and links of a PDF, read by somebody else's software. */
export async function readPdf(file: Uint8Array) {
  const pdf = await getDocument({ data: new Uint8Array(file), verbosity: 0 }).promise
  const pages = Array.from({ length: pdf.numPages }, async (_, i) => {
    const page = await pdf.getPage(i + 1)
    const links: Promise<string>[] = (await page.getAnnotations()).flatMap(({ subtype, url, dest }) =>
      subtype === 'Link' ? [url ?? pdf.getPageIndex(dest[0]).then((index) => `#page=${index + 1}`)] : [],
    )
    const items = (await page.getTextContent()).items.flatMap((item) => ('str' in item ? [item] : []))
    return { view: page.view, items, links: await Promise.all(links) }
  })
  return Promise.all(pages)
}

/** What each page of a PDF says. */
export const textOf = async (pdf: Uint8Array): Promise<string[]> =>
  (await readPdf(pdf)).map(({ items }) => items.map(({ str }) => str).join(' ').replace(/\s+/g, ' ').trim())

/** What the document says: a text for each paragraph and a list of rows for each table. */
export const text = (page: Screen) =>
  page.evaluate(() => {
    // Browsers skip pages of PDFs that are far from the cursor. For `innerText`, there's nothing on them then. And where the
    // cursor is, there are breaks that show the lines of the page.
    const style = document.createElement('style')
    style.textContent =
      '.pte-input section { content-visibility: visible !important; } .pte-lines .ProseMirror-widget { display: none; }'
    document.head.append(style)
    const blocks = [...document.querySelectorAll<HTMLElement>('.ProseMirror [data-body] > *')].map((block) =>
      block instanceof HTMLTableElement
        ? [...block.rows].map((row) => [...row.cells].map((cell) => cell.innerText.trim()))
        : block.tagName === 'HR'
          ? '(page break)'
          : block.innerText.trim(),
    )
    style.remove()
    return blocks
  })

export interface Spot {
  x: number
  y: number
  height: number
}

/** Where the drawn cursor is in the window. */
export async function caret(page: Screen): Promise<Spot> {
  const spot = await page.evaluate(() => {
    const { x, y, height } = document.querySelector('.pte-caret')?.getBoundingClientRect() ?? new DOMRect()
    return { x, y, height }
  })
  if (spot.height === 0) throw new Error('The cursor is not visible.')
  return spot
}

/** Where the browser's own, invisible cursor is. Windows of input methods open there. */
export const browserCaret = (page: Screen): Promise<Spot> =>
  page.evaluate(() => {
    const range = getSelection()!.getRangeAt(0).cloneRange()
    // At the start of a line, it's between a line break and the text.
    const next = range.startContainer.childNodes[range.startOffset]
    if (next) range.selectNodeContents(next)
    range.collapse(true)
    const { x, y, height } = range.getClientRects()[0] ?? (range.startContainer as Element).getBoundingClientRect()
    return { x, y, height }
  })

/** Opens one of the small windows of the toolbar and picks something in it. */
export async function pick(page: Page, menu: string, item: string): Promise<void> {
  await button(page, menu).click()
  const found = (role: 'button' | 'menuitem' | 'menuitemradio') =>
    page.locator(':popover-open').getByRole(role, { name: item, exact: true })
  await found('menuitem').or(found('menuitemradio')).or(found('button')).click()
}

/** Gives the selected paragraphs a style. */
export const setStyle = (page: Page, name: string): Promise<void> => pickFrom(page, /^Paragraph style/, name)

/** Says how the text goes around the selected object. */
export const setWrap = (page: Page, name: string): Promise<void> => pickFrom(page, /^Text around it/, name)

/** Adds an input to a text field, with the menu at the end of its label. */
export const addToField = (page: Page, field: string, input: string): Promise<void> =>
  pickFrom(page, `Add an input from the data: ${field}`, input)

async function pickFrom(page: Page, menu: string | RegExp, item: string): Promise<void> {
  await page.getByRole('button', { name: menu }).click()
  await page.getByRole('menu').getByText(item, { exact: true }).click()
}

/** Fills in a field in one of the small windows below the toolbar. */
export async function setValue(page: Page, menu: string, field: string | RegExp, value: string): Promise<void> {
  await button(page, menu).click()
  await page.getByLabel(field, { exact: true }).fill(value)
  await page.keyboard.press('Enter')
  await page.keyboard.press('Escape')
}

/** Drags something, by its middle if nothing else is asked for. */
export async function drag(page: Page, target: Locator, right: number, down: number, at: [number, number] = [0.5, 0.5]): Promise<void> {
  const { x, y, width, height } = (await target.boundingBox())!
  await dragFrom(page, x + width * at[0], y + height * at[1], right, down)
}

export async function dragFrom(page: Page, x: number, y: number, right: number, down: number): Promise<void> {
  // Whole pixels, because Firefox doesn't tell pages more than that.
  const [left, top, across, along] = [x, y, right, down].map(Math.round) as [number, number, number, number]
  await page.mouse.move(left, top)
  await page.mouse.down()
  await page.mouse.move(left + Math.round(across / 2), top + Math.round(along / 2), { steps: 4 })
  await page.mouse.move(left + across, top + along, { steps: 4 })
  await page.mouse.up()
}

/** Lets go of a file at a place in the window, as if it came from a folder. */
export async function dropFile(page: Page, x: number, y: number, name: string, type: string, content: Buffer): Promise<void> {
  await page.evaluate(
    ({ x, y, name, type, content }) => {
      const dataTransfer = new DataTransfer()
      const bytes = Uint8Array.from(atob(content), (letter) => letter.charCodeAt(0))
      dataTransfer.items.add(new File([bytes], name, { type }))
      const target = document.elementFromPoint(x, y)!
      for (const kind of ['dragenter', 'dragover', 'drop']) {
        target.dispatchEvent(new DragEvent(kind, { dataTransfer, clientX: x, clientY: y, bubbles: true, cancelable: true }))
      }
    },
    { x, y, name, type, content: content.toString('base64') },
  )
}

/**
 * Goes back to the document without a click. The browser would scroll to the invisible text field there, and the editor only
 * scrolls back with the next frame. Until then, everything would be in another place.
 */
export const focusDocument = (page: Page): Promise<void> =>
  page.locator('.ProseMirror').evaluate((field: HTMLElement) => field.focus({ preventScroll: true }))

/** Selects all cells, or all text, from one place to another. */
export const select = (page: Page, from: Spot, to: Spot): Promise<void> =>
  dragFrom(page, from.x, from.y + from.height / 2, to.x - from.x, to.y + to.height / 2 - from.y - from.height / 2)

/** The template that the demo saves. The keyboard goes on in the document, not in the button for saving. */
export async function savedTemplate(page: Page): Promise<PdfTemplate> {
  const { content } = await download(page, 'Save file')
  await focusDocument(page)
  return loadTemplate(content)
}

/** Saves the template, opens it again, and checks that nothing has changed. */
export async function saveAndReopen(page: Page): Promise<PdfTemplate> {
  const written = await text(page)
  const first = (await download(page, 'Save file')).content
  await button(page, 'Blank page').click()
  await expect.poll(() => text(page)).toEqual([''])
  await page.setInputFiles('.actions input[type=file]', { name: 'a', mimeType: '', buffer: Buffer.from(first) })
  await expect.poll(() => text(page)).toEqual(written)
  const second = (await download(page, 'Save file')).content
  expect(Buffer.from(second).equals(Buffer.from(first)), 'the file is the same after opening it').toBe(true)
  return loadTemplate(first)
}

export const savedDocument = async (page: Page): Promise<TemplateDocument> => (await savedTemplate(page)).document
