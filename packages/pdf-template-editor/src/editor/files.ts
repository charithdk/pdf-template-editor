import type { Assets } from '../assets.js'
import { toBase64 } from '../data.js'
import { fontsInDrawing, typeOf } from '../drawings.js'
import type { Engine } from '../engine.js'
import { PdfTemplateError } from '../error.js'
import { builtInFonts, twins } from '../fonts.js'
import type { PagePieces, PdfSource } from '../pdfs.js'
import type { Review, TemplateDocument } from '../types.js'
import { printer, type Print } from './formats.js'
import { drawImage, readImage, type ImageFile, type ImageSize } from './images.js'

export interface ImageInfo extends ImageSize {
  name: string
  /** Sentences that say what it has that PDFs can't have, but browsers can show. */
  lost?: string[]
  /** Sentences that say what nobody can show, because it isn't in the file. */
  missing?: string[]
}

/** A font in the menu. */
export interface FontChoice {
  family: string
  /** The font of Microsoft Office whose letters are just as wide. */
  twin?: string
}

/** Fonts that look alike under other names. */
const aliases = new Map(
  Object.entries({
    helvetica: 'Arial',
    'helvetica neue': 'Arial',
    times: 'Times New Roman',
    courier: 'Courier New',
    'calibri light': 'Calibri',
    'cambria math': 'Cambria',
  }),
)

/** Releases the addresses of files. Browsers need a moment to load what was drawn last, even if it's gone already. */
export function release(addresses: Iterable<string>): void {
  const all = [...addresses]
  setTimeout(() => all.forEach((address) => URL.revokeObjectURL(address)), 1000)
}

const isEqual = (one: Uint8Array, other: Uint8Array) => one.length === other.length && one.every((byte, i) => byte === other[i])

/** The images, fonts and other files that the edited template can use. */
export class Files {
  readonly #assets: Assets
  #engine: Engine
  /** Where the browser finds the images. */
  readonly #addresses = new Map<string, string>()
  /** How large the files are that PDFs bring along. */
  readonly #sizes = new Map<string, number>()
  fonts: FontChoice[] = []

  constructor(assets: Assets, engine: Engine) {
    this.#assets = assets
    this.#engine = engine
    this.setEngine(engine)
  }

  destroy(): void {
    release(this.#addresses.values())
    this.#addresses.clear()
  }

  /** What a page of an existing PDF looks like, unless its PDF isn't open. */
  readonly piecesOf = (source: string, page: number): PagePieces | undefined => this.pdfs.get(source)?.pieces(page)

  /** The PDFs whose pages the template has. */
  get pdfs(): ReadonlyMap<string, PdfSource> {
    return this.#assets.pdfs
  }

  /** Gives the engine the fonts of pages that were just taken apart. */
  updateFonts(): void {
    this.#engine.update()
    this.#listFonts()
  }

  /** A new engine has to be set after the old one has failed. */
  setEngine(engine: Engine): void {
    this.#engine = engine
    this.#listFonts()
  }

  #listFonts(): void {
    const included = Object.entries(twins).map(([twin, family]) => ({ family, twin }))
    const faces = this.#engine.json<{ family: string }[]>('fonts')
    const added = new Set(faces.map(({ family }) => family).filter((family) => !Object.hasOwn(builtInFonts, family)))
    this.fonts = [...included, ...[...added].sort().map((family) => ({ family }))]
  }

  /** The font that has this name, or whose letters are as wide. */
  readonly fontFor = (name: string): string | undefined => {
    const wanted = (aliases.get(name.toLowerCase()) ?? name).toLowerCase()
    return this.fonts.find(({ family, twin }) => [family, twin].some((name) => name?.toLowerCase() === wanted))?.family
  }

