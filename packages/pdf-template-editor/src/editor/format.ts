import type { Mark, Node } from 'prosemirror-model'
import type { Command, EditorState, Transaction } from 'prosemirror-state'
import { cellAround, TableMap } from 'prosemirror-tables'
import type { Look, Style } from '../types.js'
import { frameAround, pdfPageAround, type NodeAt } from './places.js'
import { fieldLooks, given, isLook, looksOf, marks, nodes, schema } from './schema.js'
import { eachParagraph, eachRun, plainText, selectedNode, settingsOf } from './select.js'

/** Everything about how a letter looks. */
export type TextLook = {
  [name in keyof Look]-?: name extends 'highlight' | 'position' | 'link' ? NonNullable<Look[name]> | null : NonNullable<Look[name]>
}

type Name = keyof TextLook

/** The look of a paragraph's text without formatting of its own. */
export function styleLook(style: Style | undefined): TextLook {
  const { font = 'Carlito', size = 11, color = '#000000' } = style ?? {}
  const { bold = false, italic = false, underline = false, strike = false } = style ?? {}
  return { font, size, color, bold, italic, underline, strike, highlight: null, position: null, link: null }
}

function marksLook(set: readonly Mark[]): Partial<TextLook> {
  return Object.fromEntries(set.filter(({ type }) => type !== marks.when).map(({ type, attrs }) => [type.name, attrs.value]))
}

/** The marks of the text that would be typed next. */
function currentMarks(state: EditorState): readonly Mark[] {
  return state.storedMarks ?? state.selection.$from.marks()
}

/** The selected field, if it isn't part of a line. Then it says itself what the text in it looks like. */
function selectedField(state: EditorState): NodeAt | undefined {
  const selected = selectedNode(state)
  return selected?.node.type === nodes.form_field_block ? selected : undefined
}

/** What all of the selected text has in common, or how the text typed next looks. */
export function sharedLook(state: EditorState): Partial<TextLook> {
  const { styles } = settingsOf(state)
  const field = selectedField(state)
  if (field) {
    const usual = styleLook(styles.normal)
    return Object.fromEntries(fieldLooks.map((name) => [name, field.node.attrs[name] ?? usual[name]]))
  }
  const lookOf = (paragraph: Node, marks: readonly Mark[]): TextLook => ({
    ...styleLook(styles[paragraph.attrs.style]),
    ...marksLook(marks),
  })
  let shared: Partial<TextLook> | undefined
  const add = (look: TextLook) => {
    shared ??= { ...look }
    for (const name of Object.keys(shared) as Name[]) if (shared[name] !== look[name]) delete shared[name]
  }
  const { empty, $from } = state.selection
  if (empty) return lookOf($from.parent, currentMarks(state))
  // Large selections mostly repeat the same few looks.
  const seen = new Map<Node['marks'], Set<string>>()
  eachRun(state, (run, paragraph) => {
    const styles = seen.get(run.marks) ?? new Set()
    if (styles.has(paragraph.attrs.style)) return
    seen.set(run.marks, styles.add(paragraph.attrs.style))
    add(lookOf(paragraph, run.marks))
  })
  if (!shared) eachParagraph(state, (paragraph) => add(lookOf(paragraph, [])))
  return shared ?? {}
}

/** Gives the selected text, or the text typed next, a look. Text that looks like its style says needs no mark. */
export function setLook(look: Partial<TextLook>): Command {
  return (state, dispatch) => {
    if (!dispatch) return true
    const { styles } = settingsOf(state)
    const { tr, selection } = state
    const field = selectedField(state)
    if (field) {
      for (const name of fieldLooks) {
        if (name in look) tr.setNodeAttribute(field.pos, name, look[name] === styleLook(styles.normal)[name] ? null : look[name])
      }
      dispatch(tr)
      return true
    }
    for (const [name, value] of Object.entries(look) as [Name, unknown][]) {
      const type = marks[name]
      const isUsual = (paragraph: Node) => styleLook(styles[paragraph.attrs.style])[name] === value
      if (selection.empty) {
        if (isUsual(selection.$from.parent)) tr.removeStoredMark(type)
        else tr.addStoredMark(type.create({ value }))
      } else {
        eachParagraph(state, (paragraph, _pos, from, to) => {
          if (from === to) return
          if (isUsual(paragraph)) tr.removeMark(from, to, type)
          else tr.addMark(from, to, type.create({ value }))
        })
      }
    }
    if ('size' in look) fitLines(tr, state)
    dispatch(tr)
    return true
  }
}

