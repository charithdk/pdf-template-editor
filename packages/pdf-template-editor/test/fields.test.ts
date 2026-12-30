import { Fragment, Slice } from 'prosemirror-model'
import type { Command, EditorState } from 'prosemirror-state'
import { expect, test } from 'vitest'
import { describePdfPage, setRepeated } from '../src/editor/blocks.js'
import { descriptionsOf, releaseLabels, withDescriptions } from '../src/editor/descriptions.js'
import * as fields from '../src/editor/fields.js'
import { changeSize, clearLook, setLook, sharedLook } from '../src/editor/format.js'
import { freeName } from '../src/editor/inputs.js'
import { canInsertVariable, insertFormField, insertVariable } from '../src/editor/insert.js'
import { moveInText, putInText, putIntoLine } from '../src/editor/objects.js'
import { BODY, fieldsOf, HEADER, storyStart, toPosition } from '../src/editor/places.js'
import { fromNode, given } from '../src/editor/schema.js'
import { describeText } from '../src/editor/snapshot.js'
import { toggleHeadingRow } from '../src/editor/tables.js'
import { insertText, splitParagraph } from '../src/editor/typing.js'
import { wordsToText } from '../src/editor/words.js'
import type { FormField, FormFieldBlock, Input, Paragraph, PdfFrame } from '../src/types.js'
import { file } from './files.js'
import { moveTo, open, openDocument, openWith, pick, run, select, show, type, type Text } from './notation.js'
import { frame, pdfDocument, pdfPage, text } from './pdf.js'

const { changeField, introduceCopies, setLabel, setName, setOption, setOptions } = fields
const add = (kind: fields.NewField) => insertFormField(fields.newField(kind, 400))

/** What the text around each field says about it: its label, and what a radio button stands for. */
function described({ doc }: EditorState): string[] {
  const found = descriptionsOf(doc)
  return fieldsOf(doc).map(({ node, pos }) => {
    const { label, option } = found.get(pos)!
    return [`${node.attrs.name}: ${wordsToText(label)}`, ...(option === null ? [] : [option])].join(' > ')
  })
}

const around = (...body: Text[]) => described(open(...body))
/** The same with a heading row in the table that comes first. */
const inTable = (rows: string[][], ...below: Text[]) => described(run(open(rows, ...below), toggleHeadingRow))

test('fields are about the text in front of them', () => {
  expect(around('Your name: <field: text a>')).toEqual(['a: Your name'])
  expect(around('Your name ____ <field: text a>   Date of birth: <field: text b>')).toEqual(['a: Your name', 'b: Date of birth'])
  // Only the first of them gets the label.
  expect(around('Phone', '<field: text a> <field: text b>')).toEqual(['a: Phone', 'b: '])
  expect(around('Dear {customer.name}, your phone: <field: text a>')).toEqual(['a: Dear {customer.name}, your phone'])
  const long = 'We need some details from you before we can go on with your request, which can take some time'
  expect(around(`${long}. Your phone: <field: text a>`)).toEqual(['a: Your phone'])
  expect(around(`${long} <field: text a>`)).toEqual(['a: '])
  // Without a text in its line, it's about the one above.
  expect(around('Your name', '<field: text a>')).toEqual(['a: Your name'])
  expect(around('heading1: Your address', '<form-field: text a>')).toEqual(['a: Your address'])
  expect(around('Your name', '', '<field: text a>', 'Below')).toEqual(['a: '])
  expect(around('Above', '<form-field square: text a>', 'Your name')).toEqual(['a: Your name'])
})

test('signatures are about who signs', () => {
  expect(around('Signature', '<form-field: signature a>', 'Thank you')).toEqual(['a: Signature'])
  expect(around('<form-field: signature a>', 'Ada Lovelace')).toEqual(['a: Ada Lovelace'])
  expect(around('Yours sincerely,', '<form-field: signature a>', 'Ada Lovelace, Director')).toEqual(['a: Ada Lovelace, Director'])
  expect(around('Yours sincerely,', '<form-field: signature a>')).toEqual(['a: Yours sincerely'])
})

