import type { Node } from 'prosemirror-model'
import type { Command, Transaction } from 'prosemirror-state'
import type { PageNumbering, PageSetup } from '../types.js'
import {
  BODY,
  EVEN_FOOTER,
  EVEN_HEADER,
  FIRST_FOOTER,
  FIRST_HEADER,
  FOOTER,
  hasEvenPages,
  hasStory,
  HEADER,
  storyAt,
  storyNode,
  storyStart,
  storyTypes,
  type Story,
} from './places.js'
import { isUnused, newLine, schema } from './schema.js'
import { cursorAt, settingsOf } from './select.js'
import { changeSettings } from './styles.js'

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

/** Says how the pages are counted. Letters and Roman numerals have no 0. */
export const setNumbering = (change: PageNumbering): Command =>
  changeSettings(({ pageNumbers }) => {
    const { format, start } = { ...pageNumbers, ...change }
    return { pageNumbers: { format, start: format === '1' ? start : Math.max(1, start) } }
  })

/** Pages that can have a header and footer of their own: the first one, and those with an even number. */
export type OwnPages = 'firstPage' | 'evenPages'

type Pair = readonly [header: Story, footer: Story]

export const ownStories: Record<OwnPages, Pair> = {
  firstPage: [FIRST_HEADER, FIRST_FOOTER],
  evenPages: [EVEN_HEADER, EVEN_FOOTER],
}

/** The header and footer of pages that have none of their own. The number of the first page can be even, too. */
export function usualStories(doc: Node, pages: OwnPages): Pair {
  const isEven = pages === 'firstPage' && hasEvenPages(doc) && doc.attrs.settings.pageNumbers.start % 2 === 0
  return isEven ? ownStories.evenPages : [HEADER, FOOTER]
}

const storyEnd = (doc: Node, story: Story): number => storyStart(doc, story) + storyNode(doc, story).content.size

/** Gives some pages a header and footer of their own, which nobody has used yet or which have the same as before. */
export function addOwn(tr: Transaction, pages: OwnPages, hasSame: boolean = false): void {
  const { doc } = tr
  if (hasStory(doc, ownStories[pages][0])) return
  const before = usualStories(doc, pages)
  const added = ownStories[pages].map((story, i) => {
    return schema.node(storyTypes[story], null, hasSame ? storyNode(doc, before[i]!).content : newLine(settingsOf(tr)))
  })
  tr.insert(pages === 'firstPage' ? storyEnd(doc, FOOTER) + 1 : doc.content.size, added)
}

/** Gives some pages the usual header and footer again. */
export function dropOwn(tr: Transaction, pages: OwnPages): void {
  const { doc, selection } = tr
  const [header, footer] = ownStories[pages]
  const [start, end] = [storyStart(doc, header) - 1, storyEnd(doc, footer) + 1]
  if (selection.head > start && selection.head < end) tr.setSelection(cursorAt(doc, storyStart(doc, BODY)))
  tr.delete(start, end)
}

/** Gives some pages a header and footer of their own, or the usual ones. */
export function setDifferent(pages: OwnPages, isDifferent: boolean): Command {
  return (state, dispatch) => {
    const { doc, tr } = state
    if (hasStory(doc, ownStories[pages][0]) === isDifferent) return false
    if (isDifferent) addOwn(tr, pages)
    else dropOwn(tr, pages)
    dispatch?.(tr)
    return true
  }
}

/** Takes everything out of a header or footer. If the cursor is there, it stays. */
export function clearStory(story: Story): Command {
  return (state, dispatch) => {
    const { tr, doc, selection } = state
    const [node, settings] = [storyNode(doc, story), settingsOf(state)]
    if (isUnused(node, settings)) return false
    const start = storyStart(doc, story)
    tr.replaceWith(start, start + node.content.size, newLine(settings))
    if (storyAt(selection.$head) === story) tr.setSelection(cursorAt(tr.doc, start))
    dispatch?.(tr)
    return true
  }
}

/** Whether the cursor is in a header or footer. */
export function isInFurniture(state: Parameters<Command>[0]): boolean {
  return storyAt(state.selection.$head) !== BODY
}
