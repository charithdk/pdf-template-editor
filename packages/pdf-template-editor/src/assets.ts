import { fontsInDrawing } from './drawings.js'
import { builtInFonts } from './fonts.js'
import { PdfSource } from './pdfs.js'

/** A file that templates can use. */
export type Asset = { font: Uint8Array } | { name: string; image: Uint8Array } | { name: string; attachment: Uint8Array }

/**
 * The files that a group of templates can use, such as all versions of one that is being edited. Nothing is ever taken
 * out, because undo can bring back what used it.
 */
export class Assets {
  /** A template file, which brings its own. */
  readonly file: Uint8Array | undefined
  /** If the same font comes twice, the first one counts. */
  readonly added: Asset[] = []
  /** The existing PDFs by their names. Those from the template file are only here once somebody edits it. */
  readonly pdfs: Map<string, PdfSource>
  /** Whether the pages come from a PDF that somebody has signed. */
  readonly isSigned: boolean
  /** The fonts for text in images, which is only text until an engine gets them. */
  readonly #inImages: string[]
  readonly #loaded = new Set<string>()

  constructor({ file, fonts = [], images = {}, pdfs = {}, attachments = {}, isSigned = false }: Files = {}) {
    this.file = file
    for (const font of fonts) this.added.push({ font })
    for (const [name, image] of Object.entries(images)) this.added.push({ name, image })
    for (const [name, attachment] of Object.entries(attachments)) this.added.push({ name, attachment })
    this.pdfs = new Map(Object.entries(pdfs).map(([name, pdf]) => [name, new PdfSource(pdf, 1)]))
    this.isSigned = isSigned
    this.#inImages = Object.values(images).flatMap(fontsInDrawing)
  }

  /** Whether all of these fonts are there that come with the package. */
  has(fonts: Iterable<string>): boolean {
    return [...fonts].every((name) => this.#loaded.has(name) || !Object.hasOwn(builtInFonts, name))
  }

  /** Loads those of these fonts that come with the package, and those for images. Says whether there was something new. */
  async need(fonts: Iterable<string>): Promise<boolean> {
    const all = new Set([...fonts, ...this.#inImages])
    const wanted = [...all].filter((name) => Object.hasOwn(builtInFonts, name) && !this.#loaded.has(name))
    const families = await Promise.all(wanted.map(async (name) => ({ name, files: await load(name) })))
    // They may have been needed twice at the same time.
    const added = families.filter(({ name }) => !this.#loaded.has(name))
    for (const { name, files } of added) {
      this.#loaded.add(name)
      for (const font of files) this.added.push({ font })
    }
    return added.length > 0
  }
}

/** Loads a font that comes with the package. If that fails, browsers only say which script is missing. */
async function load(name: string): Promise<Uint8Array[]> {
  try {
    return await builtInFonts[name]!()
  } catch (cause) {
    throw new TypeError(`The font ${name} could not be loaded.`, { cause })
  }
}

interface Files {
  file?: Uint8Array | undefined
  fonts?: Uint8Array[] | undefined
  images?: FilesByName | undefined
  pdfs?: FilesByName | undefined
  attachments?: FilesByName | undefined
  isSigned?: boolean
}

/** Files by the name that the template uses for them, such as `images/logo.png`. */
export type FilesByName = Record<string, Uint8Array>
