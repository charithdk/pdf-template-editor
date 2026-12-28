import { expect, test } from 'vitest'
import { readTexts } from '../src/editor/readings.js'
import { printIn } from './print.js'

/** Reads texts in a language, and gives their values and what a larger number or another day would look like. */
function read(language: string, ...texts: (string | undefined)[]) {
  const reading = readTexts(texts, language, printIn(language))
  const other = reading?.type === 'date' ? '2027-03-05T07:08:09' : -1234567.891
  return reading && [...reading.values, printIn(language)(other, reading.format).text]
}

test('reads amounts', () => {
  expect(read('en-GB', '£1,032.00')).toEqual([1032, '-£1,234,567.89'])
  expect(read('en-GB', '1,032.00', '680.00', undefined, '-5.20')).toEqual([1032, 680, undefined, -5.2, '-1,234,567.89'])
  expect(read('en-US', '$12.50')).toEqual([12.5, '-$1,234,567.89'])
  expect(read('en-US', '($12.50)', '$3.00')).toEqual([-12.5, 3, '($1,234,567.89)'])
  expect(read('en-US', '-12.50')).toEqual([-12.5, '-1,234,567.89'])
  expect(read('en-US', '12.50-', '1.00')).toEqual([-12.5, 1, '1,234,567.89-'])
  expect(read('de-DE', '1.032,00 €')).toEqual([1032, '-1.234.567,89 €'])
  expect(read('de-DE', '12,5 %')).toEqual([12.5, '-1.234.567,9 %'])
  expect(read('de-CH', "CHF 1'032.00")).toEqual([1032, "-CHF 1'234'567.89"])
  expect(read('fr-FR', '1\u202F032,00 €')).toEqual([1032, '-1\u202F234\u202F567,89 €'])
  expect(read('en-IN', '₹1,23,456')).toEqual([123456, '-₹12,34,568'])
  expect(read('en-US', '20%', '7.5%')).toEqual([20, 7.5, '-1,234,567.9%'])
  expect(read('en-US', '1,032')).toEqual([1032, '-1,234,568'])
  // An English amount in a German document.
  expect(read('de-DE', '1,032.00')).toEqual([1032, '-1,234,567.89'])
  // More digits than a number in JavaScript can have.
  expect(read('en-US', '1,234,567,890,123,456.78')).toEqual(['1234567890123456.78', '-1,234,567.89'])
})

test('reads texts in languages that browsers refuse', () => {
  for (const language of ['x-a', 'e', '1234', 'en-US-US', 'i-klingon']) {
    expect([language, read(language, '$1,032.00')]).toEqual([language, [1032, '-$1,234,567.89']])
    expect([language, read(language, '4 December 2026')]).toEqual([language, ['2026-12-04', '5 March 2027']])
  }
})

test('leaves other texts alone', () => {
  for (const text of ['', ' ', 'Tea', '2026-118', '12', '0012', 'A 12.50', '12.50 kg', '01234.50', '1,23.00', 'Room 12', '+44 20 7946 0000', '1.2.3', '12.', '.5', '--1.00', 'R1', '1 234']) {
    expect([text, read('en-US', text)]).toEqual([text, undefined])
  }
  expect(read('en-US')).toBeUndefined()
  expect(read('en-US', undefined)).toBeUndefined()
  // A column only fits as a whole.
  expect(read('en-US', '12.50', 'free')).toBeUndefined()
  expect(read('en-US', '$12.50', '€12.50')).toBeUndefined()
})

test('reads dates', () => {
  expect(read('en-GB', '4 December 2026')).toEqual(['2026-12-04', '5 March 2027'])
  expect(read('en-US', 'December 4, 2026')).toEqual(['2026-12-04', 'March 5, 2027'])
  expect(read('en-US', 'Dec 14, 2026')).toEqual(['2026-12-14', 'Mar 5, 2027'])
  expect(read('en-US', '12/4/2026')).toEqual(['2026-12-04', '3/5/2027'])
  expect(read('en-GB', '12/04/2026')).toEqual(['2026-04-12', '05/03/2027'])
  // Other cells say which one the day is.
  expect(read('en-GB', '12/04/2026', '12/24/2026')).toEqual(['2026-12-04', '2026-12-24', '03/05/2027'])
  expect(read('en-US', '24/12/2026', '12/04/2026')).toEqual(['2026-12-24', '2026-04-12', '05/03/2027'])
  expect(read('en-US', '04.12.2026')).toEqual(['2026-12-04', '05.03.2027'])
  expect(read('en-US', '2026-12-04')).toEqual(['2026-12-04', '2027-03-05'])
  expect(read('en-US', '4.12.26')).toEqual(['2026-12-04', '5.3.27'])
  expect(read('en-US', '4.12.98')).toEqual(['1998-12-04', '5.3.27'])
  expect(read('de-DE', '24. Dezember 2026')).toEqual(['2026-12-24', '5. März 2027'])
  // A German date in an English document keeps its language.
  expect(read('en-US', '24. Dezember 2026')).toEqual(['2026-12-24', '5. März 2027'])
  expect(read('es-ES', '24 de diciembre de 2026')).toEqual(['2026-12-24', '5 de marzo de 2027'])
  expect(read('en-GB', 'Thursday, 24 December 2026')).toEqual(['2026-12-24', 'Friday, 5 March 2027'])
  expect(read('ja-JP', '2026年12月24日')).toEqual(['2026-12-24', '2027年3月5日'])
  expect(read('en-US', '12/24/2026 6:30 PM')).toEqual(['2026-12-24T18:30', '3/5/2027 7:08 AM'])
  expect(read('de-DE', '24.12.2026, 18:30')).toEqual(['2026-12-24T18:30', '05.03.2027, 07:08'])
  expect(read('en-US', '2026-12-24 18:30:15')).toEqual(['2026-12-24T18:30:15', '2027-03-05 07:08:09'])
})

test('leaves alone what only looks like a date', () => {
  for (const text of ['December 2026', '31/02/2026', '99/99/2026', 'Friday, 24 December 2026', '24 December', '1.2.3', '2026/118', '10-20-30-40', 'May I 1 2026', '12:30']) {
    expect([text, read('en-US', text)]).toEqual([text, undefined])
  }
})
