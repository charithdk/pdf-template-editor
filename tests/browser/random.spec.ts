import { writeFileSync } from 'node:fs'
import { createCanvas, loadImage } from '@napi-rs/canvas'
import { expect, test, type Page, type TestInfo } from '@playwright/test'
import { PdfTemplateError, type PdfTemplate, type Problem } from 'pdf-template-editor/generate'
import { getDocument } from 'pdfjs-dist/legacy/build/pdf.mjs'
import { comparePages, largeWindow, printAsShown } from './looks.js'
import {
  button,
  inputDetails,
  openEmptyPage,
  openPdf,
  openTab,
  openTemplate,
  savedDocument,
  savedTemplate,
  titleField,
} from './tools.js'

const RUNS = 24
const ACTIONS = 150

const templates = [
  ...['invoice', 'letter', 'certificate', 'features', 'codes', 'report', 'languages', 'orders', 'values', 'invoices-from-pdf'],
  ...['form', 'sales', 'programme'],
]
const pdfs = ['invoice', 'statement', 'variable-font', 'scan']
const starts: { name: string; open: (page: Page) => Promise<void> }[] = [
  { name: 'an empty page', open: openEmptyPage },
  ...templates.map((name) => ({ name, open: (page: Page) => openTemplate(page, name) })),
  { name: 'faults', open: openFaults },
  ...pdfs.map((name) => ({ name: `${name}.pdf`, open: (page: Page) => openPdf(page, name) })),
]

/** One of its many faults would keep us from comparing it with a PDF: no font has one of the letters in its sample data. */
async function openFaults(page: Page): Promise<void> {
  await openTemplate(page, 'faults')
  await openTab(page, 'Inputs')
  await page.locator('.pte-input-name', { hasText: 'guide' }).click()
  await inputDetails(page).getByLabel('Sample').fill('Marín Ó Súilleabháin')
  await page.keyboard.press('Enter')
  const changed = await savedTemplate(page)
  await reopen(page, Buffer.from(await changed.toFile()), changed)
}

const moves = ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End', 'PageUp', 'PageDown']
const ctrl = (keys: string) => keys.split(' ').map((key) => `ControlOrMeta+${key}`)
const keys = [
  ...moves,
  ...ctrl('Home End ArrowLeft ArrowRight Enter Backspace Delete z z z y b i u = l e r j m k f q 1 \\'),
  ...ctrl('Shift+x Shift+m Shift+7 Shift+8 Shift+Space Alt+0 Alt+1 a c x v v'),
  ...['Enter', 'Enter', 'Shift+Enter', 'Tab', 'Shift+Tab', 'Backspace', 'Backspace', 'Delete', 'Escape', 'Alt+F10'],
]
const texts = ['a', 'b ', 'word ', '1. ', '- ', 'Übung ', 'e\u0301', 'https://example.com ', '.', ' ']
/** The fonts that come with the package don't have these letters. There can't be a PDF with them. */
const rareTexts = ['مرحبا ', '😀', '😀']
const values = ['', '0', '-1', '12', '1e9', '99999', 'abc', '3 cm', '0,5', '100%', '2.5', '{customer.name}', 'x y']

/** Numbers from 0 to 1 that look random, but are always the same for a seed. */
function numbersFrom(seed: number): () => number {
  let state = seed * 7919
  return () => {
    state = (state + 0x6d2b79f5) | 0
    let mixed = Math.imul(state ^ (state >>> 15), 1 | state)
    mixed ^= mixed + Math.imul(mixed ^ (mixed >>> 7), 61 | mixed)
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 2 ** 32
  }
}

/** What a run does more often than others. */
interface Focus {
  /** The parts of the editor whose tools it uses. */
  tools: string
  /** How often it does that: 0 is never, 1 is always. */
  often: number
}

