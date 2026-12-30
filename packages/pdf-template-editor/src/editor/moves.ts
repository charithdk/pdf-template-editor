import { NodeSelection, type Selection } from 'prosemirror-state'
import { CellSelection, nextCell } from 'prosemirror-tables'
import type { Editor } from './editor.js'
import type { Move } from './keys.js'
import { Step } from './layout.js'
import { BODY, cursorNear, paragraphBeside, storyNode, storyStart, toPlace, toPosition } from './places.js'
import { nudgeObject } from './objects.js'
import { pdfPages } from './pdf-pages.js'
import { findNode, textBeside } from './placing.js'
import { newLine, nodes } from './schema.js'
import { cursorAt, isWhole, settingsOf } from './select.js'
import { tableRow } from './tables.js'

/** The end of the selection that moves. */
export function headOf({ state: { doc, selection } }: Editor): Selection['$head'] {
  if (selection instanceof CellSelection) return cursorNear(doc, selection.$headCell.pos + 1)
  return selection instanceof NodeSelection ? cursorNear(doc, selection.from) : selection.$head
}

/** The end that stays while the selection becomes larger or smaller. */
export function anchorOf({ state: { selection } }: Editor): number {
  return selection instanceof CellSelection ? selection.$anchorCell.pos + 2 : selection.anchor
}

/** Moves the cursor, or the end of the selection. */
export function moveCursor(editor: Editor, move: Move, extend: boolean): void {
  const { state, story, cursor } = editor
  const { doc, selection } = state
  if (move === 'start' || move === 'end') {
    const start = storyStart(doc, story)
    const next = move === 'start' ? cursorAt(doc, start) : cursorAt(doc, start + storyNode(doc, story).content.size, -1)
    editor.select(extend ? anchorOf(editor) : next.anchor, next.anchor)
  } else if (move === 'page up' || move === 'page down') {
    movePage(editor, move === 'page up' ? -1 : 1, extend)
  } else if (move === 'paragraph up' || move === 'paragraph down') {
    moveByParagraph(editor, move === 'paragraph up' ? -1 : 1, extend)
  } else if (selection instanceof CellSelection) {
    moveCells(editor, selection, move, extend)
  } else if (selection instanceof NodeSelection) {
    moveFromObject(editor, selection, move, extend)
  } else if (!extend && !selection.empty && (move === Step.Left || move === Step.Right)) {
    // The cursor goes to that end of what was selected.
    const pos = (move === Step.Right) !== editor.caret?.rtl ? selection.to : selection.from
    editor.select(pos, pos)
  } else {
    const { page, trailing, goal } = cursor
    const next = editor.layout.step(story, page, toPlace(selection.$head, trailing), move, goal)
    if (!next) return moveBelowTable(editor, move, extend)
    const pos = toPosition(doc, story, next.place)
    const isVertical = move === Step.Up || move === Step.Down
    const at = { page: next.page, trailing: next.place.trailing }
    editor.select(extend ? selection.anchor : pos, pos, isVertical ? { ...at, goal: next.goal } : at)
  }
}

/** Goes to the start of the next paragraph, or of this one first on the way up, as Word does. */
function moveByParagraph(editor: Editor, direction: 1 | -1, extend: boolean): void {
  const $head = headOf(editor)
  // On a page of a PDF without any text, the page itself is selected.
  if (!$head.parent.isTextblock) return moveCursor(editor, direction > 0 ? Step.Down : Step.Up, extend)
  const isInside = direction < 0 && $head.parentOffset > 0
  const beside = isInside ? undefined : paragraphBeside($head, direction)
  const next = beside ?? (direction > 0 ? $head.end() : $head.start())
  editor.select(extend ? anchorOf(editor) : next, next)
}

const isBack = (step: Step) => [Step.Left, Step.WordLeft, Step.Up, Step.LineStart].includes(step)

function moveCells(editor: Editor, selection: CellSelection, step: Step, extend: boolean): void {
  if (extend) {
    const axis = step === Step.Up || step === Step.Down ? 'vert' : 'horiz'
    const $next = nextCell(selection.$headCell, axis, isBack(step) ? -1 : 1)
    if ($next) editor.select(anchorOf(editor), $next.pos + 2)
    return
  }
  const { ranges } = selection
  const { doc } = editor.state
  const { head } = isBack(step) ? cursorAt(doc, ranges[0]!.$from.pos) : cursorAt(doc, ranges.at(-1)!.$to.pos, -1)
  editor.select(head, head)
}

/** Points per key press, and with Shift. */
const [NUDGE, LARGE_NUDGE] = [1, 10]

const directions: Partial<Record<Step, [x: number, y: number]>> = {
  [Step.Left]: [-1, 0],
  [Step.Right]: [1, 0],
  [Step.Up]: [0, -1],
  [Step.Down]: [0, 1],
}

