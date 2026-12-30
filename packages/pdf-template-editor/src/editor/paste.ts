import { DOMSerializer, Fragment, Slice, type Attrs, type Mark, type Node, type ResolvedPos } from 'prosemirror-model'
import { NodeSelection, Plugin, type EditorState, type Transaction } from 'prosemirror-state'
import { CellSelection, handlePaste as pasteCells, isInTable, selectedRect } from 'prosemirror-tables'
import type { EditorView } from 'prosemirror-view'
import type { Inline, Paragraph } from '../types.js'
import { belongingsOf, readBelongings, withBelongings, type Belongings } from './belongings.js'
import { introduceCopies } from './fields.js'
import { readForeignHtml, type PasteTarget } from './foreign-html.js'
import { sampleOf } from './inputs.js'
import { inLine } from './objects.js'
import { BODY, boxAround, canHaveFields, frameAround, isObject, isSection, storyAt } from './places.js'
import { blockToNode, isAddress, isField, marks, newTable, nodes, schema, type Settings } from './schema.js'
import { isOnPdf, selectedPart, settingsOf, startAbove } from './select.js'
import { dressNewCells, fillCells, isFromPdf } from './tables.js'
import { makeRoomForText } from './typing.js'
import { apart } from './undo.js'

const { paragraph, table, table_row, page_break, page_field, figure, barcode_block, form_field, form_field_block } = nodes
const { shape, section, image, pdf_page, pdf_frame } = nodes

/** What the clipboard needs from the editor. */
export interface PasteHost {
  settings: () => Settings
  pasteTarget: () => PasteTarget
  /** The content of an image as an address that other programs can read. */
  imageAddress: (name: string) => string
  /** Inserts images from files. */
  insertImages: (files: File[]) => void
  /** Puts an image, barcode or shape on top of the page of a PDF. */
  insertOnPdf: (object: Node) => void
  /** Makes room for text where there's none yet on such a page. */
  makeRoomOnPdf: () => boolean
  /** Puts images into the template that are only known by an address yet, and says what they are called there. */
  adoptImages: (images: Node[], rtf: string) => Map<Node, Node | undefined> | Promise<Map<Node, Node | undefined>>
  /** Says that something didn't work. */
  notify: (notice: string) => void
}

/** Whether something is an image that is always the same, and not one from the data. */
const hasSource = ({ type, attrs }: Node) => (type === image || type === figure) && !attrs.variable

/** Copying and pasting. What comes from elsewhere is made to fit the template. */
export function clipboard(host: PasteHost): Plugin {
  // What the content brings along that is being pasted. All functions below are called one after the other for it.
  let belongings: Belongings | undefined
  return new Plugin({
    props: {
      transformCopied: (slice, view) => unwrap(slice, view.state),
      clipboardSerializer: new ClipboardSerializer(host),
      clipboardTextSerializer: (slice) => toText(slice.content),
      clipboardTextParser: (text, $context, _isPlain, view) => {
        belongings = undefined
        const isNew = text.trim() !== '' && selectedPart(view.state) && host.makeRoomOnPdf()
        return parseText(text, isNew ? view.state.selection.$from : $context)
      },
      transformPastedHTML: (html) => {
        belongings = isOwn(html) ? findBelongings(html, host.pasteTarget()) : undefined
        return isOwn(html) ? html : adaptHtml(html, host.pasteTarget())
      },
      transformPasted: (slice, view) => {
        const { content } = slice
        const hasText = content.textBetween(0, content.size).trim() !== ''
        if (hasText && selectedPart(view.state) && !goesOnTop(content, view.state)) host.makeRoomOnPdf()
        const target = host.pasteTarget()
        if (!canHaveFields(view.state.selection.$from) && hasField(content)) {
          host.notify('Fields to fill in only work in the text of the pages, not in what is on every page.')
        }
        return adapt(slice, view.state, { ...target, styles: { ...belongings?.styles, ...target.styles } })
      },
      handlePaste: (view, event, slice) => {
        const files = [...(event.clipboardData?.files ?? [])].filter((file) => file.type.startsWith('image/'))
        if (files.length > 0 && !slice.content.textBetween(0, slice.content.size).trim()) {
          host.insertImages(files)
          return true
        }
        const images = imagesIn(slice.content)
        const adopted = images.length > 0 ? host.adoptImages(images, event.clipboardData?.getData('text/rtf') ?? '') : new Map()
        const brought = belongings
        const finish = (adopted: Map<Node, Node | undefined>) => {
          const next = replaceImages(slice, adopted)
          if (goesOnTop(next.content, view.state)) host.insertOnPdf(next.content.firstChild!)
          else insert(view, event, next, brought)
        }
        if (adopted instanceof Promise) void adopted.then((adopted) => !view.isDestroyed && finish(adopted))
        else finish(adopted)
        return true
      },
      // What was copied before stays, because there's nothing in the drawings and pages of PDFs that could be pasted.
      handleDOMEvents: { copy: ignoreParts, cut: ignoreParts },
    },
  })
}

