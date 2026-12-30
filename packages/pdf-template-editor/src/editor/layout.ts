import type { Node } from 'prosemirror-model'
import type { Engine } from '../engine.js'
import type { BarcodeKind, Block as TemplateBlock, FieldKind } from '../types.js'
import { blocksOf, BODY, hasParts, storiesOf, storyNode, type Block, type Place, type Story } from './places.js'
import { blockFromNode, endsUnused, fromNode } from './schema.js'

/** Left, top, width and height on a page, in points. */
export type Box = [x: number, y: number, width: number, height: number]

/** One line of text, or the number or bullet of an entry. What to draw for it never changes for the same `id` and `line`. */
export interface TextLine {
  id: number
  line: number
  story: Story
  paragraph: number
  x: number
  y: number
  /** The text box around it, by its position in the objects of the layer. */
  box?: number
}

/** How a paragraph is written on the page. */
export interface Lines {
  /** The places in the paragraph where a line starts. */
  starts: number[]
  /** The number or bullet in front of it. */
  label: string | null
}

/** What an image, barcode, field or shape looks like. Positions count from its top left corner. */
export interface Drawing {
  /** The name of an image. */
  source: string | null
  /** Where the whole image goes, if it doesn't fill its room exactly. What reaches out of the room is cut off. */
  place?: Box
  /** The input that has the image, if there is none in the sample. */
  input?: string
  /** The kind of field to fill in, if it's one. */
  field?: FieldKind
  /** SVG paths. */
  paths: { path: string; fill: string | null; stroke: string | null; width: number; isRound?: true }[]
  /** The text below a barcode, or that of a field, which can be longer than the field. */
  runs: GlyphRun[]
  /** Why a barcode can't be made, which looks like an example then, or why there can't be an image. */
  problem: string | null
}

/** Letters that look the same. The glyphs are a flat list of number, x and y. */
export interface GlyphRun {
  face: number
  size: number
  color: string
  glyphs: number[]
}

/** An image, barcode or shape with a place of its own. */
export interface ObjectView {
  story: Story
  /** Its number in the story. */
  object: number
  x: number
  y: number
  width: number
  height: number
  behind: boolean
  drawing: Drawing
}

export interface Layer {
  objects: ObjectView[]
  shading: [box: Box, color: string][]
  lines: [box: Box, color: string][]
  text: TextLine[]
  /** Table cells, with the number of the first paragraph in each. */
  cells: { story: Story; paragraph: number; x: number; y: number; width: number; height: number }[]
  /** How far each paragraph reaches. It's only there if something in the document repeats or has a condition. */
  paragraphs?: ParagraphView[]
}

export interface ParagraphView {
  story: Story
  paragraph: number
  /** The left edge of its column, table cell or text box. */
  x: number
  top: number
  bottom: number
  /** The text box around it, by its position in the objects of the layer. */
  box?: number
}

export interface PageView {
  /** The part between header and footer. */
  top: number
  bottom: number
  layers: [headerAndFooter: Layer, body: Layer]
  pdf?: PdfView
}

/** Pieces of a PDF page that follow each other. What is above the height `split` has moved down by `above`. */
export type Pieces = [first: number, end: number, split: number, above: number, below: number]

/** What a page takes from an existing PDF. */
export interface PdfView {
  source: string
  /** Counts from 0. */
  page: number
  /** Which block of the text it is. */
  block: number
  /** 0 is the page itself. If it has become too long, the others are those that it goes on on. */
  part: number
  /** What to draw, from the back to the front. Without it, everything stays as it is. */
  pieces: Pieces[] | null
  /** How many of these are behind what the template adds behind the text. */
  behind: number
  /** Where the shapes and the texts of the page are, by their numbers. */
  shapes: [index: number, box: Box][]
  frames: [index: number, box: Box][]
}

/** The size of pages that follow each other, how many there are, and whether they come from existing PDFs. */
export type PageSizes = [width: number, height: number, count: number, isFromPdf: boolean][]

export interface LineView {
  highlights: [box: Box, color: string][]
  chips: [box: Box, kind: 'variable' | 'problem' | 'field'][]
  /** Images and barcodes. The last number is where each is in the paragraph. */
  pictures: [box: Box, drawing: Drawing, offset: number][]
  runs: GlyphRun[]
  strokes: [box: Box, color: string][]
}

