import type { PagePieces } from '../pdfs.js'
import type { FieldKind } from '../types.js'
import type { Box, Drawing, GlyphRun, Layer, Layout, ObjectView, PageView, PdfView, TextLine } from './layout.js'
import { PdfDrawing } from './pdf-drawing.js'
import { BODY, EVEN_FOOTER, EVEN_HEADER, FIRST_FOOTER, FIRST_HEADER, FOOTER, HEADER, type Story } from './places.js'

type Attributes = Record<string, string | number>

export const storyClass: Record<Story, string> = {
  [BODY]: 'pte-in-body',
  [HEADER]: 'pte-in-header',
  [FOOTER]: 'pte-in-footer',
  [FIRST_HEADER]: 'pte-in-header',
  [FIRST_FOOTER]: 'pte-in-footer',
  [EVEN_HEADER]: 'pte-in-header',
  [EVEN_FOOTER]: 'pte-in-footer',
}

function svg(tag: string, attributes: Attributes, parent?: Element): SVGElement {
  const element = document.createElementNS('http://www.w3.org/2000/svg', tag)
  for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, String(value))
  parent?.append(element)
  return element
}

function rect(parent: Element, [x, y, width, height]: Box, attributes: Attributes): void {
  svg('rect', { x, y, width, height, ...attributes }, parent)
}

function move(element: Element | undefined, x: number, y: number): void {
  const place = `translate(${x} ${y})`
  // The browser might paint it again even if it stays where it is.
  if (element && element.getAttribute('transform') !== place) element.setAttribute('transform', place)
}

/** Where lines of text go: on the page itself or in a text box. Highlights are behind the letters of all lines. */
interface TextGroups {
  highlights: Element
  text: Element
}

/** The groups of a layer, from the back to the front. */
interface LayerGroups extends TextGroups {
  behind: Element
  shading: Element
  lines: Element
  front: Element
}

interface DrawnObject extends TextGroups {
  element: Element
  /** The object without the text in it. */
  figure: Element
}

interface DrawnLine {
  text: Element
  highlights: Element | undefined
}

/** Where the files come from that a page shows. */
export interface PageFiles {
  addressOf: (image: string) => string
  /** The pieces of a page of an existing PDF, as soon as they are known. */
  piecesOf: (source: string, page: number) => PagePieces | undefined
}

/** The drawing of one page. What hasn't changed keeps its elements. That is what makes typing fast. */
export class PageDrawing {
  readonly element: SVGElement
  readonly #layout: Layout
  readonly #files: PageFiles
  readonly #layers: LayerGroups[]
  readonly #pdfBack: Element
  readonly #pdfFront: Element
  #pdf: { key: string; drawing: PdfDrawing } | undefined
  readonly #found: Element
  readonly #selection: Element
  #view: PageView | undefined
  #lines = new Map<string, DrawnLine>()
  /** Objects by what they look like. */
  #objects = new Map<string, DrawnObject[]>()
  /** The rectangles in some of the groups. */
  readonly #boxes = new Map<Element, string>()

