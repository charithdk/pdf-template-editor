import type { Attrs, Node, ResolvedPos } from 'prosemirror-model'
import {
  NodeSelection,
  TextSelection,
  type Command,
  type EditorState,
  type Selection,
  type Transaction,
} from 'prosemirror-state'
import { cellAround, CellSelection, inSameTable, isInTable } from 'prosemirror-tables'
import { PDF_STYLE } from '../blank.js'
import type { ListItem, Original, ShapeKind, Style } from '../types.js'
import { endOfField } from './descriptions.js'
import { secondHalf } from './originals.js'
import { changeIndent, formatOf, setFormat, withList } from './paragraphs.js'
import {
  blockDepth,
  blockNumber,
  blocksOf,
  BODY,
  boxAround,
  cursorNear,
  frameAround,
  isFloating,
  isSection,
  pdfPageAround,
  storyAt,
  storyNode,
  storyStart,
  withSections,
  type NodeAt,
  type Story,
} from './places.js'
import { isSame, looksOf, nodes, type Settings } from './schema.js'
import { cursorAt, isObjectSelected, selectedNode, selectedPart, settingsOf, startAbove } from './select.js'

const { paragraph, table, page_break, line_break, shape, form_field, pdf_page, pdf_frame } = nodes

/** Deletes what is selected. Tables at the ends of the selection go as a whole. */
export function deleteSelected(state: EditorState): Transaction {
  const { tr, doc, selection } = state
  const { $from, $to } = selection
  if (selection instanceof NodeSelection) {
    const [start, end] = withSections(doc, $from.pos, $to.pos)
    return goTo(tr.delete(start, end), start)
  }
  if (selection instanceof CellSelection) return keepLook(clearCells(tr, selection), selection.$anchorCell.pos, doc)
  const [first, last] = [cellAround($from), cellAround($to)]
  const above = startAbove(state)
  const isSimple = (!first && !last) || (first && last && inSameTable(first, last))
  const from = above ?? (first && !isSimple ? first.before(-1) : $from.pos)
  const to = last && !isSimple ? last.after(-1) : $to.pos
  const { areas, hasPage } = areasBetween(doc, from, to)
  const isWithin = !hasPage && $from.sharedDepth($to.pos) >= Math.max(blockDepth($from), blockDepth($to)) - 1
  if (above !== undefined || (areas.length > 1 && !isWithin)) deleteAcross(tr, areas, from, to, hasPage)
  else if (isSimple) tr.deleteSelection()
  else goTo(tr.delete(from, to), from)
  return keepLook(tr, $from.pos, doc)
}

/** Puts the cursor at a position, or into the text that is closest to it in the same part of the document. */
function goTo(tr: Transaction, pos: number): Transaction {
  needLine(tr, storyAt(tr.doc.resolve(pos)))
  return tr.setSelection(cursorAt(tr.doc, pos))
}

/**
 * If a part of the document has no text, such as a header with nothing but a logo, it gets an empty line for the cursor at
 * its end. Otherwise, the cursor would go somewhere else, together with what is typed next.
 */
export function needLine(tr: Transaction, story: Story): boolean {
  const start = storyStart(tr.doc, story)
  const node = storyNode(tr.doc, story)
  if (cursorNear(tr.doc, start).parent.isTextblock || blocksOf(node).some(({ node }) => node.type === pdf_page)) return false
  const { styles } = settingsOf(tr)
  const style = story !== BODY && 'headerFooter' in styles ? 'headerFooter' : 'normal'
  tr.insert(start + node.content.size, paragraph.create({ style }))
  return true
}

/** In an empty line, what is typed next looks like the first letter that was deleted, as in Word. */
function keepLook(tr: Transaction, from: number, old: Node): Transaction {
  let look: Node['marks'] | undefined
  if (tr.selection.$from.parent.content.size === 0) {
    old.nodesBetween(from, old.content.size, (node) => {
      if (node.isInline) look ??= node.marks
      return look === undefined
    })
  }
  return look ? tr.ensureMarks(looksOf(look)) : tr
}

/** An empty paragraph that looks like another one. */
export function emptyLike({ attrs }: Node, changes: Attrs = {}): Node {
  return paragraph.create({ ...attrs, list: null, ...changes })
}

