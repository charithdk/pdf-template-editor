import type { Node } from 'prosemirror-model'
import type { Command } from 'prosemirror-state'
import { expect, test, vi } from 'vitest'
import { addPage, removePage, setRepeated } from '../src/editor/blocks.js'
import { conditionTargets, setCondition, type TargetKind } from '../src/editor/conditions.js'
import { setLook } from '../src/editor/format.js'
import { addInput, setSample } from '../src/editor/input-commands.js'
import { Layout } from '../src/editor/layout.js'
import { inputFromSelection, makeInput, makeList } from '../src/editor/new-inputs.js'
import { addToBarcode, imageFor, insertFloating, newBarcode, newShape, onItsOwn } from '../src/editor/objects.js'
import { BODY } from '../src/editor/places.js'
import { repeatTargets, setRepeat } from '../src/editor/repeating.js'
import { nodes } from '../src/editor/schema.js'
import { Reader } from '../src/reader.js'
import { loadTemplate, workshopOf, type PdfTemplate } from '../src/template.js'
import type { Block, Condition, PdfPage, Section } from '../src/types.js'
import { contentOf, expectSameTemplate, file, pdf } from './files.js'
import { moveTo, run, show, type } from './notation.js'
import { edit, edited, find, open } from './opened.js'
import { print } from './print.js'

/** Puts something on the first page. It moves with the text there, unless it's fixed. */
function put(node: Node, x: number, y: number, isFixed = false): Command {
  const inText = isFixed ? undefined : { x, y }
  return insertFloating(node, { story: BODY, block: 0, isOnPdf: true, onPage: { x, y }, inText })
}

/** Makes the selected text an input with this name. */
const use = (name: string): Command => (state, dispatch) => makeInput({ ...inputFromSelection(state, print)!, name })(state, dispatch)

const pageOf = ({ document }: PdfTemplate, index = 0) => document.body[index] as PdfPage

test('an invoice becomes a template whose table grows', async () => {
  const template = await loadTemplate(pdf('invoice'))
  expect([template.title, template.document.language]).toEqual(['Invoice 2026-118', 'en'])
  expect(pageOf(template).frames).toBeUndefined()
  const opened = await edit(template)
  const items = [
    ['Description', 'Quantity', 'Price', 'Amount'],
    ['Oak shelves, oiled, 240 × 30 cm', '12', '86.00', '1,032.00'],
    ['Reading bench with a drawer below the seat and a back that folds down', '2', '340.00', '680.00'],
    ['Fitting, two days', '2', '420.00', '840.00'],
  ]
  expect(show(opened)).toContainEqual(items)

  const code = onItsOwn(newBarcode('qr', { width: 56, height: 56 }), { spaceAfter: 0, placement: { wrap: 'square' } })
  const frame = { shape: 'rounded-rectangle', width: 380, height: 44, fill: '#FFF6DA', placement: { wrap: 'behind' } }
  const state = run(
    opened,
    ...[find('2026-118'), use('invoice.number')],
    ...[find('4 December 2026'), use('invoice.date')],
    ...[find('Harbour Books Ltd'), use('customer.name')],
    ...[find('Fitting'), makeList(print)],
    ...[find('£3,062.40'), use('total')],
    ...[find('last week'), type('this week')],
    ...[put(newShape('text-box', 400, true), 262, 52, true), type('Copy for our files')],
    ...[put(code, 485, 505), addToBarcode('invoice.number')],
    put(nodes.shape.create(frame, nodes.paragraph.create()), 38, 506),
  )
  expect(show(state)).toContainEqual([items[0], ['{items.description}', '{items.quantity}', '{items.price}', '{items.amount}']])
  await expectSameTemplate(edited(template, state), 'invoice-from-pdf')
})

