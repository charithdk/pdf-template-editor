import type { PagePieces } from '../pdfs.js'
import type { Shown } from '../reader.js'
import { release } from './files.js'
import type { Pieces, PdfView } from './layout.js'

/** Pieces of the page that follow each other and move together. */
interface Group {
  /** Has one element for each piece. */
  element: SVGElement
  /** How they have moved. */
  place: string
}

/** How many drawings there have been. Names inside of them must be different on all pages. */
let count = 0

/** Draws what a page takes from an existing PDF. Pieces keep their elements unless their shape changes. */
export class PdfDrawing {
  /** What is behind everything that the template adds, and what is between its lines and its text. */
  readonly back: Element
  readonly front: Element
  readonly definitions: SVGElement
  readonly #page: PagePieces
  readonly #name = `pte-${count++}-`
  readonly #pictures: string[]
  /** By their first piece. Several rows of a table can show the same ones. */
  #groups = new Map<number, Group[]>()
  /** The pieces where a group ends and the next one starts. */
  readonly #cuts = new Set<number>()
  #copies = 0

  constructor(page: PagePieces, back: Element, front: Element) {
    this.#page = page
    this.back = back
    this.front = front
    this.#pictures = page.pictures.map((picture) => URL.createObjectURL(picture))
    this.definitions = this.#build(['defs', {}, ...page.definitions])
  }

  destroy(): void {
    release(this.#pictures)
    for (const element of [this.back, this.front]) element.replaceChildren()
    this.definitions.remove()
  }

  draw({ pieces, behind }: PdfView): void {
    const all: Pieces[] = pieces ?? [[0, this.#page.pieces.length, 0, 0, 0]]
    this.#cut(all)
    const old = this.#groups
    this.#groups = new Map()
    const elements = all.map(([first, end, ...move]) => {
      const placed: SVGElement[] = []
      let start = first
      for (let at = first + 1; at <= end; at++) {
        if (!this.#cuts.has(at)) continue
        placed.push(this.#place([start, at, ...move], old.get(start) ?? []))
        start = at
      }
      return placed
    })
    for (const rest of old.values()) for (const { element } of rest) element.remove()
    putInOrder(this.back, elements.slice(0, behind).flat())
    putInOrder(this.front, elements.slice(behind).flat())
  }

  /**
   * Splits the groups where these begin and end. They stay split, so that the next line that somebody adds there only moves
   * a few groups, and not every piece below it.
   */
  #cut(all: Pieces[]): void {
    const count = this.#cuts.size
    for (const [first, end] of all) this.#cuts.add(first).add(end)
    if (this.#cuts.size === count) return
    for (const [first, groups] of [...this.#groups]) {
      for (const { element, place } of groups) {
        const parts = [...element.childNodes]
        for (let i = parts.length - 1; i > 0; i--) {
          if (!this.#cuts.has(first + i)) continue
          const rest = element.cloneNode() as SVGElement
          for (const part of parts.splice(i)) rest.append(part)
          this.#add(first + i, { element: rest, place })
        }
      }
    }
  }

  #add(first: number, group: Group): void {
    const groups = this.#groups.get(first)
    if (groups) groups.push(group)
    else this.#groups.set(first, [group])
  }

  /**
   * Puts pieces where they belong, with their old elements if there are any. What stands above a certain height can move by
   * another distance than the rest.
   */
  #place([first, end, split, above, below]: Pieces, old: Group[]): SVGElement {
    const isStretched = above !== below
    const place = isStretched ? `${split} ${above} ${below}` : `${above}`
    const same = old.findIndex((group) => group.place === place)
    const known = old.splice(Math.max(0, same), 1)[0]
    let element = known?.element
    if (!element || known!.place !== place) {
      // Only what isn't stretched can just move.
      if (!element || isStretched || known!.place.includes(' ')) {
        element?.remove()
        const shown = this.#page.pieces.slice(first, end)
        const parts = isStretched ? shown.map((piece) => this.#stretch(piece, split, below - above)) : shown
        element = this.#build(['g', {}, ...parts.map((piece): Shown => ['g', {}, ...piece])])
      }
      if (above === 0) element.removeAttribute('transform')
      else element.setAttribute('transform', `translate(0 ${above})`)
    }
    this.#add(first, { element, place })
    return element
  }

  #stretch(parts: Shown[], split: number, distance: number): Shown[] {
    const definitions: Shown[] = []
    const names = new Map<string, string>()
    const move = ([tag, attributes, ...inside]: Shown): Shown => {
      const { d, transform, 'clip-path': clip, ...others } = attributes
      return [
        tag,
        {
          ...others,
          // Paths with a transformation are letters.
          ...(d !== undefined && { d: transform === undefined ? stretchPath(d, split, distance) : d }),
          ...(transform !== undefined && { transform }),
          ...(clip !== undefined && { 'clip-path': clip.replace(/@\w+/, moveClip) }),
        },
        ...inside.map(move),
      ]
    }
    const moveClip = (name: string): string => {
      let copy = names.get(name)
      if (copy) return copy
      const clip = this.#page.definitions.find(([, { id }]) => id === name)
      if (!clip) return name
      copy = `${name}-${this.#copies++}`
      names.set(name, copy)
      const [tag, attributes, ...inside] = move(clip)
      definitions.push([tag, { ...attributes, id: copy }, ...inside])
      return copy
    }
    const moved = parts.map(move)
    return definitions.length > 0 ? [['defs', {}, ...definitions], ...moved] : moved
  }

  /** Makes elements from what the reader says. See `engine/reader/src/draw.rs`. */
  #build([tag, attributes, ...inside]: Shown): SVGElement {
    const element = document.createElementNS('http://www.w3.org/2000/svg', tag) as SVGElement
    for (const [name, value] of Object.entries(attributes)) {
      if (name === '#') element.textContent = value
      else if (name.startsWith('$')) element.style.setProperty(name.slice(1), value)
      else element.setAttribute(name, value.replace(/@(?:image(\d+))?/g, (_, picture) => (picture ? this.#pictures[picture]! : this.#name)))
    }
    for (const part of inside) element.append(this.#build(part))
    return element
  }
}

/** Moves the lower part of a path that consists of lines, boxes and simple curves. */
export function stretchPath(path: string, split: number, distance: number): string {
  return path.replace(/(-?[\d.]+) (-?[\d.]+)/g, (point, x: string, y: string) => {
    return Number(y) < split ? point : `${x} ${Math.round((Number(y) + distance) * 1000) / 1000}`
  })
}

/** Makes these the only children of an element. Those that are in their place already aren't touched. */
function putInOrder(parent: Element, children: Element[]): void {
  let next = parent.firstChild
  for (const child of children) {
    if (child === next) next = next.nextSibling
    else parent.insertBefore(child, next)
  }
}
