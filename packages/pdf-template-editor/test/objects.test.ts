import { expect, test } from 'vitest'
import * as insert from '../src/editor/insert.js'
import * as objects from '../src/editor/objects.js'
import { changeInput, countUses } from '../src/editor/input-commands.js'
import { BODY, HEADER, objectNumber, objectPosition, toPlace, toPosition } from '../src/editor/places.js'
import { deleteSelected } from '../src/editor/typing.js'
import { textToWords, wordsToText } from '../src/editor/words.js'
import type { BarcodeBlock, ImageBlock, Shape } from '../src/types.js'
import { bodyOf, inputs, moveTo, open, openWith, pick, run, show, tableOf } from './notation.js'

const { arrange, insertFloating, insertInLine, moveInText, moveObject, newImage, newShape, nudgeObject, putInText } = objects
const { changeKind, changeObject, newBarcode } = objects
const spot = (block: number, x = 10, y = 20): objects.Spot => ({
  story: BODY,
  block,
  inText: { x, y },
  onPage: { x: x + 72, y: y + 172 },
  isOnPdf: false,
})
const objectOf = (state: ReturnType<typeof open>) =>
  bodyOf(state).find((block): block is Shape | ImageBlock | BarcodeBlock => {
    return block.type === 'shape' || block.type === 'image' || block.type === 'barcode'
  })!

test('new shapes and images', () => {
  const state = run(open('ab', 'cd|'), insertInLine(newShape('line', 451)))
  expect(show(state)).toEqual(['ab', 'cd', '[<line>]', ''])
  expect(objectOf(state)).toMatchObject({ width: 451, height: 0 })
  expect(show(run(open('ab', '|cd'), insertInLine(newShape('arrow', 451))))).toEqual(['ab', '[<arrow>]', 'cd'])
  const box = run(open('ab|', 'cd'), insertFloating(newShape('text-box', 451), spot(1)))
  expect(show(box)).toEqual(['ab', '<rectangle square: |>', 'cd'])
  expect(objectOf(box)).toMatchObject({ placement: { wrap: 'square', x: 10, y: 20 }, content: [{ type: 'paragraph' }] })
  const inline = run(open('a|b'), insert.insertInline(newImage('images/x.png', { width: 30, height: 40 })))
  expect(show(inline)).toEqual(['a<pic>|b'])
})

test('moves objects around on the pages', () => {
  const state = run(open('ab', '<image square>', 'cd', 'ef'), pick())
  // Blocks count with the objects: 0 ab, 1 the image itself, 2 cd, 3 ef.
  const near = run(state, moveObject(spot(2, 30, 5), { wrap: 'square' }))
  expect(show(near)).toEqual(['ab', '[<image square>]', 'cd', 'ef'])
  expect(objectOf(near).placement).toEqual({ wrap: 'square', x: 30, y: 5 })
  const far = run(state, moveObject(spot(3), { wrap: 'front', origin: 'page' }))
  expect(show(far)).toEqual(['ab', 'cd', '[<image front>]', 'ef'])
  expect(objectOf(far).placement).toEqual({ wrap: 'front', x: 82, y: 192, origin: 'page' })
  expect(show(run(state, moveObject(spot(0), { wrap: 'square' })))).toEqual(['[<image square>]', 'ab', 'cd', 'ef'])
  // An image from a line of text gets a place of its own.
  const inline = run(open('a<pic>b', 'cd'), pick(), moveObject(spot(1), { wrap: 'square' }))
  expect(show(inline)).toEqual(['ab', '[<image square>]', 'cd'])
  expect(objectOf(inline)).toMatchObject({ source: 'images/pic.png', width: 20, height: 10 })
  // A place in the middle of other objects of the same block is one behind them.
  const beside = run(open('<ellipse square>', '<image square>', 'ab'), pick('image'), moveObject(spot(0), { wrap: 'square' }))
  expect(show(beside)).toEqual(['<ellipse square>', '[<image square>]', 'ab'])
})

test('objects go into the text and out of it', () => {
  const floating = run(open('ab', '<image square>', 'cd'), pick())
  expect(show(run(floating, putInText('block')))).toEqual(['ab', '[<image>]', 'cd'])
  const inline = run(floating, putInText('inline'))
  expect(show(inline)).toEqual(['ab', '<pic>cd'])
  expect(objects.currentObject(inline)).toMatchObject({ isSelected: true })
  expect(show(run(inline, putInText('block')))).toEqual(['ab', '[<image>]', 'cd'])
  // Alone in a paragraph, it keeps its alignment.
  const alone = run(open('ab', '<image>', 'cd'), pick(), objects.changeObject({ align: 'center' }), putInText('inline'))
  expect(bodyOf(alone)[1]).toMatchObject({ align: 'center', content: [{ image: {} }] })
  expect(putInText('inline')(run(open('<ellipse>', ''), pick()))).toBe(false)
})