test('fields in tables are about the cell in front of them, or the heading', () => {
  expect(around([['Name', '<field: text a>', 'Phone', '<field: text b>']])).toEqual(['a: Name', 'b: Phone'])
  expect(around([['Name\n<field: text a>', 'Phone\n<field: text b>']])).toEqual(['a: Name', 'b: Phone'])
  const people = [['', 'Birthday', 'Swims'], ['Ada', '<field: text a>', '<field: checkbox b>']]
  expect(inTable(people)).toEqual(['a: Ada, Birthday', 'b: Ada, Swims'])
  expect(inTable([['Name', 'Birthday'], ['<field: text a>', '<field: text b>']])).toEqual(['a: Name', 'b: Birthday'])
  expect(around('Your cats', [['<field: text a>'], ['<field: text b>']])).toEqual(['a: Your cats', 'b: Your cats'])
})

test('boxes are about the text behind them', () => {
  expect(around('<field: checkbox a>  Tea   <field: checkbox b>  Coffee.')).toEqual(['a: Tea', 'b: Coffee'])
  expect(around('Do you agree? <field: checkbox a>')).toEqual(['a: Do you agree?'])
  expect(around([['<field: checkbox a>', 'Tea'], ['<field: checkbox b>', 'Coffee']])).toEqual(['a: Tea', 'b: Coffee'])
})

test('radio buttons are answers to a question', () => {
  const line = '<field: radio a>  Tea   <field: radio a>  Coffee'
  expect(around(`A drink: ${line}`)).toEqual(['a: A drink > Tea', 'a: A drink > Coffee'])
  expect(around(line)).toEqual(['a:  > Tea', 'a:  > Coffee'])
  // Answers are the same for everybody, so inputs aren't part of them.
  const tours = ['<field: radio a>  In the morning', '<field: radio a>  In the evening, {customer.name}']
  expect(around('Which tour?', ...tours)).toEqual(['a: Which tour? > In the morning', 'a: Which tour? > In the evening'])
  expect(around('Which one?', '<field: radio a = Two>', '<field: radio a>  Two', '<field: radio a>')).toEqual([
    'a: Which one? > Two',
    'a: Which one? > Option 2',
    'a: Which one? > Option 3',
  ])
  const down = [['<field: radio a>', 'Tea'], ['<field: radio a>', 'Coffee']]
  expect(around('A drink', down)).toEqual(['a: A drink > Tea', 'a: A drink > Coffee'])
  const across = (name: string) => [`<field: radio ${name}>`, `<field: radio ${name}>`]
  expect(inTable([['How was it?', 'Good', 'Bad'], ['Food', ...across('a')], ['Music', ...across('b')]])).toEqual([
    'a: Food > Good',
    'a: Food > Bad',
    'b: Music > Good',
    'b: Music > Bad',
  ])
})

test('on pages of PDFs, fields are about the text that they are close to', () => {
  const place = (kind: FormFieldBlock['kind'], name: string, x: number, y: number, width = 100, height = 14) => {
    return { type: 'form-field', kind, name, width, height, placement: { wrap: 'front', x, y } } as FormFieldBlock
  }
  const page = pdfPage([
    frame([text('Your name:', 100)]),
    frame([text('Street, number', 140)]),
    frame([text('Place ____________________ Date ____________________', 200)], { width: 300 }),
    frame([text('I agree', 240)], { x: 70 }),
    frame([text('Signature', 330)]),
  ])
  const objects = [
    place('text', 'name', 110, 98),
    place('text', 'street', 50, 153),
    place('text', 'place', 80, 198),
    place('text', 'date', 210, 198),
    place('checkbox', 'agree', 52, 241, 11, 11),
    place('signature', 'signature', 50, 280, 200, 48),
    place('text', 'alone', 400, 600),
  ]
  expect(described(openDocument(pdfDocument({ ...page, objects })))).toEqual([
    'name: Your name',
    'street: Street, number',
    'place: Place',
    'date: Date',
    'agree: I agree',
    'signature: Signature',
    'alone: ',
  ])
})

