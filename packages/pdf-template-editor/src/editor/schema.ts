import {
  Fragment,
  Mark,
  Schema,
  type Attrs,
  type DOMOutputSpec,
  type MarkSpec,
  type MarkType,
  type Node,
  type NodeSpec,
  type NodeType,
} from 'prosemirror-model'
import { fontsIn, SYMBOLS } from '../fonts.js'
import type {
  Barcode,
  BarcodeKind,
  Block,
  EntryField,
  FieldKind,
  FormField,
  Format,
  Image,
  Inline,
  Look,
  PageField,
  PageNumbering,
  PageSetup,
  Paragraph,
  PdfFrame,
  PdfPage,
  Section,
  ShapeKind,
  Table,
  TableCell,
  TemplateDocument,
} from '../types.js'
import { barcodeKinds } from './barcodes.js'
import { fieldNames, shapeNames } from './names.js'
import { currentOriginal, rememberOriginal } from './originals.js'
import { wordsToText } from './words.js'

type Story = 'header' | 'body' | 'footer' | 'firstPage' | 'evenPages'

/** Everything in a template except its text. It's part of the edited document, so that undo covers it. */
export type Settings = Required<Omit<TemplateDocument, 'format' | 'version' | 'fontSubstitutes' | 'pageNumbers' | Story>> & {
  pageNumbers: Required<PageNumbering>
}

/** What the engine assumes if a template says nothing about its pages. */
const usualPage: PageSetup = {
  width: 595.28,
  height: 841.89,
  margins: { top: 72, right: 72, bottom: 72, left: 72 },
  headerDistance: 36,
  footerDistance: 36,
}

const usualNumbers: Required<PageNumbering> = { format: '1', start: 1 }

/** How new tables look, and those that are pasted from elsewhere. */
export const newTable: Partial<Table> = {
  borders: 'grid',
  borderColor: '#BFC7D1',
  cellPadding: { x: 5.4, y: 3 },
  spaceAfter: 8,
}

/** The usual names of styles for headings. */
export const headingTags: Map<string, string> = new Map([
  ['title', 'h1'],
  ['heading1', 'h1'],
  ['heading2', 'h2'],
  ['heading3', 'h3'],
])

/** Attributes with their defaults. Those have to be the same as in the engine, because they are left out of the JSON. */
function attributes(defaults: Record<string, unknown>, required: string[] = []): NonNullable<NodeSpec['attrs']> {
  const entries = Object.entries(defaults).map(([name, value]) => [name, { default: value }])
  return { ...Object.fromEntries(required.map((name) => [name, {}])), ...Object.fromEntries(entries) }
}

/** It has either a source or a variable. Without `fit`, that depends on which of them it is. */
const imageDefaults = { source: null, variable: null, fit: null, anchor: 'center', alt: null, decorative: false }
const barcodeDefaults = { color: '#000000', showText: false, alt: null }
const barcodeNeeds = ['kind', 'content', 'width', 'height']
const fieldDefaults = {
  label: null,
  required: false,
  readOnly: false,
  fill: null,
  border: null,
  value: null,
  textAlign: 'start',
  multiline: false,
  maxLength: null,
  checked: false,
  option: null,
  options: [],
  editable: false,
}
const fieldNeeds = ['kind', 'name', 'width', 'height']
/** How the text in a field looks. In a line of text, that's up to the marks. */
export const fieldLooks: ('font' | 'size' | 'color' | 'bold' | 'italic')[] = ['font', 'size', 'color', 'bold', 'italic']
const placeDefaults = { align: 'start', spaceAfter: 0, placement: null, when: null }

/** `name` is what screen readers say about it. The text itself doesn't need any, since that is what most of them read. */
function story(tag: string, content: string, name?: string): NodeSpec {
  const attributes = name ? { role: 'group', 'aria-label': name } : { 'data-body': '' }
  return { content, isolating: true, selectable: false, toDOM: () => [tag, attributes, 0] }
}

/** Makes screen readers say something else than what is written, or that isn't text. */
const spoken = (...names: string[]) => ({ role: 'img', 'aria-label': names.filter(Boolean).join(': ') })

/** Reads and writes attributes as JSON in the clipboard, so that copying inside the editor loses nothing. */
export function data(attrs: Attrs): { 'data-template': string } {
  // What is copied doesn't look like it did in its PDF, because it goes somewhere else.
  const { original: _original, alternate: _alternate, isKept: _isKept, ...others } = attrs
  return { 'data-template': JSON.stringify(others) }
}

