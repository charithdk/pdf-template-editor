import { expect, test, vi } from 'vitest'
import type { Pieces, PdfView } from '../src/editor/layout.js'
import { PdfDrawing } from '../src/editor/pdf-drawing.js'
import type { PagePieces } from '../src/pdfs.js'

/** As much of a browser's elements as these drawings need. */
class Element {
  parent: Element | undefined
  childNodes: Element[] = []
  readonly attributes = new Map<string, string>()

  constructor(readonly tag: string) {}

  get firstChild(): Element | null {
    return this.childNodes[0] ?? null
  }

  get nextSibling(): Element | null {
    const all = this.parent?.childNodes ?? []
    return all[all.indexOf(this) + 1] ?? null
  }

  insertBefore(child: Element, next: Element | null): void {
    child.remove()
    this.childNodes.splice(next ? this.childNodes.indexOf(next) : this.childNodes.length, 0, child)
    child.parent = this
  }

  append(...children: Element[]): void {
    for (const child of children) this.insertBefore(child, null)
  }

  remove(): void {
    this.parent?.childNodes.splice(this.parent.childNodes.indexOf(this), 1)
    this.parent = undefined
  }

  cloneNode(): Element {
    const copy = new Element(this.tag)
    for (const [name, value] of this.attributes) copy.attributes.set(name, value)
    return copy
  }

  setAttribute(name: string, value: string): void {
    this.attributes.set(name, value)
  }

  removeAttribute(name: string): void {
    this.attributes.delete(name)
  }
}

vi.stubGlobal('document', { createElementNS: (_: string, tag: string) => new Element(tag) })

/** A page with boxes below each other. Every third is cut off by a shape of its own. */
const COUNT = 24
const box = (y: number) => `M0 ${y}L50 ${y}L50 ${y + 10}L0 ${y + 10}Z`
const page: PagePieces = {
  pieces: Array.from({ length: COUNT }, (_, i) => [
    ['path', { d: box(i * 10), ...(i % 3 === 0 && { 'clip-path': `url(#@clip${i})` }) }],
  ]),
  definitions: Array.from({ length: COUNT }, (_, i) => ['clipPath', { id: `@clip${i}` }, ['path', { d: box(i * 10 + 2) }]]),
  pictures: [],
}

function start() {
  const [back, front] = [new Element('g'), new Element('g')]
  const drawing = new PdfDrawing(page, back as never, front as never)
  return { drawing, back, front }
}

/** What can be seen, with the distance by which it has moved. */
function look({ drawing, back, front }: ReturnType<typeof start>): string[][] {
  const definitions = new Map<string, Element>()
  const note = (element: Element) => {
    const id = element.attributes.get('id')
    if (id) definitions.set(id, element)
    element.childNodes.forEach(note)
  }
  for (const element of [drawing.definitions as never as Element, back, front]) note(element)
  const lines = (element: Element, moved: string): string[] => {
    const { tag, attributes, childNodes } = element
    if (tag === 'defs') return []
    const all = `${moved}${attributes.get('transform') ?? ''}`
    if (tag === 'g') return childNodes.flatMap((child) => lines(child, all))
    const clip = definitions.get(/#([^)]+)/.exec(attributes.get('clip-path') ?? '')?.[1] ?? '')
    return [`${all} ${attributes.get('d')}${clip ? ` in ${clip.childNodes[0]!.attributes.get('d')}` : ''}`]
  }
  return [back, front].map((element) => element.childNodes.flatMap((child) => lines(child, '')))
}

test('pieces of a PDF look the same after any changes', () => {
  // Numbers that look random, but are always the same.
  let state = 7
  const below = (limit: number) => (state = (state * 48271) % 2147483647) % limit
  const distances = [0, 0, 12, 24, -5]
  const views = Array.from({ length: 3000 }, (): PdfView => {
    const pieces: Pieces[] = []
    // Some pieces are left out, and those of a row can be there several times.
    for (let first = below(3); first < COUNT; ) {
      const end = Math.min(COUNT, first + 1 + below(8))
      const above = distances[below(5)]!
      const isStretched = below(4) === 0
      pieces.push([first, end, isStretched ? first * 10 + 5 : 0, above, isStretched ? above + 12 : above])
      first = below(6) === 0 ? first : end + (below(5) === 0 ? 1 : 0)
    }
    const all = below(10) === 0 ? null : pieces
    return { source: '', page: 0, block: 0, part: 0, pieces: all, behind: below(3) === 0 ? pieces.length : 1, shapes: [], frames: [] }
  })
  const changed = start()
  for (const [i, view] of views.entries()) {
    changed.drawing.draw(view)
    const fresh = start()
    fresh.drawing.draw(view)
    expect(look(changed), `after ${i + 1} changes`).toEqual(look(fresh))
  }
  // It's not just always empty.
  expect(look(changed).flat().length).toBeGreaterThan(COUNT / 2)
})

test('a line that is added moves whole groups of pieces', () => {
  const { drawing, back } = start()
  const draw = (above: number) => {
    const pieces: Pieces[] = [[0, 4, 0, 0, 0], [4, COUNT, 0, above, above]]
    drawing.draw({ source: '', page: 0, block: 0, part: 0, pieces, behind: 2, shapes: [], frames: [] })
  }
  draw(0)
  const pieces = back.childNodes.flatMap(({ childNodes }) => childNodes)
  const change = vi.spyOn(Element.prototype, 'setAttribute')
  draw(12)
  expect(change.mock.calls).toEqual([['transform', 'translate(0 12)']])
  expect(back.childNodes.flatMap(({ childNodes }) => childNodes)).toEqual(pieces)
})
