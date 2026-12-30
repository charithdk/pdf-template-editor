import type { Align, Block, Image, Indent, Inline, ListItem, Paragraph, Style, Table, TableCell, VerticalAlign } from '../types.js'
import { hexColor, points, round, type Css } from './css.js'
import { columnWidths, placeCells, readBorders } from './foreign-tables.js'
import { linkLook, styleLook, type TextLook } from './format.js'
import { styleFormat, usualLabel } from './paragraphs.js'
import { isAddress, isSame, newTable } from './schema.js'

/** Where pasted content goes. */
export interface PasteTarget {
  styles: Record<string, Style>
  /** The font of the template that looks like one from elsewhere, if there is one. */
  fontFor: (name: string) => string | undefined
  /** The width of the text on the page. */
  room: number
}

/** What HTML from elsewhere contains: whole paragraphs, or only text for the paragraph with the cursor. */
export type ForeignContent = { blocks: Block[] } | { inline: Inline[] }

/** What an element passes on to those inside of it. */
interface Context {
  look: Partial<TextLook>
  /** The look that text has already because of its paragraph. */
  usual: Partial<TextLook>
  /** What new paragraphs are like. */
  paragraph: Paragraph
  /** How many lists are around it. */
  depth: number
  /** Whether spaces and line ends stay as they are. */
  keepsSpaces: boolean
}

/** Word processors and spreadsheets, whose formatting is worth keeping. That of web pages rarely is. */
const officePrograms =
  /schemas-microsoft-com:office|content="?(LibreOffice|OpenOffice)|docs-internal-guid|google-sheets-html-origin|data-contrast=/i

const words = (text: string) => new Set(text.split(' '))
const blockTags = words(
  'ADDRESS ARTICLE ASIDE BLOCKQUOTE BODY CAPTION CENTER DD DETAILS DIV DL DT FIELDSET FIGCAPTION FIGURE FOOTER FORM ' +
    'H1 H2 H3 H4 H5 H6 HEADER HR LI MAIN NAV OL P PRE SECTION SUMMARY TABLE UL',
)
const skippedTags = words(
  'AUDIO BUTTON CANVAS HEAD IFRAME INPUT LINK META NOSCRIPT OBJECT SCRIPT SELECT STYLE SVG TEMPLATE TEXTAREA TITLE VIDEO',
)

const codeTags = words('CODE KBD PRE SAMP TT')

/** How many tabs an element stands for. Word says it, and Safari and Google Docs have a name for such elements. */
function countTabs(element: Element, style: string): number {
  const [, count] = /mso-tab-count:\s*(\d+)/.exec(style) ?? []
  if (count) return Math.min(Number(count), 20)
  return element.className === 'Apple-tab-span' ? element.textContent.split('\t').length - 1 : 0
}

const tagLooks: Record<string, Partial<TextLook>> = {
  B: { bold: true },
  STRONG: { bold: true },
  TH: { bold: true },
  I: { italic: true },
  EM: { italic: true },
  CITE: { italic: true },
  U: { underline: true },
  S: { strike: true },
  DEL: { strike: true },
  STRIKE: { strike: true },
  SUP: { position: 'superscript' },
  SUB: { position: 'subscript' },
}

/** Turns HTML from other programs and web pages into content for a template. */
export function readForeignHtml(html: string, target: PasteTarget): ForeignContent {
  // Line ends around these comments don't belong to the text.
  const text = html.replace(/\s*<!--StartFragment-->/, '').replace(/<!--EndFragment-->\s*/, '')
  const page = new DOMParser().parseFromString(text, 'text/html')
  const isInline = ![...page.body.querySelectorAll('*')].some((element) => blockTags.has(element.tagName))
  const blocks = new Reader(page, target, officePrograms.test(html), isInline).read(page.body)
  if (!isInline || blocks.length > 1) return { blocks }
  return { inline: (blocks[0] as Paragraph | undefined)?.content ?? [] }
}

