import { expect, test } from 'vitest'
import { currencyOf, dateLike, numberLike, plainFormats, quoted, usualFormats } from '../src/editor/formats.js'
import type { Format } from '../src/types.js'
import { print, printIn } from './print.js'

/** Languages with their own digits, marks, groups, signs or orders. */
const languages = [
  ...['ar-EG', 'ar-MA', 'bg-BG', 'bn-BD', 'cs-CZ', 'da-DK', 'de-AT', 'de-CH', 'de-DE', 'el-GR', 'en-AU', 'en-CA', 'en-GB', 'en-IN'],
  ...['en-US', 'en-ZA', 'es-419', 'es-AR', 'es-ES', 'et-EE', 'fa-IR', 'fi-FI', 'fr-CA', 'fr-CH', 'fr-FR', 'gu-IN', 'he-IL', 'hi-IN'],
  ...['hr-HR', 'hu-HU', 'id-ID', 'is-IS', 'it-IT', 'ja-JP', 'ka-GE', 'ko-KR', 'lt-LT', 'lv-LV', 'mk-MK', 'mr-IN', 'ms-MY', 'my-MM'],
  ...['nb-NO', 'ne-NP', 'nl-BE', 'nl-NL', 'pl-PL', 'pt-BR', 'pt-PT', 'ro-RO', 'ru-RU', 'si-LK', 'sk-SK', 'sl-SI', 'sr-RS', 'sv-SE'],
  ...['ta-IN', 'te-IN', 'th-TH', 'tr-TR', 'uk-UA', 'ur-PK', 'vi-VN', 'zh-CN', 'zh-HK', 'zh-TW'],
]

/** Narrow spaces are in few fonts. */
const tidy = (text: string) => text.replace(/[\u202F\u2009]/g, '\u00A0')

/** Languages in which `grouping` can't say when numbers get their first mark, such as 1234 in Spanish. */
const groupsLate = (language: string) => !new Intl.NumberFormat(language).formatToParts(1234).some(({ type }) => type === 'group')

test.each(languages)('prints numbers in %s like a browser', (language) => {
  const currency = currencyOf(language)
  const styles: Intl.NumberFormatOptions[] = [
    { style: 'currency', currency },
    { style: 'currency', currency: 'EUR' },
    { style: 'currency', currency, minimumFractionDigits: 0, maximumFractionDigits: 0 },
    { style: 'percent', maximumFractionDigits: 1 },
    { minimumFractionDigits: 2, maximumFractionDigits: 2 },
    { maximumFractionDigits: 3 },
  ]
  for (const options of styles) {
    const intl = new Intl.NumberFormat(language, options)
    const format = numberLike(language, options)
    for (const value of [0, 1, -1, 0.125, 12.5, 999.994, 1234.5, -12345.678, 9876543.21]) {
      const expected = tidy(intl.format(value))
      if (groupsLate(language) && expected.replace(/[.,٫]\p{Nd}{1,2}(?!\p{Nd})/u, '').match(/\p{Nd}/gu)!.length === 4) continue
      expect([value, options, print(value, format).text]).toEqual([value, options, expected])
    }
  }
})

test.each(languages)('prints dates in %s like a browser', (language) => {
  const styles: Intl.DateTimeFormatOptions[] = [
    { dateStyle: 'full' },
    { dateStyle: 'long' },
    { dateStyle: 'medium' },
    { dateStyle: 'short' },
    { dateStyle: 'medium', timeStyle: 'short' },
    { day: '2-digit', month: '2-digit', year: 'numeric' },
    { month: 'long', year: 'numeric' },
    { weekday: 'short', day: 'numeric', month: 'short' },
  ]
  for (const options of styles) {
    const format = dateLike(language, options)
    const intl = new Intl.DateTimeFormat(language, { ...options, calendar: 'gregory' })
    for (const value of ['2026-01-05T08:03', '2026-05-31T13:30', '2026-08-09T00:00', '2026-12-24T18:45']) {
      // In Taiwan, the parts of the day have more names than AM and PM.
      if (!format || (language === 'zh-TW' && options.timeStyle)) continue
      // The names in the engine are newer than those in Node.js, and AM in India has large letters now.
      const parts = intl.formatToParts(new Date(value))
      const expected = parts.map(({ type, value }) => (language === 'en-IN' && type === 'dayPeriod' ? value.toUpperCase() : value))
      const printed = printIn(language)(value, format).text
      expect([value, options, format.pattern, printed]).toEqual([value, options, format.pattern, tidy(expected.join(''))])
    }
  }
})

test('every language has formats to choose from', () => {
  const types = ['number', 'date', 'boolean'] as const
  for (const language of [...languages, 'en', 'xx', 'not a language', '']) {
    for (const type of types) {
      const formats = usualFormats(type, language)
      expect(formats.length).toBeGreaterThan(2)
      for (const format of formats) expect(print(...exampleFor(format))).toEqual({ text: expect.any(String) })
    }
  }
  expect(usualFormats('number', 'en-US').map((format) => print(1234.5, format).text)).toEqual(['$1,234.50', '$1,235', '1,234.50', '1,235', '123,450%'])
  expect(usualFormats('date', 'de-DE').map((format) => printIn('de-DE')('2026-03-05T18:30', format).text)).toEqual([
    ...['5. März 2026', '05.03.2026', '05.03.26', 'Donnerstag, 5. März 2026', 'März 2026', '05.03.2026, 18:30'],
  ])
})

const exampleFor = (format: Format): [unknown, Format] => {
  return [{ number: 12.5, date: '2026-12-24', boolean: true }[format.type], format]
}

test('values without a format look like in the data', () => {
  expect(print('0012.50', plainFormats.number).text).toBe('12.50')
  expect(print('2026-12-24T18:30', plainFormats.date).text).toBe('2026-12-24')
  expect(print(false, plainFormats.boolean).text).toBe('No')
})

test('says what is wrong with a format or value', () => {
  expect(print(1, { type: 'number', decimalMark: ',', groupMark: ',' }).problem).toMatch('decimal mark')
  expect(print('2026-12-24', { type: 'date', pattern: 'x' }).problem).toMatch('means nothing')
  expect(print('a lot', { type: 'number' })).toEqual({})
  expect(print(undefined, { type: 'number' })).toEqual({})
})

test('letters in patterns need quotes', () => {
  expect(quoted(', ')).toBe(', ')
  expect(quoted(' de ')).toBe("' de '")
  expect(quoted("o'clock")).toBe("'o''clock'")
})