export function readData(element: HTMLElement): Attrs | null {
  try {
    const attrs: unknown = JSON.parse(element.dataset.template ?? 'null')
    return typeof attrs === 'object' ? attrs : null
  } catch {
    return null
  }
}

const read = (element: HTMLElement) => readData(element) ?? false

/** Bold, italic and lines can also be switched off, where the paragraph's style has them. */
function toggle(tags: string[], property: string, isOn: RegExp): MarkSpec {
  const isOff = (element: HTMLElement) => ['normal', '400', 'none'].includes(element.style.getPropertyValue(property))
  return {
    attrs: { value: { default: true } },
    parseDOM: [
      ...tags.map((tag) => ({ tag, getAttrs: (element: HTMLElement) => (isOff(element) ? false : null) })),
      // Text can be underlined and struck through at once.
      { style: property, consuming: false, getAttrs: (value: string) => (isOn.test(value) ? null : false) },
      { tag: `span[data-off=${tags[0]}]`, attrs: { value: false } },
    ],
    toDOM: (mark) => (mark.attrs.value ? [tags[0]!, 0] : ['span', { 'data-off': tags[0] }, 0]),
  }
}

function value(name: string, css: string, unit = ''): MarkSpec {
  return {
    attrs: { value: {} },
    parseDOM: [{ tag: `span[data-${name}]`, getAttrs: read }],
    toDOM: ({ attrs }) => ['span', { [`data-${name}`]: '', ...data(attrs), style: `${css}: ${attrs.value}${unit}` }, 0],
  }
}

export function isAddress(link: string): boolean {
  return /^(https?:\/\/|mailto:|tel:)\S/i.test(link)
}

function imageTag({ attrs }: Node, attributes: Record<string, string> = {}): DOMOutputSpec {
  const { width, height } = attrs
  const alt = attrs.decorative ? '' : wordsToText(attrs.alt)
  const name = alt || attrs.decorative ? { alt } : { 'aria-label': 'Image without a description' }
  return ['img', { ...attributes, ...name, style: `width: ${width}pt; height: ${height}pt` }]
}

/** Other programs only get the content of a barcode. */
const barcode: Partial<NodeSpec> = { leafText: (node) => wordsToText(node.attrs.content) }

function barcodeTag(tag: string, node: Node): DOMOutputSpec {
  const { kind, content } = node.attrs
  const text = wordsToText(content)
  const name = barcodeKinds[kind as BarcodeKind].name
  return [tag, { 'data-barcode': '', ...spoken(name, text), ...data(given(node)) }, text]
}

/** Other programs get what is in a field, or something that looks like it. */
function fieldText({ attrs: { kind, value } }: Node): string {
  return kind === 'checkbox' ? '\u2610' : kind === 'radio' ? '\u25cb' : wordsToText(value) || '__________'
}

function fieldTag(tag: string, node: Node): DOMOutputSpec {
  const { kind, label, option } = node.attrs
  const names = [fieldNames[kind as FieldKind], wordsToText(label), option ?? '']
  return [tag, { 'data-form-field': '', ...spoken(...names), ...data(given(node)) }, fieldText(node)]
}

const pageFields: Record<PageField | EntryField, [name: string, example: string]> = {
  'page-number': ['Page number', '1'],
  'page-count': ['Number of pages', '2'],
  'entry-number': ['Number of the entry', '1'],
}

