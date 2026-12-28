import { readFileSync } from 'node:fs'
import { expect, test } from 'vitest'
import { blankDocument } from '../src/blank.js'
import { toJson } from '../src/data.js'
import { isValue } from '../src/editor/inputs.js'
import { createTemplate, type TemplateDocument } from '../src/generate.js'

const converted = async (data: object) => JSON.parse(await toJson(data))
const date = new Date('2026-12-24T10:00:00Z')
const file = readFileSync(new URL('../../../parity/images/logo.png', import.meta.url))
const base64 = file.toString('base64')

const order: TemplateDocument = {
  ...blankDocument(),
  inputs: [
    { name: 'due', type: 'date', required: true },
    { name: 'express', type: 'boolean' },
    { name: 'photo', type: 'image' },
    { name: 'orders', type: 'list', fields: [{ name: 'items', type: 'list', fields: [{ name: 'price', type: 'number', required: true }] }] },
  ],
  body: [
    { type: 'paragraph', content: [{ variable: 'due', format: { type: 'date', pattern: "d MMMM yyyy 'at' H:mm" } }] },
    { type: 'image', variable: 'photo', width: 60, height: 40, alt: 'The photo' },
    { type: 'paragraph', when: { all: [{ input: 'express', is: 'yes' }] }, content: [{ text: 'By courier' }] },
    { type: 'section', repeat: 'orders.items', content: [{ type: 'paragraph', content: [{ variable: 'orders.items.price' }] }] },
  ],
}

test('dates become the time on the clock here', async () => {
  const zone = process.env.TZ
  process.env.TZ = 'America/New_York'
  try {
    const data = { day: new Date(2026, 11, 4), moment: new Date('2026-12-24T20:30:05.678Z'), list: [new Date(NaN)] }
    expect(await converted(data)).toEqual({ day: '2026-12-04T00:00:00', moment: '2026-12-24T15:30:05', list: ['Invalid Date'] })
  } finally {
    if (zone === undefined) delete process.env.TZ
    else process.env.TZ = zone
  }
})

test('files become Base64', async () => {
  const bytes = new Uint8Array(file)
  const larger = new Uint8Array([1, ...bytes, 2])
  const blob = new Blob([file], { type: 'image/png' })
  const forms = [file, bytes, bytes.buffer, larger.subarray(1, -1), new DataView(bytes.buffer), blob, blob, new File([file], 'logo.png')]
  expect(await converted({ forms })).toEqual({ forms: forms.map(() => base64) })
  expect(await converted({ empty: new Uint8Array() })).toEqual({ empty: '' })
})

test('everything else stays as in JSON', async () => {
  const data = { text: 'é', number: 0.1, yes: true, nothing: null, list: [{ deep: { er: [1] } }], left: undefined }
  expect(await toJson(data)).toBe(JSON.stringify(data))
  expect(await toJson('{ "a": 1.00 }')).toBe('{ "a": 1.00 }')
  expect(await converted({ own: { toJSON: () => 'its own' }, large: 2n ** 70n })).toEqual({ own: 'its own', large: String(2n ** 70n) })
  // JSON would turn these into null.
  expect(await converted({ a: NaN, b: -Infinity })).toEqual({ a: 'NaN', b: '-Infinity' })
})

test('dates, files and their texts give the same PDF', async () => {
  const template = await createTemplate(order)
  const orders = [{ items: [{ price: 1.5 }, { price: '2.50' }] }, { items: [] }, {}]
  const objects = { due: new Date(2026, 11, 24, 18, 30), express: true, photo: new Blob([file]), orders }
  const texts = { due: '2026-12-24T18:30:59+01:00', express: 'TRUE', photo: `data:image/png;base64,${base64}`, orders }
  const pdf = await template.render(objects, { date })
  expect(await template.render(texts, { date })).toEqual(pdf)
  expect(await template.render(JSON.stringify(texts), { date })).toEqual(pdf)
})

test('the editor knows which values the engine can read', async () => {
  const dates = ['2026-12-24', '2026-02-29', '2024-02-29', '2100-02-29', '0000-01-01', '2026-13-01', '2026-12-32', '2026-1-1', '24.12.2026']
  const times = ['18:30', '18:30Z', '18:30+01:00', '18:30-0500', '18:30:59.25+01', '18:30+01:00[Europe/Paris]', '18:30Z[UTC]']
  const wrongTimes = ['18', '24:00', '18:60', '18:30:60', '18:30:5', '18:30:59.', '18:30+1', '18:30[Europe/Paris]', '18:30Z[]', '18:30 Z']
  const values = [
    ...[12, -0.5, 1e21, 20261224, '12', ' 12 ', '-12.50', '007', '1e3', '1.5E+3', '1e-7', '1e400', '1e401', '1e++3', '+1', '1.', '.5', '1,5', '1 000', '0x10', '--1'],
    ...[true, false, 'true', 'TRUE', ' False ', 'yes', 'No', 0, 1],
    ...[...dates, ' 2026-12-24 ', '2026-12-24 18:30', '2026-12-24t18:30z', ...[...times, ...wrongTimes].map((time) => `2026-12-24T${time}`)],
    ...['Tea', '', ' \n', null, undefined, {}, [], [1]],
  ]
  for (const type of ['text', 'number', 'date', 'boolean'] as const) {
    const template = await createTemplate({ ...blankDocument(), inputs: [{ name: 'value', type, required: true }] })
    for (const value of values) {
      const problems = await template.check({ value })
      expect([type, value, isValue(type, value)]).toEqual([type, value, problems.length === 0])
    }
  }
})

test('checks data without making a PDF', async () => {
  const template = await createTemplate(order)
  expect(await template.check({ due: new Date() })).toEqual([])
  const wrong = {
    due: new Date(NaN),
    express: 'maybe',
    photo: new Uint8Array([1, 2, 3]),
    orders: [{ items: [{ price: 1 }, { price: 'cheap' }, {}] }, 'shelves'],
  }
  expect((await template.check(wrong)).map(({ code, message }) => `${code}: ${message}`)).toEqual([
    'wrong-type: due must be a date like 2026-12-24, but it is "Invalid Date"',
    'wrong-type: express must be true or false, but it is "maybe"',
    'wrong-type: photo must be the content of a PNG, JPEG or SVG image, but it is "AQID"',
    'wrong-type: orders[0].items[1].price must be a number, but it is "cheap"',
    'missing: orders[0].items[2].price is missing',
    'wrong-type: orders[1] must be an object with a value for each field, but it is "shelves"',
  ])
  expect(await template.check('{')).toMatchObject([{ path: '', code: 'invalid-data', message: /^The data isn't valid JSON/ }])
  expect(await template.check(undefined as never)).toMatchObject([{ path: '', message: 'The data must be an object with a value for each input' }])
  // Rendering lists the same.
  await expect(template.render(wrong)).rejects.toMatchObject({ code: 'invalid-data', problems: await template.check(wrong) })
})
