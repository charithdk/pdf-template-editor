import { expect, test } from 'vitest'
import { usualFormats } from '../src/editor/formats.js'
import { changeNumber, commonMarks, marksOf, minusOf } from '../src/editor/number-parts.js'
import type { NumberFormat } from '../src/types.js'
import { print } from './print.js'

const negative = (format: NumberFormat) => print(-1234.5, format).text
const euros: NumberFormat = { type: 'number', decimals: 2, groupMark: ',', prefix: '€' }

test('numbers below 0 follow the currency', () => {
  expect(minusOf(euros)).toBe('first')
  expect(negative(euros)).toBe('-€1,234.50')
  const all = (['first', 'before', 'after', 'brackets'] as const).map((minus) => changeNumber(euros, { minus }))
  expect(all.map(negative)).toEqual(['-€1,234.50', '€-1,234.50', '€1,234.50-', '(€1,234.50)'])
  expect(all.map(minusOf)).toEqual(['first', 'before', 'after', 'brackets'])
  const next = all.map((format) => changeNumber(format, { prefix: '', suffix: ' kr' }))
  expect(next.map(negative)).toEqual(['-1,234.50 kr', '-1,234.50 kr', '1,234.50- kr', '(1,234.50 kr)'])
  // In Arabic, the minus has an invisible mark that belongs to it.
  const [arabic] = usualFormats('number', 'ar-EG') as [NumberFormat]
  expect(minusOf(arabic)).toBe('first')
  const [minus] = arabic.negativePrefix!.split(arabic.prefix!)
  expect(minus).toHaveLength(2)
  expect(changeNumber(arabic, { prefix: 'EGP ' }).negativePrefix).toBe(`${minus}EGP `)
  // The usual one isn't written down.
  expect(changeNumber(all[3]!, { minus: 'first' })).toEqual(euros)
  // A longer minus stays one.
  const swedish = changeNumber({ type: 'number', negativePrefix: '\u2212' }, { suffix: ' kr' })
  expect(negative(swedish)).toBe('\u22121234.5 kr')
  // Something else is kept until it changes.
  const words: NumberFormat = { type: 'number', negativePrefix: 'minus ' }
  expect(minusOf(words)).toBeUndefined()
  expect(changeNumber(words, { decimals: 2 })).toEqual({ ...words, decimals: 2 })
  expect(negative(changeNumber(words, { suffix: ' m' }))).toBe('-1234.5 m')
})

test('a changed format says no more than it has to', () => {
  expect(changeNumber(euros, {})).toEqual(euros)
  expect(changeNumber(euros, { decimals: undefined, groupMark: '', prefix: '', shift: 0 })).toEqual({ type: 'number' })
  expect(changeNumber(euros, { shift: 2, dropZeros: true })).toEqual({ ...euros, shift: 2, dropZeros: true })
  // Without decimals, there are no zeros to leave out, and without marks no groups.
  expect(changeNumber({ ...euros, dropZeros: true }, { decimals: 0 })).toEqual({ ...euros, decimals: 0 })
  expect(changeNumber({ ...euros, grouping: 'indian' }, { groupMark: undefined })).not.toHaveProperty('grouping')
  // Neither do those that come from the browser.
  for (const language of ['en-US', 'de-DE', 'fr-CH', 'sv-SE', 'hi-IN', 'ar-EG', 'ja-JP', 'nl-NL', 'da-DK']) {
    for (const format of usualFormats('number', language) as NumberFormat[]) expect(changeNumber(format, {})).toEqual(format)
  }
})

test('marks between digits', () => {
  const texts = commonMarks.map((marks) => print(1234567.89, { type: 'number', ...marks }).text)
  expect(texts).toEqual([
    ...['1,234,567.89', '1.234.567,89', '1\u00A0234\u00A0567,89', '1\u00A0234\u00A0567.89', '1’234’567.89'],
    ...['12,34,567.89', '1234567.89', '1234567,89'],
  ])
  expect(commonMarks.map((marks) => marksOf({ type: 'number', decimals: 3, ...marks }))).toEqual(commonMarks)
})