/** Text from PDFs has an exact height of its lines. That grows and shrinks with the text. */
function fitLines(tr: Transaction, state: EditorState): void {
  const { styles } = settingsOf(state)
  eachParagraph(state, (paragraph, pos) => {
    const { lineHeight } = paragraph.attrs
    if (lineHeight === null) return
    const change = usualSize(tr.doc.nodeAt(pos)!, styles) / usualSize(paragraph, styles)
    if (change !== 1) tr.setNodeAttribute(pos, 'lineHeight', Math.round(lineHeight * change * 100) / 100)
  })
}

/** The size that most of the text in a paragraph has. */
function usualSize({ attrs, children }: Node, styles: Record<string, Style>): number {
  const { size: usual } = styleLook(styles[attrs.style])
  const counts = new Map<number, number>()
  for (const run of children) {
    const size: number = marks.size.isInSet(run.marks)?.attrs.value ?? usual
    counts.set(size, (counts.get(size) ?? 0) + run.nodeSize)
  }
  const [[size] = [usual]] = [...counts].sort(([, a], [, b]) => b - a)
  return size
}

export type Toggle = 'bold' | 'italic' | 'underline' | 'strike'

export function toggle(name: Toggle): Command {
  return (state, dispatch) => setLook({ [name]: sharedLook(state)[name] !== true })(state, dispatch)
}

export function togglePosition(position: 'superscript' | 'subscript'): Command {
  return (state, dispatch) =>
    setLook({ position: sharedLook(state).position === position ? null : position })(state, dispatch)
}

/** The sizes in the menu, which are also the steps in which text grows. */
export const fontSizes: number[] = [8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 32, 36, 48, 60, 72]

/** Makes text larger or smaller. Text in several sizes keeps its proportions, more or less. */
export function changeSize(direction: 1 | -1): Command {
  const next = (size: number) => {
    const steps = direction > 0 ? fontSizes : [...fontSizes].reverse()
    const step = steps.find((step) => (step - size) * direction > 0)
    return step ?? Math.max(1, Math.min(1638, size + direction * (size >= 72 ? 12 : 1)))
  }
  return (state, dispatch) => {
    const { styles } = settingsOf(state)
    const { selection, tr } = state
    if (selection.empty || selectedField(state)) return setLook({ size: next(sharedLook(state).size!) })(state, dispatch)
    const type = marks.size
    eachRun(state, (run, paragraph, from, to) => {
      const usual = styleLook(styles[paragraph.attrs.style]).size
      const size = next(type.isInSet(run.marks)?.attrs.value ?? usual)
      if (size === usual) tr.removeMark(from, to, type)
      else tr.addMark(from, to, type.create({ value: size }))
    })
    fitLines(tr, state)
    dispatch?.(tr)
    return true
  }
}

/** Takes the formatting out of the selected text, but leaves links and conditions. */
export const clearLook: Command = (state, dispatch) => {
  const { tr, selection } = state
  const field = selectedField(state)
  if (field) for (const name of fieldLooks) tr.setNodeAttribute(field.pos, name, null)
  else if (selection.empty) tr.setStoredMarks(currentMarks(state).filter((mark) => !isLook(mark.type)))
  else removeLook(tr, state)
  dispatch?.(tr)
  return true
}

