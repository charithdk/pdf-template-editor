import type { Node } from 'prosemirror-model'
import { NodeSelection, TextSelection, type Command, type EditorState } from 'prosemirror-state'
import { CellSelection } from 'prosemirror-tables'
import type { Comparison, Condition, Input, InputType } from '../types.js'
import { canBeUsed, comparisons, findInput, listsAround, listsFor, setWhen, testsOf, whenOf } from './inputs.js'
import { isObject, type NodeAt } from './places.js'
import { isSame, marks, nodes } from './schema.js'
import { settingsOf } from './select.js'
import { selectedRows } from './tables.js'

const { pdf_page, shape, section, table, table_row } = nodes

// Showing parts of the document only sometimes

/** What a condition can be for, from a few letters to a whole page. */
export type TargetKind = 'text' | 'object' | 'blocks' | 'rows' | 'table' | 'page' | 'section'

export interface Target {
  kind: TargetKind
  /** How many of them there are, such as rows. */
  count: number
  /** The list that a section repeats for. */
  list?: string
  /** The condition that it has now. Without it, several of them have different ones. */
  when?: Condition | null
  /** The lists whose fields the condition can check. */
  lists: string[]
}

/** The same with the parts of the document that get the condition. */
interface Place extends Target {
  parts: NodeAt[]
}

const kinds = new Map<Node['type'], TargetKind>([[table, 'table'], [shape, 'object'], [pdf_page, 'page'], [section, 'section']])

/** Everything around the cursor that can have a condition, from the inside out. */
function placesFor(state: EditorState): Place[] {
  const { doc, selection } = state
  const { $from, $to } = selection
  const { inputs } = settingsOf(state)
  const places: Place[] = []
  const add = (kind: TargetKind, parts: NodeAt[]) => {
    const [first] = parts
    if (!first) return
    const { repeat } = first.node.attrs
    const [when, ...others] = parts.map(({ node }) => whenOf(node))
    const lists = parts.map(({ node, pos }) => {
      // Of what repeats itself, each entry can be there or not.
      const own = node.attrs.repeat ? listsFor(inputs, node.attrs.repeat) : []
      return [...listsAround(doc.resolve(pos), inputs), ...own]
    })
    places.push({
      kind,
      count: parts.length,
      ...(kind === 'section' && { list: repeat }),
      ...(others.every((other) => isSame(other, when)) && { when: when! }),
      lists: [...new Set(lists[0])].filter((list) => lists.every((lists) => lists.includes(list))),
      parts,
    })
  }
  const selected = selection instanceof NodeSelection ? selection.node : undefined
  add(selected ? 'object' : 'text', piecesOf(state))
  const blocks = selection instanceof CellSelection ? undefined : $from.blockRange($to)
  if (blocks) {
    const { parent, startIndex, endIndex, depth } = blocks
    const found = parent.children.slice(startIndex, endIndex).map((node, i) => ({ node, pos: $from.posAtIndex(startIndex + i, depth) }))
    const isBlock = found.every(({ node }) => node.attrs.when !== undefined && node.type !== table_row)
    const isObject = selected !== undefined && !selected.isInline
    if (isBlock) add(selected?.type === pdf_page ? 'page' : isObject ? 'object' : 'blocks', found)
  }
  for (let depth = blocks?.depth ?? $from.depth; depth > 1; depth--) {
    const [node, pos] = [$from.node(depth), $from.before(depth)]
    if (node.type === table_row) add('rows', selectedRows(state))
    const kind = kinds.get(node.type)
    if (kind) add(kind, [{ node, pos }])
  }
  return places
}

/**
 * The pieces of text that are selected, or the one around the cursor if it has a condition. Whole paragraphs only count as
 * text if something in them has one.
 */
