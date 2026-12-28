import { Mark, type Attrs, type Node } from 'prosemirror-model'
import type { Transaction } from 'prosemirror-state'
import type { Original, OriginalRow, OriginalTable, PdfFrame, VerticalAlign } from '../types.js'
import { BASELINE } from './originals.js'
import { formatOf } from './paragraphs.js'
import { frameAround } from './places.js'
import { isSame, nodes, type Settings } from './schema.js'

// How the rows of a table are arranged, so that one of them can take the place of all

const { paragraph, line_break } = nodes

type Styles = Settings['styles']

/** Rows of a table that one can stand for, if it repeats. */
export interface Rows {
  table: Node
  tablePos: number
  first: number
  end: number
}

const round = (value: number) => Math.round(value * 100) / 100

/** Where a row or a table was in the PDF, and what belongs to it there. */
type Place = OriginalRow & OriginalTable & { y: number; height: number }

function placeOf({ attrs }: Node): Place | undefined {
  const { y, height } = (attrs.original ?? {}) as OriginalRow
  return y !== undefined && height !== undefined ? attrs.original : undefined
}

/** The look of the first text in a cell or a paragraph. */
export function firstMarks(node: Node): readonly Mark[] {
  let found: readonly Mark[] | undefined
  node.descendants((child) => void (found ??= child.isText ? child.marks : undefined))
  return found ?? []
}

/** The text of a paragraph, if there's nothing else in it. */
function textOf(node: Node): string {
  const isPlain = node.children.every((child) => child.isText || child.type === line_break)
  return isPlain ? node.textBetween(0, node.content.size, undefined, '\n').trim() : ''
}

/** The texts in a cell. */
export const textsIn = (cell: Node): string[] => cell.children.map(textOf).filter(Boolean)

/** Paragraphs in a cell that are one value: those below each other that look the same. */
export interface Part {
  nodes: Node[]
  text: string
  /** The distance between the lines, once there are several. Outside of PDFs, it follows from the font. */
  distance: number | undefined
}

/** Distances that differ less than this are the same. */
const EVEN = 0.6

export function partsIn(cell: Node, styles: Styles): Part[] {
  const parts: Part[] = []
  let last: Node | undefined
  for (const node of cell.children) {
    const text = textOf(node)
    const part = parts.at(-1)
    const own = distanceIn(node)
    const next = last && text ? distanceBetween(last, node, styles) : undefined
    if (part && next !== undefined && [part.distance, own].every((other) => Math.abs((other ?? next) - next) < EVEN)) {
      part.nodes.push(node)
      part.text += `\n${text}`
      part.distance ??= next
    } else if (text) {
      parts.push({ nodes: [node], text, distance: own })
    }
    last = text ? node : undefined
  }
  return parts
}

/** The distance between the lines of a paragraph from a PDF, if it has several. */
const distanceIn = ({ attrs }: Node): number | undefined => (attrs.original?.lines?.length > 1 ? attrs.lineHeight : undefined)

/** The distance between the lines of two paragraphs that look the same. It's 0 if they are like the lines of one. */
function distanceBetween(above: Node, below: Node, styles: Styles): number | undefined {
  const [one, other] = [formatOf(above, styles), formatOf(below, styles)]
  const isLike = one.style === other.style && one.align === other.align && !one.list && !other.list
  if (!isLike || !isSame(one.indent, other.indent) || !Mark.sameSet(firstMarks(above), firstMarks(below))) return undefined
  const space = one.spaceAfter + other.spaceBefore
  const [upper, lower] = [above, below].map(({ attrs }) => attrs.lineHeight as number | null)
  if (upper === null || lower === null) return space === 0 && upper === lower ? 0 : undefined
  return space + BASELINE * lower! + (1 - BASELINE) * upper!
}

/** How the lines of several paragraphs stay where they are when they become one. */
export function spacingOf({ nodes, distance }: Part, styles: Styles): Attrs {
  if (nodes.length === 1 || !distance) return {}
  const [first, last] = [nodes[0]!, nodes.at(-1)!]
  const before = formatOf(first, styles).spaceBefore + BASELINE * (first.attrs.lineHeight - distance)
  const after = formatOf(last, styles).spaceAfter + (1 - BASELINE) * (last.attrs.lineHeight - distance)
  return { lineHeight: round(distance), spaceBefore: round(before), spaceAfter: round(after) }
}

/** Where text was in the PDF: its upper and lower end, from the top of the page. */
type Extent = [top: number, bottom: number]

