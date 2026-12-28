import type { Command, EditorState, Transaction } from 'prosemirror-state'
import { afterEach, describe, expect, test, vi } from 'vitest'
import { blankDocument } from '../src/blank.js'
import { Checks, type Checked, type FoundProblem } from '../src/editor/checks.js'
import { setOption } from '../src/editor/fields.js'
import { spanOf, type Span } from '../src/editor/paths.js'
import * as repairs from '../src/editor/repairs.js'
import { settingsOf } from '../src/editor/select.js'
import { smallestHeading } from '../src/editor/tables.js'
import { createTemplate, type Finding, type Review, type Table, type TemplateDocument } from '../src/generate.js'
import { file, sharedImages } from './files.js'
import { bodyOf, inputs, moveTo, open, openDocument, paragraph, run, type, type Text } from './notation.js'
import * as opened from './opened.js'

type GetReview = (document: TemplateDocument) => Review

const nothing: Review = { standards: [], findings: [] }
const finding: Finding = { path: '', code: 'low-contrast', message: 'It is hard to read', level: 'warning', standards: [] }

/** What the checks need from an editor. */
class Bench implements Checked {
  state: EditorState
  isBusy = false
  reviews = 0
  restarts = 0
  shown: Span[] = []
  readonly checks: Checks = new Checks(this)
  readonly files = {
    pdfs: new Map(),
    hasFailed: false,
    review: (document: TemplateDocument): Review => {
      this.reviews += 1
      return this.#getReview(document)
    },
  }
  readonly #getReview: GetReview

  constructor(state: EditorState, getReview: GetReview) {
    this.state = state
    this.#getReview = getReview
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
  }

  run(command: Command): void {
    command(this.state, (tr) => this.apply(tr))
  }

  apply(tr: Transaction): void {
    const { state, transactions } = this.state.applyTransaction(tr)
    this.state = state
    this.checks.follow(transactions)
  }

  show(span: Span): void {
    this.shown.push(span)
  }

  async restart(): Promise<void> {
    this.restarts += 1
    this.files.hasFailed = false
  }

  /** Starts to listen, and says what is found at once. */
  watch(): FoundProblem[] {
    this.checks.subscribe(() => {})
    vi.runAllTimers()
    return this.problems
  }

  get problems(): FoundProblem[] {
    return this.checks.getSnapshot()?.problems ?? []
  }

  /** The text in the places of a problem. */
  textIn({ id }: FoundProblem): string[] {
    return this.checks.spansOf(id).map(({ from, to }) => this.state.doc.textBetween(from, to))
  }
}

afterEach(() => void vi.useRealTimers())

const names = (problems: FoundProblem[]) => problems.map(({ code, subject }) => (subject ? `${code}: ${subject.text}` : code))

test('lists what is wrong in a template, with its places', async () => {
  const faults: TemplateDocument = JSON.parse(file('parity/templates/faults.json').toString())
  const { state, engine } = await opened.open(await createTemplate(faults, { images: sharedImages() }))
  const editor = new Bench(state, (document) => engine.json('review_document', JSON.stringify(document)))
  const problems = editor.watch()
  // The two radio buttons need no labels, because the text around them says what they are for.
  expect(names(problems)).toEqual([
    'missing-title',
    'missing-description: Image',
    'missing-description: Image',
    'missing-description: photo',
    'missing-label: people',
    'missing-table-heading: “Tour, Price, {tours.time}, {tours.price}”',
    'missing-headings',
    'hard-to-scan: Code 128: TOUR-2027',
    'hard-to-scan: QR code: https://lighthouse.example',
    'bad-barcode: EAN-13: {ticket}',
    'low-contrast: “Open day at the lighthouse”',
    'low-contrast: “Tickets are nearly gone!”',
    'low-contrast: Style “Note”',
    'missing-letter: “{guide}”',
    'low-contrast: “Tour”',
    'private-sign',
    'low-contrast: “See you there!”',
  ])
  expect(editor.checks.getSnapshot()).toMatchObject({ standards: ['PDF/A-3a', 'PDF/A-4', 'PDF/A-4f'], hasFailed: false })
  const [title, hills, logo] = problems
  expect([title!.places, hills!.subject!.image, logo!.subject!.image]).toEqual([0, 'images/hills.jpg', 'images/logo.png'])
  // The place is selected.
  editor.checks.show(hills!.id)
  editor.checks.show(title!.id)
  expect(editor.shown).toEqual([spanOf(state.doc, 'body[3]')])
})

test('names a table by what is in it', () => {
  const rows = [['Place and date', '', 'Signature'], ['', '', '']]
  const cells = (texts: string[]) => ({ cells: texts.map((text) => ({ content: [paragraph(text)] })) })
  const state = openDocument({ ...blankDocument(), body: [{ type: 'table', columns: [2, 1, 2], rows: rows.map(cells) }, paragraph('End')] })
  const editor = new Bench(state, () => ({ standards: [], findings: [{ ...finding, path: 'body[0]' }] }))
  expect(names(editor.watch())).toEqual(['low-contrast: “Place and date, Signature”'])
})