  constructor(layout: Layout, files: PageFiles) {
    this.#layout = layout
    this.#files = files
    this.element = svg('svg', { 'aria-hidden': 'true' })
    const group = () => svg('g', {}, this.element)
    const back = () => ({ behind: group(), shading: group(), lines: group() })
    const front = () => ({ highlights: group(), text: group(), front: group() })
    const headerAndFooter = { ...back(), ...front() }
    // What a page of an existing PDF shows is part of the text.
    this.#pdfBack = group()
    const body = back()
    this.#pdfFront = group()
    this.#layers = [headerAndFooter, { ...body, ...front() }]
    this.#found = group()
    this.#selection = group()
    for (const part of [this.#pdfBack, this.#pdfFront]) part.setAttribute('class', storyClass[BODY])
  }

  destroy(): void {
    this.#pdf?.drawing.destroy()
  }

  setSize(width: number, height: number): void {
    this.element.setAttribute('viewBox', `0 0 ${width} ${height}`)
  }

  draw(page: number, view: PageView): void {
    if (view.pdf && this.#pdf?.key !== keyOf(view.pdf)) this.#openPdf(view.pdf)
    if (view === this.#view) return
    this.#view = view
    if (view.pdf) this.#pdf?.drawing.draw(view.pdf)
    else this.#closePdf()
    const boxes = this.#drawObjects(view)
    this.#drawText(page, view, boxes)
    view.layers.forEach((layer, i) => {
      const style = { class: storyClass[i === 0 ? HEADER : BODY] }
      for (const part of ['shading', 'lines'] as const) {
        this.#drawBoxes(this.#layers[i]![part], layer[part].map(([box, fill]) => [box, { fill, ...style }]))
      }
    })
  }

  /** Gets ready to draw a page of a PDF. Until its pieces are there, the page stays empty. */
  #openPdf(view: PdfView): void {
    this.#closePdf()
    const pieces = this.#files.piecesOf(view.source, view.page)
    if (!pieces) return
    const drawing = new PdfDrawing(pieces, this.#pdfBack, this.#pdfFront)
    this.element.prepend(drawing.definitions)
    this.#pdf = { key: keyOf(view), drawing }
    this.#view = undefined
  }

  #closePdf(): void {
    this.#pdf?.drawing.destroy()
    this.#pdf = undefined
  }

  /** Draws the images, barcodes and shapes. Returns where the text of each goes. */
  #drawObjects({ layers }: PageView): DrawnObject[][] {
    const old = this.#objects
    this.#objects = new Map()
    return layers.map(({ objects }, i) => {
      const { behind, front } = this.#layers[i]!
      const drawn = objects.map((object) => {
        const { story, width, height, drawing } = object
        const look = JSON.stringify([storyClass[story], width, height, drawing])
        const drawn = old.get(look)?.shift() ?? this.#drawObject(object)
        this.#objects.set(look, [...(this.#objects.get(look) ?? []), drawn])
        move(drawn.figure, object.x, object.y)
        return drawn
      })
      const elements = (isBehind: boolean) =>
        objects.flatMap((object, i) => (object.behind === isBehind ? drawn[i]!.element : []))
      setChildren(behind, elements(true))
      setChildren(front, elements(false))
      return drawn
    })
  }

  #drawObject({ story, width, height, drawing }: ObjectView): DrawnObject {
    const element = svg('g', { class: storyClass[story] })
    const figure = svg('g', {}, element)
    this.#drawFigure(figure, drawing, width, height)
    return { element, figure, highlights: svg('g', {}, element), text: svg('g', {}, element) }
  }

  #drawFigure(parent: Element, drawing: Drawing, width: number, height: number, spareImages: Element[] = []): void {
    const { source, place = [0, 0, width, height], input, field, paths, runs, problem } = drawing
    if (source !== null) {
      const href = this.#files.addressOf(source)
      const spare = spareImages.findIndex((image) => image.getAttribute('href') === href)
      const image = spareImages.splice(spare, spare < 0 ? 0 : 1)[0] ?? svg('image', { href, preserveAspectRatio: 'none' })
      const [x, y, imageWidth, imageHeight] = place
      for (const [name, value] of Object.entries({ x, y, width: imageWidth, height: imageHeight })) {
        image.setAttribute(name, String(value))
      }
      // Of images in SVG, Chrome and Safari can't cut anything off by themselves.
      const isCut = imageWidth > width || imageHeight > height
      const room = isCut ? svg('svg', { width, height }, parent) : parent
      room.append(image)
    }
    if (input !== undefined) {
      rect(parent, [0, 0, width, height], { class: 'pte-chip pte-chip-variable', rx: 2 })
      // Cuts off names that are too long.
      const inside = svg('svg', { width, height }, parent)
      svg('text', { x: '50%', y: '50%', class: 'pte-image-name' }, inside).textContent = input
    }
    for (const { path, fill, stroke, width, isRound } of paths) {
      const ends = isRound && { 'stroke-linecap': 'round', 'stroke-linejoin': 'round' }
      svg('path', { d: path, fill: fill ?? 'none', stroke: stroke ?? 'none', 'stroke-width': width, ...ends }, parent)
    }
    if (field) {
      // The ground of a field has its border. A tick has round ends.
      const border = paths.find(({ isRound }) => !isRound)?.width ?? 0
      this.#drawField(parent, field, [width, height, border], runs)
    } else {
      this.#drawRuns(parent, runs)
    }
    if (problem !== null) {
      parent.setAttribute('class', 'pte-example')
      rect(parent, [0, 0, width, height], { class: 'pte-chip pte-chip-problem' })
    }
  }

