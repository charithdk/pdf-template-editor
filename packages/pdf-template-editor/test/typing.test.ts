import { redo, undo, undoDepth } from 'prosemirror-history'
import { EditorState, NodeSelection, TextSelection, type Command, type Transaction } from 'prosemirror-state'
import { CellSelection } from 'prosemirror-tables'
import type { EditorView } from 'prosemirror-view'
import { expect, test } from 'vitest'
import { blankDocument } from '../src/blank.js'
import { setDifferent } from '../src/editor/document.js'
import { setFormat, setStyle, startList } from '../src/editor/paragraphs.js'
import { toggle } from '../src/editor/format.js'
import { HEADER, storyStart } from '../src/editor/places.js'
import { cursorAt, selectStory, selectWord } from '../src/editor/select.js'
import { tab } from '../src/editor/tabs.js'
import * as typing from '../src/editor/typing.js'
import { insertField, insertTable } from '../src/editor/insert.js'
import { commandKeys } from '../src/editor/keys.js'
import { alone, applyChange, canGoUnnoticed, undoPlugins, unnoticed } from '../src/editor/undo.js'
import { any, bodyOf, moveTo, open, openDocument, paragraph, pick, run, show, type } from './notation.js'

const backspace = any(typing.backspace)
const deleteForward = any(typing.deleteForward)
const { splitParagraph, insertPageBreak, insertLineBreak, insertText } = typing

test('Enter splits a paragraph and keeps its style', () => {
  expect(show(run(open('ab|cd'), splitParagraph))).toEqual(['ab', '|cd'])
  expect(show(run(open('heading1: ab|cd'), splitParagraph))).toEqual(['heading1: ab', 'heading1: |cd'])
  expect(show(run(open('a[b', 'c]d'), splitParagraph))).toEqual(['a', '|d'])
})

test('Enter after a heading goes on with ordinary text', () => {
  const state = run(open('heading1: ab|'), setFormat({ align: 'center' }), splitParagraph)
  expect(show(state)).toEqual(['heading1: ab', '|'])
  expect(bodyOf(state)).toEqual([{ ...paragraph('heading1: ab'), align: 'center' }, { type: 'paragraph' }])
})

test('Enter keeps bold switched on', () => {
  const state = run(open('|'), toggle('bold'), type('a'), splitParagraph, type('b'))
  expect(bodyOf(state)).toEqual([
    { type: 'paragraph', content: [{ text: 'a', bold: true }] },
    { type: 'paragraph', content: [{ text: 'b', bold: true }] },
  ])
})

test('special letters look like the text around them', () => {
  expect(bodyOf(run(open('a[bc]d'), toggle('bold'), insertText('\u2011'), type('e')))).toEqual([
    { type: 'paragraph', content: [{ text: 'a' }, { text: '\u2011e', bold: true }, { text: 'd' }] },
  ])
})

test('Enter in lists', () => {
  expect(show(run(open('* ab|'), splitParagraph))).toEqual(['* ab', '* |'])
  expect(show(run(open('1. a', '  1. |', '1. b'), splitParagraph))).toEqual(['1. a', '1. |', '1. b'])
  expect(show(run(open('1. a', '1. |'), splitParagraph))).toEqual(['1. a', '|'])
  const state = run(open('1. a|b'), (state, dispatch) => {
    dispatch?.(state.tr.setNodeAttribute(state.selection.$from.before(), 'list', { type: 'number', level: 0, start: 5 }))
    return true
  })
  expect(bodyOf(run(state, splitParagraph)).map((block) => 'list' in block && block.list)).toEqual([
    { type: 'number', level: 0, start: 5 },
    { type: 'number', level: 0 },
  ])
})

test('Backspace at the start of a paragraph', () => {
  expect(show(run(open('title: ab', '|cd'), backspace))).toEqual(['title: ab|cd'])
  expect(show(run(open('ab', '', 'title: |cd'), backspace))).toEqual(['ab', 'title: |cd'])
  expect(show(run(open('ab', '---', '|cd'), backspace))).toEqual(['ab', '|cd'])
  expect(show(run(open('|ab', 'cd'), backspace))).toEqual(['|ab', 'cd'])
  // Nothing is joined with a table. An empty line below it goes, except the last one.
  expect(show(run(open([['a', 'b']], '|cd'), backspace))).toEqual([[['a', 'b|']], 'cd'])
  expect(show(run(open([['a', 'b']], '|', 'cd'), backspace))).toEqual([[['a', 'b|']], 'cd'])
  expect(show(run(open([['a', 'b']], '|'), backspace))).toEqual([[['a', 'b|']], ''])
  // Cells and shapes keep to themselves.
  expect(show(run(open([['a', '|b']], ''), backspace))).toEqual([[['a', '|b']], ''])
  expect(show(run(open([['a', 'b\n|c']], ''), backspace))).toEqual([[['a', 'b|c']], ''])
  expect(show(run(open('ab', '<rectangle: |cd>', 'ef'), backspace))).toEqual(['ab', '<rectangle: |cd>', 'ef'])
})

