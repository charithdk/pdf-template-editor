import type { Node, ResolvedPos } from 'prosemirror-model'
import type { Command, Transaction } from 'prosemirror-state'
import type { Placement } from '../types.js'
import type { Editor } from './editor.js'
import { isInside, lineHandles } from './geometry.js'
import type { Box, Drawing } from './layout.js'
import * as objects from './objects.js'
import { findPicture } from './page.js'
import type { Frame, Point } from './pages.js'
import {
  blockNumber,
  BODY,
  cursorNear,
  footerOn,
  headerOn,
  isFloating,
  objectNumber,
  objectPosition,
  storyAt,
  toPlace,
  toPosition,
} from './places.js'
import { isField, nodes } from './schema.js'
import { currentPdfPage, selectedNode, settingsOf } from './select.js'
import { hasInside } from './typing.js'

const { pdf_page, pdf_shape, pdf_frame, shape } = nodes

/** A page of a PDF, and the text blocks and shapes on it. */
const isPart = ({ type }: Node) => type === pdf_page || type === pdf_shape || type === pdf_frame

// Everything about objects for which one has to know where things are on the pages.

interface Found {
  page: number
  box: Box
  /** Pages and shapes of PDFs have none. */
  drawing?: Drawing
}

/** Finds an image, barcode or shape on one of these pages. It can also be a page of a PDF or a part of one. */
export function boxOf(editor: Editor, pos: number, pages: Iterable<number>): Found | undefined {
  const { layout, state } = editor
  const { doc } = state
  const $pos = doc.resolve(pos)
  const story = storyAt($pos)
  const node = doc.nodeAt(pos)!
  const { isInline } = node
  const number = isInline || isPart(node) ? 0 : objectNumber(doc, pos)
  for (const page of pages) {
    if (isPart(node)) {
      const box = layout.page(page).pdf?.block === blockNumber($pos) ? partOn(editor, page, $pos) : undefined
      if (box) return { page, box }
      continue
    }
    if (story !== BODY && story !== headerOn(doc, page) && story !== footerOn(doc, page)) continue
    if (isInline) {
      const { paragraph, offset } = toPlace($pos)
      const picture = findPicture(layout, page, { story, paragraph, offset })
      if (picture) return { page, ...picture }
      continue
    }
    const objects = layout.page(page).layers.flatMap((layer) => layer.objects)
    const view = objects.find((view) => view.story === story && view.object === number)
    if (view) return { page, box: [view.x, view.y, view.width, view.height], drawing: view.drawing }
  }
  return undefined
}

/** Where a part of a PDF is on a page. */
function partOn({ layout, pages }: Editor, page: number, $pos: ResolvedPos): Box | undefined {
  const { shapes, frames } = layout.page(page).pdf!
  const { width, height } = pages.sizeOf(page)
  if ($pos.nodeAfter!.type === pdf_page) return [0, 0, width, height]
  const isShape = $pos.nodeAfter!.type === pdf_shape
  const number = $pos.index() - (isShape ? 0 : $pos.parent.children.findIndex(({ type }) => type === pdf_frame))
  return (isShape ? shapes : frames).find(([part]) => part === number)?.[1]
}

/** What to show around an object in this box. */
export function frameOf(node: Node, page: number, box: Box): Frame {
  const { attrs, type } = node
  if (isPart(node)) return { page, box, kind: type === pdf_page ? 'page' : type === pdf_frame ? 'block' : 'part', handles: [] }
  const isLine = attrs.shape !== undefined && !hasInside(attrs.shape)
  if (isLine) return { page, box, kind: 'line', handles: lineHandles(attrs.from) }
  const [corners, sides] = [['nw', 'ne', 'se', 'sw'] as const, ['n', 'e', 's', 'w'] as const]
  return { page, box, kind: 'object', handles: objects.keepsProportions(attrs) ? [...corners, ...sides] : [...sides, ...corners] }
}

/** Finds something on any page, first on those that can be seen. A header only counts where it is being edited. */
export function findNode(editor: Editor, pos: number): Found | undefined {
  const { layout, pages, story, cursor } = editor
  const all = Array.from({ length: layout.pageCount }, (_, page) => page)
  return boxOf(editor, pos, story === BODY ? [...pages.drawn, ...all] : [cursor.page])
}

/** Finds the current object. */
export function findObject(editor: Editor): Found | undefined {
  const object = objects.currentObject(editor.state)
  return object && findNode(editor, object.pos)
}