test('says which buttons still have no answer', () => {
  const editor = new Bench(open('Which tour? <field: radio tour>', 'Snack: <field: radio snack>  Tea'), () => nothing)
  const [nameless, ...others] = editor.watch()
  expect(names([nameless!, ...others])).toEqual(['missing-answer: tour'])
  expect(nameless).toMatchObject({ level: 'warning', standards: [], places: 1 })
  editor.checks.repair(repairs.at(editor.checks.placeOf(nameless!.id)!.pos, setOption('Morning')))
  vi.runAllTimers()
  expect(editor.problems).toEqual([])
})

describe('while people edit', () => {
  /** The same finding for each path. */
  const at = (...paths: string[]) => paths.map((path) => ({ ...finding, path }))
  const body: Text[] = ['Apples', 'Bananas', 'Cherries']

  test('problems stay the same, and know where they are', () => {
    let found = at('body[1]', 'body[2]')
    const editor = new Bench(open(...body), () => ({ standards: [], findings: found }))
    const [bananas, cherries] = editor.watch()
    editor.run(moveTo(0, 6))
    editor.run(type(' and pears'))
    editor.run(moveTo(1, 7))
    editor.run(type(' and figs'))
    expect([editor.textIn(bananas!), editor.textIn(cherries!)]).toEqual([['Bananas and figs'], ['Cherries']])
    expect(editor.problems).toEqual([bananas, cherries])
    // Another one comes in front of them, and one is solved.
    found = at('body[0]', 'body[2]')
    vi.runAllTimers()
    const [apples, same] = editor.problems
    expect([same!.id, same!.subject]).toEqual([cherries!.id, { text: '“Cherries”' }])
    expect([bananas!.id, cherries!.id]).not.toContain(apples!.id)
    // What is deleted has no place any more.
    const { from, to } = editor.checks.spansOf(apples!.id)[0]!
    editor.apply(editor.state.tr.delete(from, to))
    expect([editor.checks.spansOf(apples!.id), editor.checks.placeOf(apples!.id)]).toEqual([[], undefined])
    editor.checks.show(apples!.id)
    expect(editor.shown).toEqual([])
  })

  test('problems without a place stay the same, too', () => {
    const editor = new Bench(open(...body), () => ({ standards: [], findings: at('title') }))
    const [before] = editor.watch()
    editor.run(type('More '))
    vi.runAllTimers()
    expect(editor.problems).toEqual([before])
    expect(before).toMatchObject({ places: 0, subject: undefined })
  })

  test('one problem can have several places', () => {
    const several = { ...finding, path: 'body[0]', alsoAt: ['body[2]', 'styles.normal'] }
    const editor = new Bench(open(...body), () => ({ standards: [], findings: [several] }))
    const [problem] = editor.watch()
    expect([problem!.places, editor.textIn(problem!)]).toEqual([2, ['Apples', 'Cherries']])
    for (const index of [0, 1, 2]) editor.checks.show(problem!.id, index)
    expect(editor.shown.map(({ from }) => from)).toEqual(['body[0]', 'body[2]', 'body[0]'].map((path) => spanOf(editor.state.doc, path)!.from))
  })

  test('nothing is checked before they stop', () => {
    const editor = new Bench(open(...body), () => nothing)
    editor.watch()
    expect(editor.reviews).toBe(1)
    for (const letter of 'Plums') {
      editor.run(type(letter))
      vi.advanceTimersByTime(500)
    }
    // Moving the cursor doesn't change the document.
    editor.run(moveTo(2, 0))
    expect(editor.reviews).toBe(1)
    vi.advanceTimersByTime(300)
    expect(editor.reviews).toBe(2)
    vi.runAllTimers()
    expect(editor.reviews).toBe(2)
    // After a repair, nobody has to wait.
    editor.checks.repair(type('!'))
    vi.advanceTimersByTime(0)
    expect(editor.reviews).toBe(3)
  })

  test('nothing is checked if nobody wants to know', () => {
    const editor = new Bench(open(...body), () => ({ standards: [], findings: at('body[1]') }))
    editor.run(type('More '))
    vi.runAllTimers()
    expect([editor.reviews, editor.checks.getSnapshot()]).toEqual([0, undefined])
    const stop = editor.checks.subscribe(() => {})
    vi.runAllTimers()
    expect(editor.problems).toHaveLength(1)
    // Who comes back before anything has changed finds the same.
    stop()
    editor.checks.subscribe(() => {})()
    vi.runAllTimers()
    expect([editor.reviews, editor.problems.length]).toEqual([1, 1])
    editor.run(type('More '))
    vi.runAllTimers()
    expect([editor.reviews, editor.checks.getSnapshot()]).toEqual([1, undefined])
  })
})

