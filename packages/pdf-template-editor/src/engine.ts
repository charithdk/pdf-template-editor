import type { Asset, Assets } from './assets.js'
import { isDrawing } from './drawings.js'
import { PdfTemplateError } from './error.js'
import { compiled, Module } from './wasm.js'

const load = compiled(() => import('./generated/engine.js'))

/** One running copy of the engine. See `engine/src/abi.rs` for what it offers. */
export class Engine extends Module {
  readonly #assets: Assets
  readonly #withPdfs: boolean
  /** The added files that the engine has. */
  readonly #known = new Set<Asset>()
  /** Which version of each PDF it has, and how many of its fonts. */
  readonly #pdfs = new Map<string, { version: number; fonts: number }>()

  private constructor(instance: WebAssembly.Instance, assets: Assets, withPdfs: boolean) {
    super('engine', instance)
    this.#assets = assets
    this.#withPdfs = withPdfs
  }

  /** Existing PDFs are only needed to write new ones, not to lay out the pages. */
  static async start(assets: Assets, { withPdfs }: { withPdfs: boolean }): Promise<Engine> {
    const engine = new Engine(await WebAssembly.instantiate(await load()), assets, withPdfs)
    if (assets.file) engine.call('open_file', assets.file)
    engine.update()
    return engine
  }

  /** Gets the files that were added since the last time. */
  update(): void {
    const isFont = (asset: Asset) => Number('font' in asset)
    const added = this.#assets.added.filter((asset) => !this.#known.has(asset))
    // Images can have text, so the fonts come first.
    for (const asset of added.sort((a, b) => isFont(b) - isFont(a))) {
      if ('font' in asset) this.call('add_font', asset.font)
      else if ('image' in asset) this.#addImage(asset)
      else this.call('add_attachment', asset.name, asset.attachment)
      this.#known.add(asset)
    }
    for (const [name, pdf] of this.#assets.pdfs) {
      const { fonts, version } = pdf
      const known = this.#pdfs.get(name) ?? { version: 0, fonts: 0 }
      this.#pdfs.set(name, known)
      for (; known.fonts < fonts.length; known.fonts++) this.#addPdfFont(fonts[known.fonts]!)
      if (!this.#withPdfs || known.version === version) continue
      this.call('add_pdf', name, pdf.file())
      known.version = version
    }
  }

  /** The text in drawings has become outlines now. The next engine gets those, because it can have other fonts. */
  #addImage(asset: { name: string; image: Uint8Array }): void {
    this.call('add_image', asset.name, asset.image)
    if (isDrawing(asset.image)) asset.image = this.call('image', asset.name)
  }

  /** Text in fonts that can't be used gets similar ones. */
  #addPdfFont(font: Uint8Array): void {
    try {
      this.call('add_font', font)
    } catch (error) {
      if (!(error instanceof PdfTemplateError)) throw error
    }
  }
}
