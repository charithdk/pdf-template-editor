import { writeFileSync } from 'node:fs'
import { createCanvas, loadImage, type Canvas, type Image } from '@napi-rs/canvas'
import type { Page, TestInfo } from '@playwright/test'
import { createTemplate, type Format, type Input, type TemplateDocument } from 'pdf-template-editor/generate'
import type { PDFDocumentProxy } from 'pdfjs-dist/legacy/build/pdf.mjs'
import { unzip } from '../../packages/pdf-template-editor/test/unzip.js'

/** A window that shows several pages at 100 %, for `comparePages`. */
export const largeWindow = { viewport: { width: 1500, height: 4800 }, deviceScaleFactor: 2 }

// From 0 to 255. One wrong letter makes a difference of 250, and moving everything by a quarter of a pixel makes one of 90.
const limit = 70

// Hides what only helps with editing, and puts every page into the top left corner.
const content = `
  .pte-hints, .pte-caret, .pte-frame, .pte-chip, .pte-example, .pte-image-name { visibility: hidden }
  .pte-fill-in, .pte-fill-in-sign, .pte-fill-in-name { visibility: hidden }
  .pte-in-header, .pte-in-body, .pte-in-footer { opacity: 1 !important }
  .pte-page { position: fixed; left: 0 !important; top: 0 !important; z-index: 1000 }`

type Data = Record<string, unknown>
type Box = Record<'left' | 'top' | 'right' | 'bottom', number>

const isData = (value: unknown): value is Data => typeof value === 'object' && value !== null && !Array.isArray(value)

/** The value of an input. Of lists on the way there, only the first entry counts. */
function valueAt(data: unknown, name: string): unknown {
  return name.split('.').reduce<unknown>((value, key) => {
    const [first] = Array.isArray(value) ? value : [value]
    return isData(first) ? first[key] : undefined
  }, data)
}

/** The same data with one entry in every list. */
function firstEntries(data: Data, inputs: Input[]): Data {
  const result = structuredClone(data)
  for (const { name, type, fields = [] } of inputs) {
    if (type !== 'list') continue
    const path = name.split('.')
    const key = path.pop()!
    const place = path.reduce<Data>((data, key) => (data[key] ??= {}) as Data, result)
    const [entry = {}] = (place[key] ?? []) as Data[]
    place[key] = [firstEntries(entry, fields)]
  }
  return result
}

const optional = (inputs: Input[]): Input[] =>
  inputs.map(({ fields, ...input }) => ({ ...input, required: false, ...(fields && { fields: optional(fields) }) }))

/** Whether nothing would be printed for a value. */
const isEmpty = (value: unknown, format?: Format) =>
  value === undefined || value === null || value === '' || (format?.type === 'boolean' && format[value ? 'yes' : 'no'] === '')

/**
 * Makes the PDF of what the editor shows for a template file: everything once, whatever its condition says, with the first
 * entry of every list, and with the names of inputs where nothing would be printed.
 */
export async function printAsShown(file: Uint8Array): Promise<Uint8Array> {
  const files = [...unzip(file)]
  const [, json] = files.find(([name]) => name === 'template.json')!
  const { inputs = [], sample = {}, ...content } = JSON.parse(json.toString()) as TemplateDocument
  const data = firstEntries(sample, inputs)
  const change = (value: unknown): unknown => {
    if (Array.isArray(value)) return value.map(change)
    if (!isData(value)) return value
    const { when: _when, ...rest } = value
    const { variable, format, ...look } = rest
    // The place of an image without a value stays empty.
    const isText = typeof variable === 'string' && !('width' in rest)
    if (isText && isEmpty(valueAt(data, variable), format as Format)) return { ...look, text: `{${variable}}` }
    return Object.fromEntries(Object.entries(rest).map(([key, value]) => [key, change(value)]))
  }
  const document = { ...(change(content) as TemplateDocument), inputs: optional(inputs), sample: data }
  const filesIn = (folder: string) => files.filter(([name]) => name.startsWith(`${folder}/`))
  const [images, pdfs, attachments] = ['images', 'pdf', 'attachments'].map((folder) => Object.fromEntries(filesIn(folder)))
  const fonts = filesIn('fonts').map(([, font]) => font)
  const template = await createTemplate(document, { fonts, images, pdfs, attachments })
  return template.render(data)
}