test('Backspace first takes away the label and the indent of a paragraph', () => {
  const list = run(open('* ab', '  1. |cd'), backspace)
  expect(show(list)).toEqual(['* ab', '  + |cd'])
  expect(show(run(list, backspace))).toEqual(['* ab', '|cd'])
  const indented = run(open('ab', '|cd'), tab(1), tab(1))
  expect(bodyOf(indented)[1]).toMatchObject({ indent: { start: 36, firstLine: 36 } })
  const once = run(indented, backspace)
  expect(bodyOf(once)[1]).toMatchObject({ indent: { start: 36, firstLine: 0 } })
  expect(show(run(once, backspace, backspace))).toEqual(['ab|cd'])
})

test('Backspace and Delete select an object before they delete it', () => {
  const above = run(open('ab', '<image>', '|cd'), backspace)
  expect(show(above)).toEqual(['ab', '[<image>]', 'cd'])
  expect(show(run(above, backspace))).toEqual(['ab', '|cd'])
  expect(show(run(open('ab|', '<line>', 'cd'), deleteForward))).toEqual(['ab', '[<line>]', 'cd'])
  // Objects with text around them go along with their paragraph.
  expect(show(run(open('ab', '<image square>', '|cd'), backspace))).toEqual(['<image square>', 'ab|cd'])
  expect(show(run(open('ab|', '<image front>', '<image square>', 'cd'), deleteForward))).toEqual([
    '<image front>',
    '<image square>',
    'ab|cd',
  ])
})

test('Delete at the end of a paragraph', () => {
  expect(show(run(open('title: ab|', 'cd'), deleteForward))).toEqual(['title: ab|cd'])
  expect(show(run(open('|', 'title: cd'), deleteForward))).toEqual(['title: |cd'])
  expect(show(run(open('ab|', '---', 'cd'), deleteForward))).toEqual(['ab|', 'cd'])
  expect(show(run(open('ab|', [['a', 'b']], ''), deleteForward))).toEqual(['ab', [['|a', 'b']], ''])
  expect(show(run(open('|', [['a', 'b']], ''), deleteForward))).toEqual([[['|a', 'b']], ''])
  expect(show(run(open('ab|'), deleteForward))).toEqual(['ab|'])
})

test('deletes selections', () => {
  expect(show(run(open('a[b', '---', 'title: c]d'), backspace))).toEqual(['a|d'])
  // A selection that starts or ends in a table covers all of it.
  expect(show(run(open('a[b', [['c', 'd]']], 'ef'), backspace))).toEqual(['a|', 'ef'])
  expect(show(run(open('ab', [['c', 'd['], ['e', 'f']], 'g]h'), backspace))).toEqual(['ab', '|h'])
  expect(show(run(open('ab', [['c', 'd[']], '---', [['e]', 'f']], 'g'), backspace))).toEqual(['ab', '|g'])
  // Whole cells are cleared, and the whole table only goes with Backspace.
  expect(show(run(open([['a[', 'b]'], ['c', 'd']], ''), backspace))).toEqual([[['|', ''], ['c', 'd']], ''])
  expect(show(run(open([['a[', 'b]']], ''), deleteForward))).toEqual([[['|', '']], ''])
  expect(show(run(open([['a[', 'b]']], ''), backspace))).toEqual(['|'])
  // Shapes between the ends go too, and one at an end goes as a whole.
  expect(show(run(open('a[b', '<ellipse: x>', 'c]d'), backspace))).toEqual(['a|d'])
  expect(show(run(open('a[b', 'c', '<ellipse square: x]y>', 'de'), backspace))).toEqual(['a|de'])
})