function clearCells(tr: Transaction, selection: CellSelection): Transaction {
  const cells: NodeAt[] = []
  selection.forEachCell((node, pos) => cells.push({ node, pos }))
  // An empty paragraph has a size of 2.
  for (const { node, pos } of cells.reverse()) {
    if (node.content.size > 2) tr.replaceWith(pos + 1, pos + node.nodeSize - 1, emptyLike(node.firstChild!))
  }
  return tr.setSelection(cursorAt(tr.doc, tr.mapping.map(selection.$anchorCell.pos) + 1))
}

/**
 * Text that belongs together: a text block on a page of a PDF, or blocks that follow each other in the same section, or
 * outside of all.
 */
interface Area {
  start: number
  end: number
  isFrame: boolean
}

function areasBetween(doc: Node, from: number, to: number): { areas: Area[]; hasPage: boolean } {
  const areas: Area[] = []
  let hasPage = false
  doc.nodesBetween(from, to, (node, pos, parent) => {
    const isFrame = node.type === pdf_frame
    hasPage ||= node.type === pdf_page
    if (node.type === pdf_page || isSection(node) || parent === doc) return true
    if (isFrame) areas.push({ start: pos + 1, end: pos + node.nodeSize - 1, isFrame })
    else if (parent?.type !== pdf_page && pos >= (areas.at(-1)?.end ?? 0)) {
      const $pos = doc.resolve(pos)
      const isHere = (node: Node | null) => node !== null && node.type !== pdf_page && !isSection(node)
      let [first, end] = [$pos.index(), $pos.index()]
      while (isHere($pos.parent.maybeChild(first - 1))) first--
      while (isHere($pos.parent.maybeChild(end))) end++
      areas.push({ start: $pos.posAtIndex(first), end: $pos.posAtIndex(end), isFrame })
    }
    return false
  })
  return { areas, hasPage }
}

/**
 * Deletes the text in several areas. Those without any left go, and so do sections without anything else. The pages and
 * their shapes stay. For what is typed next, the first area gets an empty line if there's no text left that it could go to.
 */
function deleteAcross(tr: Transaction, areas: Area[], from: number, to: number, hasPage: boolean): void {
  const isAll = (area: Area) => from <= area.start + 1 && to >= area.end - 1
  const goesOn = !hasPage && !isAll(areas.at(-1)!)
  let start = from
  for (const area of [...areas].reverse()) {
    if (!isAll(area)) {
      tr.delete(Math.max(from, area.start), Math.min(to, area.end))
    } else if (area.isFrame && area !== areas[0]) {
      tr.delete(area.start - 1, area.end + 1)
    } else {
      const range = area.isFrame ? ([area.start, area.end] as const) : withSections(tr.doc, area.start, area.end)
      if (area !== areas[0] || goesOn) tr.delete(...range)
      else tr.replaceWith(...range, lineInstead(tr.doc, area))
      if (area === areas[0]) start = range[0]
    }
  }
  goTo(tr, start)
}

/** The empty line that an area gets. It looks like the first one that was there. */
function lineInstead(doc: Node, { start, end, isFrame }: Area): Node {
  let first: Node | undefined
  doc.nodesBetween(start, end, (node, pos) => {
    if (node.type === paragraph && pos >= start) first ??= node
    // Tables and shapes have their own look.
    return pos < start || isSection(node)
  })
  return first ? emptyLike(first) : paragraph.create(isFrame ? { style: PDF_STYLE } : null)
}

/**
 * Goes to where something new is inserted. Selected text makes room for it, but it goes behind an image, barcode or
 * shape. Nobody expects to lose those by typing. There's no result if there's no text where it could go.
 */
export function makeRoom(state: EditorState): Transaction | undefined {
  const { tr, selection } = state
  if (selectedPart(state)) return undefined
  const next = selection instanceof NodeSelection ? goTo(tr, behind(selection)) : deleteSelected(state)
  return next.selection.$from.parent.isTextblock ? next : undefined
}

/** The cursor behind a selected object. If that's a box to tick, it's behind the text that belongs to it. */
export function cursorBehind(selection: NodeSelection): Selection {
  return cursorAt(selection.$from.doc, behind(selection))
}

function behind({ node, to, $from }: NodeSelection): number {
  return node.type === form_field ? endOfField($from) : to
}