function removeLook(tr: Transaction, state: EditorState): void {
  for (const type of Object.values(marks).filter(isLook)) {
    eachParagraph(state, (_paragraph, _pos, from, to) => {
      if (from < to) tr.removeMark(from, to, type)
    })
  }
  fitLines(tr, state)
}

/** Makes whole paragraphs normal text again. Of only a part of one, just the letters. */
export const clearFormatting: Command = (state, dispatch) => {
  if (selectedField(state)) return clearLook(state, dispatch)
  const { tr, selection } = state
  let isPart = false
  eachParagraph(state, (node, pos, from, to) => (isPart ||= from > pos + 1 || to < pos + 1 + node.content.size))
  if (isPart && !selection.empty) return clearLook(state, dispatch)
  eachParagraph(state, (node, pos) => {
    for (const type of Object.values(marks).filter(isLook)) tr.removeMark(pos + 1, pos + 1 + node.content.size, type)
    // Where it was in a PDF is no format, and neither is when it's shown.
    const { original = null, when = null, ...format } = given(node)
    if (Object.keys(format).length > 0) tr.setNodeMarkup(pos, null, { original, when })
  })
  dispatch?.(tr.setStoredMarks([]))
  return true
}

/** How links look, as in Word. */
export const linkLook = { color: '#0563C1', underline: true } as const

/** The whole link around the cursor, or what is selected. */
export function linkRange(state: EditorState): { from: number; to: number; address: string | null } {
  const { from, to, empty, $from } = state.selection
  const type = marks.link
  const { parent } = $from
  const after = parent.childAfter($from.parentOffset)
  const { node, index } = after.node && type.isInSet(after.node.marks) ? after : parent.childBefore($from.parentOffset)
  const mark = node && type.isInSet(node.marks)
  if (!empty || !mark) return { from, to, address: sharedLook(state).link ?? null }
  let first = index
  let last = index + 1
  while (first > 0 && mark.isInSet(parent.child(first - 1).marks)) first--
  while (last < parent.childCount && mark.isInSet(parent.child(last).marks)) last++
  return { from: $from.posAtIndex(first), to: $from.posAtIndex(last), address: mark.attrs.value }
}

/** Links the selected text, or changes or removes the link around the cursor. Without either, it inserts the address. */
export function setLink(address: string | null): Command {
  return (state, dispatch) => {
    const { from, to, address: old } = linkRange(state)
    const { tr } = state
    if (from === to && address) {
      const text = address.replace(/^(mailto|tel):/i, '')
      tr.insert(from, schema.text(text, currentMarks(state)))
      addLink(tr, from, from + text.length, address)
    } else if (old && address) {
      // The link keeps its look.
      tr.addMark(from, to, marks.link.create({ value: address }))
    } else {
      removeLink(tr, from, to)
      if (address) addLink(tr, from, to, address)
    }
    dispatch?.(tr.scrollIntoView())
    return true
  }
}

export function addLink(tr: Transaction, from: number, to: number, address: string): void {
  for (const [name, value] of Object.entries({ link: address, ...linkLook })) {
    tr.addMark(from, to, schema.mark(name, { value }))
  }
}

function removeLink(tr: Transaction, from: number, to: number): void {
  const type = marks.link
  tr.doc.nodesBetween(from, to, (node, pos) => {
    if (!type.isInSet(node.marks)) return
    const range = [Math.max(from, pos), Math.min(to, pos + node.nodeSize)] as const
    tr.removeMark(...range, type)
    for (const [name, value] of Object.entries(linkLook)) tr.removeMark(...range, schema.mark(name, { value }))
  })
}

/** What text looks like that is typed directly after a link. It isn't part of the link any more. */
export function marksAfterLink({ selection }: EditorState): readonly Mark[] | undefined {
  const { nodeBefore, nodeAfter } = selection.$from
  const link = nodeBefore && marks.link.isInSet(nodeBefore.marks)
  if (!selection.empty || !link || (nodeAfter && link.isInSet(nodeAfter.marks))) return undefined
  const look: Record<string, unknown> = linkLook
  return selection.$from.marks().filter(({ type, attrs }) => look[type.name] !== attrs.value)
}

