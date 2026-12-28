import type { Node, ResolvedPos } from 'prosemirror-model'
import { NodeSelection, Selection, TextSelection, type Command, type EditorState } from 'prosemirror-state'
import { cellAround, CellSelection, inSameTable, isInTable } from 'prosemirror-tables'
import {
  blockNumber,
  blocksOf,
  boxAround,
  cursorNear,
  frameAround,
  isObject,
  isSection,
  pdfPageAround,
  storyAt,
  storyNode,
  storyStart,
  type NodeAt,
} from './places.js'
import { nodes, type Settings } from './schema.js'

export function settingsOf(state: Pick<EditorState, 'doc'>): Settings {
  return state.doc.attrs.settings as Settings
}

/**
 * The cursor at the closest place that can have it, on the same page of a PDF. If there's no text on that page, the page
 * itself is selected.
 */
export function cursorAt(doc: Node, pos: number, direction: 1 | -1 = 1): Selection {
  const $pos = doc.resolve(pos)
  const page = pdfPageAround($pos) ?? pdfPageBeside($pos, direction)
  const inside = page ? Math.max(page.pos + 1, Math.min(pos, page.pos + page.node.nodeSize - 1)) : pos
  const $near = cursorNear(doc, inside, direction)
  if ($near.parent.isTextblock) return new TextSelection($near)
  return page ? NodeSelection.create(doc, page.pos) : Selection.near($pos, direction)
}

/** Between two blocks, the page of a PDF that is next in this direction. After the last block, it's the one before. */
function pdfPageBeside($pos: ResolvedPos, direction: 1 | -1): NodeAt | undefined {
  if ($pos.depth !== 1 && !isSection($pos.parent)) return undefined
  const [start, blocks] = [storyStart($pos.doc, storyAt($pos)), blocksOf($pos.node(1))]
  const number = blockNumber($pos)
  const [before, after] = [blocks[number - 1], blocks[number]]
  const next = direction > 0 ? (after ?? before) : (before ?? after)
  return next?.node.type === nodes.pdf_page ? { node: next.node, pos: start + next.pos } : undefined
}

/**
 * Makes a selection that can be edited safely: within a text box or cell, of whole cells, or with whole text boxes and
 * tables at its ends.
 */
export function selectBetween(doc: Node, anchor: number, head: number): Selection {
  if (anchor === head) return cursorAt(doc, anchor)
  const forward = anchor < head
  let [$anchor, $head] = [doc.resolve(anchor), doc.resolve(head)]
  const [one, other] = [boxAround($anchor), boxAround($head)]
  if (one !== other) {
    if (one !== undefined) $anchor = besideBox(doc, one, !forward)
    if (other !== undefined) $head = besideBox(doc, other, forward)
  }
  const [first, last] = [cellAround($anchor), cellAround($head)]
  if (first && last && inSameTable(first, last)) {
    return first.pos === last.pos ? TextSelection.between($anchor, $head) : new CellSelection(first, last)
  }
  const edge = ($cell: ResolvedPos, atEnd: boolean) =>
    cursorNear(doc, atEnd ? $cell.end(-1) : $cell.start(-1), atEnd ? -1 : 1)
  if (first) $anchor = edge(first, !forward)
  if (last) $head = edge(last, forward)
  return TextSelection.between(cursorNear(doc, $anchor.pos), cursorNear(doc, $head.pos))
}

/** Whether something is selected as a whole: images, codes, shapes, fields, and what isn't text on pages of PDFs. */
export function isWhole(node: Node): boolean {
  const { type, isText } = node
  if (type === nodes.pdf_page || type === nodes.pdf_shape || isObject(node)) return true
  return type.isAtom && !isText && type.spec.selectable !== false
}

/** Selects a part of the document as a whole. If it's long, its start is what comes into view. */
export function selectPart(doc: Node, from: number, to: number): Selection {
  const node = doc.nodeAt(from)!
  const { type } = node
  const cells = type === nodes.table || type === nodes.table_row ? cellsIn(node, from) : type === nodes.table_cell ? [from] : []
  if (cells.length > 0) return CellSelection.create(doc, cells.at(-1)!, cells[0])
  if (isWhole(node)) return NodeSelection.create(doc, from)
  return node.isTextblock ? selectBetween(doc, to - 1, from + 1) : selectBetween(doc, to, from)
}

/** Where the cells of a table or row start. */
function cellsIn(parent: Node, pos: number): number[] {
  const cells: number[] = []
  parent.descendants((node, offset) => {
    if (node.type === nodes.table_cell) cells.push(pos + 1 + offset)
    return node.type === nodes.table_row
  })
  return cells
}

function besideBox(doc: Node, box: number, after: boolean): ResolvedPos {
  return cursorNear(doc, after ? box + doc.nodeAt(box)!.nodeSize : box, after ? 1 : -1)
}

type Range = [start: number, end: number]

const inside = ({ node, pos }: NodeAt): Range => [pos + 1, pos + node.nodeSize - 1]

/**
 * The whole text of the pages, or of the header, footer or text box that the cursor is in. On a page of a PDF, it's the
 * text block with the cursor, and then all text of that page.
 */
export const selectStory: Command = (state, dispatch) => {
  const { doc, selection } = state
  const all = areasAround(state).flatMap((area) => allText(doc, area) ?? [])
  const next = all.find(({ from, to }) => from < selection.from || to > selection.to) ?? all.at(-1)
  if (next) dispatch?.(state.tr.setSelection(next))
  return true
}