export const schema: Schema = new Schema({
  nodes: {
    doc: {
      content: 'header body footer (first_header first_footer)? (even_header even_footer)?',
      // Undo doesn't cover the substitutes for fonts, which come with the pages of PDFs.
      attrs: { settings: {}, substitutes: { default: {} } },
    },
    header: story('header', 'block*', 'Header'),
    body: story('div', '(block | page_break | pdf_page)+'),
    footer: story('footer', 'block*', 'Footer'),
    first_header: story('header', 'block*', 'Header of the first page'),
    first_footer: story('footer', 'block*', 'Footer of the first page'),
    even_header: story('header', 'block*', 'Header of the even pages'),
    even_footer: story('footer', 'block*', 'Footer of the even pages'),
    paragraph: {
      group: 'block',
      content: 'inline*',
      // When whole paragraphs are pasted into an empty line, they keep their format.
      definingForContent: true,
      attrs: attributes({
        style: 'normal',
        align: null,
        lineSpacing: null,
        lineHeight: null,
        spaceBefore: null,
        spaceAfter: null,
        indent: null,
        list: null,
        when: null,
        original: null,
        // Whether a header or footer keeps this line although it looks like one that nobody has used.
        isKept: false,
      }),
      parseDOM: ['p', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'li', 'blockquote', 'pre'].map((tag) => ({
        tag,
        getAttrs: (element) => readData(element) ?? { style: /^h[1-3]$/.test(tag) ? `heading${tag[1]}` : 'normal' },
      })),
      toDOM: (node) => [headingTags.get(node.attrs.style) ?? 'p', data(given(node)), 0],
    },
    /** What appears once for each entry of a list. */
    section: {
      group: 'block',
      content: '(block | page_break | pdf_page)+',
      selectable: false,
      attrs: attributes({ when: null, newPage: false }, ['repeat']),
      parseDOM: [{ tag: 'div[data-section]', getAttrs: read }],
      toDOM: (node) => ['div', { 'data-section': '', ...data(given(node)) }, 0],
    },
    page_break: {
      selectable: false,
      attrs: attributes({ when: null }),
      parseDOM: [{ tag: 'hr[data-page-break]', getAttrs: readData }],
      toDOM: (node) => ['hr', { 'data-page-break': '', 'aria-label': 'Page break', ...data(given(node)) }],
    },
    table: {
      group: 'block',
      content: 'table_row+',
      tableRole: 'table',
      isolating: true,
      selectable: false,
      attrs: attributes({
        columns: [1],
        width: 1,
        align: 'start',
        headerRows: 0,
        headerColumns: 0,
        layout: false,
        borders: 'none',
        borderColor: '#000000',
        borderWidth: 0.5,
        cellPadding: { x: 5.4, y: 3 },
        spaceAfter: 0,
        when: null,
        original: null,
      }),
      parseDOM: [{ tag: 'table', getAttrs: (element) => readData(element) ?? { ...newTable } }],
      toDOM: (node) => ['table', data(given(node)), ['tbody', 0]],
    },
    table_row: {
      content: 'table_cell*',
      tableRole: 'row',
      attrs: attributes({ repeat: null, when: null, height: 0, original: null, alternate: null }),
      parseDOM: [{ tag: 'tr', getAttrs: readData }],
      toDOM: (node) => ['tr', data(given(node)), 0],
    },
    table_cell: {
      content: 'paragraph+',
      tableRole: 'cell',
      isolating: true,
      // `prosemirror-tables` expects `colwidth`. Here, the table has the widths.
      attrs: attributes({ colspan: 1, rowspan: 1, colwidth: null, background: null, borders: {}, verticalAlign: 'top' }),
      parseDOM: ['td', 'th'].map((tag) => ({ tag, getAttrs: readCell })),
      toDOM: (node) => {
        const { colspan, rowspan, background } = node.attrs
        const style = background ? { style: `background-color: ${background}` } : {}
        return ['td', { colspan, rowspan, ...style, ...data(given(node)) }, 0]
      },
    },
    /** A page of an existing PDF. */
    pdf_page: {
      content: 'pdf_shape* pdf_frame* (figure | barcode_block | form_field_block | shape)*',
      isolating: true,
      // The editor itself selects pages and shapes, but nothing else should.
      selectable: false,
      attrs: attributes(
        {
          top: null,
          bottom: null,
          background: [],
          when: null,
          // Whether what is on the page is known. Otherwise it's only shown.
          isOpen: false,
          // Returns the shapes and frames as they were in the PDF. As long as nobody changes them, templates use the whole
          // page. It's a function because ProseMirror looks into anything else.
          found: null,
        },
        ['source', 'page', 'width', 'height'],
      ),
      // Browsers only send pasted text to a place where a cursor can be. Without the line break, some pages would have none.
      toDOM: () => ['section', ['br'], ['div', 0]],
    },
    /** Where text is on a page of a PDF. */
    pdf_frame: {
      content: '(paragraph | table)+',
      isolating: true,
      selectable: false,
      attrs: attributes({ repeat: false }, ['x', 'y', 'width', 'height']),
      toDOM: () => ['div', 0],
    },
    /** A line, an area or a picture on a page of a PDF. */
    pdf_shape: {
      selectable: false,
      attrs: attributes({ pieces: [], rigid: false, repeat: false, link: null }, ['x', 'y', 'width', 'height']),
      toDOM: () => ['hr', { 'aria-hidden': 'true' }],
    },
    /** An image with a place of its own, between paragraphs or with text around it. */
    figure: {
      group: 'block',
      attrs: attributes({ ...imageDefaults, ...placeDefaults }, ['width', 'height']),
      parseDOM: [{ tag: 'figure[data-template]', getAttrs: readImage }],
      toDOM: (node) => ['figure', data(given(node)), imageTag(node)],
    },
    /** A barcode with a place of its own. */
    barcode_block: {
      ...barcode,
      group: 'block',
      attrs: attributes({ ...barcodeDefaults, ...placeDefaults }, barcodeNeeds),
      parseDOM: [{ tag: 'div[data-barcode]', getAttrs: read }],
      toDOM: (node) => barcodeTag('div', node),
    },
    /** A field with a place of its own, which somebody can fill in or sign in the finished PDF. */
    form_field_block: {
      group: 'block',
      attrs: attributes(
        { ...fieldDefaults, ...Object.fromEntries(fieldLooks.map((name) => [name, null])), ...placeDefaults },
        fieldNeeds,
      ),
      leafText: fieldText,
      parseDOM: [{ tag: 'div[data-form-field]', getAttrs: read }],
      toDOM: (node) => fieldTag('div', node),
    },
    shape: {
      group: 'block',
      content: 'paragraph*',
      isolating: true,
      attrs: attributes(
        {
          from: 'top-left',
          fill: null,
          border: null,
          padding: { x: 7.2, y: 3.6 },
          verticalAlign: 'top',
          alt: null,
          ...placeDefaults,
        },
        ['shape', 'width', 'height'],
      ),
      parseDOM: [{ tag: 'div[data-shape]', getAttrs: read }],
      toDOM: (node) => {
        const { alt, shape } = node.attrs
        const name = wordsToText(alt) || shapeNames[shape as ShapeKind]
        return ['div', { 'data-shape': '', role: 'group', 'aria-label': name, ...data(given(node)) }, 0]
      },
    },
    text: { group: 'inline' },
    line_break: {
      group: 'inline',
      inline: true,
      selectable: false,
      leafText: () => '\n',
      parseDOM: [{ tag: 'br' }],
      toDOM: () => ['br'],
    },
    variable: {
      group: 'inline',
      inline: true,
      selectable: false,
      attrs: attributes({ format: null }, ['name']),
      leafText: (node) => `{${node.attrs.name}}`,
      parseDOM: [{ tag: 'span[data-variable]', getAttrs: read }],
      toDOM: (node) => ['span', { 'data-variable': '', ...data(given(node)) }, `{${node.attrs.name}}`],
    },
    /** The number of a page, or of an entry in what repeats. */
    page_field: {
      group: 'inline',
      inline: true,
      selectable: false,
      attrs: { field: {} },
      parseDOM: [{ tag: 'span[data-field]', getAttrs: read }],
      toDOM: (node) => {
        const [name, example] = pageFields[node.attrs.field as PageField | EntryField]
        return ['span', { 'data-field': '', ...spoken(name), ...data(node.attrs) }, example]
      },
    },
    /** An image that is part of a line of text, like a letter. */
    image: {
      group: 'inline',
      inline: true,
      attrs: attributes(imageDefaults, ['width', 'height']),
      parseDOM: [{ tag: 'img[data-template]', getAttrs: readImage }],
      toDOM: (node) => imageTag(node, data(given(node))),
    },
    /** A barcode that is part of a line of text. */
    barcode: {
      ...barcode,
      group: 'inline',
      inline: true,
      attrs: attributes(barcodeDefaults, barcodeNeeds),
      parseDOM: [{ tag: 'span[data-barcode]', getAttrs: read }],
      toDOM: (node) => barcodeTag('span', node),
    },
    /** A field that is part of a line of text. */
    form_field: {
      group: 'inline',
      inline: true,
      attrs: attributes(fieldDefaults, fieldNeeds),
      leafText: fieldText,
      parseDOM: [{ tag: 'span[data-form-field]', getAttrs: read }],
      toDOM: (node) => fieldTag('span', node),
    },
  },
  marks: {
    link: {
      attrs: { value: {} },
      inclusive: false,
      parseDOM: [
        {
          tag: 'a[href]',
          getAttrs: (element) => {
            const address = element.getAttribute('href') ?? ''
            return isAddress(address) && { value: address }
          },
        },
      ],
      toDOM: (mark) => ['a', { href: mark.attrs.value }, 0],
    },
    font: value('font', 'font-family'),
    size: value('size', 'font-size', 'pt'),
    color: value('color', 'color'),
    highlight: value('highlight', 'background-color'),
    position: {
      attrs: { value: {} },
      parseDOM: [
        { tag: 'sup', attrs: { value: 'superscript' } },
        { tag: 'sub', attrs: { value: 'subscript' } },
      ],
      toDOM: (mark) => [mark.attrs.value === 'subscript' ? 'sub' : 'sup', 0],
    },
    bold: toggle(['strong', 'b'], 'font-weight', /^(bold|bolder|[6-9]00)$/),
    italic: toggle(['em', 'i'], 'font-style', /^italic$/),
    underline: toggle(['u'], 'text-decoration', /underline/),
    strike: toggle(['s', 'del', 'strike'], 'text-decoration', /line-through/),
    /** When a piece of text is shown. Text that is typed behind it doesn't belong to it. */
    when: {
      attrs: { value: {} },
      inclusive: false,
      parseDOM: [{ tag: 'span[data-when]', getAttrs: read }],
      toDOM: ({ attrs }) => ['span', { 'data-when': '', ...data(attrs) }, 0],
    },
  },
})