test('labels are only written down for the template', () => {
  const state = open('Your name: <field: text a>', 'A drink: <field: radio b>  Tea   <field: radio b>  Coffee')
  const saved = fromNode(withDescriptions(state.doc))
  const radio = { kind: 'radio', name: 'b', label: 'A drink', width: 11, height: 11 }
  expect(saved.body).toMatchObject([
    { content: [{}, { formField: { label: 'Your name' } }] },
    { content: [{}, { formField: { ...radio, option: 'Tea' } }, {}, { formField: { ...radio, option: 'Coffee' } }, {}] },
  ])
  // When it's opened again, they go along with the text. What programs get for an answer stays the same.
  const opened = openDocument(saved)
  const again = opened.apply(releaseLabels(opened.tr))
  const changed = run(again, select(0, 5, 9), type('phone'), select(1, 12, 15), type('Cocoa'))
  expect(show(changed)).toEqual([
    'Your phone: <field: text a>',
    'A drink: <field: radio b = Tea>  Cocoa|   <field: radio b = Coffee>  Coffee',
  ])
  expect(described(changed)).toEqual(['a: Your phone', 'b: A drink > Tea', 'b: A drink > Coffee'])
  // Labels that say something else stay.
  const own = openDocument({ ...saved, body: [{ type: 'paragraph', content: [{ text: 'Name: ' }, { formField: { kind: 'text', name: 'a', label: 'Who?', width: 99, height: 20 } }] }] })
  expect(described(own.apply(releaseLabels(own.tr)))).toEqual(['a: Name'])
  expect(fieldsOf(releaseLabels(own.tr).doc)[0]!.node.attrs.label).toBe('Who?')
})

test('finds the labels of a real form', () => {
  const form = JSON.parse(file('parity/templates/form.json').toString())
  const without = JSON.parse(JSON.stringify(form), (key, value) => (key === 'label' || key === 'option' ? undefined : value))
  expect(described(openDocument(without))).toEqual([
    'member.name: Full name',
    'member.email: Email',
    'member.birthday: Date of birth',
    'member.country: Country',
    'plan: Your membership > For one person, €140 a year',
    'plan: Your membership > For the whole family, €260 a year',
    'plan: Your membership > For students, €70 a year',
    'newsletter: Send me the newsletter, about once a month',
    'child.birthday: {children.name}, Date of birth',
    'child.swims: {children.name}, Can swim',
    'notes: Anything we should know?',
    'signed: Place and date',
    'signature: Signature',
  ])
})

/** What is set for each field, without its size, place and border. */
function settings({ doc }: EditorState): Partial<FormField>[] {
  return fieldsOf(doc).map(({ node }) => {
    const { width: _width, height: _height, border: _border, placement: _placement, ...others } = given(node)
    return others
  })
}

test('new fields get a name from the text around them', () => {
  const first = run(open('Your first name (as in your passport): |'), add('line'))
  expect(show(first)).toEqual(['Your first name (as in your passport): <field: text your_first_name>'])
  // The next one goes behind it.
  const all = run(open('|'), add('line'), add('lines'), add('checkbox'), add('dropdown'), add('signature'))
  expect(show(all)).toEqual([
    '<field: text text>   <field: text text2>   <field: checkbox tick>   <field: dropdown choice>   <field: signature signature>',
  ])
  expect(settings(all)[3]).toEqual({ kind: 'dropdown', name: 'choice', options: ['Option 1', 'Option 2'] })
  // It gets its name as soon as somebody says what it's about.
  expect(show(run(open('|'), add('line'), setLabel('Phone number')))).toEqual(['<field: text phone_number>'])
  expect(show(run(open('|'), add('checkbox'), setLabel('I agree')))).toEqual(['<field: checkbox i_agree>  I agree'])
  expect(show(run(open('<form-field square: text a>', '|b'), pick('a'), add('line')))).toEqual([
    '<form-field square: text a>',
    '<field: text text>b',
  ])
})