  /** Prints values like in a PDF in this language. */
  printerFor(language: string): Print {
    return printer(this.#engine, language)
  }

  hasFonts(fonts: Iterable<string>): boolean {
    return this.#assets.has(fonts)
  }

  /** Loads fonts that come with the package. Says whether there was something new for the engine. */
  async needFonts(fonts: Iterable<string>): Promise<boolean> {
    const isNew = await this.#assets.need(fonts)
    if (isNew) this.#engine.update()
    return isNew
  }

  /** Adds a font file and says which family it belongs to. */
  async addFont(file: Blob): Promise<string> {
    const font = new Uint8Array(await file.arrayBuffer())
    const { family } = this.#engine.json<{ family: string }>('add_font', font)
    this.#assets.added.push({ font })
    this.#listFonts()
    return family
  }

  /** Adds an image and says how large it is on paper. It gets a name from its content, so none is there twice. */
  async addImage(blob: Blob): Promise<ImageInfo> {
    let info: ImageInfo | undefined
    try {
      info = await this.#addToEngine(await readImage(blob))
    } catch (error) {
      if (!(error instanceof PdfTemplateError)) throw error
    }
    // PDFs can't have every kind of PNG and JPEG file, and not all of what SVG files can have. Browsers can draw them.
    // If something is missing, they put a sign for it into the image, which isn't better.
    if (!info || (info.lost && !info.missing)) {
      try {
        info = await this.#addToEngine(await drawImage(blob, info))
      } catch (error) {
        if (!info) throw error
      }
    }
    // Text in drawings has become outlines.
    this.#assets.added.push({ name: info.name, image: this.#engine.call('image', info.name) })
    return info
  }

  async #addToEngine({ file, size }: ImageFile): Promise<ImageInfo> {
    await this.needFonts(fontsInDrawing(file))
    return { ...this.#engine.json<ImageInfo>('add_image', '', file), ...size }
  }

  /** Adds a file for PDFs to bring along, and says which name the template has for it. The same one isn't there twice. */
  async addAttachment(file: File): Promise<string> {
    const content = new Uint8Array(await file.arrayBuffer())
    const base = file.name.replace(/[\\/\p{Cc}]/gu, '-').trim() || 'file'
    for (let n = 1; ; n++) {
      // Each number has a folder of its own, so the last part is always what people know the file by.
      const name = `attachments/${n > 1 ? `${n}/` : ''}${base}`
      const known = this.attachment(name)
      if (known && isEqual(known, content)) return name
      if (known) continue
      this.#engine.call('add_attachment', name, content)
      this.#assets.added.push({ name, attachment: content })
      return name
    }
  }

  /** The content of a file that PDFs bring along. */
  attachment(name: string): Uint8Array | undefined {
    try {
      return this.#engine.call('attachment', name)
    } catch (error) {
      if (error instanceof PdfTemplateError) return undefined
      throw error
    }
  }

  /** How large a file is that PDFs bring along, in bytes. A name always stands for the same content. */
  sizeOfAttachment(name: string): number {
    const known = this.#sizes.get(name)
    if (known !== undefined) return known
    const size = this.attachment(name)?.length ?? 0
    this.#sizes.set(name, size)
    return size
  }

  /** What PDFs from a document would be like. */
  review(document: TemplateDocument): Review {
    return this.#engine.json('review_document', JSON.stringify(document))
  }

  /** Whether the engine has failed because of a mistake of its own, so that a new one is needed. */
  get hasFailed(): boolean {
    return this.#engine.hasFailed
  }

  #contentOf(name: string): Blob {
    const content = this.#engine.call('image', name)
    return new Blob([content], { type: typeOf(content) })
  }

  /** The address of an image for this page only. */
  readonly addressOf = (name: string): string => {
    let address = this.#addresses.get(name)
    if (!address) {
      address = URL.createObjectURL(this.#contentOf(name))
      this.#addresses.set(name, address)
    }
    return address
  }

  /** The image itself as an address, which other programs understand too. */
  readonly dataOf = (name: string): string => {
    const content = this.#engine.call('image', name)
    return `data:${typeOf(content)};base64,${toBase64(content)}`
  }
}