/**
 * Compares the pages that the editor has drawn with those of a PDF, and says where they look different. Both pictures of
 * such a page are in the results of the test.
 */
export async function comparePages(page: Page, pdf: PDFDocumentProxy, info: TestInfo): Promise<string[]> {
  const found: string[] = []
  const elements = await page.locator('.pte-page').elementHandles()
  const numbers = await page.locator('.pte-page').evaluateAll((pages) => pages.map((page) => Number((page as HTMLElement).dataset.page)))
  const style = await page.addStyleTag({ content })
  for (const [i, element] of elements.entries()) {
    const number = numbers[i]!
    await element.evaluate((page) => page.parentElement!.append(page))
    const { width, height } = (await element.boundingBox())!
    const clip = { x: 0, y: 0, width: Math.floor(width), height: Math.floor(height) }
    const screen = await loadImage(await page.screenshot({ clip }))

    const sheet = await pdf.getPage(number)
    const canvas = createCanvas(screen.width, screen.height)
    const viewport = sheet.getViewport({ scale: (2 * 4) / 3 })
    await sheet.render({ canvas: canvas as never, canvasContext: canvas.getContext('2d') as never, viewport }).promise

    // Of an image that is cut off, only what can be seen.
    const boxes = await element.$$eval('image', (images) =>
      images.map((image) => {
        const [whole, room] = [image, image.parentElement!.closest('svg')!].map((element) => element.getBoundingClientRect())
        const [left, top] = [Math.max(whole!.left, room!.left), Math.max(whole!.top, room!.top)]
        return { left, top, right: Math.min(whole!.right, room!.right), bottom: Math.min(whole!.bottom, room!.bottom) }
      }),
    )
    const difference = compare(screen, canvas, boxes)
    if (difference === undefined) continue
    writeFileSync(info.outputPath(`${number}-screen.png`), screen.src as Buffer)
    writeFileSync(info.outputPath(`${number}-pdf.png`), canvas.toBuffer('image/png'))
    found.push(`page ${number}, ${difference}`)
  }
  await style.evaluate((style) => (style as HTMLElement).remove())
  return found
}

/** Where two pictures of a page differ the most, if they do. */
function compare(shown: Image, printed: Canvas, images: Box[]): string | undefined {
  // At half the size, it doesn't matter how the edges of the letters are smoothed.
  const [width, height] = [shown.width / 2, shown.height / 2]
  const [screen, pdf] = [shown, printed].map((picture) => {
    const context = createCanvas(width, height).getContext('2d')
    context.drawImage(picture, 0, 0, width, height)
    return context.getImageData(0, 0, width, height).data
  }) as [Uint8ClampedArray, Uint8ClampedArray]
  // Every program has its own way to make an image smaller, so differences in images count only half.
  const isInImage = (x: number, y: number) =>
    images.some(({ left, top, right, bottom }) => x + 1 >= left && x <= right && y + 1 >= top && y <= bottom)
  const differences = screen.map((value, i) => {
    const pixel = Math.floor(i / 4)
    const difference = Math.abs(value - pdf[i]!)
    return difference > limit && isInImage(pixel % width, Math.floor(pixel / width)) ? difference / 2 : difference
  })
  const most = differences.reduce((most, value) => Math.max(most, value), 0)
  if (most <= limit) return undefined
  const pixel = Math.floor(differences.indexOf(most) / 4)
  const color = (data: Uint8ClampedArray) => [...data.slice(pixel * 4, pixel * 4 + 3)].join(' ')
  const many = differences.filter((value) => value > limit).length
  const place = `${pixel % width} to the right and ${Math.floor(pixel / width)} down`
  return `${place}: ${color(screen)} instead of ${color(pdf)}, ${many} values above the limit`
}