/** Arrows move objects that text flows around. From all others the cursor goes on into the text. */
function moveFromObject(editor: Editor, { node, from, to }: NodeSelection, step: Step, shift: boolean): void {
  const { state } = editor
  const [x, y] = directions[step] ?? [0, 0]
  const distance = shift ? LARGE_NUDGE : NUDGE
  const nudge = nudgeObject(x * distance, y * distance)
  if (step in directions && nudge(state)) {
    // Holding the key down is one change.
    editor.run(nudge, true)
    return editor.sayPosition()
  }
  const beside = textBeside(editor)
  if (beside !== undefined && !node.isInline) return editor.select(beside, beside)
  // Where the next text is, or the next page of a PDF without any.
  const { anchor: next } = isBack(step) ? cursorAt(state.doc, from, -1) : cursorAt(state.doc, to)
  const anchor = isBack(step) ? to : from
  editor.select(shift ? anchor : next, next)
  // One that is part of a line is like a letter there.
  if (node.isInline && step !== Step.Left && step !== Step.Right) moveCursor(editor, step, shift)
}

/**
 * Selects the next image, code, shape or field, or the one before. On pages of PDFs, lines and pictures count, too. After
 * the last one, it goes on with the first one.
 */
export function selectNext(editor: Editor, direction: 1 | -1): void {
  const { story, state } = editor
  const { doc, selection } = state
  const start = storyStart(doc, story)
  const found: number[] = []
  storyNode(doc, story).descendants((node, offset) => {
    // Where there's text on a page of a PDF, nobody needs to select all of it.
    const hasText = node.type === nodes.pdf_page && node.children.some(({ type }) => type === nodes.pdf_frame)
    if (isWhole(node) && !hasText) found.push(start + offset)
  })
  if (direction < 0) found.reverse()
  const from = selection instanceof NodeSelection ? selection.from + 1 : selection.from
  const next = found.find((pos) => (direction > 0 ? pos >= from : pos < selection.from)) ?? found[0]
  if (next === undefined) return editor.notify('There are no images, codes, shapes or fields here.')
  editor.selectObject(next, { page: findNode(editor, next)?.page })
  // Lines and pictures of PDFs have nothing else that one could know them by.
  if (doc.nodeAt(next)!.type === nodes.pdf_shape) editor.sayPosition()
}

/** Below a table at the end of a header or footer there is no line to go to, so this adds one. */
function moveBelowTable(editor: Editor, step: Step, extend: boolean): void {
  const { story, state } = editor
  const row = tableRow(state.selection.$head)
  if (step !== Step.Down || extend || !row) return
  const end = row.tablePos + row.table.nodeSize
  if (state.doc.resolve(end).nodeAfter) return
  editor.run((state, dispatch) => {
    const tr = state.tr.insert(end, story === BODY ? nodes.paragraph.create() : newLine(settingsOf(state)))
    dispatch?.(tr.setSelection(cursorAt(tr.doc, end + 1)).scrollIntoView())
    return true
  })
}

function movePage(editor: Editor, direction: -1 | 1, extend: boolean): void {
  const { caret, story, state, layout, pages, cursor, scroller } = editor
  if (story !== BODY) return
  const { doc, selection } = state
  const distance = direction * scroller.clientHeight * 0.9
  const goal = cursor.goal ?? caret?.x
  const { left, top } = caret ? pages.onScreen({ ...caret, x: goal! }) : middleOf(scroller)
  let { page, x, y } = pages.pointAt(left, top + distance)
  // Without any text on a page of a PDF, the page itself is selected.
  const { pdf } = layout.page(page)
  if (pdf && !extend && !layout.hit(BODY, page, x, y)) {
    scroller.scrollTop += distance
    return editor.selectObject(pdfPages(doc).get(pdf.block)!.pos)
  }
  const beside = caret ? toPlace(selection.$head).paragraph : undefined
  const start = direction < 0 && !caret ? selection.from : selection.head
  const isFurther = (pos: number) => (pos - start) * direction > 0
  let place = layout.hit(BODY, page, x, y, beside)?.place
  // On a page with little text the nearest line may be the current one. Then go on to the next page.
  while (!place || !isFurther(toPosition(doc, BODY, place))) {
    page += direction
    if (page < 0 || page >= layout.pageCount) return
    const { top, bottom } = layout.page(page)
    place = layout.hit(BODY, page, x, direction > 0 ? top : bottom, beside)?.place
  }
  const pos = toPosition(doc, BODY, place)
  scroller.scrollTop += distance
  editor.select(extend ? anchorOf(editor) : pos, pos, { trailing: place.trailing, ...(goal !== undefined && { goal }) })
}

function middleOf(element: Element): { left: number; top: number } {
  const { left, top, width, height } = element.getBoundingClientRect()
  return { left: left + width / 2, top: top + height / 2 }
}