function ignoreParts({ state }: EditorView, event: ClipboardEvent): boolean {
  if (!selectedPart(state)) return false
  event.preventDefault()
  return true
}

/** Whether this is a single image, barcode or shape that has its place on a page of a PDF, and not in the text there. */
function goesOnTop({ childCount, firstChild }: Fragment, state: EditorState): boolean {
  return childCount === 1 && isObject(firstChild!) && isOnPdf(state)
}

function insert(view: EditorView, event: ClipboardEvent, slice: Slice, belongings?: Belongings): void {
  if (slice.size === 0) return
  const { state } = view
  const dispatch = (tr: Transaction) => {
    introduceCopies(tr, state.doc)
    const settings = settingsOf(state)
    const next = belongings ? withBelongings(settings, belongings) : settings
    view.dispatch(apart(next === settings ? tr : tr.setDocAttribute('settings', next)))
  }
  const paste = (tr: Transaction) => dispatch(tr.scrollIntoView().setMeta('paste', true))
  // The cells of a table that is pasted into another one go into the cells there.
  if (isInTable(state)) {
    const rows = rowsOf(slice)
    if (rows && isFromPdf(selectedRect(state).table)) return paste(fillCells(state, rows))
    const pasteTable = (tr: Transaction) => dispatch(dressNewCells(state, tr))
    if (pasteCells({ state, dispatch: pasteTable } as EditorView, event, slice)) return
  }
  const tr = makeRoomForText(state)
  if (tr) paste(tr.replaceSelection(slice))
}

function rowsOf({ content }: Slice): readonly Node[] | undefined {
  const { firstChild: first, childCount } = content
  if (first?.type === table_row) return content.content
  return first?.type === table && childCount === 1 ? first.children : undefined
}

// Copying

/** Only whole paragraphs, rows and cells keep their format. Part of one is just text for wherever it's pasted. */
function unwrap(slice: Slice, state: EditorState): Slice {
  const { doc, selection } = state
  if (selection instanceof CellSelection || selection instanceof NodeSelection) return slice
  const start = startAbove(state)
  if (start !== undefined) return doc.slice(start, selection.to)
  let { content, openStart, openEnd } = slice
  while (openStart > 0 && openEnd > 0 && content.childCount === 1) {
    content = content.firstChild!.content
    openStart--
    openEnd--
  }
  // The pages of PDFs and the text blocks there are only places. What is in them is just text that follows each other.
  for (const edge of ['firstChild', 'lastChild'] as const) {
    let places = 0
    for (let node = content[edge]; node && (isPlace(node) || isSection(node)); node = node[edge]) places += Number(isPlace(node))
    if (edge === 'firstChild') openStart = Math.max(0, openStart - places)
    else openEnd = Math.max(0, openEnd - places)
  }
  return new Slice(Fragment.from(content.content.flatMap(textIn)), openStart, openEnd)
}

const isPlace = ({ type }: Node) => type === pdf_page || type === pdf_frame