/** The same for text. With a shape selected, it goes into the shape. */
export function makeRoomForText(state: EditorState): Transaction | undefined {
  const { tr, selection } = state
  const { node } = selectedNode(state) ?? {}
  if (node?.type !== shape || !hasInside(node.attrs.shape)) return makeRoom(state)
  const pos = selection.from
  if (node.childCount === 0) {
    tr.insert(pos + 1, paragraph.create({ align: 'center' })).setNodeAttribute(pos, 'verticalAlign', 'middle')
  }
  return tr.setSelection(cursorAt(tr.doc, pos + tr.doc.nodeAt(pos)!.nodeSize - 1, -1))
}

/** Shapes that have an inside, which can have text. */
export function hasInside(kind: ShapeKind): boolean {
  return kind !== 'line' && kind !== 'arrow'
}

const removeSelected: Command = (state, dispatch) => {
  if (state.selection.empty) return false
  dispatch?.(deleteSelected(state).scrollIntoView())
  return true
}

/** Like in Word, Backspace removes a table if all of it is selected. Delete only clears it. */
const removeSelectedTable: Command = (state, dispatch) => {
  const { selection } = state
  return selection instanceof CellSelection && selection.isRowSelection() && selection.isColSelection()
    ? removeTable(state, dispatch)
    : false
}

/** Removes the table around the cursor. Without anything else in it, a text block on a page of a PDF goes too. */
export const removeTable: Command = (state, dispatch) => {
  const { $head } = state.selection
  const depth = Array.from({ length: $head.depth }, (_, i) => $head.depth - i).find((depth) => $head.node(depth).type === table)
  if (depth === undefined) return false
  const isAll = $head.node(depth - 1).type === pdf_frame && $head.node(depth - 1).childCount === 1
  const [start, end] = withSections(state.doc, $head.before(isAll ? depth - 1 : depth), $head.after(isAll ? depth - 1 : depth))
  const tr = state.tr.delete(start, end)
  dispatch?.(tr.setSelection(cursorAt(tr.doc, start)).scrollIntoView())
  return true
}

/** Changes whether the paragraph with the cursor is an entry of a list, and how. */
function setList({ tr, selection: { $from } }: EditorState, list: ListItem | null): Transaction {
  const { parent } = $from
  return tr.setNodeMarkup($from.before(), null, { ...parent.attrs, ...withList(parent, list) }).scrollIntoView()
}

/** At the start of a paragraph, Backspace first takes away its number or bullet, and then its indent. */
const simplifyParagraph: Command = (state, dispatch, view) => {
  const { $cursor } = state.selection as TextSelection
  if (!$cursor || $cursor.parentOffset > 0) return false
  const { list, indent } = formatOf($cursor.parent, settingsOf(state).styles)
  if (list) {
    const { type, level = 0 } = list
    dispatch?.(setList(state, type === 'plain' ? null : { type: 'plain', level }))
    return true
  }
  // In a PDF, an indent only says where the text was.
  if (frameAround($cursor)) return false
  if (indent.firstLine > 0) return setFormat({ indent: { firstLine: 0 } })(state, dispatch, view)
  return indent.start > 0 && changeIndent(-1)(state, dispatch, view)
}

/** Backspace at the start of a paragraph, or Delete at its end. */
function joinWith(direction: -1 | 1): Command {
  return (state, dispatch) => {
    const { $cursor } = state.selection as TextSelection
    const atEdge = direction < 0 ? $cursor?.parentOffset === 0 : $cursor?.parentOffset === $cursor?.parent.content.size
    if (!$cursor || !atEdge) return false
    const container = $cursor.node(-1)
    const here = $cursor.index(-1)
    // Objects with text around them don't count. They go along with the paragraph.
    let there = here + direction
    while (isFloatingAt(container, there)) there += direction
    const isEmpty = $cursor.parent.content.size === 0
    if (!dispatch) return true
    const { tr } = state
    if (isEmpty && isSection(container) && container.childCount === 1) {
      // Without anything in it, nothing repeats any more.
      dispatch(tr.replaceWith($cursor.before(-1), $cursor.after(-1), $cursor.parent).setSelection(cursorAt(tr.doc, $cursor.before(-1))))
      return true
    }
    const next = blockBeside($cursor, $cursor.depth - 1, direction)
    if (!next) {
      // Without any text, a text block on a page of a PDF goes. What is below it stays where it is.
      const frame = frameAround($cursor)
      if (!isEmpty || container !== frame?.node || container.childCount > 1) return true
      tr.delete(frame.pos, frame.pos + frame.node.nodeSize)
      dispatch(tr.setSelection(cursorAt(tr.doc, frame.pos, direction)).scrollIntoView())
      return true
    }
    const { node: neighbour, pos } = next
    // There has to be a place to go on typing below a table or image.
    const isNeeded = direction < 0 && here === container.childCount - 1 && !isSection(container)
    const canGo = isEmpty && !(isNeeded && neighbour.type !== pdf_page && container.type !== pdf_frame)
    if (neighbour.type === page_break) {
      const [start, end] = withSections(tr.doc, pos, pos + neighbour.nodeSize)
      tr.delete(start, end)
    } else if (neighbour.type === paragraph && container.maybeChild(there) === neighbour) {
      join(tr, $cursor.posAtIndex(Math.min(here, there), -1), $cursor.posAtIndex(Math.max(here, there), -1))
    } else {
      // Text never leaves its section, and what repeats is never joined with what doesn't.
      if (canGo) tr.delete($cursor.before(), $cursor.after())
      const start = tr.mapping.map(pos)
      const hasText = [paragraph, table, pdf_page].includes(neighbour.type)
      if (hasText) tr.setSelection(cursorAt(tr.doc, direction < 0 ? start + neighbour.nodeSize : start, direction))
      else tr.setSelection(NodeSelection.create(tr.doc, start))
    }
    dispatch(tr.scrollIntoView())
    return true
  }
}

