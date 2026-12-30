import type { Node } from 'prosemirror-model'
import { EditorState, NodeSelection, TextSelection, type Command } from 'prosemirror-state'
import { blankDocument, PDF_STYLE } from '../src/blank.js'
import { BODY, isObject, storyStart, toPosition, type Story } from '../src/editor/places.js'
import { rules } from '../src/editor/rules.js'
import { fromNode, isField, toNode } from '../src/editor/schema.js'
import { cursorAt, selectBetween } from '../src/editor/select.js'
import { wrapOf } from '../src/editor/objects.js'
import { textToWords, wordsToText } from '../src/editor/words.js'
import type {
  Barcode,
  Block,
  Condition,
  FieldKind,
  FormField,
  Inline,
  Input,
  ListItem,
  Paragraph,
  Placement,
  Shape,
  Table,
  TemplateDocument,
} from '../src/types.js'

/**
 * Documents are written as one string per block:
 *
 * - `text`, or `title: text` with another style. `{name}` is a variable. `<pic>` is an image in the line, `<code: text>` a
 *   barcode, and `<field: checkbox name>` a field to fill in. `<field: radio name = option>` also says what it stands for.
 * - `* text` and `1. text` are entries of a list, and `+ text` is one without a label. Two spaces are one level.
 * - `---` is a page break, and a list of rows is a table.
 * - `<image square>` is an image with text around it, `<image>` one in a line of its own, `<barcode: text>` a barcode,
 *   `<form-field: text name>` a field, and `<ellipse front: text>` a shape. In a shape, ` / ` separates paragraphs.
 * - `{ items: [blocks] }` is what repeats for a list. `? text` is a paragraph with a condition, which is always the same
 *   one, and `«text»` a piece of text with it.
 *
 * `|` is the cursor, and `[` and `]` are the ends of a selection. `[<image>]` is a selected image.
 */
export type Text = string | string[][] | { [list: string]: Text[] }

/** The condition in all of these documents. */
export const when: Condition = { all: [{ input: 'customer.name', is: 'given' }] }

const listTypes: Record<string, ListItem['type']> = { '*': 'bullet', '1.': 'number', '+': 'plain' }

export function paragraph(notation: string): Paragraph {
  const isConditional = notation.startsWith('? ')
  const text = isConditional ? notation.slice(2) : notation
  const [, indent = '', sign, line] = /^((?: {2})*)(?:(\*|1\.|\+) )?(.*)$/s.exec(text)!
  const [, style, rest] = /^(?:(\w+): )?(.*)$/s.exec(sign ? line! : text)!
  const parts = rest!.split(/(<(?:code|field): .*?>|\{.*?\}|<pic>|[«»])/).filter(Boolean)
  let isInPiece = false
  const content = parts.flatMap((part): Inline[] => {
    if (part === '«' || part === '»') {
      isInPiece = part === '«'
      return []
    }
    const piece = isInPiece ? { when } : {}
    if (part === '<pic>') return [{ image: { source: 'images/pic.png', width: 20, height: 10 }, ...piece }]
    if (part.startsWith('<code: ')) return [{ barcode: code(part.slice(7, -1)), ...piece }]
    if (part.startsWith('<field: ')) return [{ formField: field(part.slice(8, -1)), ...piece }]
    return [{ ...(part.startsWith('{') ? { variable: part.slice(1, -1) } : { text: part }), ...piece }]
  })
  return {
    type: 'paragraph',
    ...(isConditional && { when }),
    ...(style && { style }),
    ...(sign && { list: { type: listTypes[sign]!, level: indent.length / 2 } }),
    ...(content.length > 0 && { content }),
  }
}

const code = (text: string): Barcode => ({ kind: 'code-128', content: textToWords(text), width: 140, height: 45 })

function field(notation: string): FormField {
  const [, kind, name, option] = /^(\w+) (.*?)(?: = (.*))?$/.exec(notation)!
  const isBox = kind === 'checkbox' || kind === 'radio'
  const size = isBox ? { width: 11, height: 11 } : { width: 100, height: 20 }
  const options = kind === 'dropdown' && { options: ['Yes', 'No'] }
  return { kind: kind as FieldKind, name: name!, ...size, ...(option && { option }), ...options }
}

const objectPattern = /^\[?<(\w[\w-]*)(?: ([\w-]+))?(?:: (.*))?>\]?$/s