test('moves objects in the text', () => {
  const inline = run(open('a<pic>b', 'cd'), pick())
  const to = (state: ReturnType<typeof open>, paragraph: number, offset: number) =>
    moveInText(toPosition(state.doc, BODY, { paragraph, offset }))
  expect(show(run(inline, to(inline, 1, 1)))).toEqual(['ab', 'c<pic>d'])
  const block = run(open('ab', '<image>', 'cd', 'ef'), pick())
  expect(show(run(block, to(block, 0, 0)))).toEqual(['[<image>]', 'ab', 'cd', 'ef'])
  expect(show(run(block, to(block, 2, 2)))).toEqual(['ab', 'cd', 'ef', '[<image>]', ''])
})

test('arrows and the order of objects', () => {
  const state = run(open('<ellipse square>', '<image square>', '<diamond square>', 'ab'), pick('image'))
  expect(show(run(state, arrange(1)))).toEqual(['<ellipse square>', '<diamond square>', '[<image square>]', 'ab'])
  expect(show(run(state, arrange(-1)))).toEqual(['[<image square>]', '<ellipse square>', '<diamond square>', 'ab'])
  expect(arrange(1)(run(state, arrange(1)))).toBe(false)
  expect(bodyOf(run(state, nudgeObject(-1, 10)))[1]).toMatchObject({ placement: { x: -1, y: 10 } })
  expect(nudgeObject(1, 0)(run(open('<image>', ''), pick()))).toBe(false)
})

test('the engine counts paragraphs and objects', () => {
  const state = open('ab', '<ellipse square: c / d|e>', [['f', 'g']], '<image>', 'hi')
  const { doc, selection } = state
  expect(toPlace(selection.$head)).toEqual({ paragraph: 2, offset: 1, trailing: false })
  expect(toPosition(doc, BODY, { paragraph: 2, offset: 1 })).toBe(selection.head)
  expect(toPosition(doc, HEADER, { paragraph: 0, offset: 0 })).toBe(2)
  const image = objectPosition(doc, BODY, 1)!
  expect(doc.nodeAt(image)!.type.name).toBe('figure')
  expect(objectNumber(doc, image)).toBe(1)
  expect(objectPosition(doc, BODY, 2)).toBeUndefined()
})

test('deleting the selected object puts the cursor where it was', () => {
  const state = run(open('ab', '<image>', 'cd'), pick())
  expect(show(state.apply(deleteSelected(state)))).toEqual(['ab', '|cd'])
})

test('the content of barcodes as text', () => {
  const content = [{ text: 'https://a.bc/' }, { variable: 'customer.name' }, { variable: 'Größe_1-a' }, { text: '?x' }]
  const text = 'https://a.bc/{customer.name}{Größe_1-a}?x'
  expect(wordsToText(content)).toBe(text)
  expect(textToWords(text)).toEqual(content)
  expect(textToWords('')).toEqual([])
  // Other braces are just letters.
  expect(textToWords('{"a": "{b}", "c d": {}}')).toEqual([{ text: '{"a": "' }, { variable: 'b' }, { text: '", "c d": {}}' }])
})

test('barcodes go into the text and out of it', () => {
  const state = run(open('ab', '<barcode square: {customer.name}>', 'cd'), pick())
  const inline = run(state, putInText('inline'))
  expect(show(inline)).toEqual(['ab', '<code: {customer.name}>cd'])
  const block = run(inline, putInText('block'))
  expect(show(block)).toEqual(['ab', '[<barcode: {customer.name}>]', 'cd'])
  expect(objectOf(block)).toEqual({
    type: 'barcode',
    kind: 'code-128',
    content: [{ variable: 'customer.name' }],
    width: 100,
    height: 50,
    spaceAfter: 8,
  })
  expect(show(run(inline, moveObject(spot(0), { wrap: 'front' })))[0]).toBe('[<barcode front: {customer.name}>]')
})