test('one page becomes a template for many invoices', async () => {
  const template = await loadTemplate(pdf('invoice'))
  workshopOf(template).assets.added.push({ name: 'images/logo.png', image: file('parity/images/logo.png') })
  const only = (kind: TargetKind, when: Condition): Command => (state, dispatch) =>
    setCondition(conditionTargets(state).targets.findIndex((target) => target.kind === kind), when)(state, dispatch)
  const repeatPage: Command = (state, dispatch) =>
    setRepeat(repeatTargets(state).targets.findIndex(({ kind }) => kind === 'page'), 'invoices')(state, dispatch)
  const fields = [{ name: 'paid', type: 'boolean' }, { name: 'logo', type: 'image' }] as const
  const logo = onItsOwn(imageFor('invoices.logo', { width: 44, height: 44 }), { spaceAfter: 0, placement: { wrap: 'front' } })
  const state = run(
    await edit(template),
    addInput(undefined, { name: 'invoices', type: 'list', fields: [...fields] }),
    ...[find('2026-118'), repeatPage, use('number')],
    // What becomes an input there is a field of the invoices, and the list is one inside of theirs.
    ...[find('4 December 2026'), use('date')],
    ...[find('Harbour Books Ltd'), use('customer')],
    ...[find('Fitting'), makeList(print)],
    ...[find('£3,062.40'), use('total')],
    ...[find('Please pay within'), only('blocks', { all: [{ input: 'invoices.paid', is: 'no' }] })],
    ...[put(newShape('text-box', 400, true), 262, 52, true), type('Paid, thank you!'), only('object', { all: [{ input: 'invoices.paid', is: 'yes' }] })],
    ...[put(logo, 500, 40, true), setSample('invoices', 'logo', 'images/logo.png')],
  )
  const next = edited(template, state)
  const [section] = next.document.body as [Section]
  expect([section.type, section.repeat, section.content!.map(({ type }) => type)]).toEqual(['section', 'invoices', ['pdf-page']])
  expect(next.inputs.map(({ name, fields }) => [name, fields!.map(({ name, type }) => `${name}: ${type}`)])).toEqual([
    ['invoices', ['paid: boolean', 'logo: image', 'number: text', 'date: date', 'customer: text', 'items: list', 'total: number']],
  ])
  await expectSameTemplate(next, 'invoices-from-pdf')
})

test('a statement shows its header and page numbers on further pages', async () => {
  const template = await loadTemplate(pdf('statement'))
  const opened = await edit(template)
  expect(show(opened).filter((text) => String(text).startsWith('Page'))).toEqual(Array(2).fill('Page <page-number> of <page-count>'))

  const note = /^This statement lists everything .* please call us\.$/
  const text = show(opened).find((text) => note.test(String(text))) as string
  const state = run(
    opened,
    ...[find('Tideway Bank'), setRepeated(true, [1, 2])],
    ...[find('Account 1200 4471'), setRepeated(true, [1, 2])],
    ...[find(text), use('note')],
  )
  await expectSameTemplate(edited(template, state), 'statement-from-pdf')
})

test('pages that nobody changes stay whole', async () => {
  const template = await loadTemplate(pdf('statement'))
  const opened = await edit(template)
  expect(edited(template, opened).document.body).toEqual(template.document.body)

  // That includes pages with something on top of them.
  const box = newShape('rectangle', 400, true)
  const [first, second] = edited(template, run(opened, put(box, 300, 100))).document.body as PdfPage[]
  expect([first!.frames, first!.objects?.length, second!.frames, second!.objects]).toEqual([undefined, 1, undefined, undefined])

  // Page numbers change with the number of pages. Then every page with one is taken apart.
  const longer = edited(template, run(opened, moveTo(0, 0), addPage(-1)))
  const pages = longer.document.body.filter((block) => block.type === 'pdf-page')
  expect(pages.map(({ frames }) => frames !== undefined)).toEqual([true, true])
  const text = contentOf(await longer.render({}))
  expect(text.match(/\/Type\s*\/Page\b/g)).toHaveLength(3)
})

test('only the text that somebody changes is written again', async () => {
  const template = await loadTemplate(pdf('invoice'))
  const state = run(await edit(template), find('30 days'), type('14 days'))
  const linesWithout = (blocks: Block[]): string[] =>
    blocks.flatMap((block) => {
      if (block.type === 'table') return block.rows.flatMap((row) => row.cells.flatMap(({ content }) => linesWithout(content ?? [])))
      if (block.type !== 'paragraph') return []
      const text = (block.content ?? []).map((run) => ('text' in run ? run.text : '')).join('')
      const kept = (block.original?.lines ?? []).filter((line) => line.pieces?.length)
      return kept.reverse().reduce((rest, { from, to }) => rest.slice(0, from) + rest.slice(to), text) || []
    })
  const frames = pageOf(edited(template, state)).frames!
  expect(frames.flatMap(({ content }) => linesWithout(content))).toEqual([
    'Please pay within 14 days and mention the invoice number. If something isn’t right ',
  ])
})

test('text with a font of the PDF can also be on other pages', async () => {
  const template = await loadTemplate(pdf('invoice'))
  const opened = await edit(template)
  const [[font, substitute]] = Object.entries(opened.doc.attrs.substitutes) as [[string, string]]
  // Nothing in the PDF has the letter "ç", so its font hasn't got it.
  const state = run(opened, addPage(1), setLook({ font }), type('Façade'))
  const next = edited(template, state)
  expect(pageOf(next).frames).toBeUndefined()
  expect(next.document.fontSubstitutes).toEqual({ [font]: substitute })
  expect(contentOf(await next.render({})).match(/\/Type\s*\/Page\b/g)).toHaveLength(2)
  // Without that text, nobody needs the font.
  expect(edited(template, run(opened, addPage(1), type('Façade'))).document.fontSubstitutes).toBeUndefined()
})