type NodeName =
  | 'paragraph'
  | 'section'
  | 'page_break'
  | 'pdf_page'
  | 'pdf_frame'
  | 'pdf_shape'
  | 'table'
  | 'table_row'
  | 'table_cell'
  | 'figure'
  | 'barcode_block'
  | 'form_field_block'
  | 'shape'
  | 'line_break'
  | 'variable'
  | 'page_field'
  | 'image'
  | 'barcode'
  | 'form_field'

/** What a document is made of, by name. */
export const nodes = schema.nodes as Record<NodeName, NodeType>
export const marks = schema.marks as Record<keyof Look | 'when', MarkType>

/** Whether a mark says how text looks. Links and conditions stay when the formatting of a text goes. */
export function isLook(type: MarkType): boolean {
  return type !== marks.link && type !== marks.when
}

/** Only the marks that say how text looks. */
export function looksOf(set: readonly Mark[]): readonly Mark[] {
  return set.filter(({ type }) => isLook(type))
}

export function isBarcode(type: NodeType): boolean {
  return type === nodes.barcode || type === nodes.barcode_block
}

export function isField(type: NodeType): boolean {
  return type === nodes.form_field || type === nodes.form_field_block
}

/** An image that was copied has its content with it, as an address. Its name may mean something else here. */
function readImage(element: HTMLElement): Attrs | false {
  const attrs = readData(element)
  const picture = element.matches('img') ? element : element.querySelector('img')
  return attrs !== null && { ...attrs, ...(!attrs.variable && { source: picture?.getAttribute('src') ?? attrs.source }) }
}