test('shows inputs in barcodes', () => {
  const state = run(open([['a|', 'b']], ''), insert.insertInline(newBarcode('code-128', { width: 9, height: 9 })), pick())
  const code = { kind: 'code-128', content: [{ text: 'EXAMPLE' }], width: 9, height: 9, showText: true }
  expect(tableOf(state).rows[0]).toHaveProperty('cells.0.content.0.content', [{ text: 'a' }, { barcode: code }])
  // An input takes the place of the example. After that, they are added.
  const one = run(state, insert.insertVariable('customer.name'))
  expect(show(one)[0]).toEqual([['a<code: {customer.name}>', 'b']])
  const two = run(one, insert.insertVariable('items.name'))
  expect(show(two)[0]).toEqual([['a<code: {customer.name}{items.name}>', 'b']])
  expect(tableOf(two).rows[0]!.repeat).toBe('items')
  // A number with a fixed length has no room for more.
  const number = run(two, changeObject({ kind: 'ean-8' }), insert.insertVariable('items.unit_price'))
  expect(show(number)[0]).toEqual([['a<code: {items.unit_price}>', 'b']])
})

test('barcodes follow the names of inputs', () => {
  const code = insert.insertInline(newBarcode('code-128', { width: 9, height: 9 }))
  const state = run(
    open([['|', '']], '<barcode: {customer.name}>', ''),
    ...[code, pick(), insert.insertVariable('items.name')],
    ...[moveTo(1, 0), insert.insertVariable('items.name')],
  )
  expect(['items', 'items.name', 'customer', 'customer.name'].map((name) => countUses(state.doc, name))).toEqual([3, 2, 1, 1])
  const items = run(state, changeInput(undefined, 'items', { ...inputs[1]!, name: 'lines' }))
  expect(show(items)[0]).toEqual([['<code: {lines.name}>', '{lines.name}|']])
  const field = run(state, changeInput('items', 'name', { name: 'title', type: 'text' }))
  expect(show(field)[0]).toEqual([['<code: {items.title}>', '{items.title}|']])
  const customer = run(state, changeInput(undefined, 'customer.name', { name: 'client', type: 'text' }))
  expect(show(customer)[1]).toBe('<barcode: {client}>')
})

test('without a value, objects get the usual one', () => {
  const plain = run(openWith({ inputs: [{ name: 'photo', type: 'image' }] }, '<barcode: a>', '<image>', ''), pick('barcode'))
  const barcode = run(plain, changeObject({ color: '#FF0000', showText: true, spaceAfter: 9 }))
  expect(barcode.doc.eq(plain.doc)).toBe(false)
  expect(run(barcode, changeObject({ color: undefined, showText: undefined, spaceAfter: undefined })).doc.eq(plain.doc)).toBe(true)
  const image = run(plain, pick('image'), changeObject({ variable: 'photo', source: undefined, fit: 'cover', anchor: 'top' }))
  const back = run(image, changeObject({ variable: undefined, source: 'images/a.png', fit: undefined, anchor: undefined }))
  expect(back.doc.eq(plain.doc)).toBe(true)
})

test('other kinds of barcodes', () => {
  const kind = (state: ReturnType<typeof open>) => {
    const { kind, content, width, height, showText = false } = objectOf(state) as BarcodeBlock
    return [kind, wordsToText(content), width, height, showText]
  }
  const size = { width: 140, height: 45 }
  const plain = run(open('<barcode: EXAMPLE>', ''), pick(), changeObject(size))
  expect(kind(plain)).toEqual(['code-128', 'EXAMPLE', 140, 45, false])
  // What is new takes everything from the other kind.
  expect(kind(run(plain, changeKind('code-39', true)))).toEqual(['code-39', 'EXAMPLE', 180, 45, false])
  expect(kind(run(plain, changeKind('qr', true)))).toEqual(['qr', 'https://example.com', 72, 72, false])
  // Otherwise, what fits is kept.
  const changed = run(plain, changeObject({ content: [{ text: 'A7' }], width: 99, showText: true }))
  expect(kind(run(changed, changeKind('code-39', true)))).toEqual(['code-39', 'A7', 99, 45, true])
  expect(kind(run(changed, changeKind('qr', true)))).toEqual(['qr', 'A7', 72, 72, false])
  expect(kind(run(changed, changeKind('qr', true), changeKind('ean-8', false)))).toEqual(['ean-8', '20000004', 64, 50, true])
  expect(changeKind('qr', true)(run(open('<image>', ''), pick()))).toBe(false)
})
