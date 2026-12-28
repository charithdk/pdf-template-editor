import type { Engine } from '../engine.js'
import type { BooleanFormat, DateFormat, Format, NumberFormat } from '../types.js'

// How people in different countries write numbers and dates. That comes from the browser, and is written down in the
// template, so it's the same everywhere afterwards.

type NumberOptions = Intl.NumberFormatOptions
type DateOptions = Intl.DateTimeFormatOptions

/** What a value looks like, or what's wrong with the format. With a value of another type, there's neither. */
export interface Printed {
  text?: string
  problem?: string
}

export type Print = (value: unknown, format: Format) => Printed

/** Prints values as the engine does it in PDFs. */
export function printer(engine: Engine, language: string): Print {
  return (value, format) => engine.json('print_value', JSON.stringify(value ?? null), JSON.stringify(format), language)
}

/** What values look like that have no format. */
export const plainFormats: Record<Format['type'], Format> = {
  number: { type: 'number' },
  date: { type: 'date', pattern: 'yyyy-MM-dd' },
  boolean: { type: 'boolean', yes: 'Yes', no: 'No' },
}

/** The language itself, or English if browsers refuse it. The engine takes more than they do. */
export function knownLanguage(language: string): string {
  try {
    return Intl.getCanonicalLocales(language)[0]!
  } catch {
    return 'en-US'
  }
}

/** Narrow spaces are in few fonts, so a usual one takes their place. It doesn't let a line end there either. */
const tidy = (text: string) => text.replace(/\u202F|\u2009/g, '\u00A0')

/** The digit for 0 in a language, if it isn't that one. */
function zeroIn(language: string): { zeroDigit?: string } {
  const digit = new Intl.NumberFormat(language).format(0)
  return digit === '0' ? {} : { zeroDigit: digit }
}

/** The format that a language has for numbers. */
export function numberLike(tag: string, options: NumberOptions = {}): NumberFormat {
  const language = knownLanguage(tag)
  const intl = new Intl.NumberFormat(language, options)
  const isDigits = ({ type }: Intl.NumberFormatPart) => ['integer', 'group', 'decimal', 'fraction'].includes(type)
  const around = (value: number) => {
    const parts = intl.formatToParts(value)
    const [first, last] = [parts.findIndex(isDigits), parts.map(isDigits).lastIndexOf(true)]
    const join = (parts: Intl.NumberFormatPart[]) => tidy(parts.map(({ value }) => value).join(''))
    return [join(parts.slice(0, first)), join(parts.slice(last + 1))] as const
  }
  const [prefix, suffix] = around(1)
  const [negativePrefix, negativeSuffix] = around(-1)
  // Some languages only start to group digits with the fifth one, and some have other marks for amounts of money.
  const long = new Intl.NumberFormat(language, { ...options, minimumFractionDigits: 1, maximumFractionDigits: 1 })
  const parts = long.formatToParts(1234567.5)
  const mark = (type: string) => parts.find((part) => part.type === type)?.value
  const [groupMark, decimalMark = '.'] = [mark('group'), mark('decimal')]
  const isIndian = parts.filter(({ type }) => type === 'integer')[1]?.value.length === 2
  const { minimumFractionDigits: least = 0, maximumFractionDigits: most = 0 } = intl.resolvedOptions()
  return {
    type: 'number',
    ...(options.maximumFractionDigits !== undefined || options.style ? { decimals: most } : {}),
    ...(least < most && { dropZeros: true }),
    ...(decimalMark !== '.' && { decimalMark }),
    ...(groupMark && options.useGrouping !== false && { groupMark: tidy(groupMark) }),
    ...(isIndian && { grouping: 'indian' }),
    ...(options.style === 'percent' && { shift: 2 }),
    ...(prefix && { prefix }),
    ...(suffix && { suffix }),
    ...(negativePrefix !== `-${prefix}` && { negativePrefix }),
    ...(negativeSuffix !== suffix && { negativeSuffix }),
    ...zeroIn(language),
  }
}