test('radio buttons next to each other belong together', () => {
  const line = run(open('A drink: |'), add('radio'), setOption('Tea'), add('radio'), setOption('Coffee'), add('radio'))
  expect(show(line)).toEqual(['A drink: <field: radio a_drink>  Tea   <field: radio a_drink>  Coffee   <field: radio a_drink>'])
  expect(described(line).at(-1)).toBe('a_drink: A drink > Option 3')
  const below = run(open('Which tour?', '<field: radio tour>  Morning', '|'), add('radio'), setOption('Evening'))
  expect(show(below)).toEqual(['Which tour?', '<field: radio tour>  Morning', '<field: radio tour>  Evening'])
  const other = run(open('Which tour?', '<field: radio tour>  Morning', 'Which drink? |'), add('radio'), setOption('Tea'))
  expect(show(other).at(-1)).toBe('Which drink? <field: radio which_drink>  Tea')
  const table = open([['Food', '<field: radio food>', '|'], ['Music', '<field: radio music>', '']], '')
  expect(show(run(table, add('radio')))[0]).toEqual([
    ['Food', '<field: radio food>', '<field: radio food>'],
    ['Music', '<field: radio music>', ''],
  ])
})

const inputs: Input[] = [
  { name: 'name', type: 'text' },
  { name: 'member', type: 'boolean' },
  { name: 'age', type: 'number' },
  { name: 'day', type: 'date' },
  { name: 'photo', type: 'image' },
]
const drinks = 'A drink: <field: radio drink>  Tea   <field: radio drink>  Coffee'

test('typing goes on behind a selected field and the text that belongs to it', () => {
  const typed = (paragraph: string, name: string) => show(run(open(paragraph), pick(name), insertText('!')))[0]
  expect(typed('Your name: <field: text a>, please', 'a')).toBe('Your name: <field: text a>!|, please')
  expect(typed('<field: checkbox a>  Yes   <field: checkbox b>  No', 'a')).toBe('<field: checkbox a>  Yes!|   <field: checkbox b>  No')
  expect(show(run(open('<field: checkbox a>  Yes'), pick('a'), splitParagraph))).toEqual(['<field: checkbox a>  Yes', '|'])
})

test('settings change wherever a field is', () => {
  const state = run(open('Your name: <field: text a>', '<field: text a>'), pick('a'))
  const changed = run(state, changeField({ required: true, multiline: true, fill: '#FFFFFF' }), setLabel('Who?'))
  const common = { kind: 'text', name: 'a', label: 'Who?', required: true, multiline: true }
  expect(settings(changed)).toEqual([{ ...common, fill: '#FFFFFF' }, common])
  // What the text around it says doesn't have to be said again.
  expect(settings(run(changed, setLabel('Your name')))[1]).toEqual({ kind: 'text', name: 'a', required: true, multiline: true })
  const [tea, coffee] = settings(run(open(drinks), pick('drink'), changeField({ checked: true, required: true })))
  expect([tea, coffee]).toMatchObject([{ checked: true, required: true }, { required: true }])
  expect(coffee).not.toHaveProperty('checked')
  const second = run(open(drinks), pick('drink'), changeField({ checked: true }), add('radio'), changeField({ checked: true }))
  expect(settings(second).map(({ checked = false }) => checked)).toEqual([false, true, false])
})

test('values of a dropdown have to be there', () => {
  const state = run(open('<field: dropdown a>'), pick('a'), changeField({ value: 'Yes' }))
  expect(settings(run(state, setOptions(['No', { text: ' yes ', value: 'Yes' }], false)))[0]).toMatchObject({ value: 'Yes' })
  expect(settings(run(state, setOptions(['No'], false)))[0]).not.toHaveProperty('value')
  expect(settings(run(state, setOptions(['No'], true)))[0]).toMatchObject({ value: 'Yes', editable: true })
  const options = ['Yes', { text: 'No = never', value: 'no' }, { text: 'Maybe', value: 'perhaps' }]
  const written = 'Yes\nNo = never = no\nMaybe = perhaps'
  expect(fields.optionsToText(options)).toBe(written)
  expect(fields.textToOptions(`${written}\n\n x = y \nz=1`, options)).toEqual([...options, { text: 'x', value: 'y' }, 'z=1'])
  // Programs could not tell two options with the same value apart.
  expect(fields.textToOptions('One = 1\nTwo = 1\nTwo\none\none', [])).toEqual([{ text: 'One', value: '1' }, 'Two', 'one'])
})

