import type { Attrs, Node } from 'prosemirror-model'
import type { Command, EditorState } from 'prosemirror-state'
import { PDF_STYLE } from '../blank.js'
import type { Align, Indent, ListItem, Style } from '../types.js'
import { styleLook, type TextLook } from './format.js'
import { isFloating } from './places.js'
import { isSame, marks } from './schema.js'
import { eachParagraph, settingsOf } from './select.js'

/** Half an inch: how far the buttons move text in, as in Word. */
const INDENT = 36
const DEEPEST_LEVEL = 8
/** The room for the number or bullet of an entry in text from a PDF. */
const LABEL = 18

export type Styles = Record<string, Style>

export interface ParagraphFormat {
  style: string
  align: Align
  /** Text from PDFs has an exact height of its lines instead. */
  lineSpacing: number | undefined
  spaceBefore: number
  spaceAfter: number
  indent: Required<Indent>
  list: ListItem | null
}

/** What several paragraphs have in common. That can also be one of the indents, or the kind of list without its level. */
export type SharedFormat = Partial<Omit<ParagraphFormat, 'indent' | 'list'>> & {
  indent?: Indent
  list?: Partial<ListItem> | null
}

/** How a paragraph with this style looks if nothing else is set. */
export function styleFormat(style: Style | undefined): Omit<ParagraphFormat, 'style' | 'list'> & { lineSpacing: number } {
  const { align = 'start', lineSpacing = 1, spaceBefore = 0, spaceAfter = 0, indent } = style ?? {}
  return { align, lineSpacing, spaceBefore, spaceAfter, indent: fullIndent(indent) }
}

function fullIndent(indent: Indent | null | undefined): Required<Indent> {
  return { start: 0, end: 0, firstLine: 0, ...indent }
}

export function formatOf({ attrs }: Node, styles: Styles): ParagraphFormat {
  const usual = styleFormat(styles[attrs.style])
  return {
    style: attrs.style,
    align: attrs.align ?? usual.align,
    lineSpacing: attrs.lineHeight === null ? (attrs.lineSpacing ?? usual.lineSpacing) : undefined,
    spaceBefore: attrs.spaceBefore ?? usual.spaceBefore,
    spaceAfter: attrs.spaceAfter ?? usual.spaceAfter,
    indent: attrs.indent ? fullIndent(attrs.indent) : usual.indent,
    list: attrs.list,
  }
}

/** What to note in a paragraph so that it has this format. What its style already says isn't kept. */
export function attrsFor({ attrs }: Node, format: Partial<ReturnType<typeof styleFormat>>, styles: Styles): Attrs {
  const usual = styleFormat(styles[attrs.style])
  const entries = Object.entries(format) as [keyof typeof usual, unknown][]
  return Object.fromEntries(entries.map(([name, value]) => [name, isSame(value, usual[name]) ? null : value]))
}

/** What all of the selected paragraphs have in common. */
export function sharedFormat(state: EditorState): SharedFormat {
  const { styles } = settingsOf(state)
  let shared: SharedFormat | undefined
  let last: Attrs | undefined
  eachParagraph(state, (node) => {
    const { original: _original, ...attrs } = node.attrs
    if (last && isSame(last, attrs)) return
    last = attrs
    const format = formatOf(node, styles)
    const { list } = format
    const next = { ...format, list: list && { level: 0, label: usualLabel(list), ...list } }
    shared = shared ? common(shared, next) : next
  })
  return shared ?? {}
}

/** What two objects have in common, and the objects in them. */
function common<T extends object>(one: T, other: T): Partial<T> {
  const entries = Object.entries(one).flatMap(([name, value]: [string, unknown]) => {
    const found: unknown = other[name as keyof T]
    if (isSame(value, found)) return [[name, value]]
    const hasParts = typeof value === 'object' && typeof found === 'object' && value !== null && found !== null
    return hasParts ? [[name, common(value, found)]] : []
  })
  return Object.fromEntries(entries) as Partial<T>
}

/** Changes the attributes of every paragraph that is at least partly selected. */
function changeParagraphs(change: (node: Node) => Attrs): Command {
  return (state, dispatch) => {
    const { tr } = state
    eachParagraph(state, (node, pos) => {
      const attrs = { ...node.attrs, ...change(node) }
      if (!isSame(attrs, node.attrs)) tr.setNodeMarkup(pos, null, attrs)
    })
    dispatch?.(tr.scrollIntoView())
    return true
  }
}

