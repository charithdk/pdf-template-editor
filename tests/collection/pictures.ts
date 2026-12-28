import { crc32, deflateSync } from 'node:zlib'
import { PDFiumLibrary, type PDFiumDocument } from '@hyzyla/pdfium'
import type { Box } from '../../packages/pdf-template-editor/src/editor/layout.js'

export interface Picture {
  width: number
  height: number
  /** Red, green, blue and alpha of every pixel. */
  data: Uint8Array
  /** How many pixels a point has. */
  scale: number
}

const library = await PDFiumLibrary.init()

/** A PDF as Chrome shows it. */
export class Shown {
  readonly pageCount: number
  readonly #document: PDFiumDocument

  private constructor(document: PDFiumDocument) {
    this.#document = document
    this.pageCount = document.getPageCount()
  }

  /** Opens a PDF. If it's locked, one of the passwords has to be right. */
  static async open(pdf: Uint8Array, passwords: string[] = []): Promise<Shown> {
    try {
      return new Shown(await library.loadDocument(pdf))
    } catch (error) {
      for (const password of passwords) {
        const document = await library.loadDocument(pdf, password).catch(() => undefined)
        if (document) return new Shown(document)
      }
      throw error
    }
  }

  async page(index: number, scale: number): Promise<Picture> {
    const [width, height] = this.sizeOf(index).map((size) => Math.max(1, Math.round(size * scale))) as [number, number]
    const page = this.#document.getPage(index)
    const { data } = await page.render({ width, height, renderFormFields: true })
    const picture = { width, height, data: data.slice(), scale }
    page.close()
    return picture
  }

  /** The width and height of a page in points. */
  sizeOf(index: number): [width: number, height: number] {
    const { originalWidth, originalHeight } = this.#document.getPage(index).getOriginalSize()
    return [originalWidth, originalHeight]
  }

  /** How often every letter is in the file. Two letters that are written as one count as two. */
  letters(): Map<string, number> {
    const counts = new Map<string, number>()
    for (const page of this.#document.pages()) {
      let text = ''
      try {
        text = page.getText()
      } catch {
        // Damaged pages have none.
      }
      for (const letter of text.normalize('NFKC').match(/[\p{L}\p{N}]/gu) ?? []) counts.set(letter, (counts.get(letter) ?? 0) + 1)
      page.close()
    }
    return counts
  }

  close(): void {
    this.#document.destroy()
  }
}

/** How far colours have to be apart to look different. */
const VISIBLE = 40

/**
 * The pixels that look different, apart from those in these places. Edges can move by a fraction of a pixel, so a pixel only
 * counts if its colour isn't between those around the same place in the other picture.
 */
export function differences(one: Picture, other: Picture, given: Box[]): [x: number, y: number][] {
  const found: [number, number][] = []
  const places = scaled(given, one.scale)
  for (let y = 0; y < Math.min(one.height, other.height); y++) {
    const ignored = places.filter(([, top, , height]) => y + 1 > top && y < top + height)
    for (let x = 0; x < Math.min(one.width, other.width); x++) {
      const [a, b] = [(y * one.width + x) * 4, (y * other.width + x) * 4]
      if (one.data[a] === other.data[b] && one.data[a + 1] === other.data[b + 1] && one.data[a + 2] === other.data[b + 2]) continue
      if (ignored.some(([left, , width]) => x + 1 > left && x < left + width)) continue
      if (isAlone(one, a, other, x, y) || isAlone(other, b, one, x, y)) found.push([x, y])
    }
  }
  return found
}

const scaled = (boxes: Box[], scale: number) => boxes.map((box) => box.map((value) => value * scale) as Box)

/** Whether the colour of this pixel isn't between those around the same place in the other picture. */
function isAlone({ data }: Picture, at: number, other: Picture, x: number, y: number): boolean {
  for (const color of [0, 1, 2]) {
    let [least, most] = [255, 0]
    for (let v = Math.max(0, y - 1); v <= Math.min(other.height - 1, y + 1); v++) {
      for (let u = Math.max(0, x - 1); u <= Math.min(other.width - 1, x + 1); u++) {
        const value = other.data[(v * other.width + u) * 4 + color]!
        least = Math.min(least, value)
        most = Math.max(most, value)
      }
    }
    const value = data[at + color]!
    if (value < least - VISIBLE || value > most + VISIBLE) return true
  }
  return false
}

/** Both pictures next to each other as a PNG file, with the differences in red and the places without them in blue. */
export function sideBySide(one: Picture, other: Picture, found: [x: number, y: number][], places: Box[]): Buffer {
  const width = one.width + 10 + other.width
  const height = Math.max(one.height, other.height)
  // Every row starts with a zero, which says that the pixels follow as they are.
  const rows = Buffer.alloc((width * 4 + 1) * height, 128)
  const set = (x: number, y: number, color: number[]) => rows.set(color, y * (width * 4 + 1) + 1 + x * 4)
  for (let y = 0; y < height; y++) rows[y * (width * 4 + 1)] = 0
  for (const [picture, left] of [[one, 0], [other, one.width + 10]] as const) {
    for (let y = 0; y < picture.height; y++) {
      const start = y * picture.width * 4
      rows.set(picture.data.subarray(start, start + picture.width * 4), y * (width * 4 + 1) + 1 + left * 4)
    }
  }
  const isInside = (x: number, y: number) => x >= 0 && y >= 0 && x < other.width && y < other.height
  for (const [left, top, wide, high] of scaled(places, other.scale)) {
    for (let x = Math.floor(left); x < left + wide; x++) {
      for (const y of [Math.floor(top), Math.floor(top + high)]) if (isInside(x, y)) set(one.width + 10 + x, y, [90, 140, 255, 255])
    }
  }
  for (const [x, y] of found) set(one.width + 10 + x, y, [255, 0, 0, 255])
  const chunk = (type: string, content: Uint8Array) => {
    const named = Buffer.concat([Buffer.from(type), content])
    const [length, sum] = [Buffer.alloc(4), Buffer.alloc(4)]
    length.writeUInt32BE(content.length)
    sum.writeUInt32BE(crc32(named))
    return Buffer.concat([length, named, sum])
  }
  const header = Buffer.from([0, 0, 0, 0, 0, 0, 0, 0, 8, 6, 0, 0, 0])
  header.writeUInt32BE(width, 0)
  header.writeUInt32BE(height, 4)
  const signature = Buffer.from('89504e470d0a1a0a', 'hex')
  return Buffer.concat([signature, chunk('IHDR', header), chunk('IDAT', deflateSync(rows)), chunk('IEND', Buffer.alloc(0))])
}