test('page breaks', () => {
  expect(show(run(open('ab|cd'), insertPageBreak))).toEqual(['ab', '---', '|cd'])
  expect(show(run(open('ab', '|cd'), insertPageBreak))).toEqual(['ab', '---', '|cd'])
  expect(show(run(open('ab|', 'cd'), insertPageBreak))).toEqual(['ab', '---', '|cd'])
  expect(show(run(open('title: ab|'), insertPageBreak))).toEqual(['title: ab', '---', '|'])
  expect(show(run(open([['a|']], ''), insertPageBreak))).toEqual([[['a|']], ''])
  expect(show(run(open('<rectangle: a|>', ''), insertPageBreak))).toEqual(['<rectangle: a|>', ''])
  // An object with text around it goes along to the new page.
  expect(show(run(open('ab', '<image square>', '|cd'), insertPageBreak))).toEqual(['ab', '---', '<image square>', '|cd'])
  // Every page has a line, so that people can go back and write there.
  expect(show(run(open('|'), insertPageBreak, insertPageBreak))).toEqual(['', '---', '', '---', '|'])
  expect(show(run(open('<image square>', '|cd'), insertPageBreak))).toEqual(['', '---', '<image square>', '|cd'])
  expect(show(run(open([['ab']], '|'), insertPageBreak))).toEqual([[['ab']], '---', '|'])
})

test('typing with an object selected', () => {
  const typed = (state: ReturnType<typeof open>) => run(state, typing.insertText('x'))
  expect(show(typed(run(open('ab', '<ellipse square>', 'cd'), pick())))).toEqual(['ab', '<ellipse square: x|>', 'cd'])
  expect(show(typed(run(open('<rectangle: a / b>', ''), pick())))).toEqual(['<rectangle: a / bx|>', ''])
  // Images aren't lost by typing.
  expect(show(typed(run(open('ab', '<image>', 'cd'), pick())))).toEqual(['ab', '<image>', 'x|cd'])
  expect(show(typed(run(open('a<pic>b'), pick())))).toEqual(['a<pic>x|b'])
  expect(show(run(open('<diamond>', ''), pick(), splitParagraph))).toEqual(['<diamond: |>', ''])
  expect(show(run(open('a<pic>b'), pick(), splitParagraph))).toEqual(['a<pic>', '|b'])
  expect(show(run(open('a<pic>b'), pick(), insertLineBreak))).toEqual(['a<pic>\n|b'])
})

test('letters that browsers report in their own way', () => {
  // ProseMirror asks the rules first and then does the usual thing.
  const press = (state: EditorState, ...keys: { charCode: number; key: string }[]) => {
    const rules = state.plugins[0]!
    const view = { state, dispatch: (tr: Transaction) => void (view.state = view.state.apply(tr)) } as EditorView
    const isDone = keys.map((key) => {
      if (rules.props.handleKeyPress!.call(rules, view, key as KeyboardEvent)) return true
      return rules.props.handleTextInput!.call(rules, view, 0, 0, key.key, () => view.state.tr)
    })
    return { text: show(view.state), isDone }
  }
  const [first, second, whole] = [0xd83d, 0xde00, 0x1f600].map((charCode) => ({ charCode, key: '😀' }))
  const done = { text: ['a😀|d'], isDone: [true] }
  expect(press(open('a[b', 'c]d'), whole!)).toEqual(done)
  expect(press(open('a[b', 'c]d'), first!, { ...second!, key: '' })).toEqual({ ...done, isDone: [true, false] })
  expect(press(open('a[bc]d'), first!)).toEqual({ text: ['abcd'], isDone: [false] })
  expect(press(open('a[b', 'c]d'), { charCode: 27, key: '\x1b' })).toEqual({ text: ['ab', 'cd'], isDone: [true] })
})

test('selections in tables are made of whole cells', () => {
  const { selection } = open([['a[b', 'cd'], ['ef', 'g]h']], '')
  expect(selection).toBeInstanceOf(CellSelection)
  expect(open([['a[bc]d', 'ef']], '').selection).toBeInstanceOf(TextSelection)
  const all = run(open('ab|', [['c', 'd']], 'ef'), selectStory)
  expect(show(run(all, backspace))).toEqual(['|'])
  expect(show(run(open('ab', [['c', 'd|']], 'ef'), selectStory, backspace))).toEqual(['|'])
  expect(show(run(open('ab', '<rectangle: c|d / e>', 'fg'), selectStory, backspace))).toEqual(['ab', '<rectangle: |>', 'fg'])
})