/** The shape of a glyph. */
export interface Outline {
  unitsPerEm: number
  /** An SVG path with y pointing up, made only of relative commands. It starts where a path before it ends. */
  path: string
}

export interface Caret {
  page: number
  x: number
  y: number
  height: number
  rtl: boolean
}

/** What is at a point on a page. */
export interface Hit {
  /** The closest place for the cursor. */
  place: Place
  /** Whether there are letters at the point, and not only somewhere near it. */
  onText: boolean
  /** Where the image or barcode is in the paragraph that is at the point. */
  picture: number | null
}

export enum Step {
  Left,
  Right,
  WordLeft,
  WordRight,
  Up,
  Down,
  LineStart,
  LineEnd,
}

/** Whether a block and all that repeats it are still the same. */
function isSameBlock(one: Block, other: Block): boolean {
  if (one.node !== other.node || one.sections.length !== other.sections.length) return false
  return one.sections.every((attrs, i) => attrs === other.sections[i])
}

/** A block with sections of its own around it. The engine shows everything once, so that makes no difference to it. */
function inSections({ node, sections }: Block): TemplateBlock {
  return sections.reduceRight<TemplateBlock>((block, { repeat }) => {
    return { type: 'section', repeat, content: [block] }
  }, blockFromNode(node))
}

/** What the engine has of a story. In headers, a line that nobody has used only takes up room while they are being edited. */
function shownBlocks(doc: Node, story: Story, edited: Story): readonly Block[] {
  const node = storyNode(doc, story)
  const blocks = blocksOf(node)
  return story !== edited && endsUnused(node, doc.attrs.settings) ? blocks.slice(0, -1) : blocks
}

/** The pages of the document that is being edited, as the engine lays them out. */
export class Layout {
  /** The number of all pages, with the extra ones. */
  pageCount = 0
  /** How many empty pages there are after those of the document. They only exist on the screen. */
  extraPages = 0
  readonly #engine: Engine
  #doc: Node
  #showNames: boolean
  /** The part of the document with the cursor. */
  #edited: Story = BODY
  #version = 0
  readonly #pages = new Map<number, { version: number; json: string; view: PageView }>()
  #sizes: { version: number; json: string; list: PageSizes } | undefined
  readonly #outlines = new Map<string, Outline>()

  constructor(engine: Engine, doc: Node, showNames: boolean) {
    this.#engine = engine
    this.#doc = doc
    this.#showNames = showNames
    this.open(doc, showNames)
  }

