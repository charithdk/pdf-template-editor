import { Fragment, type Mark, type Node, type ResolvedPos } from 'prosemirror-model'
import { TextSelection, type Command, type EditorState, type Transaction } from 'prosemirror-state'
import type { Align } from '../types.js'
import { attrsFor, changeIndent, formatOf, INDENT, setFormat, type Styles } from './paragraphs.js'
import type { Span } from './paths.js'
import { blockDepth, blocksOf, BODY, paragraphBeside, storyAt, storyNode, storyStart, type Story } from './places.js'
import { looksOf, marks, nodes, schema } from './schema.js'
import { settingsOf } from './select.js'
import { insertText } from './typing.js'

/**
 * Where text can be on a line of a header or footer: at its start, in its middle and at its end. As in Word, tabs lead from
 * one to the next. Without any tab, the alignment of the paragraph says where the text is.
 */
export type Slot = 0 | 1 | 2

/** What puts the text of a line there without tabs. */
export const alignments: Align[] = ['start', 'center', 'end']

export const slotFor = (align: Align): Slot => (align === 'center' ? 1 : align === 'end' ? 2 : 0)

/** A line of a header or footer as people write it, from one line break to the next. */
export interface SlotLine {
  /** Where it is in the document. */
  from: number
  to: number
  /** Every letter has its place in the document, and everything else counts as one. */
  text: string
  hasTabs: boolean
  /** Where the text would be without tabs. */
  home: Slot
  /** What is in each slot, as far as tabs lead there. Without tabs, that's only the text at home. */
  slots: (Span | undefined)[]
}

/** The lines of a paragraph that starts at a position. In lists, and where lines have an exact height, there are no slots. */
function linesOf(paragraph: Node, start: number, styles: Styles): SlotLine[] {
  const { align, list, lineSpacing } = formatOf(paragraph, styles)
  if (list || lineSpacing === undefined) return []
  const home = slotFor(align)
  const leaf = ({ type }: Node) => (type === nodes.line_break ? '\n' : '\ufffc')
  let next = start
  return paragraph.textBetween(0, paragraph.content.size, undefined, leaf).split('\n').map((text) => {
    const [from, to] = [next, next + text.length]
    next = to + 1
    // Further tabs only make a gap.
    const tabs = [...text.matchAll(/\t/g)].slice(0, 2).map(({ index }) => from + index)
    const slots: (Span | undefined)[] = [...tabs, to].map((end, i) => ({ from: i > 0 ? tabs[i - 1]! + 1 : from, to: end }))
    const hasTabs = tabs.length > 0
    return { from, to, text, hasTabs, home, slots: hasTabs ? slots : [...Array<undefined>(home).fill(undefined), ...slots] }
  })
}

/** The line around a position, if it has slots. In the text of the page, tables and text boxes there are none. */
export function slotLine($pos: ResolvedPos): SlotLine | undefined {
  const { parent, depth, doc, pos } = $pos
  if (!parent.isTextblock || storyAt($pos) === BODY || depth !== blockDepth($pos)) return undefined
  return linesOf(parent, $pos.start(), settingsOf({ doc }).styles).find(({ to }) => pos <= to)
}

/** All lines of a header or footer that have slots. */
export function slotLines(doc: Node, story: Story): SlotLine[] {
  const [start, { styles }] = [storyStart(doc, story), settingsOf({ doc })]
  return blocksOf(storyNode(doc, story)).flatMap(({ node, pos }) => {
    return node.isTextblock ? linesOf(node, start + pos + 1, styles) : []
  })
}

/** The slot of a line that a position is in. */
export function slotAt({ slots }: SlotLine, pos: number): Slot {
  return slots.findIndex((slot) => slot !== undefined && pos >= slot.from && pos <= slot.to) as Slot
}

/** The line that is selected or has the cursor, and the slot. If several texts of a line are selected, there's no slot. */
function selectedSlot({ selection }: EditorState): { line: SlotLine; slot: Slot | undefined } | undefined {
  const { $from, $to, empty } = selection
  const line = $from.sameParent($to) ? slotLine($from) : undefined
  if (!line || $to.pos > line.to) return undefined
  const selected = line.slots.flatMap((slot, i) => (slot && slot.from < $to.pos && slot.to > $from.pos ? [i as Slot] : []))
  if (empty || selected.length === 0) return { line, slot: slotAt(line, $from.pos) }
  return { line, slot: selected.length === 1 ? selected[0] : undefined }
}

