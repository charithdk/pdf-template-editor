import type { Node } from 'prosemirror-model'
import type { Handle } from './geometry.js'
import { hintsFor, type Edge } from './hints.js'
import type { Box, Caret, Layout, PageSizes, PageView } from './layout.js'
import { PageDrawing, storyClass, type PageFiles } from './page.js'
import type { FreeSlot } from './slots.js'

/** 100% zoom: a point is 1/72 inch, a CSS pixel 1/96 inch. */
const FULL_SIZE = 4 / 3
/** Between pages, in pixels. */
const GAP = 24

/** 1 is 100%. `auto` is that too, or less where the page would be too wide. */
export type Zoom = number | 'auto' | 'width' | 'page'

export const [LEAST_ZOOM, MOST_ZOOM] = [0.25, 4] as const

/** What is around the selected image or shape. */
export interface Frame {
  page: number
  box: Box
  /**
   * Lines only have handles at their ends, and no box around them. `text` is a text box with the cursor in it, and `part`
   * is a page of a PDF or something on it.
   */
  kind: 'object' | 'line' | 'text' | 'page' | 'part' | 'block'
  /** Those that people need more often come first. */
  handles: Handle[]
}

/** How long a side has to be for three handles, in pixels. */
const ROOM = 34

/** The handles that there's room for. Between all of them, nothing could be seen of a small object. */
function handlesFor({ kind, handles, box: [, , width, height] }: Frame, scale: number): Handle[] {
  const [isWide, isHigh] = [width * scale >= ROOM, height * scale >= ROOM]
  if (kind !== 'object' || (isWide && isHigh)) return handles
  return isWide || isHigh ? handles.slice(0, 4) : handles.filter((handle) => handle === 'se')
}

/** A point on a page, in points from its top left corner. */
export interface Point {
  page: number
  x: number
  y: number
}

interface DrawnPage {
  element: HTMLElement
  /** Where the element is, as CSS. */
  place: string
  drawing: PageDrawing
  hints: Element
  hintKey: string
  /** What the hints were made for. */
  hinted: { view: PageView; doc: Node } | undefined
}

export function div(className: string, parent?: Element): HTMLDivElement {
  const element = document.createElement('div')
  element.className = className
  parent?.append(element)
  return element
}

/** Pages that follow each other and are equally large. */
interface Run {
  first: number
  count: number
  width: number
  height: number
  /** How high all pages before them are together. */
  above: number
}

/** All pages below each other, in points and without the gaps between them. */
class Stack {
  /** The size of the widest and of the highest page. */
  width = 0
  height = 0
  readonly #runs: Run[] = []
  readonly #end: Run

  constructor(sizes: PageSizes) {
    let [first, above] = [0, 0]
    for (const [width, height, count] of sizes) {
      this.#runs.push({ first, count, width, height, above })
      this.width = Math.max(this.width, width)
      this.height = Math.max(this.height, height)
      first += count
      above += count * height
    }
    this.#end = { first, count: 1, width: this.width, height: this.height, above }
  }

  /** The size of a page, and what is above it. After the last page comes the end. */
  at(page: number): { width: number; height: number; above: number } {
    const run = this.#runs.find(({ first, count }) => page < first + count)
    if (!run) return this.#end
    const { first, width, height, above } = run
    return { width, height, above: above + (page - first) * height }
  }

  /** The page at a height of the whole stack, where every page has a gap above it. */
  pageAt(y: number, scale: number, gap: number): number {
    const run = this.#runs.find(({ first, count, height, above }) => {
      return y < (above + count * height) * scale + (first + count) * gap
    })
    if (!run) return this.#end.first - 1
    const { first, height, above } = run
    return Math.max(0, first + Math.floor((y - above * scale - first * gap) / (height * scale + gap)))
  }
}