test('text with a font of the PDF looks the same when it comes back', async () => {
  const { state, engine } = await open(await loadTemplate(pdf('invoice')))
  const written = run(state, find('last week'), type('façade'))
  const empty = run(written, addPage(1), moveTo(0, 0), removePage)
  expect(show(empty)).toEqual(['|'])
  const layout = new Layout(engine, written.doc, false)
  const lines = () => layout.page(0).layers[1].text.map((line) => layout.line(0, line))
  const before = lines()
  // Everything is laid out again if the settings change, here without any text.
  layout.open(empty.doc, false)
  expect(lines().flatMap(({ runs }) => runs)).toEqual([])
  layout.update(written.doc, false, BODY)
  expect(lines()).toEqual(before)
})

test('locked PDFs need their password', async () => {
  for (const options of [{}, { password: 'wrong' }]) {
    await expect(loadTemplate(pdf('locked'), options)).rejects.toMatchObject({ code: 'password-needed' })
  }
  const template = await loadTemplate(pdf('locked'), { password: 'secret' })
  expect(template.title).toBe('Contract')
  expect(show(await edit(template))[1]).toBe('|Contract')
  // The template and what comes from it aren't locked any more.
  const opened = await loadTemplate(await template.toFile())
  expect(Buffer.from(await opened.render({})).includes('/Encrypt')).toBe(false)
})

test('the picture of a scanned page stays, with something on top', async () => {
  const template = await loadTemplate(new File([new Uint8Array(pdf('scan'))], 'Scan of 4 May.pdf'))
  expect(template.title).toBe('Scan of 4 May')
  const state = run(await edit(template), put(newShape('text-box', 400, true), 60, 700), type('Paid on 6 May'))
  expect(show(state)).toEqual(['<page>', '<rectangle front: Paid on 6 May|>'])
  const next = edited(template, state)
  expect(pageOf(next).frames).toBeUndefined()
  const made = Buffer.from(await next.render({}))
  const picture = (file: Buffer) => file.subarray(file.indexOf('\xff\xd8\xff', 0, 'latin1'), file.indexOf('\xff\xd9', 0, 'latin1'))
  expect(picture(made).equals(picture(pdf('scan')))).toBe(true)
})

test('a page that can’t be read is shown as it is, or with a message', async () => {
  const errors = vi.spyOn(console, 'error').mockReturnValue(undefined)
  const [source] = workshopOf(await loadTemplate(pdf('statement'))).assets.pdfs.values()
  const fail = () => {
    throw new Error('The PDF reader failed.')
  }
  await source!.open()
  const read = vi.spyOn(Reader.prototype, 'page').mockImplementationOnce(fail)
  expect([source!.pieces(0), source!.isOpen, source!.isWhole(0)]).toEqual([undefined, false, true])
  await source!.open()
  const { pieces } = source!.pieces(0)!
  expect(pieces.flat().length).toBeGreaterThan(10)
  // The next page can't even be drawn.
  read.mockImplementationOnce(fail)
  expect(source!.pieces(1)).toBeUndefined()
  await source!.open()
  const drawn = vi.spyOn(Reader.prototype, 'draw').mockImplementationOnce(fail)
  const message = [['text', expect.objectContaining({ '#': 'This page can’t be shown here, but it will be in the PDF.' })]]
  expect(source!.pieces(1)!.pieces).toEqual([message])
  // It isn't tried again, and the first page is still there.
  expect([source!.pieces(1)!.pieces, source!.pieces(0)!.pieces]).toEqual([[message], pieces])
  expect([errors.mock.calls.length, drawn.mock.calls.length]).toEqual([3, 1])
  vi.restoreAllMocks()
})

test('a PDF that carries its template opens with it', async () => {
  const template = await loadTemplate(pdf('statement'))
  const next = edited(template, run(await edit(template), find('Account statement'), use('title')))
  const made = await next.render({ title: 'Statement for December' }, { includeTemplate: true })
  const opened = await loadTemplate(made)
  expect(opened.document).toEqual(next.document)
  const date = new Date('2026-12-23T10:00:00Z')
  expect(await opened.render({ title: 'B' }, { date })).toEqual(await next.render({ title: 'B' }, { date }))
  // Without the template inside, it's a PDF like any other.
  const plain = await loadTemplate(await next.render({ title: 'Statement for December' }))
  expect(pageOf(plain)).toMatchObject({ type: 'pdf-page', page: 0 })
  expect(show(await edit(plain))).toContain('Statement for December')
})