test('double-click selects a word or a variable', () => {
  const state = open('Dear {customer.name}, it’s naïve 😀 32|')
  const start = state.doc.child(0).nodeSize + 2
  const word = (offset: number, trailing = false) => {
    const { from, to } = selectWord(state, start + offset, trailing)
    return state.doc.textBetween(from, to, '', (leaf) => leaf.type.spec.leafText!(leaf))
  }
  expect(word(2)).toBe('Dear')
  expect(word(4, true)).toBe('Dear')
  expect(word(4)).toBe(' ')
  expect(word(5)).toBe('{customer.name}')
  expect(word(6, true)).toBe('{customer.name}')
  expect(word(8)).toBe('it')
  expect(word(13)).toBe('naïve')
  expect(word(19)).toBe('😀')
  expect(word(23, true)).toBe('32')
})

test('a document always ends with a paragraph', () => {
  const state = run(open('|'), insertTable(2, 2))
  const table = state.doc.child(1).firstChild!
  const end = state.doc.child(0).nodeSize + 1 + table.nodeSize
  expect(show(state.apply(state.tr.delete(end, end + 2)))).toEqual([
    [
      ['noSpacing: |', 'noSpacing: '],
      ['noSpacing: ', 'noSpacing: '],
    ],
    '',
  ])
  expect(show(run(open('<image>', '|'), backspace, backspace))).toEqual(['|'])
})

test('a dash or number at the start becomes a list', () => {
  const start = (label: string, before = '|') => {
    const state = run(open(before), type(`${label} `))
    const command = startList(state, label)
    return command ? run(state, command) : undefined
  }
  expect(show(start('-')!)).toEqual(['* |'])
  expect(bodyOf(start('–')!)).toEqual([{ type: 'paragraph', list: { type: 'bullet', level: 0, label: '–' } }])
  expect(bodyOf(start('1.')!)).toEqual([{ type: 'paragraph', list: { type: 'number', level: 0 } }])
  expect(bodyOf(start('a)')!)).toEqual([{ type: 'paragraph', list: { type: 'number', level: 0, label: 'a)' } }])
  expect(start('2.')).toBeUndefined()
  expect(start('-', 'heading1: |')).toBeUndefined()
  expect(start('-', '* |')).toBeUndefined()
})

test('all of a page includes the images above its first line', () => {
  const all = open('<image>', '<rectangle square: x>', 'ab|', '<image>', 'cd')
  expect(show(run(all, selectStory, backspace))).toEqual(['|'])
  expect(show(run(all, selectStory, typing.insertText('new')))).toEqual(['new|'])
  // Without the first letter, it isn't everything.
  const most = open('<image>', 'a[b', 'cd]')
  expect(show(run(most, backspace))).toEqual(['<image>', 'a|'])
  const table = open('<image>', [['a', 'b|']], 'c', [['d']], '')
  expect(show(run(table, selectStory, backspace))).toEqual(['|'])
  // The new text looks like the first line.
  const heading = open('<image>', 'heading1: a|b', 'cd')
  expect(show(run(heading, selectStory, insertText('x')))).toEqual(['heading1: x|'])
})

test('what is typed in a header stays there', () => {
  const inHeader = (...blocks: Parameters<typeof open>) => {
    const state = openDocument({ ...blankDocument(), header: bodyOf(open(...blocks)), body: [paragraph('page')] })
    const start = storyStart(state.doc, HEADER)
    const first = state.doc.nodeAt(start)!.isTextblock ? cursorAt(state.doc, start) : NodeSelection.create(state.doc, start)
    return state.apply(state.tr.setSelection(first).setMeta('cursor', {}))
  }
  const both = (state: EditorState, ...commands: Command[]) => {
    const next = run(state, ...commands)
    return [show(next, 0), show(next)]
  }
  expect(both(inHeader('ab', '<image>', 'cd'), selectStory, insertText('x'))).toEqual([['x|'], ['page']])
  const logo = inHeader('<image>', 'ab')
  expect(both(logo, moveTo(0, 1, HEADER), selectStory, insertText('x'))).toEqual([['x|'], ['page']])
  expect(both(logo, moveTo(0, 1, HEADER), selectStory, insertField('page-number'))).toEqual([['<page-number>|'], ['page']])
  // Without any text there, a new line goes below the image or line.
  for (const alone of ['<image>', '<image square>', '<line front>']) {
    expect(both(inHeader(alone), insertText('x'), insertText('y'))).toEqual([[alone, 'headerFooter: xy|'], ['page']])
    expect(both(inHeader(alone), insertField('page-number'))).toEqual([[alone, 'headerFooter: <page-number>|'], ['page']])
    expect(both(inHeader(alone), backspace, insertText('x'))).toEqual([['headerFooter: x|'], ['page']])
  }
  const beside = 'headerFooter: '
  expect(both(inHeader('<rectangle square: a>'), insertText('x'), insertText('y'))).toEqual([['<rectangle square: axy|>', beside], ['page']])
})