class Reader {
  readonly #target: PasteTarget
  readonly #isOffice: boolean
  /** Whether it's part of a line, where a space at the start or end matters. */
  readonly #isInline: boolean
  /** What Word and LibreOffice say about tags and classes. */
  readonly #rules: CSSStyleRule[] = []
  readonly #known = new Map<string, Css>()
  /** The notation of the numbers in Word's lists, for those that have appeared already. */
  readonly #wordLists = new Map<string, string>()
  #blocks: Block[] = []
  #paragraph: Paragraph | undefined

  constructor(page: Document, target: PasteTarget, isOffice: boolean, isInline: boolean) {
    this.#target = target
    this.#isOffice = isOffice
    this.#isInline = isInline
    if (!isOffice) return
    const sheet = new CSSStyleSheet()
    sheet.replaceSync([...page.querySelectorAll('style')].map((style) => style.textContent).join('\n'))
    this.#rules = [...sheet.cssRules].filter((rule) => rule instanceof CSSStyleRule)
  }

  read(body: Element): Block[] {
    const paragraph: Paragraph = { type: 'paragraph' }
    return this.#collect(body, { look: {}, usual: this.#lookOf(paragraph), paragraph, depth: 0, keepsSpaces: false })
  }

  /** Reads what is in an element into blocks of its own. */
  #collect(element: Element, context: Context): Block[] {
    this.#endParagraph()
    const outer = this.#blocks
    this.#blocks = []
    this.#readChildren(element, context)
    this.#endParagraph()
    const blocks = this.#blocks
    this.#blocks = outer
    return blocks
  }

  #readChildren(element: Element, context: Context): void {
    for (const child of [...element.childNodes]) {
      if (child instanceof Text) this.#addText(child.data, context)
      else if (child instanceof HTMLElement) this.#readElement(child, context)
    }
  }

  #readElement(element: HTMLElement, outer: Context): void {
    const { tagName } = element
    const css = this.#cssOf(element)
    const style = element.getAttribute('style') ?? ''
    if (skippedTags.has(tagName) || css.display === 'none' || /mso-hide:\s*all/.test(style)) return
    if (tagName === 'BR') return this.#readBreak(element, css, outer)
    if (tagName === 'IMG') return this.#addImage(element as HTMLImageElement, css, outer)
    const tabs = countTabs(element, style)
    if (tabs > 0) return this.#add({ text: '\t'.repeat(tabs) }, outer)
    const context = { ...outer, look: { ...outer.look, ...this.#readLook(element, css, outer) } }
    if (tagName === 'PRE') context.keepsSpaces = true
    if (css['white-space']) context.keepsSpaces = css['white-space'].startsWith('pre')
    if (blockTags.has(tagName)) this.#readBlock(element, css, context, outer.look)
    // Several spaces, of which HTML would only show one. They come as a mix of ordinary and protected ones.
    else if (/mso-spacerun/.test(style) || element.className === 'Apple-converted-space') {
      this.#add({ text: element.textContent.replace(/\r\n|\s/g, ' ') }, context)
    } else this.#readChildren(element, context)
  }

  /** What the page says about an element, without what it inherits. */
  #cssOf(element: HTMLElement): Css {
    const css: Css = {}
    const add = (style: CSSStyleDeclaration) => {
      // Firefox takes vertical-align apart, and only names the parts.
      for (const name of [...style, 'vertical-align']) {
        const value = style.getPropertyValue(name)
        if (value) css[name] = value
      }
    }
    if (this.#isOffice) {
      const key = `${element.tagName}.${element.className}`
      if (!this.#known.has(key)) {
        // Rules for elements inside of others are rare here, and don't say anything important.
        const isSimple = ({ selectorText }: CSSStyleRule) => !/[^,]\s|[>+~]/.test(selectorText)
        for (const rule of this.#rules) if (isSimple(rule) && element.matches(rule.selectorText)) add(rule.style)
        this.#known.set(key, { ...css })
      }
      Object.assign(css, this.#known.get(key))
    }
    add(element.style)
    if (element.tagName === 'FONT') {
      css.color ??= element.getAttribute('color') ?? ''
      css['font-family'] ??= element.getAttribute('face') ?? ''
    }
    return css
  }

  // Text

  #lookOf({ style = 'normal' }: Paragraph): TextLook {
    return styleLook(this.#target.styles[style])
  }

  #readLook(element: HTMLElement, css: Css, { look }: Context): Partial<TextLook> {
    const { tagName } = element
    const found: Partial<TextLook> = { ...tagLooks[tagName] }
    if (codeTags.has(tagName)) found.font = this.#target.fontFor('Courier New')
    const weight = css['font-weight']
    if (weight) found.bold = weight === 'bold' || weight === 'bolder' || Number(weight) >= 600
    if (css['font-style']) found.italic = css['font-style'] === 'italic'
    const lines = css['text-decoration-line'] ?? css['text-decoration']
    if (lines?.includes('underline')) found.underline = true
    if (lines?.includes('line-through')) found.strike = true
    if (css['vertical-align'] === 'super') found.position = 'superscript'
    if (css['vertical-align'] === 'sub') found.position = 'subscript'
    if (tagName === 'A') {
      const link = element.getAttribute('href') ?? ''
      if (isAddress(link)) Object.assign(found, { link, ...(!this.#isOffice && linkLook) })
    }
    if (!this.#isOffice) return found
    found.color = hexColor(css.color) ?? look.color
    const size = points(css['font-size'], look.size)
    // Raised and lowered letters become smaller by themselves.
    if (size && size >= 1 && !found.position) found.size = Math.min(1638, round(size, 0.5))
    const fonts = (css['font-family'] ?? '').split(',').map((name) => name.trim().replace(/^["']|["']$/g, ''))
    for (const name of fonts) found.font ??= this.#target.fontFor(name)
    found.font ??= look.font
    const background = hexColor(css['background-color'])
    const isText = !blockTags.has(tagName) && tagName !== 'TD' && tagName !== 'TH'
    if (isText && background) found.highlight = background === '#FFFFFF' ? null : background
    return found
  }

  #addText(text: string, context: Context): void {
    let next = text.replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f]/g, '')
    if (context.keepsSpaces) {
      next = next.replace(/\r\n?/g, '\n')
    } else {
      next = next.replace(/[\t\n\r ]+/g, ' ')
      const before = this.#paragraph?.content?.at(-1)
      const isStart = before ? 'text' in before && /[ \n]$/.test(before.text) : !this.#isInline
      if (isStart) next = next.replace(/^ /, '')
    }
    if (next) this.#add({ text: next }, context)
  }

  /** Adds something to the paragraph, with the formatting that doesn't come from the paragraph already. */
  #add(content: { text: string } | { image: Image }, { look, usual, paragraph }: Context): void {
    const formatting = Object.entries(look).filter(([name, value]) => {
      return value !== undefined && value !== null && value !== (usual[name as keyof TextLook] ?? false)
    })
    this.#paragraph ??= structuredClone({ ...paragraph, content: [] })
    // Only the first paragraph of an entry has the bullet or number.
    if (paragraph.list) {
      delete paragraph.list.label
      delete paragraph.list.start
      paragraph.list.type = 'plain'
    }
    this.#paragraph.content!.push({ ...content, ...Object.fromEntries(formatting) })
  }

  #readBreak(element: HTMLElement, css: Css, context: Context): void {
    if (startsPage(css)) {
      this.#endParagraph()
      this.#blocks.push({ type: 'page-break' })
    } else if (!element.classList.contains('Apple-interchange-newline')) {
      this.#add({ text: '\n' }, context)
    }
  }

  /** Images are loaded later. Until then, the address stands for the image, and a size of 0 means that it's not known. */
  #addImage(element: HTMLImageElement, css: Css, context: Context): void {
    const source = element.getAttribute('src') ?? ''
    if (!/^(data:image\/|https?:|blob:|file:)/i.test(source)) return
    const size = (name: 'width' | 'height') => points(css[name]) ?? points(`${element.getAttribute(name) ?? 0}px`) ?? 0
    const [width, height] = [size('width'), size('height')]
    // Images that nobody can see only count visitors.
    if (width > 0 && height > 0 && width < 3 && height < 3) return
    const alt = element.getAttribute('alt')?.trim()
    const { link } = context.look
    this.#add({ image: { source, width, height, ...(alt && { alt }) } }, { ...context, look: { ...(link && { link }) } })
  }

  // Paragraphs

  #endParagraph(): void {
    const paragraph = this.#paragraph
    this.#paragraph = undefined
    if (!paragraph) return
    const { content = [] } = paragraph
    const last = content.at(-1)
    if (last && 'text' in last && !this.#isInline) {
      // A line break or space at the end of a paragraph isn't visible.
      last.text = last.text.replace(/ ?\n$|[ \t]+$/, '')
      // Word puts a space into empty paragraphs.
      if (content.length === 1 && last.text === '\u00a0') last.text = ''
      if (!last.text) content.pop()
    }
    if (content.length === 0) delete paragraph.content
    this.#blocks.push(paragraph)
  }

  #readBlock(element: HTMLElement, css: Css, context: Context, outer: Partial<TextLook>): void {
    const { tagName } = element
    this.#endParagraph()
    if (startsPage(css)) this.#blocks.push({ type: 'page-break' })
    if (tagName === 'TABLE') return this.#readTable(element as HTMLTableElement, context)
    if (tagName === 'UL' || tagName === 'OL') return this.#readList(element, context)
    if (tagName === 'HR') {
      const border = { color: '#808080', width: 0.75 }
      this.#blocks.push({ type: 'shape', shape: 'line', width: this.#target.room, height: 0, border, spaceAfter: 8 })
      return
    }
    const paragraph = this.#readParagraph(element, css, context)
    // A heading looks like the headings of the template, except where something in it stands out.
    const own = Object.entries(context.look).filter(([name, value]) => value !== outer[name as keyof TextLook])
    const usual = { ...this.#lookOf(paragraph), ...(this.#isHeading(paragraph) && Object.fromEntries(own)) }
    this.#readChildren(element, { ...context, paragraph, usual })
    const hasBlocks = [...element.children].some((child) => blockTags.has(child.tagName))
    if (this.#isOffice && !hasBlocks) this.#paragraph ??= paragraph
    this.#endParagraph()
  }

  #isHeading({ style }: Paragraph): boolean {
    return this.#target.styles[style ?? '']?.role?.startsWith('heading') ?? false
  }

  /** What the paragraphs in an element are like. */
  #readParagraph(element: HTMLElement, css: Css, context: Context): Paragraph {
    const style = this.#styleFor(element, css) ?? context.paragraph.style
    const paragraph: Paragraph = { ...context.paragraph, ...(style && { style }) }
    const usual = styleFormat(this.#target.styles[style ?? 'normal'])
    if (['BLOCKQUOTE', 'DD'].includes(element.tagName) && !paragraph.list) {
      paragraph.indent = { start: (paragraph.indent?.start ?? 0) + 36 }
    }
    if (!this.#isOffice) return paragraph
    const list = this.#readWordList(element)
    if (list) paragraph.list = list
    const align = readAlign(css['text-align'] ?? element.getAttribute('align'), element)
    if (align && align !== usual.align) paragraph.align = align
    if (this.#isHeading(paragraph)) return paragraph

    const spacing = { spaceBefore: points(css['margin-top']), spaceAfter: points(css['margin-bottom']) }
    for (const [name, value] of Object.entries(spacing) as ['spaceBefore' | 'spaceAfter', number | undefined][]) {
      // Entries of a list have no space between them anyway.
      if (value === undefined || value < 0 || (paragraph.list && value === 0)) continue
      if (Math.abs(value - usual[name]) > 0.2) paragraph[name] = round(value)
    }
    const lineSpacing = readLineSpacing(css['line-height'])
    if (lineSpacing && Math.abs(lineSpacing - usual.lineSpacing) > 0.02) paragraph.lineSpacing = lineSpacing
    if (paragraph.list) return paragraph
    const distance = (name: string) => round(points(css[name]) ?? 0)
    const start = Math.max(0, distance('margin-left'))
    const indent = { start, end: Math.max(0, distance('margin-right')), firstLine: Math.max(-start, distance('text-indent')) }
    if (!isSame(indent, usual.indent)) {
      paragraph.indent = Object.fromEntries(Object.entries(indent).filter(([, distance]) => distance !== 0)) as Indent
    }
    return paragraph
  }

  /** The style of the template that fits best. */
  #styleFor({ tagName, className }: HTMLElement, css: Css): string | undefined {
    const { styles } = this.#target
    const [, level] = /^H([1-6])$/.exec(tagName) ?? []
    if (level) {
      const key = `heading${level}`
      return key in styles ? key : Object.keys(styles).find((other) => styles[other]!.role === key)
    }
    if (className === 'MsoTitle' && 'title' in styles) return 'title'
    if (!this.#isOffice || tagName !== 'P' || !('noSpacing' in styles)) return undefined
    const isTight = points(css['margin-bottom']) === 0 && readLineSpacing(css['line-height']) === 1
    return isTight ? 'noSpacing' : 'normal'
  }

  // Lists

  #readList(element: HTMLElement, context: Context): void {
    const type = element.tagName === 'OL' ? 'number' : 'bullet'
    const level = Math.min(8, context.depth)
    const first = listStart(Number.parseInt(element.getAttribute('start') ?? '')) ?? 1
    // Otherwise, a list goes on with the numbers of the one directly before it.
    let start = first !== 1 || (level === 0 && this.#isAfterList()) ? first : undefined
    for (const child of [...element.children] as HTMLElement[]) {
      if (child.tagName !== 'LI') {
        // Some programs put a list directly into another one.
        this.#readElement(child, { ...context, depth: context.depth + 1 })
        continue
      }
      const css = this.#cssOf(child)
      const label = labelFor(css['list-style-type'] ?? element.getAttribute('type'), level)
      const list: ListItem = { type, level, ...(label && { label }), ...(type === 'number' && start !== undefined && { start }) }
      start = undefined
      const look = { ...context.look, ...this.#readLook(child, css, context) }
      this.#readChildren(child, { ...context, look, paragraph: { ...context.paragraph, list }, depth: context.depth + 1 })
      this.#endParagraph()
    }
  }

  #isAfterList(): boolean {
    const last = this.#blocks.at(-1)
    return last?.type === 'paragraph' && last.list !== undefined
  }

  /** Word writes lists as paragraphs that have the number or bullet as text. */
  #readWordList(element: HTMLElement): ListItem | undefined {
    const [, id, number] = /mso-list:\s*(l\d+) level(\d+)/.exec(element.getAttribute('style') ?? '') ?? []
    const isLabel = (span: Element) => /mso-list:\s*ignore/i.test(span.getAttribute('style')!)
    const label = [...element.querySelectorAll('[style]')].find(isLabel)
    if (!id || !label) return undefined
    const text = label.textContent.replace(/\s+/g, '')
    label.remove()
    const level = Math.min(8, Number(number) - 1)
    const key = `${id} ${number}`
    const known = this.#wordLists.get(key)
    const notation = known ?? notationOf(text)
    if (!notation) return { type: 'bullet', level, ...(/^[-–]$/.test(text) && { label: text }) }
    this.#wordLists.set(key, notation)
    const list: ListItem = { type: 'number', level }
    if (notation !== usualLabel(list)) list.label = notation
    const value = valueOf(text)
    if (level > 0 || value === undefined) return list
    if (known !== undefined && !this.#isAfterList()) return value === 1 ? list : { ...list, start: 'continue' }
    if (known === undefined && (value !== 1 || this.#isAfterList())) list.start = value
    return list
  }

  // Tables

  #readTable(element: HTMLTableElement, context: Context): void {
    const hasCells = (row: HTMLTableRowElement) => row.cells.length > 0
    const rows = [...element.rows].filter(hasCells)
    if (element.caption) this.#readElement(element.caption, context)
    const { cells, columns } = placeCells([...element.rows])
    if (cells.length === 0) return
    if (cells.length === 1) {
      // Not really a table, only something that holds a page together.
      this.#blocks.push(...this.#collect(cells[0]!.element, context))
      return
    }
    const { styles, room } = this.#target
    const paragraph: Paragraph = { type: 'paragraph', ...('noSpacing' in styles && { style: 'noSpacing' }) }
    const read = cells.map((cell) => this.#readCell(cell.element, { ...context, paragraph, depth: 0 }))
    const isHeading = (row: HTMLTableRowElement) => [...row.cells].every((cell) => cell.tagName === 'TH')
    const heading = element.tHead ? [...element.tHead.rows].filter(hasCells).length : rows.findIndex((row) => !isHeading(row))
    const table: Table = { type: 'table', ...newTable, columns: [], headerRows: Math.max(0, Math.min(heading, rows.length - 1)), rows: [] }
    if (/^(presentation|none)$/.test(element.getAttribute('role') ?? '')) table.layout = true

    const widthOf = (cell: Element) => points(this.#cssOf(cell as HTMLElement).width) ?? points(`${cell.getAttribute('width')}px`)
    const widths = columnWidths(cells, columns, widthOf)
    const known = widths.filter((width) => width !== undefined)
    const sum = known.reduce((sum, width) => sum + width, 0)
    table.columns = widths.map((width) => round(width || sum / known.length || 1))
    const share = round(sum / room, 0.01)
    if (this.#isOffice && known.length === columns && share < 0.97) {
      table.width = Math.max(0.05, share)
      const align = readAlign(element.getAttribute('align') ?? element.parentElement!.getAttribute('align'), element)
      if (align) table.align = align
    }
    if (this.#isOffice) {
      const borders = readBorders(cells, (cell) => this.#cssOf(cell as HTMLElement))
      Object.assign(table, borders.table)
      borders.cells.forEach((lines, i) => Object.keys(lines).length > 0 && (read[i]!.borders = lines))
      const css = this.#cssOf(cells[0]!.element)
      const [x, y] = [points(css['padding-left']), points(css['padding-top'])]
      // Spreadsheets have nearly none.
      if (x !== undefined && y !== undefined && x >= 2) table.cellPadding = { x: round(x), y: round(y) }
    }
    table.rows = rows.map(() => ({ cells: [] }))
    cells.forEach(({ row, colspan, rowspan }, i) => {
      table.rows[row]!.cells.push({ ...(colspan > 1 && { colspan }), ...(rowspan > 1 && { rowspan }), ...read[i]! })
    })
    this.#blocks.push(table)
  }

  #readCell(element: HTMLElement, outer: Context): TableCell {
    const css = this.#cssOf(element)
    const look = { ...outer.look, ...this.#readLook(element, css, outer) }
    const align = this.#isOffice && readAlign(css['text-align'] ?? element.getAttribute('align'), element)
    const paragraph: Paragraph = { ...outer.paragraph, ...(align && align !== 'start' && { align }) }
    const content = this.#collect(element, { ...outer, look, paragraph, usual: this.#lookOf(paragraph) }).flatMap(paragraphsIn)
    if (content.length === 0) content.push(paragraph)
    if (!this.#isOffice) return { content }
    const background = hexColor(css['background-color'] ?? element.parentElement!.getAttribute('bgcolor') ?? undefined)
    const verticalAlign = css['vertical-align'] ?? element.getAttribute('valign')
    return {
      ...(background && background !== '#FFFFFF' && { background }),
      ...(['middle', 'bottom'].includes(verticalAlign!) && { verticalAlign: verticalAlign as VerticalAlign }),
      content,
    }
  }
}

function startsPage(css: Css): boolean {
  return css['page-break-before'] === 'always' || ['page', 'always'].includes(css['break-before']!)
}

/** Table cells can only have paragraphs. */
function paragraphsIn(block: Block): Paragraph[] {
  if (block.type === 'paragraph') return [block]
  return block.type === 'table' ? block.rows.flatMap((row) => row.cells.flatMap((cell) => cell.content ?? [])) : []
}

function readAlign(value: string | null | undefined, element: Element): Align | undefined {
  const isRtl = element.closest('[dir]')?.getAttribute('dir') === 'rtl'
  switch (value?.toLowerCase()) {
    case 'start':
    case 'end':
    case 'center':
    case 'justify':
      return value.toLowerCase() as Align
    case 'left':
      return isRtl ? 'end' : 'start'
    case 'right':
      return isRtl ? 'start' : 'end'
    default:
      return undefined
  }
}

/** Word writes percentages of the font's own line height. Others write multiples of the font size, which is less. */
function readLineSpacing(value: string = ''): number | undefined {
  const number = Number.parseFloat(value)
  if (value === 'normal') return 1
  const lines = value.endsWith('%') ? number / 100 : /^[\d.]+$/.test(value) ? number / 1.2 : NaN
  return lines >= 0.1 && lines <= 100 ? round(lines, 0.01) : undefined
}

const labels = new Map(
  Object.entries({
    decimal: '1.',
    1: '1.',
    'lower-alpha': 'a.',
    'lower-latin': 'a.',
    a: 'a.',
    'upper-alpha': 'A.',
    'upper-latin': 'A.',
    A: 'A.',
    'lower-roman': 'i.',
    i: 'i.',
    'upper-roman': 'I.',
    I: 'I.',
    disc: '•',
    circle: '◦',
    square: '▪',
  }),
)

function labelFor(type: string | null | undefined, level: number): string | undefined {
  const label = labels.get(type ?? '')
  const isUsual = label === usualLabel({ type: 'bullet', level }) || label === usualLabel({ type: 'number', level })
  return isUsual ? undefined : label
}

/** `3.2.` is `1.1.`, and `c)` is `a)`. Bullets have none. */
function notationOf(label: string): string | undefined {
  const [, before = '', number = '', after = ''] = /^(\(?)([a-z\d.]*[a-z\d])([.)]?)$/i.exec(label) ?? []
  // Word writes the letter o for round bullets.
  if (!number || label === 'o') return undefined
  if (/^\d+(\.\d+)+$/.test(number)) return `1.1${after || '.'}`
  if (/^\d+$/.test(number)) return `${before}1${after || '.'}`
  const isUpper = number === number.toUpperCase()
  const isRoman = /^([ivx]|[ivxlcdm]{2,})$/i.test(number)
  if (!isRoman && number.length > 1) return undefined
  return `${before}${isRoman ? (isUpper ? 'I' : 'i') : isUpper ? 'A' : 'a'}${after || '.'}`
}

/** The numbers with which lists can start in a template. */
function listStart(number: number): number | undefined {
  return number >= 0 && number < 1_000_000 ? number : undefined
}

/** The number that a label stands for, if that's easy to tell. */
function valueOf(label: string): number | undefined {
  const [number] = /\d+(?=\D*$)/.exec(label) ?? []
  if (number) return listStart(Number(number))
  const [letter] = /^[a-z](?=[.)]*$)/i.exec(label.replace('(', '')) ?? []
  if (!letter) return undefined
  return /[ivx]/i.test(letter) ? (letter.toLowerCase() === 'i' ? 1 : undefined) : letter.toLowerCase().charCodeAt(0) - 96
}