/** The tools for what is selected, such as a table, an image or the page of a PDF, and the list of problems. */
const usual: Focus = { tools: '.pte-context, .pte-page-tools, .pte-story-tools, .pte-checks', often: 0 }
/** Going in and out of headers and footers between changes is the hardest thing for "Undo". */
const headers: Focus = { tools: '.pte-places, .pte-story-tools', often: 0.45 }

/** Does one random thing, and says what. */
async function act(page: Page, next: () => number, texts: string[], focus: Focus): Promise<string> {
  const { keyboard, mouse } = page
  const any = <T>(list: readonly T[]): T => list[Math.floor(next() * list.length)]!
  const between = (from: number, to: number) => Math.round(from + next() * (to - from))
  const area = (await page.locator('.pte-scroller').boundingBox())!
  const spot = () => [between(area.x + 20, area.x + area.width - 20), between(area.y + 5, area.y + area.height - 15)] as const
  const isWindowOpen = (await page.locator('.pte-popover:popover-open').count()) > 0
  const kind = next() < (isWindowOpen ? 0.7 : focus.often) ? 1 : next()
  if (kind < 0.3) {
    const key = any(keys)
    await keyboard.press(key)
    return `press ${key}`
  }
  if (kind < 0.38) {
    const key = `Shift+${next() < 0.3 ? 'ControlOrMeta+' : ''}${any(moves)}`
    const times = between(1, 4)
    for (let i = 0; i < times; i++) await keyboard.press(key)
    return `press ${key} ${times} times`
  }
  if (kind < 0.5) {
    const text = any(texts)
    if (/^[ -~]{1,5}$/.test(text)) await keyboard.type(text)
    // Without a key, text only gets into fields. Here, it would also get to where the cursor was before.
    else if (await page.evaluate(() => document.activeElement!.matches('input, textarea, .ProseMirror'))) await keyboard.insertText(text)
    return `type "${text}"`
  }
  if (kind < 0.62) {
    const [x, y] = spot()
    const clickCount = any([1, 1, 1, 2, 3])
    const isWithShift = next() < 0.15
    if (isWithShift) await keyboard.down('Shift')
    await mouse.click(x, y, { clickCount })
    if (isWithShift) await keyboard.up('Shift')
    return `click ${clickCount} times at ${x}, ${y}${isWithShift ? ' with Shift' : ''}`
  }
  if (kind < 0.74) {
    const handles = page.locator('[data-handle]')
    const count = kind < 0.7 ? 0 : await handles.count()
    const handle = count > 0 ? await handles.nth(between(0, count - 1)).boundingBox() : null
    const [x, y] = handle ? [handle.x + handle.width / 2, handle.y + handle.height / 2] : spot()
    const [toX, toY] = next() < 0.5 ? spot() : [x + between(-80, 80), y + between(-60, 60)]
    await mouse.move(x, y)
    await mouse.down()
    await mouse.move(toX, toY, { steps: 4 })
    await mouse.up()
    return `drag ${handle ? 'a handle ' : ''}from ${x}, ${y} to ${toX}, ${toY}`
  }
  return useTool(page, focus, any(values), any(['Enter', 'Tab', 'Escape']), [next(), next(), next()])
}

type Tool = HTMLButtonElement | HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement

type Dice = [where: number, which: number, choice: number]

