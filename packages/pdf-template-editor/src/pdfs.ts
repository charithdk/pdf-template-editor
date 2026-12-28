import { PdfTemplateError } from './error.js'
import { Reader, type PageDrawn, type PageOpened, type PdfInfo } from './reader.js'

/** What a page looks like, with the files of its pictures. */
export interface PagePieces extends Omit<PageDrawn, 'pictures'> {
  pictures: Blob[]
}

/** What is on a page. */
export type PageParts = NonNullable<PageOpened['page']>

/** How many pages are kept as they look. */
const KEPT = 12

/** What people see instead of a page that is damaged, or has too much on it. */
function notShown([width, height]: PdfInfo['pages'][number]): PagePieces {
  const text = 'This page can’t be shown here, but it will be in the PDF.'
  const place = { x: `${width / 2}`, y: `${height / 2}`, 'font-size': `${Math.min(13, width / 32)}` }
  return { pieces: [[['text', { ...place, class: 'pte-not-shown', '#': text }]]], definitions: [], pictures: [] }
}

/**
 * An existing PDF whose pages a group of templates uses. Its file is in the plain form that `engine/reader/src/clean.rs`
 * writes, and has all pages that are needed.
 */
export class PdfSource {
  /** Grows with every change that engines need to know about. 0 is what they have from the template file. */
  version: number
  /** Fonts with the letters of the PDF, for new text on the pages that were taken apart. */
  readonly fonts: Uint8Array[] = []
  /** The family that is closest to each of them, for other letters. */
  readonly substitutes: Record<string, string> = {}
  readonly #original: Uint8Array
  /** Pages that templates have in pieces, but the original file doesn't. */
  readonly #changed = new Set<number>()
  /** Pages that the reader has taken apart, in this order. */
  readonly #apart = new Set<number>()
  /** Pages that can only be shown as they are. */
  readonly #whole = new Set<number>()
  /** Pages that can't even be shown, with what people see instead. */
  readonly #notShown = new Map<number, PagePieces>()
  readonly #known = new Map<number, PagePieces>()
  /** What is on pages that were shown before somebody asked for it. */
  readonly #found = new Map<number, PageParts>()
  #families: string[] = []
  #opening: Promise<void> | undefined
  #reader: Reader | undefined

  constructor(original: Uint8Array, version: number) {
    this.#original = original
    this.version = version
  }

  /** Gets ready to show pages and take them apart. New fonts get other names than these families. */
  open(families: string[] = this.#families): Promise<void> {
    this.#families = families
    this.#opening ??= Reader.open(this.#original, { families }).then(
      (reader) => {
        // After a failure, fonts need the same names as before.
        for (const page of this.#apart) reader.page(page, false)
        this.#reader = reader
      },
      (error: unknown) => {
        this.#opening = undefined
        throw error
      },
    )
    return this.#opening
  }

  get isOpen(): boolean {
    return this.#reader !== undefined
  }

  /** Not known while the PDF isn't open. */
  get pageCount(): number | undefined {
    return this.#reader?.info.pages.length
  }

  /** The PDF as templates need it now. If some of its pages have changed, it has to be open. */
  file(): Uint8Array {
    return this.#changed.size > 0 ? this.#use((reader) => reader.save(this.#changed)) : this.#original
  }

  /** Waits until `file` has everything that it needs. */
  async prepare(): Promise<void> {
    if (this.#changed.size > 0) await this.open()
  }

  /** Says that a template has a page in pieces. If that isn't due to this reader, the file has them already. */
  use(page: number): void {
    if (!this.#apart.has(page)) this.#whole.add(page)
    else if (!this.#changed.has(page)) {
      this.#changed.add(page)
      this.version++
    }
  }

  /** Whether a page can only be shown, as far as that's known. */
  isWhole(page: number): boolean {
    return this.#whole.has(page)
  }

  /** Finds out what is on a page. Returns nothing if it can only be shown. The PDF has to be open. */
  takeApart(page: number): PageParts | undefined {
    const parts = this.#found.get(page) ?? this.#find(page, false)
    this.#found.delete(page)
    return parts
  }

  #find(page: number, isDrawn: boolean): PageParts | undefined {
    if (this.#whole.has(page)) return undefined
    try {
      return this.#use((reader) => {
        const { page: parts, fonts, drawing } = reader.page(page, isDrawn)
        if (drawing) this.#keep(reader, page, drawing)
        for (const { number, family, similar } of fonts) {
          this.fonts.push(reader.font(number))
          this.substitutes[family] = similar
        }
        ;(parts ? this.#apart : this.#whole).add(page)
        return parts ?? undefined
      })
    } catch (error) {
      console.error(error)
      this.#whole.add(page)
      return undefined
    }
  }

  /** What a page looks like, in the pieces that templates know. The PDF has to be open, also again after a failure. */
  pieces(page: number): PagePieces | undefined {
    const known = this.#known.get(page) ?? this.#notShown.get(page)
    if (known) return known
    if (!this.#reader) return undefined
    const size = this.#reader.info.pages[page]!
    const isNew = !this.#apart.has(page)
    const parts = this.#find(page, true)
    if (isNew && parts) this.#found.set(page, parts)
    // Even if nobody can find out what is on the page, the next reader may be able to show it.
    if (!this.isOpen) return undefined
    try {
      return this.#known.get(page) ?? this.#use((reader) => this.#keep(reader, page, reader.draw(page)))
    } catch (error) {
      console.error(error)
      const look = notShown(size)
      this.#notShown.set(page, look)
      return look
    }
  }

  #keep(reader: Reader, page: number, { pieces, definitions, pictures }: PageDrawn): PagePieces {
    const files = pictures.map((type, number) => new Blob([reader.picture(number)], { type }))
    const look = { pieces, definitions, pictures: files }
    this.#known.set(page, look)
    const [oldest] = this.#known.keys()
    if (this.#known.size > KEPT) this.#known.delete(oldest!)
    return look
  }

  #use<T>(run: (reader: Reader) => T): T {
    if (!this.#reader) throw new Error('The PDF is not open.')
    try {
      return run(this.#reader)
    } catch (error) {
      // After any other error, the reader can't be used any more. `open` starts a new one.
      if (!(error instanceof PdfTemplateError)) this.#opening = this.#reader = undefined
      throw error
    }
  }
}