/** What can be selected as a whole, from small to large. */
function areasAround(state: EditorState): Range[] {
  const { selection, doc } = state
  const { $from } = selection
  const isNode = selection instanceof NodeSelection
  const box = isNode ? undefined : boxAround($from)
  if (box !== undefined) return [inside({ node: doc.nodeAt(box)!, pos: box })]
  const page = currentPdfPage(state)
  if (!page) return [textAround($from)]
  const frame = isNode ? undefined : frameAround($from)
  return [...(frame ? [inside(frame)] : []), inside(page)]
}

/** The header or footer around a position, or the blocks between two pages of PDFs. */
export function textAround($pos: ResolvedPos): Range {
  const story = storyAt($pos)
  const [start, blocks] = [storyStart($pos.doc, story), blocksOf(storyNode($pos.doc, story))]
  const isHere = (number: number) => (blocks[number]?.node.type ?? nodes.pdf_page) !== nodes.pdf_page
  let first = blockNumber($pos)
  let end = first
  while (isHere(first - 1)) first--
  while (isHere(end)) end++
  if (first === end) return [$pos.pos, $pos.pos]
  const last = blocks[end - 1]!
  return [start + blocks[first]!.pos, start + last.pos + last.node.nodeSize]
}

function allText(doc: Node, [start, end]: Range): Selection | undefined {
  const [$start, $end] = [cursorNear(doc, start), cursorNear(doc, end, -1)]
  return $start.parent.isTextblock ? selectBetween(doc, $start.pos, $end.pos) : undefined
}

/** If all text is selected, the images and shapes above the first line belong to it. Then this is where they start. */
export function startAbove({ doc, selection }: EditorState): number | undefined {
  const { $from, from, to, empty } = selection
  if (empty || selection instanceof NodeSelection || boxAround($from) !== undefined || pdfPageAround($from)) return undefined
  const area = textAround($from)
  const all = allText(doc, area)
  const first = doc.nodeAt(area[0])
  return first && isObject(first) && all?.from === from && all.to === to ? area[0] : undefined
}

const placeholder = '\ufffc'

/** The text of a paragraph in which every letter has the position that it has in the document. */
export function plainText(paragraph: Node): string {
  return paragraph.textBetween(0, paragraph.content.size, undefined, placeholder)
}

/** The letters and digits around a place, or a variable. `trailing` says that the letter before the place is meant. */
export function selectWord(state: EditorState, pos: number, trailing: boolean): Selection {
  const $pos = state.doc.resolve(pos)
  const start = $pos.start()
  const text = plainText($pos.parent)
  const isLetter = (i: number) => /[\p{L}\p{N}\p{M}_]/u.test(text[i] ?? '') || /[\ud800-\udfff]/.test(text[i] ?? '')
  let from = Math.max(0, $pos.parentOffset - (trailing ? 1 : 0))
  let to = Math.min(from + 1, text.length)
  if (isLetter(from)) {
    while (from > 0 && isLetter(from - 1)) from--
    while (isLetter(to)) to++
  }
  return TextSelection.create(state.doc, start + from, start + to)
}

/** What is selected apart from text: an image, barcode or shape, or a part of a PDF. */
export function selectedNode({ selection }: EditorState): NodeAt | undefined {
  return selection instanceof NodeSelection ? { node: selection.node, pos: selection.from } : undefined
}

/** The page of a PDF that is selected, or the line, area or picture on one. There's no text in it. */
export function selectedPart(state: EditorState): NodeAt | undefined {
  const selected = selectedNode(state)
  const { type } = selected?.node ?? {}
  return type === nodes.pdf_page || type === nodes.pdf_shape ? selected : undefined
}

/** The page of a PDF that is selected, or that the cursor is on. */
export function currentPdfPage(state: EditorState): NodeAt | undefined {
  const selected = selectedNode(state)
  return selected?.node.type === nodes.pdf_page ? selected : pdfPageAround(state.selection.$from)
}

/** Whether new images and barcodes go on top of a page of a PDF. They only go into the text in cells and text boxes. */
export function isOnPdf(state: EditorState): boolean {
  return currentPdfPage(state) !== undefined && !isInTable(state) && boxAround(state.selection.$from) === undefined
}

export function isObjectSelected(state: EditorState): boolean {
  const selected = selectedNode(state)
  return selected !== undefined && isObject(selected.node)
}

type Visit = (node: Node, pos: number, from: number, to: number) => void

/** Goes through all paragraphs that are at least partly selected, with what is selected of each. */
export function eachParagraph({ doc, selection }: EditorState, visit: Visit): void {
  // Text boxes that lie between the ends of a selection aren't marked as selected, so they aren't changed either.
  const skipsBoxes = !(selection instanceof NodeSelection)
  for (const { $from, $to } of selection.ranges) {
    const box = boxAround($from)
    doc.nodesBetween($from.pos, $to.pos, (node, pos) => {
      if (node.isTextblock) visit(node, pos, Math.max($from.pos, pos + 1), Math.min($to.pos, pos + 1 + node.content.size))
      return !node.isTextblock && !(skipsBoxes && isObject(node) && pos !== box)
    })
  }
}

/** Goes through all pieces of text, variables, images and so on that are at least partly selected. */
export function eachRun(state: EditorState, visit: (run: Node, paragraph: Node, from: number, to: number) => void): void {
  eachParagraph(state, (paragraph, pos, from, to) => {
    paragraph.forEach((run, offset) => {
      const start = pos + 1 + offset
      const end = start + run.nodeSize
      if (start < to && end > from) visit(run, paragraph, Math.max(start, from), Math.min(end, to))
    })
  })
}