function piecesOf({ doc, selection }: EditorState): NodeAt[] {
  const { $from, $to, from, to, empty } = selection
  if (!(selection instanceof TextSelection) && !(selection instanceof NodeSelection && selection.node.isInline)) return []
  const pieces: NodeAt[] = []
  if (empty) {
    const { parent } = $from
    const beside = [$from.nodeBefore, $from.nodeAfter].map((node) => node && marks.when.isInSet(node.marks))
    const mark = beside.find(Boolean)
    if (!mark) return []
    const isPart = (index: number) => parent.maybeChild(index)?.marks.some((other) => other.eq(mark)) ?? false
    let index = isPart($from.index()) ? $from.index() : $from.index() - 1
    while (isPart(index - 1)) index--
    for (; isPart(index); index++) pieces.push({ node: parent.child(index), pos: $from.posAtIndex(index) })
    return pieces
  }
  doc.nodesBetween(from, to, (node, pos) => {
    if (!node.isInline) return
    const [start, end] = [Math.max(from, pos), Math.min(to, pos + node.nodeSize)]
    pieces.push({ node: node.isText ? node.cut(start - pos, end - pos) : node, pos: start })
  })
  const isWhole = $from.parentOffset === 0 && $to.parentOffset === $to.parent.content.size && selection instanceof TextSelection
  return isWhole && pieces.every(({ node }) => whenOf(node) === null) ? [] : pieces
}

/** What a condition can be set for, and which of these people most likely mean. */
export function conditionTargets(state: EditorState): { targets: Target[]; likely: number } {
  const targets = placesFor(state).map(({ parts: _parts, ...target }) => target)
  if (!state.selection.empty && targets[0]?.kind === 'text') return { targets, likely: 0 }
  const conditional = targets.findIndex(({ when }) => when !== null)
  const rows = targets.findIndex(({ kind }) => kind === 'rows')
  return { targets, likely: Math.max(0, conditional < 0 ? rows : conditional) }
}

/** The number of the target that something with a condition is, once the cursor is there. */
export function conditionTargetOf(state: EditorState, { node }: NodeAt): number | undefined {
  const { type, isInline, attrs } = node
  const kind = isInline ? 'text' : type === table_row ? 'rows' : (kinds.get(type) ?? (isObject(node) ? 'object' : 'blocks'))
  const index = placesFor(state).findIndex((place) => place.kind === kind && (kind !== 'section' || place.list === attrs.repeat))
  return index < 0 ? undefined : index
}

/** Shows something only if a condition is met, or always. `target` is its number among those of `conditionTargets`. */
export function setCondition(target: number, when: Condition | null): Command {
  return (state, dispatch) => {
    const place = placesFor(state)[target]
    const { inputs } = settingsOf(state)
    const isPossible = testsOf(when).every((test) => {
      const { input, lists } = findInput(inputs, test.input) ?? {}
      return input && lists!.every((list) => place?.lists.includes(list)) && canBeUsed(test, input.type)
    })
    if (!place || !isPossible) return false
    const { tr } = state
    for (const { node, pos } of place.parts) setWhen(tr, node, pos, when)
    dispatch?.(tr)
    return true
  }
}

/** The comparisons that there are for inputs of a type. */
export function comparisonsFor(type: InputType): Comparison[] {
  return (Object.keys(comparisons) as Comparison[]).filter((is) => comparisons[is].includes(type))
}

// In words

const usualWords: Record<Comparison, string> = {
  given: 'is there',
  missing: 'is missing',
  yes: 'is yes',
  no: 'is no',
  'equal-to': 'is',
  'not-equal-to': 'is not',
  'more-than': 'is more than',
  'less-than': 'is less than',
  'at-least': 'is at least',
  'at-most': 'is at most',
}

const otherWords: { [type in InputType]?: { [is in Comparison]?: string } } = {
  list: { given: 'has entries', missing: 'is empty' },
  date: { 'more-than': 'is after', 'less-than': 'is before', 'at-least': 'is on or after', 'at-most': 'is on or before' },
}

/** What a comparison is called for an input of a type. */
export function wordsFor(is: Comparison, type: InputType): string {
  return otherWords[type]?.[is] ?? usualWords[is]
}

/**
 * A condition as people would say it, such as `total is more than 100 and paid is yes`. The fields of `list` are only
 * called by their own names.
 */
export function describeCondition(when: Condition, inputs: Input[], list?: string): string {
  const tests = testsOf(when).map(({ input, is, value }) => {
    const type = findInput(inputs, input)?.input.type ?? 'text'
    const wanted = value === undefined ? '' : type === 'text' ? ` “${value}”` : ` ${value}`
    const name = list !== undefined && input.startsWith(`${list}.`) ? input.slice(list.length + 1) : input
    return `${name} ${wordsFor(is, type)}${wanted}`
  })
  return tests.join('all' in when ? ' and ' : ' or ')
}