function readCell(element: HTMLElement): Attrs {
  const span = (name: string) => Math.max(1, Number(element.getAttribute(name)) || 1)
  return { ...readData(element), colspan: span('colspan'), rowspan: span('rowspan') }
}

/** Before this version of the format, tabs were only spaces. */
const FIRST_WITH_TABS = 6

/** The attributes that differ from their defaults. */
export function given({ attrs, type }: Node): Attrs {
  const isUsual = ([name, value]: [string, unknown]) => isSame(value, type.spec.attrs?.[name]?.default)
  return Object.fromEntries(Object.entries(attrs).filter((entry) => !isUsual(entry)))
}

/** Compares plain data. */
export function isSame(a: unknown, b: unknown): boolean {
  if (a === b) return true
  return isObject(a) && isObject(b) && JSON.stringify(a) === JSON.stringify(b)
}

const isObject = (value: unknown) => typeof value === 'object' && value !== null

/** Whether there's a place to write between some blocks. There's none if they are only pictures, or text boxes with their own text. */
export function hasPlaceForText(blocks: readonly Node[]): boolean {
  const { paragraph, table, pdf_page, section } = nodes
  return blocks.some(({ type, children }) => {
    return [paragraph, table, pdf_page].includes(type) || (type === section && hasPlaceForText(children))
  })
}

/**
 * An empty line for the cursor. As in Word, there's always a place to write in headers and footers, also if there's nothing in them
 * or just a logo. But the line only belongs to the template if somebody uses it.
 */