/** Where the selected text is on its line if tabs lead there. If it's at several places, that's `mixed`. */
export function alignFromTabs(state: EditorState): Align | 'mixed' | undefined {
  const { line, slot } = selectedSlot(state) ?? {}
  if (!line?.hasTabs) return undefined
  return slot === undefined ? 'mixed' : alignments[slot]
}

// Adding tabs and taking them away

/** The look of a tab in a header. Nobody wants a line under the gap that it makes. */
function lookOfTab(tr: Transaction, pos: number): readonly Mark[] {
  const visible = [marks.underline, marks.strike, marks.highlight, marks.position]
  return looksOf(tr.storedMarks ?? tr.doc.resolve(pos).marks()).filter(({ type }) => !visible.includes(type))
}

function insertTabs(tr: Transaction, pos: number, count: number): void {
  tr.insert(pos, schema.text('\t'.repeat(count), lookOfTab(tr, pos)))
}

/**
 * Puts tabs in front of a line that is in the middle or at the end because of its alignment. Then there can be something
 * else beside it. Returns how far its text has moved in the document.
 */
function replaceAlignment(tr: Transaction, { from, to, hasTabs, home }: SlotLine): number {
  if (hasTabs || home === 0) return 0
  insertTabs(tr, from, home)
  const $from = tr.doc.resolve(from)
  const { parent } = $from
  // The other lines of the paragraph still need it.
  if (from === $from.start() && to + home === $from.end()) {
    const attrs = attrsFor(parent, { align: 'start' }, settingsOf(tr).styles)
    tr.setNodeMarkup($from.before(), null, { ...parent.attrs, ...attrs })
  }
  return home
}

/** Adds the tabs that are missing until a slot, and returns where the text there ends. */
export function reachSlot(tr: Transaction, line: SlotLine, slot: Slot): number {
  const known = line.slots[slot]
  if (known) return known.to
  const missing = Math.max(0, slot + 1 - line.slots.length)
  if (missing > 0) insertTabs(tr, line.to, missing)
  const moved = replaceAlignment(tr, { ...line, to: line.to + missing })
  return missing > 0 ? line.to + missing + moved : line.from + slot
}

/** Takes away the tabs at the ends of lines that don't lead to anything. */
export function dropUnusedTabs(tr: Transaction, story: Story): void {
  for (const { to, text, home } of slotLines(tr.doc, story).reverse()) {
    const used = text.replace(/\t+$/, '')
    // Without any tab, the alignment would put the text somewhere else.
    const isNeeded = used !== '' && !used.includes('\t') && home !== 0
    const count = text.length - used.length - Number(isNeeded)
    if (count > 0) tr.delete(to - count, to)
  }
}

// Commands

/** Goes to a slot of the line with the cursor, behind the text there. */
export function goToSlot(slot: Slot): Command {
  return (state, dispatch) => {
    const line = slotLine(state.selection.$head)
    if (!line) return false
    const { tr } = state
    const pos = reachSlot(tr, line, slot)
    dispatch?.(tr.setSelection(TextSelection.create(tr.doc, pos)).scrollIntoView())
    return true
  }
}

/** Goes to the first text of the next line, or to the last one of the line before. If there's no such line, nothing happens. */
function goToLine(direction: 1 | -1): Command {
  return (state, dispatch) => {
    const { doc, tr, selection } = state
    const $pos = direction > 0 ? selection.$to : selection.$from
    const { from, to } = slotLine($pos)!
    const isAtEdge = direction > 0 ? to === $pos.end() : from === $pos.start()
    const next = isAtEdge ? paragraphBeside($pos, direction) : direction > 0 ? to + 1 : from - 1
    if (next === undefined) return true
    const $next = doc.resolve(next)
    const pos = direction > 0 ? (slotLine($next)?.slots.find(Boolean)?.to ?? next) : isAtEdge ? $next.end() : next
    dispatch?.(tr.setSelection(TextSelection.create(doc, pos)).scrollIntoView())
    return true
  }
}