test('takes back letters together, but each command on its own', () => {
  const nothing = () => () => true
  const keys = commandKeys({ ask: nothing, selectNext: nothing })
  const { doc, selection } = open('|')
  let state = EditorState.create({ doc, selection, plugins: undoPlugins() })
  const seen = [bodyOf(state)]
  const does = (...commands: Command[]) => {
    for (const command of commands) command(state, (tr) => (state = applyChange(state, tr).state))
  }
  for (const next of [[type('T'), type('o')], 'Mod-e', 'Mod-Alt-1', 'Shift-Mod-8', 'Tab', [type('u'), type('r')]]) {
    does(...(typeof next === 'string' ? [keys[next]!] : next))
    seen.push(bodyOf(state))
  }
  // This only changes how the next letters look.
  does(keys['Mod-i']!, type('s'), type('!'))
  seen.push(bodyOf(state))
  expect(show(state)).toEqual(['  * heading1: Tours!|'])
  for (const before of seen.slice(0, -1).reverse()) {
    does(undo)
    expect(bodyOf(state)).toEqual(before)
  }
})

test('undo and redo show what they change', () => {
  const footer = [paragraph('ef')]
  const start = openDocument({ ...blankDocument(), body: [paragraph('ab'), paragraph('cd')], footer })
  let state = EditorState.create({ doc: start.doc, selection: start.selection, plugins: undoPlugins() })
  const does = (...commands: Command[]) => {
    for (const command of commands) command(state, (tr) => (state = applyChange(state, tr).state))
    return [show(state), show(state, 2)]
  }
  const centre = alone(setFormat({ align: 'center' }))
  const heading = alone(setStyle('heading1'))
  // After the second one, the history doesn't know any more where the cursor was.
  does(moveTo(1, 1), centre, heading, undo, undo)
  expect(does(redo)).toEqual([['ab', 'cd|'], ['ef']])
  expect(does(redo)).toEqual([['ab', 'heading1: c|d'], ['ef']])
  does(moveTo(0, 1), centre, heading, undo, undo)
  expect(does(redo)).toEqual([['ab|', 'heading1: cd'], ['ef']])
  // A header that comes back leaves the cursor where it is.
  does(moveTo(0, 1), alone(setDifferent('firstPage', true)), alone(type('x')), undo, undo)
  expect(does(redo)).toEqual([['a|b', 'heading1: cd'], ['ef']])
})

test('takes back what people didn’t notice together with the change before it', () => {
  const { doc, selection } = open('ab|', 'cd')
  let state = EditorState.create({ doc, selection, plugins: undoPlugins() })
  const does = (...commands: Command[]) => {
    for (const command of commands) command(state, (tr) => (state = applyChange(state, tr).state))
    return show(state)
  }
  // This takes something away in front of the cursor, as it happens in a header when the cursor leaves it.
  const tidy: Command = (state, dispatch) => {
    if (!canGoUnnoticed(state)) return false
    dispatch?.(unnoticed(state.tr.delete(state.selection.head - 2, state.selection.head - 1), state))
    return true
  }
  // It can't be taken back without a change to go with.
  expect(does(tidy)).toEqual(['ab|', 'cd'])
  expect(does(alone(type('1')), tidy)).toEqual(['a1|', 'cd'])
  expect(does(alone(type('2')), tidy, tidy)).toEqual(['2|', 'cd'])
  expect(undoDepth(state)).toBe(2)
  // As long as there's something to redo, everything has to stay where it was.
  expect(does(undo, tidy)).toEqual(['a1|', 'cd'])
  expect(does(undo, tidy)).toEqual(['ab|', 'cd'])
  expect(does(redo, tidy)).toEqual(['a1|', 'cd'])
  expect(does(redo)).toEqual(['2|', 'cd'])
  expect(does(type('34'), tidy)).toEqual(['24|', 'cd'])
  expect(does(undo)).toEqual(['2|', 'cd'])
  expect(does(redo, tidy)).toEqual(['4|', 'cd'])
  expect(does(undo, undo, undo)).toEqual(['ab|', 'cd'])
  does(redo, redo, redo)
  expect(bodyOf(state)).toEqual([paragraph('4'), paragraph('cd')])
})