export function newLine({ styles }: Settings): Node {
  return nodes.paragraph.create({ style: 'headerFooter' in styles ? 'headerFooter' : 'normal' })
}

/** Whether a header or footer ends with such a line. Tabs alone are nothing, but a line can have a format of its own. */
export function endsUnused({ type, children }: Node, settings: Settings): boolean {
  const line = children.at(-1)
  if (type === schema.nodes.body || !line?.sameMarkup(newLine(settings)) || hasPlaceForText(children.slice(0, -1))) return false
  return line.children.every(({ text }) => text !== undefined && /^\t*$/.test(text))
}

/** Whether there's nothing in a header or footer but such a line. */
export function isUnused(story: Node, settings: Settings): boolean {
  return story.childCount === 1 && endsUnused(story, settings)
}

/** Makes a document for ProseMirror from a template. */
export function toNode(template: TemplateDocument): Node {
  const { format: _format, version, header, body, footer, firstPage, evenPages, ...others } = template
  const { fontSubstitutes: substitutes = {}, page, pageNumbers, ...rest } = others
  const settings: Settings = {
    title: '',
    language: 'en-US',
    page: { ...usualPage, ...page },
    pageNumbers: { ...usualNumbers, ...pageNumbers },
    fallbackFonts: [SYMBOLS],
    inputs: [],
    sample: {},
    details: {},
    bookmarks: 'headings',
    attachments: [],
    ...rest,
  }
  const story = (name: string, blocks: Block[] = []) => {
    const children = blocks.map(blockToNode)
    if (!hasPlaceForText(children)) children.push(newLine(settings))
    // An empty line that the template has is there for a reason.
    else if (endsUnused(schema.node(name, null, children), settings)) {
      const { attrs, content } = children.pop()!
      children.push(nodes.paragraph.create({ ...attrs, isKept: true }, content))
    }
    return schema.node(name, null, children)
  }
  const text = schema.node('body', null, body.length > 0 ? body.map(blockToNode) : nodes.paragraph.create())
  const stories = [story('header', header), text, story('footer', footer)]
  for (const [name, own] of [['first', firstPage], ['even', evenPages]] as const) {
    if (own) stories.push(story(`${name}_header`, own.header), story(`${name}_footer`, own.footer))
  }
  const doc = schema.node('doc', { settings, substitutes }, stories)
  return version < FIRST_WITH_TABS ? withoutTabs(doc) : doc
}

/** The same with spaces in the place of tabs. */
function withoutTabs(node: Node): Node {
  if (node.isText) return node.text!.includes('\t') ? schema.text(node.text!.replaceAll('\t', ' '), node.marks) : node
  const children = node.children.map(withoutTabs)
  return children.every((child, i) => child === node.child(i)) ? node : node.copy(Fragment.from(children))
}

export function blockToNode(block: Block): Node {
  switch (block.type) {
    case 'paragraph':
      return paragraphToNode(block)
    case 'page-break':
      return schema.node('page_break', { when: block.when ?? null })
    case 'section': {
      const { type: _type, content = [], ...attrs } = block
      return schema.node('section', attrs, (content.length > 0 ? content : [{ type: 'paragraph' } as const]).map(blockToNode))
    }
    case 'image': {
      const { type: _type, ...attrs } = block
      return schema.node('figure', attrs)
    }
    case 'barcode': {
      const { type: _type, ...attrs } = block
      return schema.node('barcode_block', attrs)
    }
    case 'form-field': {
      const { type: _type, ...attrs } = block
      return schema.node('form_field_block', attrs)
    }
    case 'shape': {
      const { type: _type, content = [], ...attrs } = block
      return schema.node('shape', attrs, content.map(paragraphToNode))
    }
    case 'pdf-page': {
      const { type: _type, frames, shapes = [], objects = [], ...attrs } = block
      const content = [
        ...shapes.map((shape) => schema.node('pdf_shape', shape)),
        ...(frames ?? []).map(({ content, ...attrs }) => schema.node('pdf_frame', attrs, content.map(blockToNode))),
        ...objects.map(blockToNode),
      ]
      return schema.node('pdf_page', { ...attrs, isOpen: frames !== undefined }, content)
    }
    case 'table': {
      const { type: _type, rows, ...attrs } = block
      const cellToNode = ({ content = [], ...attrs }: TableCell) =>
        schema.node('table_cell', attrs, (content.length > 0 ? content : [{} as Paragraph]).map(paragraphToNode))
      const row = ({ cells, ...attrs }: Table['rows'][number]) => schema.node('table_row', attrs, cells.map(cellToNode))
      return schema.node('table', attrs, rows.map(row))
    }
  }
}

