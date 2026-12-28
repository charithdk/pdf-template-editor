import type { DateFormat, Format, NumberFormat } from '../types.js'
import { dateLike, knownCurrencies, knownLanguage, quoted, usualDate, type Print } from './formats.js'

// Understanding the amounts and dates in a text, so that new ones can be printed in the same way

/** Values that are printed with the same format. Where there was no text, there's none. */
export interface Reading {
  type: 'number' | 'date'
  values: (string | number | undefined)[]
  format: Format
}

/**
 * Finds out whether some texts are amounts, percentages or dates, such as those in a column of a table. Printing the values
 * has to result in exactly the same texts. Plain numbers stay text, because they can also be those of articles or phones.
 */
export function readTexts(texts: readonly (string | undefined)[], tag: string, print: Print): Reading | undefined {
  const language = knownLanguage(tag)
  const given = texts.filter((text) => text !== undefined)
  if (given.length === 0) return undefined
  for (const reading of [...readNumbers(given, language), ...readDates(given, language)]) {
    if (!reading.values.every((value, i) => print(value, reading.format).text === given[i])) continue
    let next = 0
    return { ...reading, values: texts.map((text) => (text === undefined ? undefined : reading.values[next++])) }
  }
  return undefined
}

// Numbers

interface NumberParts {
  /** What stands in front of the digits and after them, with a minus or brackets if it's below 0. */
  before: string
  after: string
  isNegative: boolean
  /** The currency or the percent sign, if there's one. */
  sign: string
  whole: string
  fraction: string
}

const minus = /[-\u2212\u2013]/

/** What some countries write for their currency. It can also mean something else, such as the room R1. */
const localSigns = ['Rs', 'Rs.', 'kr', 'kr.', 'zł', 'Kč', 'Ft', 'lei', 'RM', 'Rp', 'R', 'S/', 'лв.', 'руб.', 'грн', 'дин.', 'din.', 'Fr.', 'Fr', 'SFr.']

/** Whether a text can only be the sign of a currency, also with letters as in `US$`, or a percent sign. */
const isCertain = (text: string) => /^(%|\p{L}{0,3}\p{Sc})$/u.test(text) || knownCurrencies.includes(text)

const digits = (text: string) => text.replace(/\D/g, '')

/** Reads one number if its marks are these. */
function splitNumber(text: string, decimalMark: string, groupMark: string): NumberParts | undefined {
  const [first, last] = [text.search(/\d/), text.length - [...text].reverse().join('').search(/\d/)]
  if (first < 0) return undefined
  const [before, body, after] = [text.slice(0, first), text.slice(first, last), text.slice(last)]
  const [whole = '', fraction = '', more] = body.split(decimalMark)
  if (more !== undefined || /\D/.test(fraction) || (body.includes(decimalMark) && !fraction)) return undefined
  const mark = groupMark && groupMark.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  const isWhole = /^(0|[1-9]\d*)$/.test(whole) || (mark && new RegExp(`^[1-9]\\d{0,2}((${mark}\\d{3})+|(${mark}\\d{2})*${mark}\\d{3})$`).test(whole))
  if (!isWhole) return undefined
  const around = `${before} ${after}`
  const signs = around.replace(/[\s\u00A0\u202F]+/g, ' ').split(minus)
  const isInBrackets = before.startsWith('(') && after.endsWith(')')
  if (signs.length > 2 || (isInBrackets && signs.length > 1)) return undefined
  const sign = (isInBrackets ? `${before.slice(1)} ${after.slice(0, -1)}` : signs.join(' ')).trim()
  if (sign !== '' && !isCertain(sign) && !localSigns.includes(sign)) return undefined
  return { before, after, isNegative: isInBrackets || signs.length === 2, sign, whole: digits(whole), fraction }
}

/** Which marks numbers can have: for decimals, and between groups of digits. */
function marksIn(texts: readonly string[], language: string): [decimalMark: string, groupMark: string][] {
  const usual = new Intl.NumberFormat(language).formatToParts(1234567.5).find(({ type }) => type === 'decimal')?.value ?? '.'
  const groups = [...new Set(texts.flatMap((text) => text.match(/(?<=\d)[^\d](?=\d{2,3}(\D|$))/g) ?? []))]
  const decimals = usual === ',' ? [',', '.'] : ['.', ',']
  return decimals.flatMap((decimal) => ['', ...groups].filter((group) => group !== decimal).map((group): [string, string] => [decimal, group]))
}