test('fields start with what is in the data', () => {
  const edit = (body: Text, ...commands: Command[]) => settings(run(openWith({ inputs }, body), pick(), ...commands))
  const [text] = edit('<field: text a>', insertVariable('name'), insertVariable('day'))
  const day = { variable: 'day', format: { type: 'date', pattern: 'MMMM d, yyyy' } }
  expect(text).toEqual({ kind: 'text', name: 'a', value: [{ variable: 'name' }, { text: ' ' }, day] })
  const [choice] = edit('<field: dropdown a>', insertVariable('name'), insertVariable('age'), setOptions(['1', '2'], false))
  expect(choice).toMatchObject({ value: [{ variable: 'age' }], options: ['1', '2'] })
  const [box] = edit('<field: checkbox a>', insertVariable('member'))
  expect(box).toEqual({ kind: 'checkbox', name: 'a', checked: { all: [{ input: 'member', is: 'yes' }] } })
  // An input with the answer decides about all buttons. The answers don't follow the text any more then.
  const button = (option: string) => {
    const checked = { all: [{ input: 'name', is: 'equal-to', value: option }] }
    return { kind: 'radio', name: 'drink', option, checked }
  }
  const all = [insertVariable('name'), add('radio'), setOption('Milk')]
  expect(edit(drinks, ...all)).toEqual([button('Tea'), button('Milk'), button('Coffee')])
  const [tea, coffee] = edit(drinks, insertVariable('member'))
  expect([tea, coffee]).toEqual([{ kind: 'radio', name: 'drink', checked: { all: [{ input: 'member', is: 'yes' }] } }, { kind: 'radio', name: 'drink' }])
  // Not every input makes sense everywhere.
  const usable = (field: string) => {
    const state = run(openWith({ inputs }, field), pick())
    return inputs.map(({ name }) => name).filter((name) => canInsertVariable(state, name))
  }
  expect(usable('<field: text a>')).toEqual(['name', 'member', 'age', 'day'])
  expect(usable('<field: checkbox a>  Yes')).toEqual(['member'])
  expect(usable('<field: radio a>  Yes')).toEqual(['name', 'member'])
  expect(usable('<field: radio a>  18')).toEqual(['name', 'member', 'age'])
  expect(usable('<field: signature a>')).toEqual([])
})

test('names say which places are the same field', () => {
  const state = open('Your name: <field: text a>', 'And again: <field: text b.c>', drinks, '<field: signature d>')
  const problem = (name: string, field = 'a') => fields.fieldNameProblem(run(state, pick(field)), name)
  expect(['a', 'b.c', 'new.one'].map((name) => problem(name))).toEqual([undefined, undefined, undefined])
  expect(problem('')).toBe('A field needs a name.')
  expect(problem('x y')).toBe('Names use letters, digits, - and _, with dots to group them.')
  expect(problem('b')).toBe('This can’t be used together with b.c, because one is inside the other.')
  expect(problem('drink')).toBe('There is already a radio button called drink.')
  expect(problem('d', 'b.c')).toBe('There is already a signature called d.')
  const same = run(state, pick('a'), changeField({ required: true }), pick('b.c'), setName('a'))
  expect(settings(same).slice(0, 2)).toEqual([0, 1].map(() => ({ kind: 'text', name: 'a', required: true })))
  expect(described(same).slice(0, 2)).toEqual(['a: Your name', 'a: Your name'])
  expect(show(run(same, setName('x'))).slice(0, 2)).toEqual(['Your name: <field: text x>', 'And again: <field: text x>'])
  expect(show(run(same, fields.separateField)).slice(0, 2)).toEqual(['Your name: <field: text a>', 'And again: <field: text and_again>'])
  const [one, other] = ['One: <field: radio a>  Tea', 'Other: <field: radio b>  Tea   <field: radio b>  Milk']
  expect(fields.fieldNameProblem(run(open(one, other), pick('b')), 'a')).toBe('There is already a button called a for “Tea”.')
})