  /** Lays out what has changed. `edited` is the part of the document with the cursor. */
  update(doc: Node, showNames: boolean, edited: Story): void {
    const hasSameStories = storiesOf(doc).join() === storiesOf(this.#doc).join()
    const isSame = doc.attrs.settings === this.#doc.attrs.settings && hasSameStories
    if (!isSame || showNames !== this.#showNames) return this.open(doc, showNames, edited)
    // What is laid out from here on may need them.
    const { substitutes } = doc.attrs
    if (substitutes !== this.#doc.attrs.substitutes) this.#engine.call('editor_substitutes', JSON.stringify(substitutes))
    for (const story of storiesOf(doc)) {
      this.#splice(story, shownBlocks(this.#doc, story, this.#edited), shownBlocks(doc, story, edited))
    }
    this.#doc = doc
    this.#edited = edited
  }

  /** Lays out everything, which is also needed after new fonts or images were added. */
  open(doc: Node, showNames: boolean, edited: Story = this.#edited): void {
    this.#engine.update()
    // What is added later can need other fonts than what is there now.
    const template = { ...fromNode(doc), fontSubstitutes: doc.attrs.substitutes }
    this.pageCount = this.#engine.json('editor_open', JSON.stringify(template), showNames)
    this.#doc = doc
    this.#showNames = showNames
    this.#edited = edited
    this.#version++
    const { extraPages } = this
    this.extraPages = 0
    this.#splice(edited, shownBlocks(doc, edited, BODY), shownBlocks(doc, edited, edited))
    this.setExtraPages(extraPages)
  }

  /** Sets how many empty pages there are at the end. They show headers and footers that no other page has. */
  setExtraPages(count: number): void {
    if (count === this.extraPages) return
    this.pageCount = this.#engine.json('editor_extra_pages', count)
    this.extraPages = count
    this.#version++
  }

  isExtra(page: number): boolean {
    return page >= this.pageCount - this.extraPages
  }

  /** Sends only the blocks that differ. Nodes that didn't change are still the same objects. */
  #splice(story: Story, old: readonly Block[], next: readonly Block[]): void {
    if (old === next) return
    let start = 0
    while (start < old.length && start < next.length && isSameBlock(old[start]!, next[start]!)) start++
    let [oldEnd, end] = [old.length, next.length]
    while (oldEnd > start && end > start && isSameBlock(old[oldEnd - 1]!, next[end - 1]!)) {
      oldEnd--
      end--
    }
    if (oldEnd === start && end === start) return
    const blocks = JSON.stringify(next.slice(start, end).map(inSections))
    this.pageCount = this.#engine.json('editor_splice', story, start, oldEnd - start, blocks)
    this.#version++
  }

  /** How large the pages are. As long as that doesn't change, this is the same list. */
  get sizes(): PageSizes {
    if (this.#sizes?.version !== this.#version) {
      const json = this.#engine.text('editor_sizes')
      const list = this.#sizes?.json === json ? this.#sizes.list : (JSON.parse(json) as PageSizes)
      this.#sizes = { version: this.#version, json, list }
    }
    return this.#sizes.list
  }

  /** Whether a page comes from an existing PDF. Those have no header and footer. */
  isFromPdf(page: number): boolean {
    let end = 0
    return this.sizes.find(([, , count]) => page < (end += count))?.[3] ?? false
  }

  /** What is on a page. As long as nothing on it changes, this is the same object. */
  page(index: number): PageView {
    const known = this.#pages.get(index)
    if (known?.version === this.#version) return known.view
    const json = this.#engine.text('editor_page', index, hasParts(this.#doc))
    const view = known?.json === json ? known.view : (JSON.parse(json) as PageView)
    this.#pages.set(index, { version: this.#version, json, view })
    return view
  }

  line(page: number, { story, paragraph, line }: TextLine): LineView {
    return this.#engine.json('editor_line', story, page, paragraph, line)
  }

  outline(face: number, glyph: number): Outline {
    const key = `${face}:${glyph}`
    let outline = this.#outlines.get(key)
    if (!outline) {
      outline = this.#engine.json<Outline>('editor_outline', face, glyph)
      this.#outlines.set(key, outline)
    }
    return outline
  }

  /** Where the cursor is. Headers and footers are on every page, so the page has to be given for them. */
  caret(story: Story, page: number, place: Place): Caret | null {
    return this.#engine.json('editor_caret', story, page, place.paragraph, place.offset, place.trailing)
  }

  lines(story: Story, page: number, paragraph: number): Lines | null {
    return this.#engine.json('editor_lines', story, page, paragraph)
  }

  /**
   * What is at a point on a page. With `beside`, only the text box around that paragraph counts, or only what is
   * outside of all boxes if there's none around it.
   */
  hit(story: Story, page: number, x: number, y: number, beside: number = -1): Hit | null {
    return this.#engine.json('editor_hit', story, page, x, y, beside)
  }

  /**
   * The block that an object belongs to if it's put in this place, and the height from which it counts then. On pages of
   * PDFs, there's none if it can't be there and move along with the text. `object` is its number if it isn't new.
   */
  anchor(story: Story, page: number, box: Box, object: number = -1): { block: number; y: number } | null {
    return this.#engine.json('editor_anchor', story, page, ...box, object)
  }

  /**
   * The blocks of a story that start on a page, each with its height there. What has a place of its own starts together
   * with the block that it belongs to.
   */
  starts(story: Story, page: number): [block: number, y: number][] {
    return this.#engine.json('editor_starts', story, page)
  }

  selection(story: Story, page: number, from: Place, to: Place): Box[] {
    const range = [from.paragraph, from.offset, to.paragraph, to.offset]
    return this.#engine.json('editor_selection', story, page, ...range)
  }

  /** What's wrong with a text for a kind of barcode. */
  barcodeProblem(kind: BarcodeKind, text: string): string | null {
    return this.#engine.json('check_barcode', kind, text)
  }

  /** Where a key such as an arrow leads. `goal` is the horizontal position to aim for when going up or down. */
  step(
    story: Story,
    page: number,
    { paragraph, offset, trailing }: Place,
    step: Step,
    goal: number = NaN,
  ): { place: Place; page: number; goal: number } | null {
    return this.#engine.json('editor_step', story, page, paragraph, offset, trailing, step, goal)
  }
}