/** The place in the text next to what is selected on a page of a PDF, if there's text on it. */
export function textBeside(editor: Editor): number | undefined {
  const { layout, state } = editor
  const { doc } = state
  const [selected, page] = [selectedNode(state), currentPdfPage(state)]
  const $text = page && cursorNear(doc, page.pos + 1)
  const found = selected && $text?.parent.isTextblock ? findNode(editor, selected.pos) : undefined
  const hit = found && layout.hit(BODY, found.page, found.box[0], found.box[1], toPlace($text!).paragraph)
  return hit ? toPosition(doc, BODY, hit.place) : undefined
}

/** What an object belongs to if it's in this place. `moved` says where it is in the document if it isn't new. */
export function spotAt(editor: Editor, page: number, box: Box, moved?: number): objects.Spot | undefined {
  const { story, layout, state } = editor
  const { pdf, bottom } = layout.page(page)
  const [x, , width, height] = box
  // The pages that a page of a PDF goes on on have no lower margin where something could stand.
  const y = pdf?.part ? Math.min(box[1], bottom - height) : box[1]
  const object = moved === undefined ? undefined : objectNumber(state.doc, moved)
  const anchor = layout.anchor(story, page, [x, y, width, height], object)
  const place = { story, onPage: { x, y } }
  if (story === BODY && pdf) {
    const { block, part } = pdf
    // On the page itself, it can also stay where it is, whatever the text does.
    if (!anchor && part > 0) return undefined
    return { ...place, block, inText: anchor ? { x, y: y - anchor.y } : undefined, isOnPdf: true }
  }
  if (!anchor) return undefined
  const { left } = settingsOf(state).page.margins
  return { ...place, block: anchor.block, inText: { x: x - left, y: y - anchor.y }, isOnPdf: false }
}

/** Moves the current object to a place on a page. */
export function putObject(editor: Editor, page: number, box: Box, change: Pick<Placement, 'wrap' | 'origin'>): void {
  const object = objects.currentObject(editor.state)
  if (!object) return
  const { pdf } = editor.layout.page(page)
  const spot = spotAt(editor, page, box, isFloating(object.node) ? object.pos : undefined)
  if (!spot) return pdf && editor.notify(NO_PLACE)
  // The pages that a page of a PDF goes on on only exist because of the text, so everything moves with it there.
  const origin = pdf?.part ? 'text' : change.origin
  editor.run(objects.moveObject(spot, { ...change, origin }))
  if (!spot.inText && origin !== 'page') {
    editor.notify('It stays in this place on the page, even if the text gets longer.')
  }
}

/** Moves the current object to this distance from the left and the top edge of its page. What is left out stays the same. */
export function setPosition(editor: Editor, { x, y }: { x?: number; y?: number }): void {
  const place = findObject(editor)
  const placement: Placement | undefined = objects.currentObject(editor.state)?.node.attrs.placement
  if (!place || !placement) return
  const [left, top, width, height] = place.box
  putObject(editor, place.page, [x ?? left, y ?? top, width, height], placement)
}

const NO_PLACE = 'Nothing can stay in this place, because it depends on how long the text is.'

/** Changes how the current object goes together with the text. It stays where it is, as far as that's possible. */
export function setWrap(editor: Editor, wrap: objects.Wrap): void {
  const object = objects.currentObject(editor.state)
  if (!object) return
  const place = findObject(editor)
  if (wrap === 'inline' && place && currentPdfPage(editor.state)) {
    const hit = editor.layout.hit(BODY, place.page, place.box[0], place.box[1])
    if (hit) editor.run(objects.putIntoLine(toPosition(editor.state.doc, BODY, hit.place)))
    return
  }
  if (wrap === 'inline' || wrap === 'block') return editor.run(objects.putInText(wrap))
  if (isFloating(object.node)) {
    return editor.run(objects.changeObject({ placement: { ...object.node.attrs.placement, wrap } }))
  }
  if (place) putObject(editor, place.page, place.box, { wrap })
}

/** Says whether the current object moves along with the text or stays where it is on the page. */
export function setFixed(editor: Editor, isFixed: boolean): void {
  const place = findObject(editor)
  const wrap = objects.currentObject(editor.state)?.node.attrs.placement?.wrap
  if (place && wrap) putObject(editor, place.page, place.box, { wrap, origin: isFixed ? 'page' : 'text' })
}