/** Applies a style. As in Word, it takes the place of what was set for the paragraph and for most of its text. */
export function setStyle(style: string): Command {
  return (state, dispatch) => {
    const { styles } = settingsOf(state)
    // There are keys for some styles, which a template needn't have.
    if (!(style in styles)) return false
    const { tr } = state
    const look = Object.entries(styleLook(styles[style])) as [keyof TextLook, unknown][]
    eachParagraph(state, (node, pos) => {
      // This one says nothing about how text from a PDF looks, only the text itself does.
      if (style === PDF_STYLE && node.attrs.style === style) return
      const [start, end] = [pos + 1, pos + 1 + node.content.size]
      for (const [name, value] of look) {
        const type = marks[name]
        let marked = 0
        for (const child of node.children) if (type.isInSet(child.marks)) marked += child.nodeSize
        const isMost = marked > node.content.size / 2 && !['link', 'highlight', 'position'].includes(name)
        // Text that looks like the new style anyway needs no mark either.
        tr.removeMark(start, end, isMost ? type : type.create({ value }))
      }
      tr.setNodeMarkup(pos, null, { style, original: node.attrs.original, when: node.attrs.when })
    })
    dispatch?.(tr.scrollIntoView())
    return true
  }
}

/** Changes alignment, spacing or some of the indents. */
export function setFormat({ indent, ...format }: Omit<SharedFormat, 'style' | 'list'>): Command {
  return (state, dispatch) => {
    const { styles } = settingsOf(state)
    return changeParagraphs((node) => {
      const next = { ...format, ...(indent && { indent: { ...formatOf(node, styles).indent, ...indent } }) }
      return { ...attrsFor(node, next, styles), ...(format.lineSpacing !== undefined && { lineHeight: null }) }
    })(state, dispatch)
  }
}

const noFormat = { align: null, lineSpacing: null, lineHeight: null, spaceBefore: null, spaceAfter: null, indent: null }

export const resetFormat: Command = (state, dispatch) => changeParagraphs(() => noFormat)(state, dispatch)

/** Moves text further in or out. Entries of a list change their level instead. */
export function changeIndent(direction: 1 | -1): Command {
  return (state, dispatch) => {
    const { styles } = settingsOf(state)
    return changeParagraphs((node) => {
      if (node.attrs.list) return changeLevel(node, direction)
      const { indent } = formatOf(node, styles)
      const steps = direction > 0 ? Math.floor(indent.start / INDENT + 1.01) : Math.ceil(indent.start / INDENT - 1.01)
      const next = { ...indent, start: Math.max(0, steps * INDENT) }
      return { indent: isSame(next, styleFormat(styles[node.attrs.style]).indent) ? null : next }
    })(state, dispatch)
  }
}

/** Moves an entry to another level. In text from a PDF, its indent says where it is. */
export function changeLevel({ attrs }: Node, change: number): Attrs {
  const list = withLevel(attrs.list, change)
  if (attrs.lineHeight === null) return { list }
  const { start, end, firstLine } = fullIndent(attrs.indent)
  const step = (list.level! - (attrs.list.level ?? 0)) * LABEL
  return { list, indent: { start: Math.max(-firstLine, start + step), end, firstLine } }
}

/** With another level, an entry also gets the usual number or bullet of that level. */
function withLevel(list: ListItem, change: number): ListItem {
  const level = Math.max(0, Math.min(DEEPEST_LEVEL, (list.level ?? 0) + change))
  const { label, start: _start, ...rest } = list
  const keepsLabel = label?.startsWith('1.1') || level === (list.level ?? 0)
  return { ...rest, level, ...(keepsLabel && label && { label }) }
}

/**
 * Tab at the start of a paragraph moves it in, first only its first line. In a list it changes the level from anywhere.
 * Elsewhere it does nothing, because leaving the text at a Tab would surprise people who are used to Word.
 */
export function tab(direction: 1 | -1): Command {
  return (state, dispatch) => {
    const { $from, empty } = state.selection
    const { styles } = settingsOf(state)
    const format = $from.parent.isTextblock ? formatOf($from.parent, styles) : undefined
    if (!format) return true
    if (format.list || !empty) return changeIndent(direction)(state, dispatch)
    if ($from.parentOffset > 0) return true
    const { firstLine } = format.indent
    if (direction > 0 && firstLine === 0) return setFormat({ indent: { firstLine: INDENT } })(state, dispatch)
    if (direction < 0 && firstLine > 0) return setFormat({ indent: { firstLine: 0 } })(state, dispatch)
    return changeIndent(direction)(state, dispatch)
  }
}

// Lists

const usualLabels = { bullet: ['•', '◦', '▪'], number: ['1.', 'a.', 'i.'], plain: [] }