/** Text in a pattern for dates. Letters would mean something there. */
export function quoted(text: string): string {
  return /[a-z']/i.test(text) ? `'${text.replaceAll("'", "''")}'` : text
}

/** A day of every month, in the morning and with one digit each. */
const examples = Array.from({ length: 12 }, (_, month) => new Date(2023, month, 1 + ((month + 4) % 9), 9, 7, 8))

const nameForms: [pattern: string, options: DateOptions][] = [
  ['MMMM', { month: 'long', day: 'numeric' }],
  ['LLLL', { month: 'long' }],
  ['MMM', { month: 'short', day: 'numeric' }],
  ['LLL', { month: 'short' }],
  ['EEEE', { weekday: 'long', day: 'numeric' }],
  ['cccc', { weekday: 'long' }],
  ['EEE', { weekday: 'short', day: 'numeric' }],
  ['ccc', { weekday: 'short' }],
]

/** The format that a language has for dates. There's none if it has something else in it, such as a time zone. */
export function dateLike(tag: string, options: DateOptions): DateFormat | undefined {
  const language = knownLanguage(tag)
  const partsWith = (options: DateOptions) => {
    const intl = new Intl.DateTimeFormat(language, { ...options, calendar: 'gregory' })
    return examples.map((date) => intl.formatToParts(date))
  }
  const all = partsWith(options)
  const zero = zeroIn(language)
  const { zeroDigit = '0' } = zero
  const western = (text: string) => text.replace(/\p{Nd}/gu, (digit) => String(digit.codePointAt(0)! - zeroDigit.codePointAt(0)!))
  const is12Hours = all[0]!.some(({ type }) => type === 'dayPeriod')
  const letters: Record<string, string> = { day: 'd', month: 'M', hour: is12Hours ? 'h' : 'H', minute: 'm', second: 's' }
  let isKnown = true
  const pattern = all[0]!.map(({ type, value }, i) => {
    const number = western(value)
    if (type === 'literal') return quoted(tidy(value))
    if (type === 'dayPeriod') return 'a'
    if (type === 'year' && /^\d+$/.test(number)) return number.length === 2 ? 'yy' : 'yyyy'
    if (letters[type] && /^\d+$/.test(number)) return letters[type].repeat(number.length)
    const form = nameForms.find(([pattern, options]) => {
      if ((pattern[0] === 'M' || pattern[0] === 'L') !== (type === 'month')) return false
      const names = partsWith(options)
      return all.every((parts, month) => names[month]!.find((part) => part.type === type)?.value === parts[i]?.value)
    })
    isKnown &&= form !== undefined
    return form?.[0] ?? ''
  })
  return isKnown ? { type: 'date', pattern: pattern.join(''), ...zero } : undefined
}

/** How dates are usually written in a letter. */
export function usualDate(language: string): DateFormat {
  return dateLike(language, { dateStyle: 'long' }) ?? { type: 'date', pattern: 'yyyy-MM-dd' }
}

/** The currencies of countries where people often send invoices. */
const currencies: Record<string, string> = Object.fromEntries(
  Object.entries({
    AED: 'AE',
    ARS: 'AR',
    AUD: 'AU',
    BDT: 'BD',
    BGN: 'BG',
    BRL: 'BR',
    CAD: 'CA',
    CHF: 'CH LI',
    CLP: 'CL',
    CNY: 'CN',
    COP: 'CO',
    CZK: 'CZ',
    DKK: 'DK',
    EGP: 'EG',
    EUR: 'AT BE CY DE EE ES FI FR GR HR IE IT LT LU LV MT NL PT SI SK',
    GBP: 'GB',
    HKD: 'HK',
    HUF: 'HU',
    IDR: 'ID',
    ILS: 'IL',
    INR: 'IN',
    ISK: 'IS',
    JPY: 'JP',
    KES: 'KE',
    KRW: 'KR',
    LKR: 'LK',
    MAD: 'MA',
    MXN: 'MX',
    MYR: 'MY',
    NGN: 'NG',
    NOK: 'NO',
    NZD: 'NZ',
    PEN: 'PE',
    PHP: 'PH',
    PKR: 'PK',
    PLN: 'PL',
    RON: 'RO',
    RSD: 'RS',
    SAR: 'SA',
    SEK: 'SE',
    SGD: 'SG',
    THB: 'TH',
    TRY: 'TR',
    TWD: 'TW',
    UAH: 'UA',
    USD: 'US',
    VND: 'VN',
    ZAR: 'ZA',
  }).flatMap(([currency, regions]) => regions.split(' ').map((region) => [region, currency])),
)

/** The currencies to choose from. */
export const knownCurrencies: string[] = [...new Set(Object.values(currencies))].sort()

/** The currency of the country that a language belongs to, such as `EUR` for `de-DE`. */
export function currencyOf(language: string): string {
  const { region } = new Intl.Locale(knownLanguage(language)).maximize()
  return currencies[region ?? ''] ?? 'USD'
}

/** Formats to choose from, starting with the most common ones. */
export function usualFormats(type: Format['type'], language: string, currency: string = currencyOf(language)): Format[] {
  if (type === 'number') {
    const money: NumberOptions = { style: 'currency', currency }
    return [
      numberLike(language, money),
      numberLike(language, { ...money, minimumFractionDigits: 0, maximumFractionDigits: 0 }),
      numberLike(language, { minimumFractionDigits: 2, maximumFractionDigits: 2 }),
      numberLike(language, { maximumFractionDigits: 0 }),
      numberLike(language, { style: 'percent', maximumFractionDigits: 1 }),
    ]
  }
  // Without any format, dates are like 2026-12-24.
  if (type === 'date') {
    const styles = ['long', 'medium', 'short', 'full'] as const
    const formats = [
      ...styles.map((dateStyle) => dateLike(language, { dateStyle })),
      dateLike(language, { day: '2-digit', month: '2-digit', year: 'numeric' }),
      dateLike(language, { month: 'long', year: 'numeric' }),
      dateLike(language, { dateStyle: 'medium', timeStyle: 'short' }),
    ].filter((format) => format !== undefined)
    const isPlain = ({ pattern, zeroDigit }: DateFormat) => pattern === 'yyyy-MM-dd' && !zeroDigit
    return formats.filter((format, i) => formats.findIndex(({ pattern }) => pattern === format.pattern) === i && !isPlain(format))
  }
  // Without any format, it's Yes and No.
  const pairs = [['✓', '–'], ['☑', '☐'], ['✓', '']]
  return pairs.map(([yes, no]): BooleanFormat => ({ type: 'boolean', yes: yes!, no: no! }))
}
