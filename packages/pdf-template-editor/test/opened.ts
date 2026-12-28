import type { Node } from 'prosemirror-model'
import { TextSelection, type Command, type EditorState } from 'prosemirror-state'
import { fillPages, openPdfs, pdfPages, templateFrom } from '../src/editor/pdf-pages.js'
import { Engine } from '../src/engine.js'
import { fontsIn } from '../src/fonts.js'
import type { PageParts } from '../src/pdfs.js'
import { makeTemplate, workshopOf, type PdfTemplate } from '../src/template.js'
import { openDocument } from './notation.js'

export interface Opened {
  state: EditorState
  engine: Engine
}

/**
 * Starts editing a template and takes the pages of its PDFs apart, like the editor does with those that people see: all of
 * them, or only the first ones.
 */
export async function open(template: PdfTemplate, count: number = Infinity): Promise<Opened> {
  const { assets } = workshopOf(template)
  await assets.need(fontsIn(template.document))
  const engine = await Engine.start(assets, { withPdfs: false })
  await openPdfs(assets, engine, template.document)
  const state = openDocument(template.document)
  const found = new Map<Node, PageParts>()
  for (const { node } of [...pdfPages(state.doc).values()].slice(0, count)) {
    const { source, page, isOpen } = node.attrs
    const parts = isOpen ? undefined : assets.pdfs.get(source)!.takeApart(page)
    if (parts) found.set(node, parts)
  }
  const substitutes = Object.assign({}, ...[...assets.pdfs.values()].map((pdf) => pdf.substitutes))
  await assets.need([...Object.values<string>(substitutes), ...fontsIn([...found.values()])])
  return { state: state.apply(fillPages(state.tr, found, substitutes)), engine }
}

export const edit = async (template: PdfTemplate): Promise<EditorState> => (await open(template)).state

/** The template after it was edited. */
export function edited(template: PdfTemplate, state: EditorState): PdfTemplate {
  const workshop = workshopOf(template)
  return makeTemplate(templateFrom(state.doc, workshop.assets.pdfs), workshop)
}

/** Selects the first place with this text. */
export function find(text: string): Command {
  return ({ doc, tr }, dispatch) => {
    let from: number | undefined
    doc.descendants((node, pos) => {
      const at = node.isTextblock ? node.textBetween(0, node.content.size, '', ' ').indexOf(text) : -1
      if (at >= 0) from ??= pos + 1 + at
    })
    dispatch?.(tr.setSelection(TextSelection.create(doc, from!, from! + text.length)))
    return true
  }
}
