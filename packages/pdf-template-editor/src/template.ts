import { Assets, type FilesByName } from './assets.js'
import { blankDocument, PDF_STYLE, pdfStyle } from './blank.js'
import { fileToBase64, toJson } from './data.js'
import { Engine } from './engine.js'
import { PdfTemplateError } from './error.js'
import { fontsIn } from './fonts.js'
import { isPdf, Reader, wholePages, type PdfInfo } from './reader.js'
import type { Attachment, Input, Problem, RenderOptions, Review, TemplateDocument } from './types.js'

/** An engine for a group of templates that use the same files, such as all versions of one being edited. */
export class Workshop {
  readonly assets: Assets
  #engine: Promise<Engine> | undefined
  #open: PdfTemplate | undefined

  constructor(assets: Assets) {
    this.assets = assets
  }

  /** Runs something with this template open in the engine. */
  async use<T>(template: PdfTemplate, run: (engine: Engine) => T): Promise<T> {
    if (this.#open !== template) {
      await this.assets.need(fontsIn(template.document))
      await Promise.all([...this.assets.pdfs.values()].map((pdf) => pdf.prepare()))
    }
    const engine = await this.#start()
    return this.#guard(() => {
      if (this.#open !== template) {
        this.#open = undefined
        engine.update()
        engine.call('open_document', JSON.stringify(template.document))
        this.#open = template
      }
      return run(engine)
    })
  }

  /** The template of the file that everything comes from. */
  async openFile(): Promise<PdfTemplate> {
    const engine = await this.#start()
    return this.#guard(() => (this.#open = makeTemplate(engine.json('document'), this)))
  }

  #start(): Promise<Engine> {
    const start = async () => {
      await this.assets.need([])
      return Engine.start(this.assets, { withPdfs: true })
    }
    this.#engine ??= start().catch((error: unknown) => {
      this.#engine = undefined
      throw error
    })
    return this.#engine
  }

  #guard<T>(run: () => T): T {
    try {
      return run()
    } catch (error) {
      if (!(error instanceof PdfTemplateError)) {
        // The engine crashed and can't be used any more. The next call gets a new one.
        this.#engine = undefined
        this.#open = undefined
      }
      throw error
    }
  }
}

/** For the editor, which shares the fonts and images of a template and makes a new one after every change. */
export let workshopOf: (template: PdfTemplate) => Workshop
export let makeTemplate: (document: TemplateDocument | (() => TemplateDocument), workshop: Workshop) => PdfTemplate

/** A template that can be filled in. It never changes: the editor makes a new one for every change. */
export class PdfTemplate {
  #document: TemplateDocument | (() => TemplateDocument)
  readonly #workshop: Workshop

  static {
    workshopOf = (template) => template.#workshop
    makeTemplate = (document, workshop) => new PdfTemplate(document, workshop)
  }

  private constructor(document: TemplateDocument | (() => TemplateDocument), workshop: Workshop) {
    this.#document = document
    this.#workshop = workshop
  }