/** Pastes a copy of a part of a paragraph at the cursor. */
function copy(paragraph: number, from: number, to: number): Command {
  return (state, dispatch) => {
    const { content, openStart, openEnd } = run(state, select(paragraph, from, to)).selection.content()
    // What comes from the clipboard was written down and read again.
    const slice = new Slice(Fragment.fromJSON(state.schema, content.toJSON()), openStart, openEnd)
    const tr = state.tr.replaceSelection(slice)
    introduceCopies(tr, state.doc)
    dispatch?.(tr)
    return true
  }
}

test('copies are fields of their own', () => {
  const state = open('Your name: <field: text a>', 'Your phone: |', drinks, '<field: checkbox d.x>  Yes', '<field: signature s>')
  const pasted = (...commands: Command[]) => show(run(state, ...commands))[1]
  // Their name comes from the text around them, or else from the old name.
  expect(pasted(copy(0, 11, 12))).toBe('Your phone: <field: text your_phone>|')
  expect(pasted(copy(3, 0, 1))).toBe('Your phone: <field: checkbox your_phone>|')
  const signatures = run(state, moveTo(4, 1), copy(4, 0, 1), copy(4, 0, 1))
  expect(show(signatures)[4]).toBe('<field: signature s><field: signature s2><field: signature s3>|')
  // All buttons together are another question, and a single one is another answer to the same.
  expect(pasted(copy(2, 0, 27))).toBe(`Your phone: ${drinks.replaceAll('radio drink', 'radio your_phone_a_drink')}|`)
  const single = run(state, pick('drink'), setOption('Black tea'), changeField({ checked: true }), moveTo(2, 27), copy(2, 9, 15))
  expect(show(single)[2]).toBe(`${drinks.replace('drink>', 'drink = Black tea>')}<field: radio drink>  Tea|`)
  expect(settings(single).filter(({ checked }) => checked)).toHaveLength(1)
  // What was cut keeps its name.
  const without: Command = (state, dispatch) => {
    dispatch?.(state.tr.deleteSelection())
    return true
  }
  const cut = run(state, select(0, 11, 12), without)
  const { content } = run(state, select(0, 11, 12)).selection.content()
  const back = cut.tr.replaceSelection(new Slice(Fragment.fromJSON(cut.schema, content.toJSON()), 2, 2))
  introduceCopies(back, cut.doc)
  expect(show(cut.apply(back))[0]).toBe('Your name: <field: text a>|')
})

/** Changes attributes of the fields behind the editor's back, like other programs that write templates. */
const broken = (state: EditorState, change: (tr: EditorState['tr'], fields: ReturnType<typeof fieldsOf>) => void): EditorState => {
  const { tr } = state
  change(tr, fieldsOf(state.doc))
  return state.apply(tr)
}

test('fields always work, whatever happens to them', () => {
  const state = open('|', '<field: text a>', '<field: text a>', '<field: checkbox b.c>', drinks, '<field: signature s>')
  expect(broken(state, (tr) => tr.insertText('x', storyStart(tr.doc, BODY) + 1)).doc.textContent).toMatch(/^x/)
  // Fields with one name are the same. If they become different, they are two.
  const rename = (from: number, name: string) => {
    return show(broken(state, (tr, all) => tr.setNodeAttribute(all[from]!.pos, 'name', name))).slice(1)
  }
  expect(rename(1, 'b.c')).toEqual(['<field: text a>', '<field: text b.c>', '<field: checkbox b.c2>', drinks, '<field: signature s>'])
  expect(rename(1, 'b')).toEqual(['<field: text a>', '<field: text b>', '<field: checkbox b2.c>', drinks, '<field: signature s>'])
  expect(rename(5, 'a')[4]).toBe('<field: signature a2>')
  const required = broken(state, (tr, all) => tr.setNodeAttribute(all[1]!.pos, 'required', true))
  expect(show(required).slice(1, 3)).toEqual(['<field: text a>', '<field: text a2>'])
  const buttons = broken(state, (tr, all) => {
    for (const { pos } of all.slice(3, 5)) tr.setNodeAttribute(pos, 'option', 'Tea').setNodeAttribute(pos, 'checked', true)
  })
  expect(show(buttons)[4]).toBe(drinks.replace('drink>', 'drink = Tea>'))
  expect(settings(buttons).filter(({ checked }) => checked)).toHaveLength(1)
  // Nobody can fill in what is on every page.
  const inHeader = broken(state, (tr, all) => tr.insert(storyStart(tr.doc, HEADER), tr.doc.resolve(all[0]!.pos).parent))
  expect(inHeader.doc.firstChild!.childCount).toBe(2)
  expect(fieldsOf(inHeader.doc)).toHaveLength(6)
})

