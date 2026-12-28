import type { Node } from 'prosemirror-model'
import { TableMap } from 'prosemirror-tables'
import type { Editor } from './editor.js'
import { distanceFromLine, isInside, lineEnds } from './geometry.js'
import type { Box, ObjectView } from './layout.js'
import { currentObject } from './objects.js'
import type { Point } from './pages.js'
import { pdfPages } from './pdf-pages.js'
import { BODY, footerOn, headerOn, objectPosition, toPosition, type Story } from './places.js'
import { nodes } from './schema.js'
import { isFromPdf, tableRow } from './tables.js'
import { hasInside } from './typing.js'

/** How close the mouse has to be to a line or the edge of a text box, in pixels. */
const REACH = 5
/** The same for the borders of columns. */
const COLUMN_REACH = 3

export interface ObjectTarget {
  kind: 'object'
  /** Where the image, barcode or shape is in the document. */
  pos: number
}

/** The border on the right side of a table column. */
export interface ColumnTarget {
  kind: 'column'
  tablePos: number
  /** How many columns there are to the left of it. */
  index: number
  x: number
  page: number
  /** The part of the table that is on this page. */
  table: Box
}

/** The header or footer that a double-click opens. */
export interface StoryTarget {
  kind: 'story'
  story: Story
}

/** A line, area or picture on a page of a PDF, or a whole page without text. */
export interface PartTarget {
  kind: 'part'
  pos: number
}

export type Target = ObjectTarget | ColumnTarget | StoryTarget | PartTarget | { kind: 'text' }

/** What the mouse would get hold of at a point of the page. */
export function targetAt(editor: Editor, point: Point): Target {
  const { layout, story, state, pages, cursor } = editor
  const { page, x, y } = point
  const text: Target = { kind: 'text' }
  const isHere = story === BODY || page === cursor.page
  const reach = REACH / pages.scale
  const { objects } = layout.page(page).layers[story === BODY ? 1 : 0]

  // What is selected can also be moved where something else covers it.
  const selected = currentObject(state)
  let behind: Target | undefined
  // The last one is in front of the others.
  for (const view of isHere ? [...objects].reverse() : []) {
    if (view.story !== story) continue
    const pos = objectPosition(state.doc, story, view.object)!
    const node = state.doc.nodeAt(pos)!
    if (!isAt(node, view, x, y, reach)) continue
    const isSelected = selected?.isSelected && selected.pos === pos
    if (node.childCount > 0 && isInside(boxOfView(view), [x, y], reach)) return text
    if (!view.behind || isSelected) return { kind: 'object', pos }
    behind ??= { kind: 'object', pos }
  }
  const around = storyAround(editor, point)
  if (around !== story) return behind ?? { kind: 'story', story: around }
  if (!isHere) return text
  const column = columnAt(editor, point)
  if (column) return column
  const hit = layout.hit(story, page, x, y)
  if (hit && hit.picture !== null) {
    const { paragraph } = hit.place
    return { kind: 'object', pos: toPosition(state.doc, story, { paragraph, offset: hit.picture }) }
  }
  return (hit?.onText ? undefined : (behind ?? partAt(editor, point))) ?? text
}

/** What there is beside the text on a page of a PDF. */
function partAt({ layout, pages, state }: Editor, { page, x, y }: Point): PartTarget | undefined {
  const { pdf } = layout.page(page)
  const { node, pos } = (pdf && pdfPages(state.doc).get(pdf.block)) ?? {}
  if (!pdf || !node || pos === undefined) return undefined
  const isIn = (box: Box, inset = 0) => isInside(box, [x, y], inset)
  const reach = REACH / pages.scale
  const isOverlapping = ([left, top, width, height]: Box) =>
    pdf.frames.some(([, [x, y, w, h]]) => x < left + width && x + w > left && y < top + height && y + h > top)
  const isOnShape = ([index, box]: [number, Box]) => {
    // Pictures are there as a whole. Of an area with text on it, only the edges count.
    const isWhole = node.child(index).attrs.rigid || !isOverlapping(box)
    return isIn(box, -reach) && (isWhole || !isIn(box, reach))
  }
  const size = ([, [, , width, height]]: [number, Box]) => width * height
  const [shape] = pdf.frames.some(([, box]) => isIn(box)) ? [] : pdf.shapes.filter(isOnShape).sort((a, b) => size(a) - size(b))
  if (shape) return { kind: 'part', pos: pos + 1 + shape[0] }
  return node.children.some(({ type }) => type === nodes.pdf_frame) ? undefined : { kind: 'part', pos }
}