/** Uses a random button or field of the editor: often in the small window if one is open, or in what the run is about. */
async function useTool(page: Page, { tools, often }: Focus, value: string, key: string, dice: Dice): Promise<string> {
  const pick = { tools, share: often > 0 ? 0.8 : 0.5, where: dice[0], which: dice[1] }
  const tool = await page.evaluateHandle(({ tools: special, share, where, which }) => {
    const root = document.querySelector('.pte-root')!
    const open = root.querySelector('.pte-popover:popover-open')
    const parts = [...root.querySelectorAll(special)]
    const scopes = open && where < 0.85 ? [open] : where < share && parts.length > 0 ? parts : [root]
    const toolsIn = (scope: Element) => {
      const fields = 'button, select, input:not([type=file], [type=color]), textarea'
      return [...scope.querySelectorAll<Tool>(fields)].filter((tool) => !tool.disabled && tool.checkVisibility())
    }
    const found = scopes.flatMap(toolsIn)
    // Some windows only say something.
    const tools = found.length > 0 ? found : toolsIn(root)
    return tools[Math.floor(which * tools.length)]!
  }, pick)
  const { tag, type, name, choices } = await tool.evaluate((tool: Tool) => ({
    tag: tool.tagName,
    type: tool.type,
    name: tool.getAttribute('aria-label') ?? tool.labels?.[0]?.textContent ?? tool.textContent,
    choices: tool instanceof HTMLSelectElement ? [...tool.options].map((option) => option.value) : [],
  }))
  // Something else can lie on top of it. Then nothing happens, as for a person.
  const options = { timeout: 1000 }
  const failed = await (async () => {
    if (tag === 'SELECT') {
      value = choices[Math.floor(dice[2] * choices.length)]!
      await tool.selectOption(value, options)
    } else if (tag === 'BUTTON' || type === 'checkbox' || type === 'radio') {
      value = ''
      await tool.click(options)
    } else {
      await tool.fill(value, options)
      await page.keyboard.press(key)
    }
  })().then(() => '', () => ' (not possible)')
  await tool.dispose()
  return `use ${name}${value && ` with "${value}"`}${failed}`
}

/** `problems` gets the errors on the page. After one, the button may do nothing any more. */
async function pressUntilDone(page: Page, name: 'Undo' | 'Redo', problems: string[]): Promise<void> {
  while (await button(page, name).isEnabled()) {
    await button(page, name).click()
    expect(problems).toEqual([])
  }
}

/** Opens the file of a template, and waits until it's there. */
async function reopen(page: Page, file: Buffer, { document }: PdfTemplate): Promise<void> {
  await openEmptyPage(page)
  await page.setInputFiles('.actions input[type=file]', { name: 'last.pdftemplate', mimeType: '', buffer: file })
  await expect.poll(() => savedDocument(page)).toEqual(document)
}

/** Shows the first pages at their full size, with the sample data. */
async function showStart(page: Page): Promise<void> {
  // A header has tools of its own that need room, and it can be on a page that is only there to show it.
  const close = button(page, 'Close header and footer')
  if (await close.isVisible()) await close.click()
  await button(page, 'Sample data').click()
  await page.locator('.pte-zoom').click()
  await page.getByRole('menuitemradio', { name: '100%', exact: true }).click()
  await page.locator('.pte-scroller').evaluate((scroller) => scroller.scrollTo(0, 0))
}

/** Generates a PDF, and compares it with the template in a new window. */
async function compareWithPdf(page: Page, template: PdfTemplate, file: Buffer, info: TestInfo, name: string): Promise<void> {
  const content = await printAsShown(file).catch((error: unknown) => {
    // People can choose a kind of barcode that can't hold what is in the sample data, and write a page into a text box.
    // The sample data can also have more than fits into a field, or something that isn't one of the options.
    const expected = ['bad-barcode', 'too-long', 'bad-value']
    // The names of months can have other letters than the font.
    if (new Intl.Locale(template.document.language ?? 'en').maximize().script !== 'Latn') expected.push('missing-letter')
    const isExpected = ({ code }: Problem) => expected.includes(code)
    if (error instanceof PdfTemplateError && error.problems.length > 0 && error.problems.every(isExpected)) return undefined
    throw error
  })
  if (!content) return
  const pdf = await getDocument({ data: content, verbosity: 0 }).promise
  await reopen(page, file, template)
  await showStart(page)
  await expect(page.locator('.pte-page-number')).toHaveText(new RegExp(` of ${pdf.numPages}$`))
  // The font of the statement isn't in the file. Every program shows it with another one.
  if (name !== 'statement.pdf') expect(await comparePages(page, pdf, info)).toEqual([])
}

