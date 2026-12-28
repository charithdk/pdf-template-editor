import { builtInFonts } from './fonts.js'
import type { Block, PdfPage } from './types.js'
import { compiled, Module } from './wasm.js'

const load = compiled(() => import('./generated/reader.js'))

/** What goes into the names of fonts that come from PDFs, as in "Garamond (from PDF)". */
const LABEL = 'PDF'

export interface PdfInfo {
  /** What templates call this PDF. It's the same for every copy of the file. */
  name: string
  title: string
  /** The language of the text, or nothing. */
  language: string
  /** The width and height of each page, in points. */
  pages: [width: number, height: number][]
  isSigned: boolean
  /** Whether the PDF was made from a template that is attached to it. */
  hasTemplate: boolean
}

/** A part of an SVG drawing: the name of its tag, its attributes, and then the parts inside. */
export type Shown = [tag: string, attributes: Record<string, string>, ...inside: Shown[]]

/** What a page looks like. */
export interface PageDrawn {
  /** What to draw for each piece of the page. */
  pieces: Shown[][]
  definitions: Shown[]
  /** What kind of file each picture is. */
  pictures: string[]
}

export interface NewFont {
  number: number
  family: string
  bold: boolean
  italic: boolean
  /** The family that comes with the package and is closest to it, for letters that the font doesn't have. */
  similar: string
}

/** A page that was taken apart, so that it can be changed. */
export interface PageOpened {
  /** What is on it. Without this, the page can only be shown. */
  page: Omit<PdfPage, 'source' | 'page' | 'objects'> | null
  /** Those that no other page had before. */
  fonts: NewFont[]
  drawing: PageDrawn | null
}

interface OpenOptions {
  password?: string | undefined
  /** Fonts that there are already, besides those of the package. */
  families?: string[]
}

/** An existing PDF that is open. See `engine/reader/src/abi.rs`. */
export class Reader extends Module {
  readonly info: PdfInfo

  private constructor(instance: WebAssembly.Instance, file: Uint8Array, { password = '', families = [] }: OpenOptions) {
    super('reader', instance)
    const available = [...Object.keys(builtInFonts), ...families]
    this.info = this.json('reader_open', file, password, LABEL, JSON.stringify(available))
  }

  static async open(file: Uint8Array, options: OpenOptions = {}): Promise<Reader> {
    return new Reader(await WebAssembly.instantiate(await load()), file, options)
  }

  /** Takes a page apart, and also draws it if asked to. Pages count from 0. */
  page(index: number, isDrawn: boolean): PageOpened {
    return this.json('reader_page', index, isDrawn)
  }

  /** Draws a page in the pieces that it already has. */
  draw(index: number): PageDrawn {
    return this.json('reader_draw', index)
  }

  /** The file of a picture on the page that was drawn last. */
  picture(number: number): Uint8Array<ArrayBuffer> {
    return this.call('reader_picture', number)
  }

  font(number: number): Uint8Array<ArrayBuffer> {
    return this.call('reader_font', number)
  }

  /** Writes the PDF in the plain form that templates have. These pages are in the pieces that `page` found. */
  save(apart: Iterable<number> = []): Uint8Array<ArrayBuffer> {
    const forms = this.info.pages.map(() => 'w')
    for (const page of apart) forms[page] = 'p'
    return this.call('reader_save', forms.join(''))
  }

  /** The template that is attached to the PDF. */
  template(): Uint8Array<ArrayBuffer> {
    return this.call('reader_template')
  }
}

/** Whether a file is a PDF and not a template, which can have one in it. Some PDFs have other data in front. */
export function isPdf(file: Uint8Array): boolean {
  const start = new TextDecoder('latin1').decode(file.subarray(0, 1024))
  return start.includes('%PDF-') && !start.startsWith('PK')
}

/** The pages of a PDF as they are in a template that nobody has changed yet. */
export function wholePages({ name, pages }: PdfInfo): Block[] {
  return pages.map(([width, height], page) => ({ type: 'pdf-page', source: name, page, width, height }))
}