/**
 * What text looks like that is typed into an empty line on a page of a PDF: like what was just deleted there, or like the
 * text next to it. The style of the paragraph knows nothing about the PDF.
 */
export function marksBeside({ doc, selection }: EditorState, old: EditorState): readonly Mark[] | undefined {
  const { $from, empty } = selection
  const [page, frame] = [pdfPageAround($from), frameAround($from)]
  if (!empty || !page || !frame || $from.parent.content.size > 0) return undefined
  const { $from: $old } = old.selection
  const wasHere = old.doc !== doc && $old.parent.isTextblock && $old.start() === $from.start()
  const deleted = wasHere ? $old.parent.firstChild : null
  const look = deleted ?? textInColumn(doc, $from.pos) ?? closestText(frame.node, $from.pos - frame.pos) ?? closestText(page.node, $from.pos - page.pos)
  return look && looksOf(look.marks)
}

/** The text in the closest cell above or below that has some. Headings often look different, so they come last. */
function textInColumn(doc: Node, pos: number): Node | undefined {
  const $cell = cellAround(doc.resolve(pos))
  if (!$cell) return undefined
  const table = $cell.node(-1)
  const map = TableMap.get(table)
  const { top, left } = map.findCell($cell.pos - $cell.start(-1))
  const distance = (row: number) => Math.abs(row - top) + (row < table.attrs.headerRows ? map.height : 0)
  const rows = Array.from({ length: map.height }, (_, row) => row).sort((a, b) => distance(a) - distance(b))
  for (const row of rows) {
    const text = table.nodeAt(map.map[row * map.width + left]!)!.children.find((child) => child.content.size > 0)
    if (text) return text.firstChild!
  }
  return undefined
}

function closestText(root: Node, pos: number): Node | undefined {
  let closest: { node: Node; distance: number } | undefined
  root.descendants((node, start) => {
    const distance = Math.abs(start + 1 - pos)
    if (node.isInline && distance < (closest?.distance ?? Infinity)) closest = { node, distance }
  })
  return closest?.node
}

/** The address that somebody means who types `example.com` or `me@example.com`, or undefined if it can't be one. */
export function toAddress(text: string): string | undefined {
  const typed = text.trim()
  if (!typed || /\s/.test(typed)) return undefined
  if (/^(https?:\/\/|mailto:|tel:)./i.test(typed)) return typed
  // Other kinds of addresses don't work in every PDF reader.
  if (/^[a-z][a-z\d+.-]*:(?!\d)/i.test(typed)) return undefined
  if (/^[^@/]+@[^@/]+$/.test(typed)) return `mailto:${typed}`
  return /^[\p{L}\d]/u.test(typed) && /[.:]/.test(typed) ? `https://${typed}` : undefined
}

const webAddress = /(?:^|[\s(])((?:https?:\/\/|www\.)\S+|[\w.+-]+@[\w-]+(?:\.[\w-]+)+[^\w\s]*)$/i

/** Makes a link from a web or mail address that was just typed. `end` is where it ends. */
export function linkTyped(state: EditorState, end: number): Command | undefined {
  const $end = state.doc.resolve(end)
  const before = plainText($end.parent).slice(0, $end.parentOffset)
  const text = webAddress.exec(before)?.[1]?.replace(/[.,;:!?'")\]]+$/, '')
  if (!text) return undefined
  const from = $end.start() + before.lastIndexOf(text)
  const to = from + text.length
  if (state.doc.rangeHasMark(from, to, marks.link)) return undefined
  return (state, dispatch) => {
    const { tr } = state
    addLink(tr, from, to, toAddress(text)!)
    dispatch?.(tr)
    return true
  }
}