/** Goes to the next slot. In front of some text, that text goes there, too, as long as there's a slot for it. */
const goOn: Command = (state, dispatch, view) => {
  const { $to, empty } = state.selection
  const line = slotLine($to)!
  const slot = slotAt(line, $to.pos)
  if (slot === 2) return goToLine(1)(state, dispatch, view)
  const isInFront = empty && $to.pos < line.slots[slot]!.to
  if (!isInFront || line.slots[2]) return goToSlot((slot + 1) as Slot)(state, dispatch, view)
  const { tr } = state
  insertTabs(tr, $to.pos, 1)
  const pos = $to.pos + 1 + replaceAlignment(tr, { ...line, to: line.to + 1 })
  dispatch?.(tr.setSelection(TextSelection.create(tr.doc, pos)).scrollIntoView())
  return true
}

const goBack: Command = (state, dispatch, view) => {
  const { $from } = state.selection
  const slot = slotAt(slotLine($from)!, $from.pos)
  return (slot === 0 ? goToLine(-1) : goToSlot((slot - 1) as Slot))(state, dispatch, view)
}

/**
 * What Tab and Shift+Tab do in text. On a line of a header or footer, they go from slot to slot. Elsewhere, Tab moves a
 * paragraph in if it's at its start, first only its first line. In a list it changes the level from anywhere.
 */
export function tab(direction: 1 | -1): Command {
  return (state, dispatch, view) => {
    const { $from, $to, empty } = state.selection
    const format = $from.parent.isTextblock ? formatOf($from.parent, settingsOf(state).styles) : undefined
    if (!format) return true
    const { firstLine, start } = format.indent
    const isAtStart = $from.parentOffset === 0
    const goesOut = direction < 0 && isAtStart && (firstLine > 0 || start > 0)
    if (!goesOut && $from.sameParent($to) && slotLine($from)) {
      return (direction > 0 ? goOn : goBack)(state, dispatch, view)
    }
    if (format.list || !empty) return changeIndent(direction)(state, dispatch, view)
    if (isAtStart) {
      if (direction > 0 && firstLine === 0) return setFormat({ indent: { firstLine: INDENT } })(state, dispatch, view)
      if (direction < 0 && firstLine > 0) return setFormat({ indent: { firstLine: 0 } })(state, dispatch, view)
      return changeIndent(direction)(state, dispatch, view)
    }
    // Text from a PDF has its own places. And leaving the text at a Tab would surprise people who are used to Word.
    return direction > 0 && format.lineSpacing !== undefined ? insertText('\t')(state, dispatch, view) : true
  }
}

/** Aligns paragraphs. On a line with tabs, the selected text changes places with what is in the wanted slot. */
export function setAlign(align: Align): Command {
  return (state, dispatch, view) => {
    const { line, slot: own } = selectedSlot(state) ?? {}
    if (!line?.hasTabs) return setFormat({ align })(state, dispatch, view)
    const { from, to, text, home, slots } = line
    const next = slotFor(align)
    // If texts at several places are selected, nobody knows where they should go. And further tabs would lead elsewhere.
    if (own === undefined || own === next || text.split('\t').length > 3) return true
    const { tr, selection } = state
    const { content } = selection.$from.parent
    const start = selection.$from.start()
    const texts = Array.from({ length: 3 }, (_, i) => {
      const slot = slots[i]
      return slot ? content.cut(slot.from - start, slot.to - start) : Fragment.empty
    })
    ;[texts[own], texts[next]] = [texts[next]!, texts[own]!]
    // A tab at the end can be needed to say that the text isn't where the alignment would put it.
    const least = next + 1 + Number(next === 0 && home !== 0)
    while (texts.length > least && texts.at(-1)!.size === 0) texts.pop()
    const tab = Fragment.from(schema.text('\t', lookOfTab(tr, from)))
    const before = texts.slice(0, next).reduce((size, text) => size + text.size + 1, 0)
    const old = slots[own]!
    const [anchor, head] = [selection.anchor, selection.head].map((pos) => {
      return from + before + Math.max(old.from, Math.min(old.to, pos)) - old.from
    }) as [number, number]
    tr.replaceWith(from, to, texts.reduce((all, text) => all.append(tab).append(text)))
    dispatch?.(tr.setSelection(TextSelection.create(tr.doc, anchor, head)).scrollIntoView())
    return true
  }
}