/** What is left of something without the places in it. */
function textIn(node: Node): Node[] {
  if (isSection(node)) return [node.copy(Fragment.from(node.children.flatMap(textIn)))]
  if (!isPlace(node)) return [node]
  return (node.type === pdf_page ? node.children.filter(isPlace) : node.children).flatMap(textIn)
}

/** Whether the editor has written this HTML, in this window or another one. */
const isOwn = (html: string) => html.includes('data-pm-slice') && html.includes('data-template')

/** What HTML from this editor brings along, with fonts that there are here. */
function findBelongings(html: string, { fontFor, styles: { normal } }: PasteTarget): Belongings | undefined {
  const page = new DOMParser().parseFromString(html, 'text/html')
  const found = readBelongings(page.querySelector<HTMLElement>('[data-belongings]')?.dataset.belongings ?? '')
  if (!found) return undefined
  const styles = Object.entries(found.styles).map(([key, style]) => {
    return [key, { ...style, font: fontFor(style.font) ?? normal!.font }] as const
  })
  return { ...found, styles: Object.fromEntries(styles) }
}

/** Writes HTML that also contains the images, and what else the content needs in another template. */
class ClipboardSerializer extends DOMSerializer {
  readonly #host: PasteHost

  constructor(host: PasteHost) {
    const nodes = DOMSerializer.nodesFromSchema(schema)
    const withContent = (name: string) => (node: Node) => {
      const { dom } = DOMSerializer.renderSpec(document, nodes[name]!(node)) as { dom: HTMLElement }
      const picture = dom instanceof HTMLImageElement ? dom : dom.querySelector('img')!
      const { source, variable } = node.attrs
      // Elsewhere, images from the data are the ones of the sample.
      const shown = variable ? sampleOf(host.settings(), variable) : source
      if (typeof shown === 'string') picture.src = host.imageAddress(shown)
      return dom
    }
    super({ ...nodes, image: withContent('image'), figure: withContent('figure') }, DOMSerializer.marksFromSchema(schema))
    this.#host = host
  }

  override serializeFragment(
    fragment: Fragment,
    options: { document?: Document } = {},
    target?: HTMLElement | DocumentFragment,
  ): HTMLElement | DocumentFragment {
    if (target) return super.serializeFragment(fragment, options, target)
    const result = (options.document ?? document).createDocumentFragment()
    if (fragment.firstChild?.isInline) {
      // ProseMirror writes notes for pasting into the first element, so text needs one around it.
      const wrapper = result.ownerDocument.createElement('span')
      wrapper.setAttribute('data-template', '{}')
      result.append(super.serializeFragment(fragment, options, wrapper))
    } else {
      super.serializeFragment(fragment, options, result)
    }
    markTabs(result)
    const belongings = belongingsOf(fragment, this.#host.settings())
    result.firstElementChild?.setAttribute('data-belongings', JSON.stringify(belongings))
    return result
  }
}

/** Other programs only take a tab for more than a space if it's marked like this, as Safari and Google Docs do it. */
function markTabs(content: DocumentFragment): void {
  const { ownerDocument: page } = content
  const walker = page.createTreeWalker(content, NodeFilter.SHOW_TEXT)
  const texts: Text[] = []
  while (walker.nextNode()) texts.push(walker.currentNode as Text)
  for (const text of texts) {
    const parts = text.data.split(/(\t)/).filter(Boolean)
    if (!parts.includes('\t')) continue
    const marked = parts.map((part) => {
      if (part !== '\t') return part
      const tab = page.createElement('span')
      tab.className = 'Apple-tab-span'
      tab.style.whiteSpace = 'pre'
      tab.textContent = part
      return tab
    })
    text.replaceWith(...marked)
  }
}

/** Paragraphs become lines, and cells are separated by tabs, as spreadsheets expect it. */
function toText(content: Fragment): string {
  return content.content
    .map((node) => {
      if (node.isLeaf) return node.text ?? node.type.spec.leafText?.(node) ?? ''
      if (node.isTextblock) return toText(node.content)
      const cells = node.type === table_row
      return node.children.map((child) => toText(Fragment.from(child))).join(cells ? '\t' : '\n')
    })
    .join(content.firstChild?.isInline ? '' : '\n')
}

// Pasting

/** Text without formatting looks like the paragraph where it goes. */
function parseText(text: string, $context: ResolvedPos): Slice {
  const lines = text.replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f]/g, '').split(/\r\n?|\n/)
  // Text from Word ends with a line end if whole paragraphs were copied.
  if (lines.length > 1 && lines.at(-1) === '') lines.pop()
  const marks = $context.marks()
  const { parent } = $context
  const { list, ...attrs } = parent.isTextblock ? parent.attrs : {}
  const { start: _start, ...entry } = list ?? {}
  const paragraphs = lines.map((line) =>
    paragraph.create({ ...attrs, list: list ? entry : null, original: null }, line ? schema.text(line, marks) : null),
  )
  return lines.length === 1 ? new Slice(paragraphs[0]!.content, 0, 0) : new Slice(Fragment.from(paragraphs), 1, 1)
}