/** Where the text of a row or a cell was in the PDF. */
function extentOf(node: Node): Extent | undefined {
  let found: Extent | undefined
  node.descendants((child) => {
    const { y, height } = (child.type === paragraph && (child.attrs.original as Original | null)) || {}
    if (y !== undefined && height) found = [Math.min(found?.[0] ?? y, y), Math.max(found?.[1] ?? 0, y + height)]
  })
  return found
}

/** Differences that don't mean that a text is somewhere else in its cell. */
const TOLERANCE = 2.5

/**
 * Text that is in the middle of its cells or at the bottom goes on being there, however high the rows get. That only
 * shows next to a cell with more text.
 */
function positionIn(rows: readonly Node[], index: number): VerticalAlign {
  const found = rows.flatMap((row): VerticalAlign[] => {
    const own = extentOf(row.child(index))
    const most = extentOf(row)
    if (!own || !most) return []
    const [above, below] = [own[0] - most[0], most[1] - own[1]]
    if (above + below < 2 * TOLERANCE) return []
    if (above < TOLERANCE) return ['top']
    if (Math.abs(above - below) < TOLERANCE) return ['middle']
    return below < TOLERANCE ? ['bottom'] : ['top']
  })
  return found.length > 0 && found.every((position) => position === found[0]) ? found[0]! : 'top'
}

/**
 * Gives a cell the same position for its text as in all of these rows. `place` says where the first of them starts and how
 * high it is.
 */
export function placeIn(cell: Node, rows: readonly Node[], index: number, place?: { y: number; height: number }): Node {
  const verticalAlign = positionIn(rows, index)
  const text = extentOf(rows[0]!.child(index))
  const { y, height } = place ?? placeOf(rows[0]!) ?? {}
  if (verticalAlign === 'top' || !text || y === undefined || height === undefined) return cell
  const [first, last] = [cell.firstChild!, cell.lastChild!]
  const [above, below] = [text[0] - y, y + height - text[1]]
  // The text keeps the distance to the closer edge that it has at least, and what it is off the middle.
  const { spaceAfter } = last.attrs
  const space = verticalAlign === 'middle' ? spaceAfter + above - below : Math.min(first.attrs.spaceBefore, spaceAfter)
  return withSpaces(cell.type.create({ ...cell.attrs, verticalAlign }, cell.content), { before: Math.max(0, space) })
}

/** Changes the space above the first paragraph of a cell and below the last one. */
function withSpaces(cell: Node, { before, after }: { before?: number; after?: number }): Node {
  const content = cell.children.map((node, i) => {
    const spaceBefore = i === 0 && before !== undefined ? round(before) : node.attrs.spaceBefore
    const spaceAfter = i === cell.childCount - 1 && after !== undefined ? round(after) : node.attrs.spaceAfter
    return node.type.create({ ...node.attrs, spaceBefore, spaceAfter }, node.content, node.marks)
  })
  return cell.type.create(cell.attrs, content)
}

/** Moves the upper or the lower edge of a row down, or up if the distance is negative. Its text stays where it is. */
function moveEdge(row: Node, edge: 'top' | 'bottom', distance: number, styles: Styles): Node {
  if (distance === 0) return row
  const isTop = edge === 'top'
  const growth = isTop ? -distance : distance
  const cells = row.children.map((cell) => {
    if (!extentOf(cell)) return cell
    if (isTop) return withSpaces(cell, { before: formatOf(cell.firstChild!, styles).spaceBefore + growth })
    return withSpaces(cell, { after: formatOf(cell.lastChild!, styles).spaceAfter + growth })
  })
  const place = placeOf(row)
  const original = place && { ...place, y: round(isTop ? place.y + distance : place.y), height: round(place.height + growth) }
  const height = round(Math.max(0, row.attrs.height + growth))
  return row.type.create({ ...row.attrs, original: original ?? null, height }, cells)
}

/** How the entries of a list follow each other. All of them have the same space around their text. */
export interface Rhythm {
  above: number
  below: number
  /** How high an entry is at least. */
  least: number
  /** Where the entries start in the PDF, and last where all of them end when they are laid out like this. */
  edges: number[]
  /** The height that the first one has then. */
  height: number
}

/** The mean of the values that are hardly larger than the smallest one. */
function usual(values: readonly number[]): number {
  const least = Math.min(...values)
  const close = values.filter((value) => value < least + EVEN)
  return close.reduce((sum, value) => sum + value, 0) / close.length
}

/** How much text can overlap with something else, because its lines have some room above and below the letters. */
const AIR = 3

/**
 * How the rows of a table in a PDF follow each other. Where no lines separate them, the first and the last one often have
 * more or less space around them than the others, which isn't part of an entry then. `above` is the row before them.
 */