test('waits for fonts that are still on their way', () => {
  const editor = new Bench(open('Text'), () => nothing)
  editor.isBusy = true
  editor.checks.subscribe(() => {})
  vi.advanceTimersByTime(5000)
  expect([editor.reviews, editor.checks.getSnapshot()]).toEqual([0, undefined])
  editor.isBusy = false
  vi.runAllTimers()
  expect([editor.reviews, editor.problems]).toEqual([1, []])
})

test('says when it does not work, and goes on after the next edit', () => {
  const logged = vi.spyOn(console, 'error').mockImplementation(() => {})
  let isBroken = true
  const editor: Bench = new Bench(open('Text'), () => {
    editor.files.hasFailed = isBroken
    if (isBroken) throw new Error('unreachable')
    return nothing
  })
  expect(editor.watch()).toEqual([])
  expect(editor.checks.getSnapshot()).toMatchObject({ hasFailed: true, standards: [] })
  expect([editor.restarts, logged.mock.calls.length]).toEqual([1, 1])
  isBroken = false
  editor.run(type('More '))
  vi.runAllTimers()
  expect(editor.checks.getSnapshot()).toMatchObject({ hasFailed: false })
  expect(editor.restarts).toBe(1)
  logged.mockRestore()
})

test('gives texts, barcodes and fields another colour', () => {
  const state = open('Dear {customer.name}, your cat', '* An entry', '<barcode: 123>', '<form-field: text a>', 'End')
  const spans = ['body[0].content[1]', 'body[1]', 'body[2]', 'body[3]'].map((path) => spanOf(state.doc, path)!)
  const color = '#102030'
  expect(bodyOf(run(state, repairs.recolor(spans, color)))).toMatchObject([
    { content: [{ text: 'Dear ' }, { variable: 'customer.name', color }, { text: ', your cat' }] },
    { content: [{ text: 'An entry', color }] },
    { color },
    { color },
    { content: [{ text: 'End' }] },
  ])
  const [greeting] = bodyOf(run(state, repairs.recolor(spans, color)))
  expect(JSON.stringify(greeting).split(color)).toHaveLength(2)
})

test('puts another image in the place of several', () => {
  const state = open('<image>', 'In the text <pic>', '<image>', 'End')
  const spans = ['body[0]', 'body[1].content[1]'].map((path) => spanOf(state.doc, path)!)
  const source = 'images/new.png'
  // They stay as wide as they are.
  expect(bodyOf(run(state, repairs.replaceImages(spans, { name: source, width: 200, height: 50 })))).toMatchObject([
    { source, width: 100, height: 25 },
    { content: [{ text: 'In the text ' }, { image: { source, width: 20, height: 5 } }] },
    { source: 'images/a.png', width: 100, height: 50 },
    { content: [{ text: 'End' }] },
  ])
})

test('knows how many rows the heading of a table needs', () => {
  const smallest = (state: EditorState) => smallestHeading(state.doc.child(1).firstChild!)
  expect(smallest(open([['Tea', '3'], ['Cake', '5']]))).toBe(1)
  const cell = (text: string, rowspan = 1) => ({ rowspan, content: [{ type: 'paragraph' as const, content: [{ text }] }] })
  const rows = [{ cells: [cell('Name', 2), cell('Price')] }, { cells: [cell('in euros')] }, { cells: [cell('Tea'), cell('3')] }]
  const table = (rows: Table['rows']) => {
    return openDocument({ ...blankDocument(), inputs, body: [{ type: 'table', columns: [1, 1], rows }] })
  }
  expect(smallest(table(rows))).toBe(2)
  expect(smallest(table(rows.map((row) => ({ ...row, repeat: 'items' }))))).toBe(0)
})

test('makes the data have what a description needs', () => {
  const state = open('Text')
  const words = [{ text: 'By ' }, { variable: 'customer.name' }, { variable: 'items.name' }, { variable: 'customer.name' }]
  const optional = (state: EditorState) => repairs.optionalInputs(settingsOf(state), words)
  expect([optional(state), repairs.optionalInputs(settingsOf(state), 'By {nobody}')]).toEqual([['customer.name', 'items.name'], []])
  const next = run(state, repairs.requireInput('items.name'))
  expect(optional(next)).toEqual(['customer.name'])
  expect(settingsOf(next).inputs[1]!.fields![1]).toEqual({ name: 'name', type: 'text', required: true })
  expect(optional(run(next, repairs.requireInput('customer.name')))).toEqual([])
  expect(repairs.requireInput('gone')(state)).toBe(false)
})

test('takes missing letters from more fonts', () => {
  const { fallbackFonts } = settingsOf(run(open('Text'), repairs.useFallbacks(['Tajawal']), repairs.useFallbacks(['Tajawal', 'Noto Sans'])))
  expect(fallbackFonts).toEqual(['Template Symbols', 'Tajawal', 'Noto Sans'])
})