/** Turns HTML from elsewhere into the form in which the editor itself copies. */
function adaptHtml(html: string, target: PasteTarget): string {
  const content = readForeignHtml(html, target)
  const nodes = 'inline' in content ? toInline(content.inline) : Fragment.from(content.blocks.map(blockToNode))
  const holder = document.implementation.createHTMLDocument().createElement('div')
  DOMSerializer.fromSchema(schema).serializeFragment(nodes, { document: holder.ownerDocument }, holder)
  // Paragraphs at the edges can become one with the text around them. The note also keeps spaces there.
  const isOpen = (node: Node | null) => Number(node?.type === paragraph)
  // ProseMirror puts text in a <div> into a paragraph of its own.
  const tag = 'inline' in content ? 'span' : 'div'
  return `<${tag} data-pm-slice="${isOpen(nodes.firstChild)} ${isOpen(nodes.lastChild)} []">${holder.innerHTML}</${tag}>`
}

const toInline = (content: Inline[]) => blockToNode({ type: 'paragraph', content } satisfies Paragraph).content

/** Makes pasted content fit the place where it goes. */
function adapt(slice: Slice, state: EditorState, target: PasteTarget): Slice {
  const { firstChild: first, childCount } = slice.content
  const fit = (content: Fragment) => fitting(content, state, target)
  if (first?.type === table_row) {
    const rows = fit(slice.content)
    if (isInTable(state)) return new Slice(rows, slice.openStart, slice.openEnd)
    const columns = Array.from({ length: first.childCount }, () => 1)
    return new Slice(Fragment.from(table.create({ ...newTable, columns }, rows)), 0, 0)
  }
  if (first?.type === table && childCount === 1 && isInTable(state)) {
    // Its cells go into those of the table around the cursor.
    return new Slice(Fragment.from(first.copy(fit(first.content))), slice.openStart, slice.openEnd)
  }
  if (goesOnTop(slice.content, state)) return slice
  const content = fit(slice.content)
  if (content.eq(slice.content)) return slice
  const { openStart, openEnd } = Slice.maxOpen(content)
  return new Slice(content, Math.min(slice.openStart, openStart), Math.min(slice.openEnd, openEnd))
}