function block(text: Text): Block {
  if (text === '---') return { type: 'page-break' }
  if (Array.isArray(text)) {
    const rows = text.map((row) => ({ cells: row.map((cell) => ({ content: cell.split('\n').map(paragraph) })) }))
    return { type: 'table', columns: text[0]!.map(() => 1), rows }
  }
  if (typeof text === 'object') {
    const [[repeat, content]] = Object.entries(text) as [[string, Text[]]]
    return { type: 'section', repeat, content: content.map(block) }
  }
  const [, kind, wrap, inside] = objectPattern.exec(text) ?? []
  if (!kind || kind === 'pic' || kind === 'code' || kind === 'field') return paragraph(text)
  const place = { width: 100, height: 50, ...(wrap && { placement: { wrap: wrap as Placement['wrap'], x: 0, y: 0 } }) }
  if (kind === 'image') return { type: 'image', source: 'images/a.png', ...place }
  if (kind === 'barcode') return { type: 'barcode', ...code(inside ?? ''), ...place }
  if (kind === 'form-field') return { type: 'form-field', ...place, ...field(inside!) }
  const content = inside?.split(' / ').map(paragraph)
  return { type: 'shape', shape: kind as Shape['shape'], ...place, ...(content && { content }) }
}

export const inputs: Input[] = [
  { name: 'customer.name', type: 'text' },
  {
    name: 'items',
    type: 'list',
    fields: [
      { name: 'unit_price', type: 'number' },
      { name: 'name', type: 'text' },
    ],
  },
]
export const sample: Record<string, unknown> = {
  customer: { name: 'Ada' },
  items: [
    { unit_price: 3, name: 'Tea' },
    { unit_price: 5, name: 'Cake' },
  ],
}

/** Starts editing a template with these blocks. */
export const open = (...body: Text[]): EditorState => openWith({ inputs, sample }, ...body)

/** The same with other inputs. */
export function openWith(known: Pick<TemplateDocument, 'inputs' | 'sample'>, ...body: Text[]): EditorState {
  return openDocument({ ...blankDocument(), ...known, body: body.map(block) })
}

export function openDocument(document: TemplateDocument): EditorState {
  const doc = toNode(document)
  doc.check()
  const marks: Record<string, number> = {}
  doc.descendants((node, pos) => {
    for (const { 0: mark, index } of node.text?.matchAll(/[|[\]]/g) ?? []) marks[mark] = pos + index
  })
  let state = EditorState.create({ doc, selection: cursorAt(doc, storyStart(doc, BODY)), plugins: [rules()] })
  const { tr } = state
  for (const pos of Object.values(marks).sort((a, b) => b - a)) tr.delete(pos, pos + 1)
  const at = (mark: string) => marks[mark]! - Object.values(marks).filter((pos) => pos < marks[mark]!).length
  if ('|' in marks) tr.setSelection(TextSelection.create(tr.doc, at('|')))
  if ('[' in marks) tr.setSelection(selectBetween(tr.doc, at('['), at(']')))
  // Without this, the cursor couldn't go to a header.
  return state.apply(tr.setMeta('cursor', {}))
}

/** Selects the first `image`, `barcode` or shape of this kind, the first field with this name, or the first of all. */
export function pick(kind?: string): Command {
  return (state, dispatch) => {
    let found: number | undefined
    state.doc.descendants((node, pos) => {
      const isWanted = isObject(node) || node.type.name === 'image' || node.type.name === 'barcode' || isField(node.type)
      if (isWanted && (!kind || kind === nameOf(node) || (isField(node.type) && kind === node.attrs.name))) found ??= pos
    })
    dispatch?.(state.tr.setSelection(NodeSelection.create(state.doc, found!)))
    return true
  }
}

const nameOf = ({ type, attrs }: Node): string => {
  return attrs.shape ?? (isField(type) ? 'form-field' : attrs.kind ? 'barcode' : 'image')
}

/** Puts the cursor into a paragraph of the page. */
export function moveTo(paragraph: number, offset: number, story: Story = BODY): Command {
  return (state, dispatch) => {
    const pos = toPosition(state.doc, story, { paragraph, offset })
    dispatch?.(state.tr.setSelection(TextSelection.create(state.doc, pos)))
    return true
  }
}

/** Selects letters of a paragraph of the page. */
export function select(paragraph: number, from: number, to: number): Command {
  return (state, dispatch) => {
    const [start, end] = [from, to].map((offset) => toPosition(state.doc, BODY, { paragraph, offset }))
    dispatch?.(state.tr.setSelection(TextSelection.create(state.doc, start!, end)))
    return true
  }
}

/** Runs commands one after the other, like a person would. */
export function run(state: EditorState, ...commands: Command[]): EditorState {
  for (const command of commands) command(state, (tr) => (state = state.apply(tr)))
  state.doc.check()
  return state
}