/** Draws the pages that can be seen, with the selection and the cursor. */
export class Pages {
  /** Holds all pages. Its size and what is in it are in pixels, counted from its top left corner. */
  readonly sheet: HTMLElement
  /** Pixels per point. */
  scale: number = FULL_SIZE
  /** How far the pages were scrolled when they were painted last. */
  scrolled: { left: number; top: number } = { left: 0, top: 0 }
  #zoom: Zoom = 'auto'
  /** The point in the window that has to stay where it is while the zoom changes. */
  #center: { clientX: number; clientY: number } | undefined
  readonly #scroller: HTMLElement
  readonly #files: PageFiles
  readonly #caret: HTMLElement
  readonly #frame: HTMLElement
  readonly #guide: HTMLElement
  readonly #slots: HTMLElement
  readonly #drawn = new Map<number, DrawnPage>()
  readonly #keys = new Map<HTMLElement, string>()
  #layout: Layout
  #sizes: PageSizes | undefined
  #stack = new Stack([])
  /** The room on each side of the widest page. */
  #beside = 0

  constructor(scroller: HTMLElement, layout: Layout, files: PageFiles) {
    this.#scroller = scroller
    this.#layout = layout
    this.#files = files
    this.sheet = div('pte-sheet', scroller)
    this.#frame = div('pte-frame', this.sheet)
    this.#guide = div('pte-guide', this.sheet)
    this.#slots = div('pte-slots', this.sheet)
    // With the keyboard, Tab leads there.
    this.#slots.setAttribute('aria-hidden', 'true')
    this.#caret = div('pte-caret', this.sheet)
    for (const element of [this.#frame, this.#guide, this.#slots, this.#caret]) element.hidden = true
  }

  destroy(): void {
    this.#clear()
    this.sheet.remove()
  }

  /** How large the pages are. 1 is 100%. */
  get zoom(): number {
    return this.scale / FULL_SIZE
  }

  get zoomChoice(): Zoom {
    return this.#zoom
  }

  /** Takes effect with the next painting. The point stays where it is in the window, if there's one. */
  setZoom(zoom: Zoom, center?: { clientX: number; clientY: number }): void {
    this.#zoom = typeof zoom === 'number' ? Math.max(LEAST_ZOOM, Math.min(MOST_ZOOM, zoom)) : zoom
    this.#center = center
  }

  top(page: number): number {
    return GAP * (page + 1) + this.#stack.at(page).above * this.scale
  }

  /** How far a page is from the left edge of the widest one. All are in the middle. */
  #left(page: number): number {
    return ((this.#stack.width - this.#stack.at(page).width) / 2) * this.scale
  }

  /** The size of a page in points. */
  sizeOf(page: number): { width: number; height: number } {
    return this.#stack.at(page)
  }

  /** The page at a height on the sheet. */
  pageAt(y: number): number {
    return Math.max(0, Math.min(this.#layout.pageCount - 1, this.#stack.pageAt(y - GAP / 2, this.scale, GAP)))
  }

  /** The page in the middle of what can be seen. */
  get current(): number {
    return this.pageAt(this.#scroller.scrollTop + this.#scroller.clientHeight / 2)
  }

  /** Whether something can be seen without scrolling up or down. */
  shows(point: Point & { height: number }): boolean {
    const { scrollTop, clientHeight } = this.#scroller
    const { top } = this.#onSheet(point)
    return top < scrollTop + clientHeight && top + point.height * this.scale > scrollTop
  }

  /** The pages that are drawn, which are those that can be seen and their neighbours. */
  get drawn(): number[] {
    return [...this.#drawn.keys()]
  }

  /** Where a point in the browser window is on a page. Without a page, on the one that is there. */
  pointAt(clientX: number, clientY: number, page?: number): Point {
    const { left, top } = this.sheet.getBoundingClientRect()
    const on = page ?? this.pageAt(clientY - top)
    const [x, y] = [clientX - left - this.#left(on), clientY - top - this.top(on)]
    return { page: on, x: x / this.scale, y: y / this.scale }
  }

  paint(layout: Layout, doc: Node): void {
    if (layout !== this.#layout) this.#clear()
    this.#layout = layout
    // Hidden. It's painted again when its size changes.
    const { clientWidth } = this.#scroller
    if (clientWidth === 0) return
    const { sizes } = layout
    const stack = sizes === this.#sizes ? this.#stack : new Stack(sizes)
    const scale = this.#scaleFor(stack)
    if (scale !== this.scale || stack !== this.#stack) this.#resize(stack, scale)
    this.#sizes = sizes
    this.#beside = Math.max(0, (clientWidth - stack.width * scale) / 2)
    this.#fitHeight()
    const { scrollLeft, scrollTop, clientHeight } = this.#scroller
    this.scrolled = { left: scrollLeft, top: scrollTop }
    const first = Math.max(0, this.pageAt(scrollTop) - 1)
    const last = Math.min(layout.pageCount - 1, this.pageAt(scrollTop + clientHeight) + 1)
    for (const [index, page] of this.#drawn) {
      if (index >= first && index <= last) continue
      page.element.remove()
      page.drawing.destroy()
      this.#drawn.delete(index)
    }
    for (let index = first; index <= last; index++) this.#draw(index, doc)
  }

  #scaleFor({ width, height }: Stack): number {
    const { clientWidth, clientHeight } = this.#scroller
    const fitWidth = Math.max(LEAST_ZOOM / 2, (clientWidth - 2 * GAP) / width)
    if (typeof this.#zoom === 'number') return this.#zoom * FULL_SIZE
    if (this.#zoom === 'auto') return Math.min(FULL_SIZE, fitWidth)
    return this.#zoom === 'width' ? fitWidth : Math.min(fitWidth, (clientHeight - 2 * GAP) / height)
  }

  #resize(stack: Stack, scale: number): void {
    const scroller = this.#scroller
    const { left, top } = scroller.getBoundingClientRect()
    const center = this.#center ?? {
      clientX: left + scroller.clientWidth / 2,
      clientY: top + scroller.clientHeight / 2,
    }
    // Somebody who looks at the top of the first page wants to go on seeing it.
    const staysAtTop = scroller.scrollTop === 0 && !this.#center
    const isFirst = this.#stack.width === 0
    const point = isFirst ? { page: 0, x: 0, y: 0 } : this.pointAt(center.clientX, center.clientY)
    // Unlike the pages themselves, the hints on them are drawn in pixels.
    if (scale !== this.scale) for (const page of this.#drawn.values()) page.hinted = undefined
    this.#keys.clear()
    this.scale = scale
    this.#stack = stack
    this.#center = undefined
    this.sheet.style.width = `${stack.width * scale}px`
    // Lines in PDFs are at least this thick.
    this.sheet.style.setProperty('--pte-pixel', `${1 / scale}px`)
    this.#fitHeight()
    if (isFirst) return
    const sheet = this.sheet.getBoundingClientRect()
    const isBelow = sheet.top + this.top(point.page) + point.y * scale - center.clientY
    const isBeside = sheet.left + this.#left(point.page) + point.x * scale - center.clientX
    if (!staysAtTop && Math.abs(isBelow) >= 0.5) scroller.scrollTop += isBelow
    if (Math.abs(isBeside) >= 0.5) scroller.scrollLeft += isBeside
  }

  #clear(): void {
    for (const { element, drawing } of this.#drawn.values()) {
      element.remove()
      drawing.destroy()
    }
    this.#drawn.clear()
    this.#keys.clear()
  }

  #fitHeight(): void {
    const height = `${this.top(this.#layout.pageCount)}px`
    if (this.sheet.style.height !== height) this.sheet.style.height = height
  }

  #draw(index: number, doc: Node): void {
    let page = this.#drawn.get(index)
    if (!page) {
      const element = div('pte-page')
      const drawing = new PageDrawing(this.#layout, this.#files)
      element.dataset.page = String(index + 1)
      element.append(drawing.element)
      this.sheet.prepend(element)
      const hints = div('pte-hints', element)
      // Screen readers get what they say in the text field.
      hints.setAttribute('aria-hidden', 'true')
      page = { element, place: '', drawing, hints, hintKey: '', hinted: undefined }
      this.#drawn.set(index, page)
    }
    const { width, height } = this.sizeOf(index)
    const size = `width: ${width * this.scale}px; height: ${height * this.scale}px`
    const beside = Math.max(0, Math.floor(this.#beside + this.#left(index)) - 6)
    const place = `left: ${this.#left(index)}px; top: ${this.top(index)}px; ${size}; --pte-beside: ${beside}px`
    if (place !== page.place) {
      page.place = place
      page.element.style.cssText = place
      page.drawing.setSize(width, height)
    }
    const view = this.#layout.page(index)
    page.drawing.draw(index, view)
    this.#drawHints(index, page, doc)
  }

  #drawHints(index: number, page: DrawnPage, doc: Node): void {
    const view = this.#layout.page(index)
    if (page.hinted?.view === view && page.hinted.doc === doc) return
    page.hinted = { view, doc }
    const hints = hintsFor(index, this.#layout, doc, this.sizeOf(index).height, this.scale)
    const key = JSON.stringify([hints, this.scale])
    if (key === page.hintKey) return
    page.hintKey = key
    page.hints.replaceChildren()
    const onPage = div('pte-hints-on-page', page.hints)
    for (const { story, first, last, isRepeat, isText, boxes, title, name } of hints.marks) {
      const add = (className: string, about: 'repeat' | 'condition', parent = onPage) => {
        const element = div(`${className} pte-for-${about}`, parent)
        Object.assign(element.dataset, { mark: `${story} ${first} ${last}`, about })
        element.title = title
        return element
      }
      const main = isRepeat ? 'repeat' : 'condition'
      for (const box of boxes) this.#place(add(`${isText ? 'pte-mark-text' : 'pte-mark'} ${storyClass[story]}`, main), box)
      if (!name) continue
      const kind = name.isAfter ? 'pte-mark-names-after' : name.lines === 2 ? 'pte-mark-names-two' : ''
      const names = div(`pte-mark-names ${kind} ${storyClass[story]}`, page.hints)
      this.#place(names, name.box)
      if (!name.isAfter) {
        // They can go on beside the page.
        names.style.left = `calc(${names.style.left} - var(--pte-beside))`
        names.style.width = `calc(${names.style.width} + var(--pte-beside))`
      }
      if (name.repeat) add('pte-mark-name', 'repeat', names).textContent = `↻ ${name.repeat}`
      if (name.condition) add('pte-mark-name', 'condition', names).textContent = name.condition
    }
    for (const box of hints.outlines) this.#place(div('pte-outline', onPage), box)
    for (const box of hints.conditional) this.#place(div('pte-outline pte-for-condition', onPage), box)
    for (const { name, label, help, y } of hints.edges) {
      const edge = div(`pte-edge pte-edge-${name}`, onPage)
      edge.style.top = `${y * this.scale}px`
      const words = div('pte-edge-name', edge)
      words.dataset.edge = name
      words.textContent = label
      div('pte-edge-help', words).textContent = ` – ${help}`
    }
    if (hints.note) div('pte-note', page.hints).textContent = hints.note
  }

  /** Shows where the header or footer of a page is while the mouse is there. */
  setNear(near: { page: number; edge: Edge['name'] } | undefined): void {
    for (const [index, { element }] of this.#drawn) {
      if (near?.page === index) element.dataset.near = near.edge
      else delete element.dataset.near
    }
  }

  #place({ style }: HTMLElement, [x, y, width, height]: Box, page?: number): void {
    const { scale } = this
    const [left, top] = page === undefined ? [0, 0] : [this.#left(page), this.top(page)]
    style.left = `${left + x * scale}px`
    style.top = `${top + y * scale}px`
    style.width = `${width * scale}px`
    style.height = `${height * scale}px`
  }

  /** Marks what is selected and what was found. The functions give the marked parts of a page. */
  mark(selected: (page: number) => Box[], found: (page: number) => Box[]): void {
    for (const [index, { drawing }] of this.#drawn) {
      drawing.select(selected(index))
      drawing.markFound(found(index))
    }
  }

  /** Changes one of the elements that lie over the pages, if it isn't like that already. Without a value it's hidden. */
  #show<T>(element: HTMLElement, value: T | null, draw: (value: T) => void): void {
    const key = JSON.stringify([value, this.scale])
    if (this.#keys.get(element) === key) return
    this.#keys.set(element, key)
    element.hidden = value === null
    if (value !== null) draw(value)
  }

  /** Puts the cursor somewhere, or hides it. */
  setCaret(caret: Caret | null): void {
    this.#show(this.#caret, caret, (caret) => {
      const { style } = this.#caret
      const { left, top } = this.#onSheet(caret)
      style.transform = `translate(${left}px, ${top}px)`
      style.height = `${caret.height * this.scale}px`
      // It stays visible while it moves.
      for (const animation of this.#caret.getAnimations()) animation.currentTime = 0
    })
  }

  /** Puts a frame around an object, or takes it away. */
  setFrame(frame: Frame | null): void {
    this.#show(this.#frame, frame, (frame) => {
      this.#place(this.#frame, frame.box, frame.page)
      const handles = handlesFor(frame, this.scale)
      this.#frame.className = `pte-frame pte-frame-${frame.kind}${handles.length === 1 ? ' pte-frame-tiny' : ''}`
      this.#frame.replaceChildren()
      for (const handle of handles) div(`pte-handle pte-handle-${handle}`, this.#frame).dataset.handle = handle
    })
  }

  /** Shows a vertical line where the border of a column would go. */
  setGuide(guide: { page: number; x: number; top: number; bottom: number } | null): void {
    this.#show(this.#guide, guide, ({ page, x, top, bottom }) => {
      this.#place(this.#guide, [x, top, 0, bottom - top], page)
    })
  }

  /** Shows where a click adds text to the line with the cursor in a header or footer. */
  setSlots(slots: FreeSlot[]): void {
    this.#show(this.#slots, slots.length > 0 ? slots : null, (slots) => {
      this.#slots.replaceChildren()
      for (const { slot, page, box } of slots) {
        const element = div('pte-slot', this.#slots)
        element.dataset.slot = String(slot)
        element.textContent = 'Write here'
        this.#place(element, box, page)
        element.style.fontSize = `${Math.min(11, box[3] * this.scale * 0.8)}px`
      }
    })
  }

  #onSheet({ page, x, y }: Point): { left: number; top: number } {
    return { left: this.#left(page) + x * this.scale, top: this.top(page) + y * this.scale }
  }

  /** Where a point on a page is in the browser window. */
  onScreen(point: Point): { left: number; top: number } {
    const { left, top } = this.sheet.getBoundingClientRect()
    const on = this.#onSheet(point)
    return { left: left + on.left, top: top + on.top }
  }

  /**
   * Scrolls until something can be seen. If that is necessary, it returns true. With `hasContext`, there's more around it
   * then. What `isAtEdge` of its page can also be at the edge of the window, or else that edge comes into view with it.
   */
  scrollTo(
    point: Point & { height: number },
    { hasContext = false, isAtEdge = false }: { hasContext?: boolean; isAtEdge?: boolean } = {},
  ): boolean {
    const { scrollTop, clientHeight, clientWidth, scrollLeft } = this.#scroller
    const { left, top } = this.#onSheet(point)
    const bottom = top + point.height * this.scale
    const edge = Math.min(GAP * 2, clientHeight / 4)
    const least = isAtEdge ? edge / 4 : edge
    let wanted = scrollTop
    const isVisible = () => top >= wanted + least && bottom <= wanted + clientHeight - least
    if (isAtEdge && !isVisible()) {
      const { height } = this.sizeOf(point.page)
      const start = this.top(point.page) - GAP / 2
      wanted = point.y < height / 2 ? start : start + height * this.scale + GAP - clientHeight
    }
    const margin = isVisible() ? least : hasContext ? clientHeight / 4 : edge
    if (top < wanted + margin) wanted = top - margin
    // Of something higher than the window, the top is more important.
    else if (bottom > wanted + clientHeight - margin) wanted = Math.min(top - margin, bottom + margin - clientHeight)
    if (wanted !== scrollTop) this.#scroller.scrollTop = wanted
    const x = left + this.sheet.offsetLeft
    if (x < scrollLeft || x > scrollLeft + clientWidth) this.#scroller.scrollLeft = x - clientWidth / 2
    return this.#scroller.scrollTop !== scrollTop || this.#scroller.scrollLeft !== scrollLeft
  }

  /** Goes to a page. */
  scrollToPage(page: number): void {
    this.#scroller.scrollTop = this.top(page) - GAP / 2
  }
}