test('fields stay where people can fill them in', () => {
  const page = pdfPage([frame([text('Your name:', 100)]), frame([text('Page 1', 20)])])
  const name = { formField: { kind: 'text', name: 'a', width: 100, height: 14 } } as const
  const [first, footer] = page.frames as [PdfFrame, PdfFrame]
  const [line] = first.content as [Paragraph]
  const withField = { ...first, content: [{ ...line, content: [...line.content!, name] }] }
  const placement = { wrap: 'front', x: 300, y: 600 } as const
  const other = { type: 'form-field', kind: 'text', name: 'b', width: 100, height: 14, placement } as const
  const state = openDocument(pdfDocument({ ...page, frames: [withField, { ...footer, repeat: true }], objects: [other] }))
  expect(described(state)).toEqual(['a: Your name', 'b: '])
  // What is on every page can't have fields, and what has fields can't be on every page.
  const [inField, inFooter] = [run(state, moveTo(0, 2)), run(state, moveTo(1, 2))]
  expect([inField, inFooter].map((state) => describePdfPage(state)!.canRepeat)).toEqual([false, true])
  expect(setRepeated(true, [1, 1])(inField)).toBe(false)
  expect([inField, inFooter].map((state) => describeText(state).canInsert.formField)).toEqual([true, false])
  expect(add('line')(inFooter)).toBe(false)
  const target = toPosition(state.doc, BODY, { paragraph: 1, offset: 2 })
  expect(moveInText(target)(run(state, pick('a')))).toBe(false)
  expect(putIntoLine(target)(run(state, pick('b')))).toBe(false)
  const inLine = run(state, pick('b'), putIntoLine(toPosition(state.doc, BODY, { paragraph: 0, offset: 0 })))
  expect(described(inLine)).toEqual(['b: ', 'a: Your name'])
})

test('a field with a place of its own has a look of its own', () => {
  const state = run(open('ab', '<form-field: text a>'), pick('a'))
  const usual = { font: 'Carlito', size: 11, color: '#000000', bold: false, italic: false }
  expect(sharedLook(state)).toEqual(usual)
  const changed = run(state, setLook({ bold: true, size: 14, highlight: '#FFFF00' }), changeSize(1))
  expect(sharedLook(changed)).toEqual({ ...usual, bold: true, size: 16 })
  expect(settings(changed)[0]).toEqual({ kind: 'text', name: 'a', bold: true, size: 16 })
  // As in the style, it doesn't have to be said.
  expect(settings(run(changed, setLook({ bold: false })))[0]).toEqual({ kind: 'text', name: 'a', size: 16 })
  expect(settings(run(changed, clearLook))[0]).toEqual({ kind: 'text', name: 'a' })
  // In the text, it looks like the text around it.
  const inline = run(changed, putInText('inline'))
  expect(show(inline)).toEqual(['ab', '<field: text a>', ''])
  expect(sharedLook(inline)).toMatchObject({ bold: true, size: 16 })
  expect(settings(run(inline, putInText('block')))[0]).toMatchObject({ bold: true, size: 16 })
})

test('free names', () => {
  expect(freeName('a', ['a', 'a2'])).toBe('a3')
  expect(freeName('a', ['a.b'])).toBe('a2')
  expect(freeName('a.b.c', ['a.b', 'a.b2'])).toBe('a.b3.c')
  expect(freeName('a.b.c', ['a', 'a.b'])).toBe('a2.b.c')
})