export const any =
  (commands: Command[]): Command =>
  (state, dispatch) =>
    commands.some((command) => command(state, dispatch))

export const type =
  (text: string): Command =>
  (state, dispatch) => {
    dispatch?.(state.tr.insertText(text))
    return true
  }

const signs = { bullet: '*', number: '1.', plain: '+' }

const fieldToText = ({ attrs: { kind, name, option } }: Node) => `${kind} ${name}${option === null ? '' : ` = ${option}`}`

/**
 * The text of the page in the same notation, with the cursor or the selected object. A page of a PDF starts with `<page>`,
 * and each of its text blocks but the first with `<block>`.
 */
export function show(state: EditorState, story = 1): Text[] {
  const { selection } = state
  const leaf = (node: Node) => {
    if (node.type.name === 'image') return '<pic>'
    if (node.type.name === 'page_field') return `<${node.attrs.field}>`
    if (isField(node.type)) return `<field: ${fieldToText(node)}>`
    const text = node.type.spec.leafText!(node)
    return node.type.name === 'barcode' ? `<code: ${text}>` : text
  }
  const paragraph = (node: Node, pos: number) => {
    const { list, style, when } = node.attrs as Paragraph
    let text = `${when ? '? ' : ''}${list ? `${'  '.repeat(list.level ?? 0)}${signs[list.type]} ` : ''}`
    if (style !== 'normal' && style !== PDF_STYLE) text += `${style}: `
    const cursor = selection.empty ? selection.head - pos - 1 : -1
    let isInPiece = false
    for (let i = 0; i <= node.content.size; i++) {
      const isPiece = node.nodeAt(i)?.marks.some(({ type }) => type.name === 'when') ?? false
      if (isInPiece && !isPiece) text += '»'
      if (i === cursor) text += '|'
      if (isPiece && !isInPiece) text += '«'
      isInPiece = isPiece
      if (i < node.content.size) text += node.textBetween(i, i + 1, '', leaf)
    }
    return text
  }
  const object = (node: Node, pos: number) => {
    const wrap = wrapOf(node)
    const parts: string[] = []
    node.forEach((child, offset) => parts.push(paragraph(child, pos + 1 + offset)))
    if (isField(node.type)) parts.push(fieldToText(node))
    else if (node.attrs.kind) parts.push(wordsToText(node.attrs.content))
    const name = [nameOf(node), ...(wrap === 'block' ? [] : [wrap])].join(' ')
    const text = `<${name}${parts.length > 0 ? `: ${parts.join(' / ')}` : ''}>`
    return selection instanceof NodeSelection && selection.from === pos ? `[${text}]` : text
  }
  let start = 1
  for (let i = 0; i < story; i++) start += state.doc.child(i).nodeSize
  const add = (out: Text[], node: Node, pos: number) => {
    const isPage = node.type.name === 'pdf_page'
    if (node.type.name === 'section') {
      const inside: Text[] = []
      node.forEach((child, offset) => add(inside, child, pos + 1 + offset))
      out.push({ [node.attrs.repeat]: inside })
    } else if (isPage || node.type.name === 'pdf_frame') {
      if (isPage) out.push(selection instanceof NodeSelection && selection.from === pos ? '[<page>]' : '<page>')
      else if (out.at(-1) !== '<page>') out.push('<block>')
      node.forEach((child, offset) => add(out, child, pos + 1 + offset))
    } else if (node.type.name === 'pdf_shape') {
      if (selection.from === pos) out.push('[<part>]')
    } else if (node.type.name === 'page_break') out.push('---')
    else if (isObject(node)) out.push(object(node, pos))
    else if (node.isTextblock) out.push(paragraph(node, pos))
    else {
      const rows: string[][] = []
      node.descendants((child, at) => {
        if (child.type.name === 'table_row') rows.push([])
        else if (child.type.name === 'table_cell') rows.at(-1)!.push('')
        else if (child.isTextblock) {
          const cells = rows.at(-1)!
          cells.push([cells.pop(), paragraph(child, pos + 1 + at)].filter(Boolean).join('\n'))
        }
        return !child.isTextblock
      })
      out.push(rows)
    }
  }
  const out: Text[] = []
  state.doc.child(story).forEach((node, offset) => add(out, node, start + offset))
  return out
}

export const bodyOf = (state: EditorState): Block[] => fromNode(state.doc).body

export function tableOf(state: EditorState): Table {
  return bodyOf(state).find((block) => block.type === 'table')!
}
