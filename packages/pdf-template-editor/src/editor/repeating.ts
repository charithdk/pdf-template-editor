import type { Node } from 'prosemirror-model'
import type { Command, EditorState, Transaction } from 'prosemirror-state'
import { allLists, entriesAt, listsAround, sampleOf } from './inputs.js'
import { blockDepth, isFloating, isObject, isSection, sectionsAround, type NodeAt } from './places.js'
import { nodes } from './schema.js'
import { settingsOf } from './select.js'
import { listsMissing, partsOfSection, putTogether, takeApart } from './strays.js'
import { canRepeat, selectedRows } from './tables.js'
import { startWithObjects } from './typing.js'

const { pdf_page, section, table } = nodes

// Parts of the document that appear once for each entry of a list

/** What can repeat: rows of a table, whole blocks, such as a page of a PDF, or a section, which already does. */
export type RepeatKind = 'rows' | 'blocks' | 'table' | 'object' | 'page' | 'section'

export interface RepeatTarget {
  kind: RepeatKind
  /** How many rows or blocks there are. */
  count: number
  /** The list that it repeats for now. Without it, several rows have different ones. */
  repeat?: string | null
  /** The lists that it could repeat for: all that don't already repeat what is around it. */
  lists: string[]
  /** Whether each entry starts on a new page. Only sections can do that. */
  newPage?: boolean
}

/** The same with what is needed to change it. */
interface Place extends RepeatTarget {
  pos: number
  /** What there would be if it repeated for another list. */
  next: (repeat: string | null) => readonly Node[]
  set: (tr: Transaction, repeat: string | null) => void
}

/** Everything around the cursor that can repeat, from the inside out. */
function placesFor(state: EditorState): Place[] {
  const { doc, selection } = state
  const { inputs } = settingsOf(state)
  const places: Place[] = []
  const add = (place: Omit<Place, 'lists'>) => {
    const around = listsAround(doc.resolve(place.pos), inputs)
    places.push({ ...place, lists: allLists(inputs).filter((list) => !around.includes(list)) })
  }
  if (canRepeat(state)) {
    const rows = selectedRows(state)
    const { repeat } = rows[0]!.node.attrs
    add({
      kind: 'rows',
      count: rows.length,
      ...(rows.every(({ node }) => node.attrs.repeat === repeat) && { repeat }),
      pos: rows[0]!.pos,
      next: (repeat) => rows.map(({ node }) => node.type.create({ ...node.attrs, repeat }, node.content)),
      set: (tr, repeat) => rows.forEach(({ pos }) => tr.setNodeAttribute(pos, 'repeat', repeat)),
    })
  }
  const { start, end } = selectedBlocks(state)
  const blocks = doc.slice(start, end).content.content
  // Objects beside the text go along with it.
  const main = blocks.filter((block) => !isFloating(block))
  add({
    kind: kindOf(main.length > 0 ? main : blocks),
    count: main.length || blocks.length,
    repeat: null,
    pos: start,
    next: (repeat) => (repeat === null ? blocks : [section.create({ repeat }, blocks)]),
    set: (tr, repeat) => repeat !== null && putTogether(tr, start, end, repeat),
  })
  for (const { node, pos } of sectionsAround(selection.$from).reverse()) {
    const { repeat, newPage } = node.attrs
    add({
      kind: 'section',
      count: node.childCount,
      repeat,
      newPage,
      pos,
      next: (repeat) => (repeat === null ? partsOfSection(node) : [section.create({ ...node.attrs, repeat }, node.content)]),
      set: (tr, repeat) => (repeat === null ? takeApart(tr, pos, node.attrs.when) : tr.setNodeAttribute(pos, 'repeat', repeat)),
    })
  }
  return places.filter(({ lists }) => lists.length > 0)
}

function kindOf([block, ...others]: readonly Node[]): RepeatKind {
  if (!block || others.length > 0) return 'blocks'
  return block.type === table ? 'table' : block.type === pdf_page ? 'page' : isObject(block) ? 'object' : 'blocks'
}

/** The whole blocks that something is selected in, from the first one's objects on. */
function selectedBlocks({ doc, selection: { $from, $to } }: EditorState): { start: number; end: number } {
  // Around both ends, there's a story or a section, unless they are in the same block.
  const depth = Math.min(blockDepth($from), $from.sharedDepth($to.pos) + 1)
  const start = $from.depth < depth ? $from.pos : $from.before(depth)
  return { start: startWithObjects(doc, start), end: $to.depth < depth ? $to.pos : $to.after(depth) }
}

/** What can repeat at the cursor, and which of these people most likely mean. Without any lists, there's nothing. */
export function repeatTargets(state: EditorState): { targets: RepeatTarget[]; likely: number } {
  const targets = placesFor(state).map(({ pos: _pos, next: _next, set: _set, ...target }) => target)
  const section = targets.findIndex(({ kind }) => kind === 'section')
  // With several blocks in it selected, it's rather those that should repeat.
  const isLikely = section > 0 && targets[0]!.kind !== 'rows' && targets[section - 1]!.count === 1
  return { targets, likely: isLikely ? section : 0 }
}

/** Which of the targets a section or table row is that the cursor is in. */
export function repeatTargetOf(state: EditorState, { node }: NodeAt): number | undefined {
  const kind = isSection(node) ? 'section' : 'rows'
  const index = placesFor(state).findIndex((place) => place.kind === kind && place.repeat === node.attrs.repeat)
  return index < 0 ? undefined : index
}

/**
 * The lists that keep something from repeating for another one, or for none: those whose fields it uses, and that wouldn't
 * repeat around these any more. If it's the wanted one itself, something inside already repeats for it.
 */
export function repeatNeeds(state: EditorState, target: number, repeat: string | null): string[] {
  const { inputs } = settingsOf(state)
  const place = placesFor(state)[target]
  return place ? listsMissing(place.next(repeat), inputs, listsAround(state.doc.resolve(place.pos), inputs)) : []
}

/** Makes something appear once for each entry of a list, or only once. `target` is its number in `repeatTargets`. */
export function setRepeat(target: number, repeat: string | null): Command {
  return (state, dispatch) => {
    const place = placesFor(state)[target]
    const isPossible = place && (repeat === null || place.lists.includes(repeat))
    if (!isPossible || repeatNeeds(state, target, repeat).length > 0) return false
    const { tr } = state
    place.set(tr, repeat)
    dispatch?.(tr.scrollIntoView())
    return true
  }
}

/** Starts each entry of a section on a new page, or lets them follow each other. */
export function setNewPage(target: number, newPage: boolean): Command {
  return (state, dispatch) => {
    const { kind, pos } = placesFor(state)[target] ?? {}
    if (kind !== 'section') return false
    dispatch?.(state.tr.setNodeAttribute(pos!, 'newPage', newPage))
    return true
  }
}

/** How many entries a list has in the sample data. The pages show the first one. */
export function countEntries(state: EditorState, list: string): number {
  return entriesAt({ list: sampleOf(settingsOf(state), list) }, 'list').length
}
