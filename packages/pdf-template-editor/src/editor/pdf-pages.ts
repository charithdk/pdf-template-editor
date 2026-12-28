import type { Node } from 'prosemirror-model'
import { NodeSelection, type Transaction } from 'prosemirror-state'
import type { Assets } from '../assets.js'
import { PDF_STYLE, pdfStyle } from '../blank.js'
import type { Engine } from '../engine.js'
import { PdfSource, type PageParts } from '../pdfs.js'
import type { Block, PdfPage, TemplateDocument } from '../types.js'
import { withDescriptions } from './descriptions.js'
import { BODY, blocksOf, storyNode, storyStart, type NodeAt } from './places.js'
import { blockFromNode, blockToNode, fromNode, isPartOfPdf, isUntouched, nodes, wholePage, type Settings } from './schema.js'
import { cursorAt } from './select.js'

const { page_field, pdf_page } = nodes

/** All pages of PDFs in a template, also those in sections. */
function pagesIn(blocks: Block[]): PdfPage[] {
  return blocks.flatMap((block) => {
    return block.type === 'pdf-page' ? [block] : block.type === 'section' ? pagesIn(block.content ?? []) : []
  })
}

/** Gets ready to show and change the pages of existing PDFs in a template. */
export async function openPdfs({ pdfs }: Assets, engine: Engine, { body }: TemplateDocument): Promise<void> {
  for (const block of pagesIn(body)) {
    const { source, page, frames } = block
    if (!pdfs.has(source)) pdfs.set(source, new PdfSource(engine.call('pdf', source), 0))
    if (frames) pdfs.get(source)!.use(page)
  }
  if (pdfs.size === 0) return
  const families = engine.json<{ family: string }[]>('fonts').map(({ family }) => family)
  await Promise.all([...pdfs.values()].map((pdf) => pdf.open(families)))
}

/** The pages of PDFs in the text, by their numbers there. */
export function pdfPages(doc: Node): Map<number, NodeAt> {
  const pages = new Map<number, NodeAt>()
  const start = storyStart(doc, BODY)
  blocksOf(storyNode(doc, BODY)).forEach(({ node, pos }, number) => {
    if (node.type === pdf_page) pages.set(number, { node, pos: start + pos })
  })
  return pages
}

/** Fills pages with what the reader has found on them, so that it can be edited. Nobody has to undo that. */
export function fillPages(tr: Transaction, found: Map<Node, PageParts>, substitutes: Record<string, string>): Transaction {
  const { selection } = tr
  for (const { node, pos } of [...pdfPages(tr.doc).values()].reverse()) {
    const parts = found.get(node)
    if (!parts) continue
    const { attrs, content } = openPage(node, parts)
    tr.setNodeMarkup(pos, null, attrs).insert(pos + 1, content)
  }
  const settings = tr.doc.attrs.settings as Settings
  if (!(PDF_STYLE in settings.styles)) {
    tr.setDocAttribute('settings', { ...settings, styles: { ...settings.styles, [PDF_STYLE]: pdfStyle } })
  }
  const known = tr.doc.attrs.substitutes as Record<string, string>
  const hasNew = Object.keys(substitutes).some((family) => !(family in known))
  if (hasNew) tr.setDocAttribute('substitutes', { ...substitutes, ...known })
  const isSelected = selection instanceof NodeSelection && found.has(selection.node)
  if (isSelected) tr.setSelection(cursorAt(tr.doc, tr.mapping.map(selection.from, -1) + 1))
  return tr.setMeta('addToHistory', false).setMeta(FILLS, true)
}

/** A page with what the reader has found on it, but not what the template has put there. */
function openPage(page: Node, parts: PageParts): Node {
  const { source, page: number } = page.attrs as PdfPage
  const { attrs, content } = blockToNode({ source, page: number, frames: [], ...parts })
  return pdf_page.create({ ...attrs, found: () => content.content }, content)
}

/**
 * The template that a document stands for. Pages of PDFs that nobody has changed are in it as a whole, unless they show
 * page numbers that can be others now. The PDFs keep the other pages in pieces from now on.
 */
export function templateFrom(edited: Node, pdfs: ReadonlyMap<string, PdfSource>): TemplateDocument {
  const doc = withDescriptions(edited)
  const blocks = blocksOf(storyNode(doc, BODY))
  const isUnchanged = (node: Node) => node.type === pdf_page && (!node.attrs.isOpen || isUntouched(node))
  // With pages that repeat or aren't always there, the numbers depend on the data.
  const hasOldNumber = ({ attrs }: Node, index: number) => {
    return attrs.page === index && !attrs.when && pdfs.get(attrs.source)?.pageCount === blocks.length
  }
  const isSamePdf = blocks.every(({ node, sections }, index) => {
    return sections.length === 0 && isUnchanged(node) && hasOldNumber(node, index)
  })
  const convert = (node: Node) => {
    if (!isUnchanged(node)) return blockFromNode(node)
    const numbered = isSamePdf ? undefined : withNumbers(node, pdfs)
    return numbered ? blockFromNode(numbered) : wholePage(node)
  }
  const substitutes = [...pdfs.values()].map((pdf) => pdf.substitutes)
  const document = fromNode(doc, convert, Object.assign({}, ...substitutes, doc.attrs.substitutes))
  for (const { frames, source, page } of pagesIn(document.body)) if (frames) pdfs.get(source)?.use(page)
  return document
}

/** Pages with everything that's on them, if there are page numbers among that. */
const numbered = new WeakMap<Node, Node | null>()

function withNumbers(page: Node, pdfs: ReadonlyMap<string, PdfSource>): Node | null {
  const known = numbered.get(page)
  if (known !== undefined) return known
  let all: Node | undefined = page
  if (!page.attrs.isOpen) {
    const pdf = pdfs.get(page.attrs.source)
    if (!pdf?.isOpen) return null
    const parts = pdf.takeApart(page.attrs.page)
    const opened = parts && openPage(page, parts)
    all = opened?.copy(opened.content.append(page.content))
  }
  let hasNumbers = false
  all?.descendants(({ type }) => {
    hasNumbers ||= type === page_field
    return !hasNumbers
  })
  const found = all && hasNumbers ? all : null
  numbered.set(page, found)
  return found
}

/** Marks transactions that change nothing in the template. */
export const FILLS = 'fills pages'

/** The shapes and text blocks of a page, without what lies on top of it. */
export const partsOf = (page: Node): Node[] => page.children.filter(isPartOfPdf)
