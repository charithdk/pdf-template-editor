import { gzipSync } from 'node:zlib'
import { expect, test } from 'vitest'
import { fontsInDrawing, isDrawing, typeOf } from '../src/drawings.js'
import { loadImage, readImage } from '../src/editor/images.js'
import { createTemplate, loadTemplate, type TemplateDocument } from '../src/generate.js'
import { file } from './files.js'
import { unzip } from './unzip.js'

const bytes = (text: string) => new TextEncoder().encode(text)
const date = new Date('2026-12-25T10:00:00Z')

/** An image of 100 by 50 points. */
const svg = (content: string) => bytes(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 50">${content}</svg>`)

/** A document with nothing but a line of text and an image, which is a file of the template or comes from the data. */
const withImage = (image: { source: string } | { variable: string }): TemplateDocument => ({
  format: 'pdf-template',
  version: 5,
  language: 'en',
  styles: { normal: { name: 'Normal', font: 'Carlito', size: 11, color: '#000000', lineSpacing: 1.2 } },
  inputs: [{ name: 'chart', type: 'image' }],
  body: [
    { type: 'paragraph', content: [{ text: 'A chart' }] },
    { type: 'image', width: 200, height: 100, alt: 'A chart', ...image },
  ],
})

test('drawings are prepared once and look the same after saving', async () => {
  const sales: TemplateDocument = JSON.parse(file('parity/templates/sales.json').toString())
  const names = ['harbour', 'evening', 'revenue', 'sold'].map((name) => `images/${name}.svg`)
  const images = Object.fromEntries(names.map((name) => [name, file(`parity/${name}`)]))
  const template = await createTemplate(sales, { images })
  const saved = await template.toFile()
  const logo = unzip(saved).get('images/harbour.svg')!.toString()
  expect(images['images/harbour.svg']!.toString()).toMatch(/<!DOCTYPE[^]*<text/)
  expect(logo).toMatch(/^<!--pdf-template \w+-->\n<svg /)
  expect(logo).not.toMatch(/<!DOCTYPE|<text/)
  const opened = await loadTemplate(saved)
  expect(opened.document).toEqual(sales)
  expect(await opened.render(sales.sample!, { date })).toEqual(await template.render(sales.sample!, { date }))
  // Nothing changes when it's saved again.
  expect(unzip(await opened.toFile()).get('images/harbour.svg')!.toString()).toBe(logo)
})

test('text in a drawing gets its font, which the template then no longer needs', async () => {
  const filesWith = async (font: string) => {
    const image = svg(`<text y="20" font-family="${font}">Text</text>`)
    const template = await createTemplate(withImage({ source: 'images/a.svg' }), { images: { 'images/a.svg': image } })
    return unzip(await template.toFile())
  }
  const [arial, courier] = await Promise.all([filesWith('Arial'), filesWith('Courier New, monospace')])
  const image = 'images/a.svg'
  expect(arial.get(image)!.toString()).toContain('<path')
  expect(arial.get(image)!.equals(courier.get(image)!)).toBe(false)
  for (const files of [arial, courier]) {
    expect([...files.keys()].filter((name) => name.startsWith('fonts/'))).toEqual(['fonts/Carlito-Regular.ttf'])
  }
})

test('says what a drawing has that PDFs can’t have', async () => {
  const html = svg('<foreignObject width="50" height="20"><p xmlns="http://www.w3.org/1999/xhtml">Text</p></foreignObject>')
  const added = createTemplate(withImage({ source: 'images/a.svg' }), { images: { 'images/a.svg': html } })
  await expect(added).rejects.toMatchObject({ code: 'invalid-image', problems: [{ path: 'images/a.svg', code: 'bad-image' }] })
  const template = await createTemplate(withImage({ variable: 'chart' }))
  await expect(template.render({ chart: html })).rejects.toMatchObject({ code: 'invalid-data', problems: [{ path: 'chart' }] })
  // Shadows are only left out.
  const shadow = '<filter id="s"><feDropShadow/></filter><path d="M0 0h9v9z" filter="url(#s)"/>'
  const [plain, pretty] = await Promise.all(
    [svg('<path d="M0 0h9v9z"/>'), svg(shadow)].map((chart) => template.render({ chart }, { date })),
  )
  expect(pretty).toEqual(plain)
})

test('takes drawings from the data in many forms', async () => {
  const template = await createTemplate(withImage({ variable: 'chart' }))
  const image = svg('<text y="20">Größe</text>')
  const text = new TextDecoder().decode(image)
  const base64 = Buffer.from(image).toString('base64')
  const expected = await template.render({ chart: image }, { date })
  const charts = [
    text,
    text.replace(' xmlns="http://www.w3.org/2000/svg"', ''),
    base64,
    `data:image/svg+xml;base64,${base64}`,
    `data:image/svg+xml,${encodeURIComponent(text)}`,
    new Blob([image]),
  ]
  for (const chart of charts) expect(await template.render({ chart }, { date })).toEqual(expected)
})

test('knows drawings and the fonts that they may need', async () => {
  const kinds = [svg(''), bytes('\ufeff \n<?xml version="1.0"?><svg/>'), Uint8Array.of(0x1f, 0x8b, 8)]
  expect(kinds.map(isDrawing)).toEqual([true, true, true])
  const photo = file('parity/images/hills.jpg')
  const logo = file('parity/images/logo.png')
  expect([photo, logo, new Uint8Array()].map(isDrawing)).toEqual([false, false, false])
  expect([photo, logo, kinds[0]!].map(typeOf)).toEqual(['image/jpeg', 'image/png', 'image/svg+xml'])

  const fonts = (look: string) => fontsInDrawing(svg(`<text ${look}>Text</text>`))
  expect(fonts('font-family="Helvetica, sans-serif"')).toEqual(['Liberation Sans'])
  expect(fonts('style="font: 12px Georgia, serif"')).toEqual(['Liberation Serif'])
  expect(fonts('font-family="Consolas, monospace"')).toEqual(['Liberation Mono'])
  expect(fonts('font-family="Calibri"')).toEqual(['Carlito'])
  expect(fonts('font-family="Fraktur"')).toEqual([])
  expect(fontsInDrawing(svg('<g font-family="Arial"><path d="M0 0h9"/></g>'))).toEqual([])
  expect(fontsInDrawing(photo)).toEqual([])
})

test('unpacks drawings, but not without an end', async () => {
  const image = svg('<path d="M0 0h9v9z"/>')
  const unpack = async (file: Uint8Array) => (await readImage(new Blob([new Uint8Array(gzipSync(file))]))).file
  expect(await unpack(image)).toEqual(image)
  await expect(unpack(new Uint8Array(100_000_001).fill(32))).rejects.toThrow('too large')
})

test('gets pasted images out of their addresses', async () => {
  const text = '<svg xmlns="http://www.w3.org/2000/svg"><!-- 100 % größer --></svg>'
  const base64 = Buffer.from(text).toString('base64')
  const addresses = [
    `data:image/svg+xml,${encodeURIComponent(text)}`,
    `data:image/svg+xml;charset=utf-8,${text.replace('100 %', '100 %25')}`,
    `data:image/svg+xml;charset=utf-8;base64,${base64}`,
  ]
  for (const address of addresses) {
    const blob = await loadImage(address)
    expect(blob.type).toBe('image/svg+xml')
    expect(await blob.text()).toBe(text)
    // It stays as it is, whatever it's called.
    expect(new TextDecoder().decode((await readImage(new Blob([blob]))).file)).toBe(text)
  }
})