  /** The template as JSON. To change it, change a copy and pass that to `createTemplate`. */
  get document(): TemplateDocument {
    if (typeof this.#document === 'function') this.#document = this.#document()
    return this.#document
  }

  get title(): string {
    return this.document.title ?? ''
  }

  /** What the template needs, for example to build a form. */
  get inputs(): Input[] {
    return this.document.inputs ?? []
  }

  /** A complete example of the data. */
  get sample(): Record<string, unknown> {
    return this.document.sample ?? {}
  }

  /**
   * Fills in the template and returns the PDF. If something is missing or wrong, it throws a `PdfTemplateError` that lists
   * everything to fix.
   *
   * The data is an object with a value for each input, or its JSON. Dates are texts such as `2026-12-24` or objects of the
   * class `Date`, which are printed in the time zone of the computer. Images are the content of a PNG, JPEG or SVG file,
   * as bytes, a `Blob` or Base64. An SVG image can also be its text.
   */
  async render(data: object | string, options: RenderOptions = {}): Promise<Uint8Array<ArrayBuffer>> {
    for (const name of ['password', 'ownerPassword'] as const) {
      // A setting that somebody forgot must not lead to a PDF that everybody can open.
      if (name in options && options[name] == null) {
        const message = `The option ${name} is ${options[name]}. Leave it out if the PDF doesn't need one.`
        throw new PdfTemplateError('invalid-options', message)
      }
    }
    const { date = new Date(), attachments = [], ...rest } = options
    const json = await toJson(data)
    const encode = async (file: Attachment) => ({ ...file, content: await fileToBase64(file.content) })
    const isLocked = [rest.password, rest.permissions, rest.ownerPassword].some((option) => option !== undefined)
    const settings = JSON.stringify({
      ...rest,
      date: date.toISOString().replace(/\.\d+Z$/, 'Z'),
      attachments: await Promise.all(attachments.map(encode)),
      // The engine has no source of random numbers.
      random: isLocked ? await fileToBase64(crypto.getRandomValues(new Uint8Array(32))) : undefined,
    })
    return this.#workshop.use(this, (engine) => engine.call('render', json, settings))
  }

  /** Lists everything that is missing or wrong in the data, without making a PDF. If nothing is, the list is empty. */
  async check(data: object | string): Promise<Problem[]> {
    const json = await toJson(data)
    return this.#workshop.use(this, (engine) => engine.json<Problem[]>('check_data', json))
  }

  /**
   * Says which standards PDFs from this template can meet, and lists what stands in the way of the others or makes the
   * PDFs hard to read for some people. It looks at the pages with the sample data.
   */
  review(): Promise<Review> {
    return this.#workshop.use(this, (engine) => engine.json<Review>('review'))
  }

  /** The content of a `.pdftemplate` file, which the libraries for all languages can open. */
  toFile(): Promise<Uint8Array<ArrayBuffer>> {
    return this.#workshop.use(this, (engine) => engine.call('save_file'))
  }
}

/** Files that a template can use, and the editor offers. A saved template contains the ones that it does use. */
export interface TemplateAssets {
  /** TTF or OTF files, one for each style of a font. */
  fonts?: Uint8Array[]
  /**
   * PNG, JPEG or SVG files by the name that the template uses for them, such as `images/logo.png`. SVG images lose effects
   * such as shadows, which PDFs can't have.
   */
  images?: FilesByName
  /** Existing PDFs by the name that the template uses for them, in the form in which template files contain them. */
  pdfs?: FilesByName
  /** The files that the template attaches to PDFs, by the names that it uses for them, such as `attachments/terms.pdf`. */
  attachments?: FilesByName
}

export interface LoadOptions extends TemplateAssets {
  /** Opens a PDF that is locked. */
  password?: string
}

/**
 * Opens a `.pdftemplate` file, which brings its own fonts and images, or makes a template from the pages of a PDF. If the
 * PDF was made from a template and contains it, this opens that one.
 */
export async function loadTemplate(
  file: Uint8Array | ArrayBuffer | Blob,
  { password, ...assets }: LoadOptions = {},
): Promise<PdfTemplate> {
  let bytes: Uint8Array
  if (ArrayBuffer.isView(file)) bytes = file
  else if (file && typeof file === 'object') bytes = new Uint8Array('arrayBuffer' in file ? await file.arrayBuffer() : file)
  else throw new TypeError('This needs the content of a file, as a Uint8Array, ArrayBuffer or Blob.')
  if (!isPdf(bytes)) {
    // Template files are ZIP archives.
    if (bytes[0] !== 0x50 || bytes[1] !== 0x4b) {
      throw new PdfTemplateError('invalid-template', "This is neither a PDF nor a .pdftemplate file, or it's damaged.")
    }
    return new Workshop(new Assets({ ...assets, file: bytes })).openFile()
  }
  const reader = await Reader.open(bytes, { password })
  const { info } = reader
  if (info.hasTemplate) return new Workshop(new Assets({ ...assets, file: reader.template() })).openFile()
  const pdfs = { ...assets.pdfs, [info.name]: reader.save() }
  const workshop = new Workshop(new Assets({ ...assets, pdfs, isSigned: info.isSigned }))
  return makeTemplate(pdfDocument(info, 'name' in file ? String(file.name) : ''), workshop)
}

const isLanguage = /^[a-z]{2,3}(-[a-z0-9]{2,8})*$/i

/** A template that is the same as a PDF. New pages in it are as large as the first one, but never tiny. */
function pdfDocument(info: PdfInfo, fileName: string): TemplateDocument {
  const [width, height] = info.pages[0]!.map((size) => Math.max(size, 72)) as [number, number]
  const blank = blankDocument()
  const margin = Math.min(72, Math.round(Math.min(width, height) / 8))
  const page = { ...blank.page!, width, height, margins: { top: margin, right: margin, bottom: margin, left: margin } }
  return {
    ...blank,
    title: info.title || fileName.replace(/\.pdf$/i, '') || blank.title!,
    language: isLanguage.test(info.language) ? info.language : blank.language!,
    page: { ...page, headerDistance: margin / 2, footerDistance: margin / 2 },
    styles: { ...blank.styles, [PDF_STYLE]: pdfStyle },
    body: wholePages(info),
  }
}

/**
 * Makes a template from its JSON, or an empty one. Besides the files that are passed in, it can use the fonts that come
 * with this package: Carlito, Liberation Sans, Liberation Serif, Caladea and Liberation Mono.
 */
export async function createTemplate(
  document: TemplateDocument = blankDocument(),
  assets: TemplateAssets = {},
): Promise<PdfTemplate> {
  const template = makeTemplate(JSON.parse(JSON.stringify(document)), new Workshop(new Assets(assets)))
  await workshopOf(template).use(template, () => {})
  return template
}