function readNumbers(texts: readonly string[], language: string): Reading[] {
  const readings: Reading[] = []
  for (const [decimalMark, groupMark] of marksIn(texts, language)) {
    if (!/^[.,'\u2019\u00A0\u202F\u2009 ]?$/.test(groupMark)) continue
    const all = texts.map((text) => splitNumber(text, decimalMark, groupMark))
    if (!all.every((parts) => parts !== undefined)) continue
    const lengths = all.map(({ fraction }) => fraction.length)
    const hasSign = all.some(({ sign }) => isCertain(sign))
    const hasGroups = groupMark !== '' && !(/\s/.test(groupMark) && !hasSign && Math.max(...lengths) === 0)
    // Only a number with something special about it is certainly one.
    if (!hasSign && !hasGroups && Math.max(...lengths) === 0) continue
    const positive = all.find(({ isNegative }) => !isNegative)
    const negative = all.find(({ isNegative }) => isNegative)
    const withoutSign = (text: string) => text.replace(minus, '')
    const isInBrackets = negative?.before.startsWith('(') && negative.after.endsWith(')')
    const prefix = positive?.before ?? withoutSign(isInBrackets ? negative!.before.slice(1) : negative!.before)
    const suffix = positive?.after ?? withoutSign(isInBrackets ? negative!.after.slice(0, -1) : negative!.after)
    const most = Math.max(...lengths)
    const isIndian = groupMark !== '' && texts.some((text) => text.split(groupMark).slice(1, -1).some((group) => group.length === 2))
    const format: NumberFormat = {
      type: 'number',
      decimals: most,
      ...(Math.min(...lengths) < most && { dropZeros: true }),
      ...(decimalMark !== '.' && { decimalMark }),
      ...(groupMark && { groupMark }),
      ...(isIndian && { grouping: 'indian' }),
      ...(prefix && { prefix }),
      ...(suffix && { suffix }),
      ...(negative && negative.before !== `-${prefix}` && { negativePrefix: negative.before }),
      ...(negative && negative.after !== suffix && { negativeSuffix: negative.after }),
    }
    const values = all.map(({ isNegative, whole, fraction }) => {
      const text = `${isNegative ? '-' : ''}${whole}${fraction && `.${fraction}`}`
      const value = Number(text)
      // Only very long numbers aren't exactly the same as a number in JavaScript.
      return Math.abs(value) < 1e15 && fraction.length < 6 ? value : text
    })
    // Larger numbers than these ones get groups like those that people in this country expect.
    const isShort = !groupMark && all.every(({ whole }) => whole.length < 4) && (most > 0 || hasSign)
    const usual = isShort ? usualGroups(language, decimalMark) : undefined
    readings.push({ type: 'number', values, format: { ...format, ...usual } })
  }
  return readings
}

/** The mark between groups of digits that goes with a decimal mark. */
function usualGroups(language: string, decimalMark: string): Partial<NumberFormat> {
  const parts = new Intl.NumberFormat(language).formatToParts(1234567.5)
  const mark = (type: string) => parts.find((part) => part.type === type)?.value
  const group = mark('decimal') === decimalMark ? mark('group')?.replace(/[\u202F\u2009]/, '\u00A0') : decimalMark === ',' ? '.' : ','
  const isIndian = parts.filter(({ type }) => type === 'integer')[1]?.value.length === 2 && group === ','
  return { ...(group && { groupMark: group }), ...(isIndian && { grouping: 'indian' }) }
}

// Dates

/** Words that dates in some languages have between their parts. */
const links = ['de', 'del', 'of', 'the', 'den', 'na', 'ng', 'da', 'di', '年', '月', '日', '년', '월', '일']

/** The languages to try for the names of months, after that of the document. */
const languages = ['en', 'de', 'fr', 'es', 'it', 'nl', 'pt', 'sv', 'da', 'nb', 'fi', 'pl', 'cs', 'sk', 'hu', 'ro', 'tr', 'el', 'ru', 'uk', 'bg', 'hr', 'id', 'vi']

interface Names {
  language: string
  /** The number of the month or weekday, counted from 1, and the letters that print it. */
  months: Map<string, { value: number; pattern: string }[]>
  weekdays: Map<string, { value: number; pattern: string }[]>
}

const known = new Map<string, Names>()

function namesOf(language: string): Names {
  let names = known.get(language)
  if (names) return names
  names = { language, months: new Map(), weekdays: new Map() }
  const add = (map: Names['months'], text: string | undefined, value: number, pattern: string) => {
    if (text && !/^\d+$/.test(text)) map.set(text, [...(map.get(text) ?? []), { value, pattern }])
  }
  const forms = [['MMMM', 'long', true], ['MMM', 'short', true], ['LLLL', 'long', false], ['LLL', 'short', false]] as const
  for (const [pattern, month, isWithDay] of forms) {
    const intl = new Intl.DateTimeFormat(language, { month, ...(isWithDay && { day: 'numeric' }), calendar: 'gregory' })
    for (let i = 0; i < 12; i++) {
      const text = intl.formatToParts(new Date(2023, i, 15)).find(({ type }) => type === 'month')?.value
      add(names.months, text, i + 1, pattern)
    }
  }
  for (const [pattern, weekday] of [['EEEE', 'long'], ['EEE', 'short']] as const) {
    const intl = new Intl.DateTimeFormat(language, { weekday, calendar: 'gregory' })
    for (let i = 0; i < 7; i++) add(names.weekdays, intl.format(new Date(2023, 0, 1 + i)), i, pattern)
  }
  known.set(language, names)
  return names
}

interface Token {
  text: string
  type: 'number' | 'word' | 'other'
}

function tokensOf(text: string): Token[] {
  const tokens = text.match(/\d+|[\p{L}\p{M}]+\.?|[^\d\p{L}]+/gu) ?? []
  return tokens.map((text) => ({ text, type: /^\d/.test(text) ? 'number' : /^\p{L}/u.test(text) ? 'word' : 'other' }))
}

type Field = 'y' | 'M' | 'd'

/** What each number of a date is, for dates with and without the name of a month. */
const orders: Field[][] = [['d', 'M', 'y'], ['M', 'd', 'y'], ['y', 'M', 'd']]

function readDates(texts: readonly string[], language: string): Reading[] {
  const all = texts.map(tokensOf)
  const [first] = all
  const isAlike = all.every((tokens) => tokens.length === first!.length && tokens.every(({ type }, i) => type === first![i]!.type))
  if (!isAlike || first!.length < 5 || first!.length > 20) return []
  const hasMonth = (names: Names) => all.every((tokens) => tokens.some(({ text }) => wordIn(names.months, text)))
  const names = [language, ...languages].map((language) => namesOf(language)).find(hasMonth)
  if (!names && !hasDateMarks(first!)) return []
  const usual = usualOrder(language)
  // With points, the day comes first everywhere.
  const likely = first!.some(({ text }) => text === '.') ? orders[0]! : usual
  const possible = [...orders].sort((a, b) => Number(isSameOrder(b, likely)) - Number(isSameOrder(a, likely)))
  return possible.flatMap((order) => readInOrder(all, order, names, language) ?? [])
}

const isSameOrder = (a: Field[], b: Field[]) => a.join() === b.join()

/** Whether the first three numbers have the same sign between them, as in 24/12/2026, or are followed by 年, 月 and 日. */
function hasDateMarks(tokens: Token[]): boolean {
  const numbers = tokens.flatMap(({ type }, i) => (type === 'number' ? [i] : [])).slice(0, 3)
  const [first, second] = numbers.map((index) => tokens[index + 1])
  if (first?.type === 'word' && second?.type === 'word') return true
  return first?.type === 'other' && first.text === second?.text && /^( ?[/-] ?|\. ?)$/.test(first.text)
}

/** The order of day, month and year in a language. */
function usualOrder(language: string): Field[] {
  const pattern = usualDate(language).pattern.replace(/'.*?'/g, '')
  const letters: Field[] = ['d', 'M', 'y']
  return letters.sort((a, b) => pattern.replaceAll('L', 'M').indexOf(a) - pattern.replaceAll('L', 'M').indexOf(b))
}

/** Finds a name, also if the point behind it is only the end of an abbreviation in the text. */
function wordIn(names: Names['months'], text: string): { value: number; pattern: string }[] | undefined {
  return names.get(text) ?? names.get(text.replace(/\.$/, ''))
}

function readInOrder(all: Token[][], order: Field[], names: Names | undefined, language: string): Reading[] {
  const numbers = order.filter((field) => field !== 'M' || !names)
  const [first] = all
  const values = all.map((): Record<string, number> => ({}))
  const patterns: string[][] = first!.map(() => [])
  let count = 0
  let hasWeekday = false
  for (const [i, { type, text }] of first!.entries()) {
    const column = all.map((tokens) => tokens[i]!.text)
    const isSame = column.every((other) => other === text)
    if (type === 'other') {
      // Dates have the same signs between their parts.
      if (!isSame || !/^[\s\u00A0\u202F.,/:()-]+$/.test(text)) return []
      patterns[i] = [quoted(text)]
    } else if (type === 'word') {
      const found = names && wordsOf(column, names.months)
      const days = names && !found && wordsOf(column, names.weekdays)
      if (found && !values[0]!.M) {
        found.values.forEach((value, row) => (values[row]!.M = value))
        patterns[i] = found.patterns
      } else if (days && !hasWeekday) {
        hasWeekday = true
        patterns[i] = days.patterns
      } else if (isSame && links.includes(text.toLowerCase())) {
        patterns[i] = [quoted(text)]
      } else {
        const isHalf = column.every((text) => /^[ap]m$/i.test(text)) && values[0]!.h !== undefined
        if (!isHalf) return []
        column.forEach((text, row) => (values[row]!.half = /^p/i.test(text) ? 12 : 0))
        patterns[i] = ['a']
      }
    } else {
      const field = numbers[count] ?? (['H', 'm', 's'] as const)[count - numbers.length]
      if (!field) return []
      count++
      const lengths = column.map((text) => text.length)
      const isPadded = column.some((text) => text.startsWith('0') && text.length === 2)
      const isShort = lengths.some((length) => length === 1)
      if (field === 'y') {
        if (new Set(lengths).size > 1 || (lengths[0] !== 4 && lengths[0] !== 2)) return []
        patterns[i] = ['y'.repeat(lengths[0]!)]
      } else {
        if (Math.max(...lengths) > 2 || (isPadded && isShort)) return []
        // Where it can't be seen, it's like the other parts.
        patterns[i] = isPadded ? [field.repeat(2)] : isShort ? [field] : [field.repeat(2), field]
      }
      column.forEach((text, row) => {
        const year = Number(text) + (Number(text) < 70 ? 2000 : 1900)
        values[row]![field === 'H' ? 'h' : field] = field === 'y' && text.length === 2 ? year : Number(text)
      })
    }
  }
  if (count < numbers.length || values.some(({ M }) => !M)) return []
  const hasTime = count > numbers.length
  // Without minutes, it's something else.
  if (hasTime && count === numbers.length + 1) return []
  const has12Hours = values[0]!.half !== undefined
  const two = (value: number) => String(value).padStart(2, '0')
  const dates = values.map(({ y, M, d, h = 0, m = 0, s, half }) => {
    const hour = half === undefined ? h : (h % 12) + half
    const time = hasTime ? `T${two(hour)}:${two(m)}${s === undefined ? '' : `:${two(s)}`}` : ''
    return `${String(y).padStart(4, '0')}-${two(M!)}-${two(d!)}${time}`
  })
  const isElsewhere = names && names.language.split('-')[0] !== language.split('-')[0]
  return combine(patterns, language, has12Hours).map((pattern): Reading => {
    const format: DateFormat = {
      type: 'date',
      pattern: has12Hours ? pattern.replace(/H/g, 'h') : pattern,
      ...(isElsewhere && { language: names.language }),
    }
    return { type: 'date', values: dates, format }
  })
}

/** Reads the names in a column. The point behind an abbreviation may only belong to the text. */
function wordsOf(column: string[], names: Names['months']): { values: number[]; patterns: string[] } | undefined {
  const found = column.map((text) => wordIn(names, text))
  if (!found.every((entries) => entries !== undefined)) return undefined
  const values = found.map((entries) => entries[0]!.value)
  const patterns = found[0]!.map(({ pattern }) => pattern).filter((pattern) => {
    return found.every((entries) => entries.some((entry) => entry.pattern === pattern))
  })
  const hasPoint = column.every((text) => text.endsWith('.') && !names.has(text))
  return { values, patterns: hasPoint ? patterns.map((pattern) => `${pattern}.`) : patterns }
}

/**
 * All patterns that these pieces can make, starting with the most likely one. A day with two digits doesn't say whether
 * others would have a 0 in front.
 */
function combine(pieces: string[][], language: string, has12Hours: boolean): string[] {
  const all = pieces.reduce<string[]>((starts, piece) => starts.flatMap((start) => piece.map((end) => start + end)), [''])
  const usual = Number(/dd/.test(dateLike(language, { dateStyle: 'short' })?.pattern ?? 'dd'))
  const oddness = (pattern: string) => {
    const has = (piece: RegExp) => Number(piece.test(pattern))
    const [day, hour] = [has(/dd/), has12Hours ? has(/HH/) : 0]
    const isNamed = has(/MMM|LLL/)
    // Beside names and words, days hardly ever have a 0 in front, but those as in 2026-03-05 always do.
    const expected = has(/^yyyy-/) || (isNamed || has(/[年년]/) ? 0 : usual)
    return 2 * Math.abs(day - (isNamed ? day : has(/MM/))) + Math.abs(day - expected) + hour
  }
  return all.sort((a, b) => oddness(a) - oddness(b))
}