/** The next block in a direction that has a place of its own in the text. It can be in another section. */
function blockBeside($pos: ResolvedPos, depth: number, direction: -1 | 1): NodeAt | undefined {
  const container = $pos.node(depth)
  let index = $pos.index(depth) + direction
  while (isFloatingAt(container, index)) index += direction
  const node = container.maybeChild(index)
  if (node) return blockAtEdge({ node, pos: $pos.posAtIndex(index, depth) }, direction)
  return isSection(container) ? blockBeside($pos, depth - 1, direction) : undefined
}

/** The first block in a section if somebody comes from above, or the last one from below. */
function blockAtEdge({ node, pos }: NodeAt, direction: -1 | 1): NodeAt {
  if (!isSection(node)) return { node, pos }
  const isAbove = direction < 0
  const edge = isAbove ? node.lastChild! : node.firstChild!
  return blockAtEdge({ node: edge, pos: isAbove ? pos + node.nodeSize - 1 - edge.nodeSize : pos + 1 }, direction)
}

function isFloatingAt(container: Node, index: number): boolean {
  const node = container.maybeChild(index)
  return node !== null && isFloating(node)
}

/** Joins two paragraphs. The objects between them then belong to the result. */
function join(tr: Transaction, upper: number, lower: number): void {
  const first = tr.doc.nodeAt(upper)!
  const end = upper + first.nodeSize
  // An empty paragraph gives way to the other one and its style.
  if (first.content.size === 0) {
    tr.delete(upper, end)
    return
  }
  const { content } = tr.doc.slice(end, lower)
  if (content.size > 0) tr.delete(end, lower).insert(upper, content)
  tr.join(end + content.size)
}

export const backspace: Command[] = [removeSelectedTable, removeSelected, simplifyParagraph, joinWith(-1)]
export const deleteForward: Command[] = [removeSelected, joinWith(1)]

/** What the second half of a paragraph is that is split. */
export function nextAttrs({ attrs, content }: Node, offset: number, styles: Record<string, Style>): Attrs {
  // After a heading goes ordinary text.
  if (offset === content.size && styles[attrs.style]?.role?.startsWith('heading')) return { when: attrs.when }
  const { start: _start, ...list } = (attrs.list ?? {}) as ListItem
  return { ...attrs, list: attrs.list && list, original: secondHalf(attrs.original as Original | null) }
}

/** Splits the paragraph at the cursor. */
export function split(tr: Transaction, { styles }: Settings): void {
  const { $from } = tr.selection
  const { parent } = $from
  const marks = tr.storedMarks ?? $from.marks()
  const attrs = nextAttrs(parent, $from.parentOffset, styles)
  tr.split($from.pos, 1, [{ type: paragraph, attrs }])
  if ((attrs.style ?? 'normal') === parent.attrs.style) tr.ensureMarks(marks)
}

/** With something selected that has a place of its own, there is no line to end. Enter goes into a shape. */
const goInside: Command = (state, dispatch) => {
  if (!isObjectSelected(state)) return false
  const tr = selectedNode(state)!.node.type === shape ? makeRoomForText(state) : undefined
  if (tr) dispatch?.(tr.scrollIntoView())
  return true
}