/** What the first pages look like, without anything that depends on the cursor or on the settings of the window. */
async function picture(page: Page): Promise<Buffer> {
  await showStart(page)
  return page.locator('.pte-scroller').screenshot({
    style: `
      .pte-find, .pte-hints, .pte-caret, .pte-frame, .pte-guide, .pte-selection, .pte-found { visibility: hidden !important }
      .pte-in-header, .pte-in-body, .pte-in-footer { opacity: 1 !important }`,
  })
}

/** How different two pictures are where they differ the most, from 0 to 255. */
async function difference(...files: [Buffer, Buffer]): Promise<number> {
  const [one, other] = await Promise.all(
    files.map(async (file) => {
      const image = await loadImage(file)
      const context = createCanvas(image.width, image.height).getContext('2d')
      context.drawImage(image, 0, 0)
      return context.getImageData(0, 0, image.width, image.height).data
    }),
  )
  expect(one!.length).toBe(other!.length)
  return one!.reduce((most, value, i) => Math.max(most, Math.abs(value - other![i]!)), 0)
}

const first = Number(process.env.SEED)
for (let seed = first; seed < first + RUNS; seed++) {
  const { name, open } = starts[seed % starts.length]!
  const isPrinted = Math.floor(seed / starts.length) % 2 === 0
  const focus = seed % 3 === 0 ? headers : usual
  test(`run ${seed}: ${name}${focus === headers ? ', mostly headers' : ''}`, async ({ page, browser, baseURL }, info) => {
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.stack ?? error.message))
    page.on('console', (message) => message.type() === 'error' && problems.push(message.text()))
    page.on('dialog', (dialog) => dialog.accept())
    await page.addInitScript(() => (window.open = () => null))
    const done: string[] = []
    try {
      await open(page)
      // The file itself can say the same in other words.
      await openTab(page, 'Document')
      await titleField(page).fill('Changed')
      // Every run starts with the same clipboard.
      for (const key of ['ControlOrMeta+a', 'ControlOrMeta+c', 'Enter']) await page.keyboard.press(key)
      await button(page, 'Undo').click()
      const original = await savedDocument(page)
      if (seed % 5 < 2) await openTab(page, 'Checks')
      const next = numbersFrom(seed)
      while (done.length < ACTIONS) {
        done.push(await act(page, next, isPrinted ? texts : [...texts, ...rareTexts], focus))
        expect(problems).toEqual([])
        await expect(page.locator('.pte-failure')).toHaveCount(0)
      }
      // Whatever happened, the template can be saved, everything can be taken back, and a file brings back the same.
      for (let i = 0; i < 3; i++) await page.keyboard.press('Escape')
      await pressUntilDone(page, 'Redo', problems)
      const last = await savedTemplate(page)
      await pressUntilDone(page, 'Undo', problems)
      expect(await savedDocument(page)).toEqual(original)
      await pressUntilDone(page, 'Redo', problems)
      expect(await savedDocument(page)).toEqual(last.document)
      await page.setViewportSize({ width: 1400, height: 2600 })
      const shown = await picture(page)
      const file = Buffer.from(await last.toFile())
      await reopen(page, file, last)
      // After all these changes, the pages have to look like those that are drawn at once here. Browsers smooth the edges
      // of letters differently if they only paint a part again. One wrong letter makes a difference of about 250.
      writeFileSync(info.outputPath('changed.png'), shown)
      const compare = async () => {
        const opened = await picture(page)
        writeFileSync(info.outputPath('opened.png'), opened)
        return difference(shown, opened)
      }
      await expect.poll(compare, 'it looks the same').toBeLessThan(70)
      expect(problems).toEqual([])
      if (!isPrinted) return
      const window = await browser.newPage({ baseURL, ...largeWindow })
      await compareWithPdf(window, last, file, info, name)
      await window.close()
    } catch (error) {
      console.log(`The last things before run ${seed} failed:\n  ${done.slice(-15).join('\n  ')}`)
      throw error
    }
  })
}