export function rhythmOf(rows: readonly Node[], above: Node | undefined): Rhythm | undefined {
  const texts = rows.flatMap((row) => [extentOf(row)].filter((text) => text !== undefined))
  const [first, last] = [rows[0]!, rows.at(-1)!].map(placeOf)
  if (rows.length < 2 || !first || !last || texts.length < rows.length) return undefined
  const distances = texts.slice(1).map(([top], i) => top - texts[i]![0])
  if (Math.min(...distances) <= 0) return undefined
  const least = usual(distances)
  const space = usual(distances.map((distance, i) => distance - texts[i]![1] + texts[i]![0]))
  const heights = texts.map(([top, bottom]) => Math.max(least, bottom - top + space))

  // If there is room for that, the first entry starts so far up that the last one ends where the last row did.
  const start = texts[0]![0]
  const length = heights.reduce((sum, height) => sum + height, 0)
  const highest = ((above && extentOf(above)?.[1]) ?? first.y) - AIR
  const wanted = start + length - last.y - last.height
  const own = start - first.y
  const most = Math.max(0, Math.min(space, start - highest))
  // On further pages, the first entry stands directly below the heading.
  let before = Math.min(most, Math.max(wanted, Math.min(space, own, Math.max(space / 2, 0))))
  if (Math.abs(before - own) < 0.1) before = own
  const after = space - before
  // Rows with lines around them can be higher than their text needs.
  const isDrawn = rows.some((row) => placeOf(row)?.shapes?.length)
  const edges = [...texts.map(([top]) => top), start + length].map((edge) => round(edge - before))
  return { above: before, below: isDrawn && after > before + 1.5 ? before : after, least: round(least), edges, height: heights[0]! }
}

/** Gives the text of a row the space around it that all entries have. */
export function inRhythm(row: Node, { above, below }: Rhythm): Node {
  const [top] = extentOf(row)!
  const cells = row.children.map((cell) => {
    const text = extentOf(cell)
    return text ? withSpaces(cell, { before: above + text[0] - top, after: below }) : cell
  })
  return row.type.create(row.attrs, cells)
}

/**
 * Puts a row in the place of several others. In tables from PDFs, `edges` say where the entries of a list are that it
 * stands for. What is around them gets the space that isn't part of an entry. Returns where the new row is.
 */
export function replaceRows(tr: Transaction, rows: Rows, row: Node, edges: number[] | undefined, styles: Styles): number {
  const { table, tablePos, first, end } = rows
  const sizeOf = (from: number, to: number) => table.children.slice(from, to).reduce((sum, { nodeSize }) => sum + nodeSize, 0)
  const start = tablePos + 1 + sizeOf(0, first)
  tr.replaceWith(start, start + sizeOf(first, end), row)
  const [one, last, all] = [table.child(first), table.child(end - 1), table].map(placeOf)
  if (!edges || !one || !last || !all) return start
  const [up, down] = [round(edges[0]! - one.y), round(edges.at(-1)! - last.y - last.height)]
  const move = (index: number, edge: 'top' | 'bottom', distance: number) => {
    const node = table.child(index)
    const pos = edge === 'bottom' ? start - node.nodeSize : start + row.nodeSize
    tr.replaceWith(pos, pos + node.nodeSize, moveEdge(node, edge, distance, styles))
  }
  if (first > 0) move(first - 1, 'bottom', up)
  if (end < table.childCount) move(end, 'top', down)
  // Otherwise it's the table that starts or ends somewhere else, and the text block that it's in.
  const [above, below] = [first > 0 ? 0 : up, end < table.childCount ? 0 : down]
  const moved = <T extends { y: number; height: number }>({ y, height, ...rest }: T) => {
    return { ...rest, y: round(y + above), height: round(height - above + below) }
  }
  // What reaches over several rows starts and ends where they do.
  const ends = [one.y, last.y + last.height]
  const shift = (edge: number) => [up, down][ends.findIndex((end) => Math.abs(end - edge) < 0.1)] ?? 0
  const spans = all.spans?.map(({ y = 0, height = 0, ...pieces }) => {
    return { ...pieces, y: round(y + shift(y)), height: round(height - shift(y) + shift(y + height)) }
  })
  tr.setNodeAttribute(tablePos, 'original', { ...moved(all), ...(spans && { spans }) })
  const frame = frameAround(tr.doc.resolve(tablePos))
  if (frame?.node.childCount === 1) tr.setNodeMarkup(frame.pos, null, moved(frame.node.attrs as PdfFrame))
  return start
}