/** Enter on an empty entry of a list ends the list, or goes on with the one around it. */
const leaveList: Command = (state, dispatch) => {
  const { $from, empty } = state.selection
  const { list } = $from.parent.attrs as { list?: ListItem }
  if (!empty || !list || $from.parent.content.size > 0) return false
  if ((list.level ?? 0) > 0) return changeIndent(-1)(state, dispatch)
  dispatch?.(setList(state, null))
  return true
}

/**
 * Enter on an empty line at the end of what repeats or has a condition goes on below it. Without such a way out, nobody
 * could write there.
 */
const leavePart: Command = (state, dispatch) => {
  const { $from, empty } = state.selection
  const [container, index] = [$from.node(-1), $from.index(-1)]
  const { when } = $from.parent.attrs
  if (!empty || !$from.parent.isTextblock || $from.parent.content.size > 0) return false
  const [above, below] = [container.maybeChild(index - 1), container.maybeChild(index + 1)]
  const isEnd = (node: Node | null) => !node || !isSame(node.attrs.when, when)
  if (when && above?.type === paragraph && isSame(above.attrs.when, when) && isEnd(below)) {
    dispatch?.(state.tr.setNodeAttribute($from.before(), 'when', null).scrollIntoView())
    return true
  }
  if (!isSection(container) || below || !above || isFloating(above)) return false
  const tr = state.tr.delete($from.before(), $from.after())
  const pos = tr.mapping.map($from.after(-1))
  dispatch?.(tr.insert(pos, $from.parent).setSelection(cursorAt(tr.doc, pos)).scrollIntoView())
  return true
}

export const splitParagraph: Command = (state, dispatch) => {
  if (goInside(state, dispatch) || leaveList(state, dispatch) || leavePart(state, dispatch)) return true
  const tr = makeRoom(state)
  if (!tr) return true
  split(tr, settingsOf(state))
  dispatch?.(tr.scrollIntoView())
  return true
}

export const insertLineBreak: Command = (state, dispatch) => {
  const tr = makeRoomForText(state)
  if (tr) dispatch?.(tr.replaceSelectionWith(line_break.create(), true).scrollIntoView())
  return true
}

export function insertText(text: string): Command {
  return (state, dispatch) => {
    const tr = makeRoomForText(state)
    if (tr) dispatch?.(tr.insertText(text).scrollIntoView())
    return true
  }
}

/** Whether tables can go where the cursor is: in the text of the page itself, or in a text block of a PDF. */
export function canHaveTable(state: EditorState): boolean {
  return !selectedPart(state) && !isInTable(state) && boxAround(state.selection.$from) === undefined
}

/** Whether the cursor is in text that runs from page to page. Page breaks can only go there. */
export function canHavePageBreak(state: EditorState): boolean {
  const { $from } = state.selection
  return canHaveTable(state) && storyAt($from) === BODY && !pdfPageAround($from)
}

/** Where a block starts, together with the objects that belong to it. */
export function startWithObjects(doc: Node, pos: number): number {
  const $pos = doc.resolve(pos)
  let index = $pos.index()
  while (isFloatingAt($pos.parent, index - 1)) index--
  return $pos.posAtIndex(index)
}

/** Starts a new page at the cursor. */
export const insertPageBreak: Command = (state, dispatch) => {
  const tr = canHavePageBreak(state) ? makeRoom(state) : undefined
  if (!tr || !dispatch) return tr !== undefined
  const $at = tr.selection.$from
  const next = $at.node(-1).maybeChild($at.index(-1) + 1)
  if ($at.parentOffset === 0) {
    const start = startWithObjects(tr.doc, $at.before())
    const above = blocksOf($at.node(1))[blockNumber(tr.doc.resolve(start)) - 1]?.node.type
    // On a page without anything else, there has to be a line for people who want to write something there later.
    const isEmpty = !above || above === page_break || above === pdf_page
    tr.insert(start, isEmpty ? [paragraph.create(), page_break.create()] : page_break.create())
  } else if ($at.parentOffset === $at.parent.content.size && next?.type === paragraph) {
    const end = $at.after()
    tr.insert(end, page_break.create()).setSelection(TextSelection.create(tr.doc, end + 2))
  } else {
    split(tr, settingsOf(state))
    tr.insert($at.pos + 1, page_break.create())
  }
  dispatch(tr.scrollIntoView())
  return true
}