  /** Shows that people can fill something in here, which many fields don't say by themselves. */
  #drawField(parent: Element, kind: FieldKind, [width, height, border]: [number, number, number], runs: GlyphRun[]): void {
    const [middle, center] = [width / 2, height / 2]
    if (kind === 'radio') svg('ellipse', { cx: middle, cy: center, rx: middle, ry: center, class: 'pte-fill-in' }, parent)
    else rect(parent, [0, 0, width, height], { class: 'pte-fill-in' })
    // What is too long is cut off at the border, as in the PDF.
    const room = { x: border, y: border, width: Math.max(0, width - 2 * border), height: Math.max(0, height - 2 * border) }
    const inside = svg('svg', { ...room, viewBox: Object.values(room).join(' ') }, parent)
    this.#drawRuns(inside, runs)
    if (kind === 'signature') svg('text', { x: middle, y: center, class: 'pte-fill-in-name' }, inside).textContent = 'Signature'
    if (kind === 'dropdown' && width > 24) {
      svg('path', { d: `M${width - 11} ${center - 1.8}h7l-3.5 4z`, class: 'pte-fill-in-sign' }, inside)
    }
  }

  /** All letters that look the same become one shape. The browser draws that much faster than one for each letter. */
  #drawRuns(parent: Element, runs: GlyphRun[]): void {
    for (const { face, size, color, glyphs } of runs) {
      let scale = 1
      let path = ''
      for (let i = 0; i < glyphs.length; i += 3) {
        const outline = this.#layout.outline(face, glyphs[i]!)
        scale = size / outline.unitsPerEm
        path += `M${(glyphs[i + 1]! / scale).toFixed(1)} ${(-glyphs[i + 2]! / scale).toFixed(1)}${outline.path}`
      }
      svg('path', { d: path, fill: color, transform: `scale(${scale} ${-scale})` }, parent)
    }
  }

  /** Lines that are still there only move. */
  #drawText(page: number, { layers }: PageView, boxes: DrawnObject[][]): void {
    const old = this.#lines
    this.#lines = new Map()
    const key = ({ id, line }: TextLine) => `${id}:${line}`
    const kept = new Set(layers.flatMap(({ text }) => text.map(key)))
    const spareImages: Element[] = []
    for (const [key, { text, highlights }] of old) {
      if (kept.has(key)) continue
      // Images would flicker if every key press made new elements for them.
      spareImages.push(...text.querySelectorAll('image'))
      text.remove()
      highlights?.remove()
    }
    layers.forEach((layer, i) => {
      for (const line of layer.text) {
        const parent: TextGroups = line.box === undefined ? this.#layers[i]! : boxes[i]![line.box]!
        const drawn = old.get(key(line)) ?? this.#drawLine(page, line, spareImages)
        move(drawn.text, line.x, line.y)
        move(drawn.highlights, line.x, line.y)
        if (drawn.text.parentNode !== parent.text) {
          parent.text.append(drawn.text)
          if (drawn.highlights) parent.highlights.append(drawn.highlights)
        }
        this.#lines.set(key(line), drawn)
      }
    })
  }

  #drawLine(page: number, line: TextLine, spareImages: Element[]): DrawnLine {
    const view = this.#layout.line(page, line)
    // What is in a text box gets its paleness from the box.
    const style: Attributes = line.box === undefined ? { class: storyClass[line.story] } : {}
    const text = svg('g', style)
    for (const [box, kind] of view.chips) rect(text, box, { class: `pte-chip pte-chip-${kind}`, rx: 2 })
    for (const [[x, y, width, height], drawing] of view.pictures) {
      const picture = svg('g', {}, text)
      move(picture, x, y)
      this.#drawFigure(picture, drawing, width, height, spareImages)
    }
    this.#drawRuns(text, view.runs)
    for (const [box, fill] of view.strokes) rect(text, box, { fill })
    let highlights: Element | undefined
    if (view.highlights.length > 0) {
      highlights = svg('g', style)
      for (const [box, fill] of view.highlights) rect(highlights, box, { fill })
    }
    return { text, highlights }
  }

  /** Marks what is selected. */
  select(boxes: Box[]): void {
    this.#drawBoxes(this.#selection, boxes.map((box) => [box, { class: 'pte-selection' }]))
  }

  /** Marks what a search has found. */
  markFound(boxes: Box[]): void {
    this.#drawBoxes(this.#found, boxes.map((box) => [box, { class: 'pte-found' }]))
  }

  /** Fills a group with rectangles, if it doesn't have the same ones already. */
  #drawBoxes(group: Element, boxes: [Box, Attributes][]): void {
    const key = JSON.stringify(boxes)
    if ((this.#boxes.get(group) ?? '[]') === key) return
    this.#boxes.set(group, key)
    group.replaceChildren()
    for (const [box, attributes] of boxes) rect(group, box, attributes)
  }
}

const keyOf = ({ source, page }: PdfView) => `${source} ${page}`

/** Like `replaceChildren`, but elements that are already in place aren't touched. */
function setChildren(parent: Element, children: Element[]): void {
  const isSame = parent.childNodes.length === children.length && children.every((child, i) => parent.childNodes[i] === child)
  if (!isSame) parent.replaceChildren(...children)
}

/** Finds an image or barcode that is part of a line of text. */
export function findPicture(
  layout: Layout,
  page: number,
  { story, paragraph, offset }: { story: Story; paragraph: number; offset: number },
): { box: Box; drawing: Drawing } | undefined {
  for (const line of layout.page(page).layers.flatMap((layer: Layer) => layer.text)) {
    if (line.story !== story || line.paragraph !== paragraph) continue
    const [box, drawing] = layout.line(page, line).pictures.find((picture) => picture[2] === offset) ?? []
    if (box && drawing) return { box: [line.x + box[0], line.y + box[1], box[2], box[3]], drawing }
  }
  return undefined
}