/** Inserts a shape or text box at the height of the cursor. */
export function insertObject(editor: Editor, kind: objects.NewObject): void {
  const { state, caret, story } = editor
  const pdf = currentPdfPage(state)
  if (pdf && kind === 'text-box') return insertOnPdf(editor, newTextBox(editor))
  if (pdf) return insertOnPdf(editor, objects.newShape(kind, pdf.node.attrs.width * MOST_ON_PDF, true))
  const { width, margins } = settingsOf(state).page
  const node = objects.newShape(kind, width - margins.left - margins.right)
  if (!isFloating(node)) return editor.run(objects.insertInLine(node))
  const box: Box = [width - margins.right - node.attrs.width, caret?.y ?? 0, node.attrs.width, node.attrs.height]
  const spot = caret && spotAt(editor, caret.page, box)
  // In an empty header there may be nothing yet that it could belong to.
  const beside: objects.Spot = { story, block: 0, inText: { x: 0, y: 0 }, onPage: { x: 0, y: 0 }, isOnPdf: false }
  editor.run(objects.insertFloating(node, spot ?? beside))
}

/** The most that something new takes up of a page of a PDF, in both directions. */
export const MOST_ON_PDF = 0.5

/** The height of a line in a new text box on a page of a PDF. */
export const NEW_LINE = 13.4
/** The least width of such a text box, and how far it stays away from the edge at its right side. */
const [LEAST_WIDTH, FROM_EDGE] = [40, 6]

/** A text box for the place on a page of a PDF where somebody has clicked. In a box on that page, it fits into it. */
export function newTextBox(editor: Editor): Node {
  const { spot, state } = editor
  const { width } = currentPdfPage(state)!.node.attrs
  const part = spot && boxOf(editor, state.selection.from, [spot.page])
  const room = part ? part.box[0] + part.box[2] - spot.x - FROM_EDGE : Infinity
  return objects.newShape('text-box', Math.max(LEAST_WIDTH, Math.min(room, width * MOST_ON_PDF)), true)
}

/** How far something new is from what was selected before, or from the text above it, in points. */
const [BESIDE, BELOW] = [12, 4]

interface Insertion {
  /** Where somebody wants to have it. */
  center?: Point | undefined
  /** Whether the next change belongs to this one. */
  goesOn?: boolean
  /** What else to change once it's there. It's selected then. */
  finish?: (tr: Transaction) => void
}

/**
 * Puts something on top of a page of a PDF: around a point, where somebody has clicked, next to what is selected, or below
 * the cursor.
 */
export function insertOnPdf(editor: Editor, node: Node, { center, goesOn, finish }: Insertion = {}): void {
  const { caret, pages, spot: clicked, state } = editor
  const { width, height } = node.attrs
  const selected = center || clicked ? undefined : findObject(editor)
  const { page } = center ?? clicked ?? selected ?? caret ?? { page: currentPage(editor) }
  const size = pages.sizeOf(page)
  let [x, y] = [(size.width - width) / 2, (size.height - height) / 2]
  if (center) [x, y] = [center.x - width / 2, center.y - height / 2]
  else if (clicked) ({ x, y } = clicked)
  else if (selected && isField(node.type) && isField(selectedNode(state)!.node.type)) {
    // Most forms ask for one thing below the other.
    [x, y] = [selected.box[0], selected.box[1] + selected.box[3] + BESIDE / 2]
  } else if (selected) [x, y] = [selected.box[0] + BESIDE, selected.box[1] + BESIDE]
  else if (caret) [x, y] = [caret.x, caret.y + caret.height + BELOW]
  // Not exactly on top of something else, where nobody would see it.
  const others = editor.layout.page(page).layers[1].objects
  while (others.some((other) => Math.abs(other.x - x) < 1 && Math.abs(other.y - y) < 1)) [x, y] = [x + BESIDE, y + BESIDE]
  const within = (value: number, most: number) => Math.max(0, Math.min(value, most))
  const spot = spotAt(editor, page, [within(x, size.width - width), within(y, size.height - height), width, height])
  if (!spot) return editor.notify(NO_PLACE)
  const attrs = { ...node.attrs, align: 'start', spaceAfter: 0, placement: { wrap: 'front' } }
  const insert = objects.insertFloating(node.type.create(attrs, node.content), spot)
  const run: Command = (state, dispatch) => {
    return insert(state, (tr) => {
      finish?.(tr)
      dispatch?.(tr)
    })
  }
  editor.run(run, goesOn)
}

/** The first page on which the selected page of a PDF can be seen. */
function currentPage(editor: Editor): number {
  return findNode(editor, currentPdfPage(editor.state)!.pos)?.page ?? editor.pages.current
}

/** Whether a point on a page of a PDF is in a table cell or text box, where images are a part of the text. */
export function isInBox({ layout, state: { doc } }: Editor, { page, x, y }: Point): boolean {
  const [, { cells, objects }] = layout.page(page).layers
  const boxes = objects.filter(({ story, object }) => doc.nodeAt(objectPosition(doc, story, object)!)?.type === shape)
  return [...cells, ...boxes].some(({ x: left, y: top, width, height }) => isInside([left, top, width, height], [x, y], 0))
}