function paragraphToNode({ type: _type, content = [], ...attrs }: Paragraph): Node {
  return rememberOriginal(schema.node('paragraph', attrs, content.flatMap(inlineToNodes)))
}

function inlineToNodes(inline: Inline): Node[] {
  type Field = PageField | EntryField
  type Content = {
    text?: string
    variable?: string
    format?: Format
    field?: Field
    image?: Image
    barcode?: Barcode
    formField?: FormField
  }
  const { text, variable, format = null, field, image, barcode, formField, ...given } = inline as Content
  const look = Object.entries(given).map(([name, value]) => schema.mark(name, { value }))
  if (variable !== undefined) return [nodes.variable.create({ name: variable, format }, null, look)]
  if (field !== undefined) return [nodes.page_field.create({ field }, null, look)]
  if (image !== undefined) return [nodes.image.create(image, null, look)]
  if (barcode !== undefined) return [nodes.barcode.create(barcode, null, look)]
  if (formField !== undefined) return [nodes.form_field.create(formField, null, look)]
  return (text ?? '').split('\n').flatMap((line, i) => [
    ...(i > 0 ? [nodes.line_break.create(null, null, look)] : []),
    ...(line ? [schema.text(line, look)] : []),
  ])
}

/** The template that a document stands for. Blocks and the substitutes for fonts can be others than they are in it. */
export function fromNode(
  doc: Node,
  convert: (node: Node) => Block = blockFromNode,
  substitutes: Record<string, string> = doc.attrs.substitutes,
): TemplateDocument {
  const convertAll = (node: Node): Block => {
    if (node.type !== nodes.section || convert === blockFromNode) return convert(node)
    return { ...sectionFromNode(node), content: node.children.map(convertAll) }
  }
  const settings = doc.attrs.settings as Settings
  const blocksIn = (story: Node) => story.children.slice(0, endsUnused(story, settings) ? -1 : undefined).map(convertAll)
  const found = Object.fromEntries(doc.children.map((story) => [story.type.name, blocksIn(story)]))
  const { header, footer, first_header: firstHeader, first_footer: firstFooter, even_header: evenHeader, even_footer: evenFooter } = found
  const { details, bookmarks, attachments, pageNumbers, ...others } = settings
  const stories = {
    header,
    body: found.body!,
    footer,
    ...(firstHeader && { firstPage: { header: firstHeader, footer: firstFooter } }),
    ...(evenHeader && { evenPages: { header: evenHeader, footer: evenFooter } }),
  }
  // Text from a PDF can also be on other pages, and styles can use its fonts.
  const used = Object.keys(substitutes).length > 0 ? fontsIn([settings, stories]) : new Set()
  const needed = Object.entries(substitutes).filter(([family]) => used.has(family))
  return {
    format: 'pdf-template',
    version: 6,
    ...others,
    ...(Object.keys(details).length > 0 && { details }),
    ...(bookmarks !== 'headings' && { bookmarks }),
    ...(attachments.length > 0 && { attachments }),
    ...(!isSame(pageNumbers, usualNumbers) && { pageNumbers }),
    ...(needed.length > 0 && { fontSubstitutes: Object.fromEntries(needed) }),
    ...stories,
  }
}

/** Whether the shapes and texts of a page are still what they are in the PDF, and nothing lies between them. */
export function isUntouched({ type, attrs, children }: Node): boolean {
  if (type !== nodes.pdf_page || !attrs.found) return false
  const now = children.filter(isPartOfPdf)
  const found = (attrs.found as () => readonly Node[])()
  if (children.slice(now.length).some((object) => object.attrs.placement?.wrap === 'behind')) return false
  return now.length === found.length && found.every((node, i) => node === now[i] || node.eq(now[i]!))
}

/** Whether something on a page comes from the PDF itself. */
export function isPartOfPdf({ type }: Node): boolean {
  return type === nodes.pdf_frame || type === nodes.pdf_shape
}