/** What the engine uses for entries that don't say it. */
export function usualLabel({ type, level = 0 }: ListItem): string | undefined {
  return usualLabels[type][level % 3]
}

/**
 * Makes a paragraph an entry of a list, changes that, or ends it. In text from a PDF, indents say where everything is: the
 * number or bullet of an entry is where the text started before, and the text goes back there with the end of the list.
 */
export function withList({ attrs }: Node, list: ListItem | null): Attrs {
  if (attrs.lineHeight === null || Boolean(attrs.list) === Boolean(list)) return { list }
  const { start, end, firstLine } = fullIndent(attrs.indent)
  const left = start + Math.min(0, firstLine)
  const next = list ? Math.max(start, left + LABEL) : left
  return { list, indent: { start: next, end, firstLine: left - next } }
}

/** Makes the selected paragraphs entries of a list, or ordinary paragraphs again if all of them are that already. */
export function toggleList(type: 'bullet' | 'number'): Command {
  return (state, dispatch) => {
    let isList = true
    eachParagraph(state, ({ attrs }) => (isList &&= attrs.list?.type === type))
    const change = (node: Node) => withList(node, isList ? null : { type, level: node.attrs.list?.level ?? 0 })
    return changeParagraphs(change)(state, dispatch)
  }
}

/** Calls `visit` for all entries of the list that a paragraph is in. Objects with text around them don't end a list. */
function eachEntry(doc: Node, pos: number, visit: (list: ListItem, pos: number) => void): void {
  const $pos = doc.resolve(pos)
  const { parent } = $pos
  const isInside = (node: Node | null) => node !== null && (node.attrs.list || isFloating(node))
  let first = $pos.index()
  while (first > 0 && isInside(parent.child(first - 1))) first--
  for (let i = first; isInside(parent.maybeChild(i)); i++) {
    if (parent.child(i).attrs.list) visit(parent.child(i).attrs.list, $pos.posAtIndex(i))
  }
}

/** Changes the number or bullet of whole lists, on the levels that are selected. */
export function setListLabel(type: 'bullet' | 'number', label: string): Command {
  return (state, dispatch) => {
    const { tr, doc } = state
    const change = (pos: number) => {
      const node = doc.nodeAt(pos)!
      const { level = 0, start } = (node.attrs.list ?? {}) as Partial<ListItem>
      const next = { type, level, label, ...(type === 'number' && start !== undefined && { start }) }
      tr.setNodeMarkup(pos, null, { ...node.attrs, ...withList(node, next) })
    }
    eachParagraph(state, ({ attrs }, pos) => {
      change(pos)
      if (!attrs.list) return
      eachEntry(doc, pos, (list, pos) => {
        if (list.type === attrs.list.type && (list.level ?? 0) === (attrs.list.level ?? 0)) change(pos)
      })
    })
    dispatch?.(tr.scrollIntoView())
    return true
  }
}

/** Where the numbers go on from the first selected entry: from a number, or from the list before. */
export function setListStart(start: number | 'continue'): Command {
  return (state, dispatch) => {
    let isFirst = true
    return changeParagraphs(({ attrs }) => {
      if (!isFirst || attrs.list?.type !== 'number') return {}
      isFirst = false
      const { start: _start, ...list } = attrs.list
      return { list: { ...list, start } }
    })(state, dispatch)
  }
}

/** What an entry of a list looks like if somebody types it by hand. */
const typedLabels: [RegExp, 'bullet' | 'number'][] = [
  [/^[-–*•]$/, 'bullet'],
  [/^\(?(1|a|A|i|I)[.)]$/, 'number'],
]

/** Makes a list from a paragraph that starts like one, such as with `- ` or `1. `. `label` is what stands there. */
export function startList(state: EditorState, label: string): Command | undefined {
  const { $from } = state.selection
  const { styles } = settingsOf(state)
  const isPlain = (styles[$from.parent.attrs.style]?.role ?? 'paragraph') === 'paragraph' && !$from.parent.attrs.list
  const [, type] = typedLabels.find(([pattern]) => pattern.test(label)) ?? []
  if (!type || !isPlain) return undefined
  const isUsual = type === 'number' ? label === '1.' : /[-*•]/.test(label)
  const list: ListItem = { type, level: 0, ...(!isUsual && { label }) }
  return (state, dispatch) => {
    const { $from } = state.selection
    const start = $from.start()
    const marks = state.storedMarks ?? $from.marks()
    const tr = state.tr.delete(start, start + label.length + 1)
    tr.setNodeMarkup(start - 1, null, { ...$from.parent.attrs, ...withList($from.parent, list) })
    dispatch?.(tr.ensureMarks(marks))
    return true
  }
}