/** Leaves out what can't be where it is pasted. */
function fitting(fragment: Fragment, state: EditorState, target: PasteTarget): Fragment {
  const { styles } = target
  const { $from } = state.selection
  const inBody = storyAt($from) === BODY
  const frame = frameAround($from)
  // Cells and text boxes only have paragraphs. Images and barcodes get one that looks like the one around the cursor.
  const inBox = isInTable(state) || boxAround($from) !== undefined
  // The text blocks of PDFs can also have tables.
  const onlyText = inBox || frame !== undefined
  const canFillIn = canHaveFields($from)
  const around = $from.parent.isTextblock ? { ...$from.parent.attrs, original: null } : null
  const isUsable = ({ type, attrs: { value } }: Mark) => {
    return type === marks.font ? target.fontFor(value) === value : type !== marks.link || isAddress(value) || frame !== undefined
  }
  const fit = (node: Node, isShaded = false): Node[] => {
    const children = () => Fragment.from(node.children.flatMap((child) => fit(child, isShaded || Boolean(node.attrs.shading))))
    switch (node.type) {
      case page_field:
        return inBody && !frame?.node.attrs.repeat && node.attrs.field !== 'entry-number' ? [] : [node]
      case page_break:
        return inBody && !onlyText ? [node] : []
      case section: {
        const content = children()
        return onlyText || content.size === 0 ? [...content.content] : [node.copy(content)]
      }
      case table:
        return inBox ? textblocksIn(node).flatMap((text) => fit(text)) : [node.copy(children())]
      case shape:
        return onlyText ? textblocksIn(node).flatMap((text) => fit(text)) : [node.copy(children())]
      case form_field:
        return canFillIn ? [node] : []
      case form_field_block:
        if (!canFillIn) return []
      case figure:
      case barcode_block:
        return onlyText ? [paragraph.create(around, inLine(node))] : [node]
      case paragraph: {
        const style = Object.hasOwn(styles, node.attrs.style) ? node.attrs.style : 'normal'
        if (frame) return [paragraph.create({ ...node.attrs, style }, children())]
        const isAlone = isExact(node) && !isShaded
        return [paragraph.create({ ...withoutPlace(node), style }, isAlone ? readable(children()) : children())]
      }
      default: {
        const next = node.marks.every(isUsable) ? node : node.mark(node.marks.filter(isUsable))
        return [node.isLeaf ? next : next.copy(children())]
      }
    }
  }
  return Fragment.from(fragment.content.flatMap((node) => fit(node)))
}

/** On pages of PDFs, the format of a paragraph says exactly where its text is. */
const isExact = (paragraph: Node) => paragraph.attrs.lineHeight !== null

/** Elsewhere, only its spaces matter. */
function withoutPlace(paragraph: Node): Attrs {
  if (!isExact(paragraph)) return paragraph.attrs
  const { lineHeight: _lineHeight, indent: _indent, spaceBefore, spaceAfter, ...attrs } = paragraph.attrs
  const positive = (space: number | null) => space && Math.max(0, space)
  return { ...attrs, spaceBefore: positive(spaceBefore), spaceAfter: positive(spaceAfter) }
}

/** The dark areas of a PDF aren't copied, and light text can't be read without them. So it gets the usual colour. */
function readable(content: Fragment): Fragment {
  const isPale = ({ type, attrs: { value } }: Mark) => {
    const [red, green, blue] = [1, 3, 5].map((at) => parseInt(String(value).slice(at, at + 2), 16)) as [number, number, number]
    return type === marks.color && 0.3 * red + 0.6 * green + 0.1 * blue > 200
  }
  return Fragment.from(content.content.map((node) => node.mark(node.marks.filter((mark) => !isPale(mark)))))
}

function textblocksIn(node: Node): Node[] {
  return node.isTextblock ? [node] : node.children.flatMap(textblocksIn)
}

function hasField(content: Fragment): boolean {
  let isThere = false
  content.descendants(({ type }) => {
    isThere ||= isField(type)
    return !isThere
  })
  return isThere
}

function imagesIn(content: Fragment): Node[] {
  const images: Node[] = []
  content.descendants((node) => {
    if (hasSource(node)) images.push(node)
  })
  return images
}

/** Puts in the images as they are known in the template. Those that could not be loaded go. */
function replaceImages(slice: Slice, adopted: Map<Node, Node | undefined>): Slice {
  if (adopted.size === 0) return slice
  const replace = (fragment: Fragment): Fragment =>
    Fragment.from(
      fragment.content.flatMap((node) => {
        if (adopted.has(node)) return adopted.get(node) ?? []
        return node.isLeaf ? node : node.copy(replace(node.content))
      }),
    )
  const content = replace(slice.content)
  const { openStart, openEnd } = Slice.maxOpen(content)
  return new Slice(content, Math.min(slice.openStart, openStart), Math.min(slice.openEnd, openEnd))
}