/** The link of a picture or an area on a page of a PDF. */
export function linkOfPart({ layout, state }: Editor, { page, x, y }: Point): string | undefined {
  const { pdf } = layout.page(page)
  const { node } = (pdf && pdfPages(state.doc).get(pdf.block)) ?? {}
  const links = pdf?.shapes.filter(([, box]) => isInside(box, [x, y], 0)).map(([index]) => node?.child(index).attrs.link)
  return links?.find(Boolean)
}

/** The part of the document that a point belongs to. Images of a header can also be somewhere else on the page. */
function storyAround({ layout, story, state: { doc } }: Editor, { page, x, y }: Point): Story {
  const { top, bottom, layers, pdf } = layout.page(page)
  // Pages of PDFs have no header or footer.
  if (pdf) return BODY
  if (y < top) return headerOn(doc, page)
  if (y > bottom) return footerOn(doc, page)
  const elsewhere = layers[0].objects.find((view) => isInside(boxOfView(view), [x, y], 0))
  if (!elsewhere) return BODY
  if (elsewhere.story === story) return story
  const isCovered = layout.hit(BODY, page, x, y)?.onText || layers[1].objects.some((view) => isInside(boxOfView(view), [x, y], 0))
  return isCovered ? BODY : elsewhere.story
}

const boxOfView = ({ x, y, width, height }: ObjectView): Box => [x, y, width, height]

/** Whether a point is on an object, or very close to it. */
function isAt({ attrs }: Node, view: ObjectView, x: number, y: number, reach: number): boolean {
  if (attrs.shape === undefined || hasInside(attrs.shape)) return isInside(boxOfView(view), [x, y], -reach)
  const [start, end] = lineEnds(boxOfView(view), attrs.from)
  return distanceFromLine([x, y], start, end) <= reach
}

function columnAt({ layout, story, state: { doc }, pages }: Editor, { page, x, y }: Point): ColumnTarget | undefined {
  const reach = COLUMN_REACH / pages.scale
  const cells = layout.page(page).layers.flatMap((layer) => layer.cells.filter((cell) => cell.story === story))
  const cell = cells.find((cell) => {
    return y >= cell.y && y <= cell.y + cell.height && Math.abs(cell.x + cell.width - x) <= reach
  })
  if (!cell) return undefined
  const start = (paragraph: number) => doc.resolve(toPosition(doc, story, { paragraph, offset: 0 }))
  const $cell = start(cell.paragraph)
  const { table, tablePos } = tableRow($cell)!
  if (isFromPdf(table)) return undefined
  const index = TableMap.get(table).findCell($cell.before(-1) - tablePos - 1).right
  // Tables at the right side end where the text does.
  if (index === table.attrs.columns.length && table.attrs.align === 'end') return undefined
  const part = cells.filter(({ paragraph }) => tableRow(start(paragraph))!.tablePos === tablePos)
  const left = Math.min(...part.map((cell) => cell.x))
  const top = Math.min(...part.map((cell) => cell.y))
  const right = Math.max(...part.map((cell) => cell.x + cell.width))
  const bottom = Math.max(...part.map((cell) => cell.y + cell.height))
  return { kind: 'column', tablePos, index, x: cell.x + cell.width, page, table: [left, top, right - left, bottom - top] }
}