/** A page of a PDF as it is there, with what lies on top of it. */
export function wholePage({ attrs, children }: Node): PdfPage {
  const { source, page, width, height, when } = attrs as PdfPage
  const objects = children.filter((node) => !isPartOfPdf(node)).map(blockFromNode) as NonNullable<PdfPage['objects']>
  return { type: 'pdf-page', source, page, width, height, ...(when && { when }), ...(objects.length > 0 && { objects }) }
}

const sectionFromNode = (node: Node): Section => ({ type: 'section', repeat: node.attrs.repeat, ...given(node), content: [] })

// Nodes never change, so what they stand for is worked out only once.
const blocks = new WeakMap<Node, Block>()

export function blockFromNode(node: Node): Block {
  let block = blocks.get(node)
  if (!block) {
    block = convertBlock(node)
    blocks.set(node, block)
  }
  return block
}

function convertBlock(node: Node): Block {
  const content = () => node.children.map(paragraphFromNode)
  switch (node.type.name) {
    case 'section':
      return { ...sectionFromNode(node), content: node.children.map(blockFromNode) }
    case 'page_break':
      return { type: 'page-break', ...given(node) }
    case 'figure':
      return { type: 'image', ...given(node) } as Block
    case 'barcode_block':
      return { type: 'barcode', ...given(node) } as Block
    case 'form_field_block':
      return { type: 'form-field', ...given(node) } as Block
    case 'shape':
      return { type: 'shape', ...given(node), ...(node.childCount > 0 && { content: content() }) } as Block
    case 'pdf_page': {
      if (!node.attrs.isOpen) return wholePage(node)
      const { isOpen: _isOpen, found: _found, ...attrs } = given(node) as PdfPage & { isOpen: true; found?: unknown }
      const part = (type: NodeType) => node.children.filter((child) => child.type === type)
      return {
        ...wholePage(node),
        ...attrs,
        shapes: part(nodes.pdf_shape).map((shape) => given(shape) as NonNullable<PdfPage['shapes']>[number]),
        frames: part(nodes.pdf_frame).map(frameFromNode),
      }
    }
    case 'table': {
      const cell = (node: Node): TableCell => ({ ...given(node), content: node.children.map(paragraphFromNode) })
      const rows = node.children.map((row) => ({ ...given(row), cells: row.children.map(cell) }))
      return { type: 'table', ...given(node), columns: node.attrs.columns, rows }
    }
    default:
      return paragraphFromNode(node)
  }
}

const frames = new WeakMap<Node, PdfFrame>()

function frameFromNode(node: Node): PdfFrame {
  let frame = frames.get(node)
  if (!frame) {
    frame = { ...given(node), content: node.children.map(blockFromNode) } as PdfFrame
    frames.set(node, frame)
  }
  return frame
}

/** A piece of a paragraph, as a template counts them: text with one look, or a single input, image and so on. */
export interface Piece {
  /** The first or only node of it. */
  node: Node
  /** Empty for everything but text. */
  text: string
  /** Where it is, from the start of the paragraph's content. */
  from: number
  to: number
}

export function piecesOf(paragraph: Node): Piece[] {
  const pieces: Piece[] = []
  paragraph.forEach((node, from) => {
    const text = node.isText ? node.text! : node.type === nodes.line_break ? '\n' : ''
    const to = from + node.nodeSize
    const last = pieces.at(-1)
    if (text && last?.text && Mark.sameSet(last.node.marks, node.marks)) {
      last.text += text
      last.to = to
    } else {
      pieces.push({ node, text, from, to })
    }
  })
  return pieces
}

function inlineFromPiece({ node, text }: Piece): Inline {
  const look = Object.fromEntries(node.marks.map((mark) => [mark.type.name, mark.attrs.value]))
  switch (node.type) {
    case nodes.variable: {
      const { name, format } = node.attrs
      return { variable: name, ...(format && { format }), ...look }
    }
    case nodes.page_field:
      return { field: node.attrs.field, ...look }
    case nodes.image:
      return { image: given(node) as Image, ...look }
    case nodes.barcode:
      return { barcode: given(node) as Barcode, ...look }
    case nodes.form_field:
      return { formField: given(node) as FormField, ...look }
    default:
      return { text, ...look }
  }
}

function paragraphFromNode(node: Node): Paragraph {
  const content = piecesOf(node).map(inlineFromPiece)
  const { original: _original, isKept: _isKept, ...attrs } = given(node)
  const original = currentOriginal(node)
  return { type: 'paragraph', ...attrs, ...(content.length > 0 && { content }), ...(original && { original }) }
}
