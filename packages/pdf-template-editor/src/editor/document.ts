import type { Command, Transaction } from 'prosemirror-state'
import type { PageSetup } from '../types.js'
import { BODY, FIRST_HEADER, FOOTER, hasFirstPage, HEADER, storyAt, storyNode, storyStart, type Story } from './places.js'
import { schema } from './schema.js'
import { cursorAt } from './select.js'
import { changeSettings } from './styles.js'
import { needLine } from './typing.js'

/** The least room for text between the margins, in points. The engine refuses anything smaller. */
const LEAST_ROOM = 36

export interface Paper {
  name: string
  /** In points, upright. */
  width: number
  height: number
}

export const papers: Paper[] = [
  { name: 'A4', width: 595.28, height: 841.89 },
  { name: 'Letter', width: 612, height: 792 },
  { name: 'Legal', width: 612, height: 1008 },
  { name: 'A3', width: 841.89, height: 1190.55 },
  { name: 'A5', width: 419.53, height: 595.28 },
  { name: 'A6', width: 297.64, height: 419.53 },
]

/** The usual paper with this size, in either direction. */
export function paperOf({ width, height }: PageSetup): Paper | undefined {
  const [short, long] = [Math.min(width, height), Math.max(width, height)]
  return papers.find((paper) => Math.abs(paper.width - short) < 0.5 && Math.abs(paper.height - long) < 0.5)
}

export function isLandscape({ width, height }: PageSetup): boolean {
  return width > height
}

/** Why pages can't be like this, or undefined if they can. */
export function pageProblem({ width, height, margins }: PageSetup): string | undefined {
  const isTooNarrow = width - margins.left - margins.right < LEAST_ROOM
  const isTooLow = height - margins.top - margins.bottom < LEAST_ROOM
  return isTooNarrow || isTooLow ? 'That leaves no room for text.' : undefined
}

export const setPage = (change: Partial<PageSetup>): Command =>
  changeSettings(({ page }) => ({ page: { ...page, ...change } }))

/** Turns the pages. As in Word, the margins turn along with the text. */
export const turnPage: Command = (state, dispatch) =>
  changeSettings(({ page }) => {
    const { top, right, bottom, left } = page.margins
    const margins = isLandscape(page)
      ? { top: right, right: bottom, bottom: left, left: top }
      : { top: left, right: top, bottom: right, left: bottom }
    return { page: { ...page, width: page.height, height: page.width, margins } }
  })(state, dispatch)

/** Gives the first page a header and footer of its own, which are empty or have the same as those of the other pages. */
export function addFirstPage(tr: Transaction, hasSame: boolean = false): void {
  const { doc } = tr
  if (hasFirstPage(doc)) return
  const content = (story: Story) => (hasSame ? storyNode(doc, story).content : undefined)
  const added = [schema.node('first_header', null, content(HEADER)), schema.node('first_footer', null, content(FOOTER))]
  tr.insert(doc.content.size, added)
}

/** Gives the first page the header and footer of the other pages again. */
export function dropFirstPage(tr: Transaction): void {
  const { doc, selection } = tr
  const start = storyStart(doc, FIRST_HEADER) - 1
  if (selection.head > start) tr.setSelection(cursorAt(doc, storyStart(doc, BODY)))
  tr.delete(start, doc.content.size)
}

/** Gives the first page a header and footer of its own, or the same ones as the other pages. */
export function setFirstPage(isDifferent: boolean): Command {
  return (state, dispatch) => {
    const { doc, tr } = state
    if (hasFirstPage(doc) === isDifferent) return false
    if (isDifferent) addFirstPage(tr)
    else dropFirstPage(tr)
    dispatch?.(tr)
    return true
  }
}

/** Takes everything out of a header or footer. If the cursor is there, it stays, in an empty line. */
export function clearStory(story: Story): Command {
  return (state, dispatch) => {
    const { tr, doc, selection } = state
    const { size } = storyNode(doc, story).content
    if (size === 0) return false
    const start = storyStart(doc, story)
    tr.delete(start, start + size)
    if (storyAt(selection.$head) === story) {
      needLine(tr, story)
      tr.setSelection(cursorAt(tr.doc, start))
    }
    dispatch?.(tr)
    return true
  }
}

/** Whether the cursor is in a header or footer. */
export function isInFurniture(state: Parameters<Command>[0]): boolean {
  return storyAt(state.selection.$head) !== BODY
}
