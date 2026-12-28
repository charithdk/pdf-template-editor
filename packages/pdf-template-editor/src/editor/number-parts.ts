import type { NumberFormat } from '../types.js'

// What people can choose about the look of numbers, one by one

/**
 * Where numbers below 0 have their minus: in front of everything as in -$5, right before the digits as in $-5, right after
 * them as in $5-, or nowhere, but with brackets around everything.
 */
export type Minus = 'first' | 'before' | 'after' | 'brackets'

export type NumberChange = Partial<Omit<NumberFormat, 'type' | 'negativePrefix' | 'negativeSuffix'>> & { minus?: Minus }

/** A minus, with the invisible marks that keep it at its place in Arabic or Hebrew. */
const minusSign = /[\u061C\u200E\u200F]*[-\u2212\u2013]/

/** Prefix and suffix of numbers below 0. */
function around({ prefix = '', suffix = '' }: NumberFormat, minus: Minus, sign: string): [prefix: string, suffix: string] {
  switch (minus) {
    case 'first':
      return [sign + prefix, suffix]
    case 'before':
      return [prefix + sign, suffix]
    case 'after':
      return [prefix, sign + suffix]
    case 'brackets':
      return [`(${prefix}`, `${suffix})`]
  }
}

function negativeOf({ prefix = '', suffix = '', ...format }: NumberFormat): [prefix: string, suffix: string] {
  return [format.negativePrefix ?? `-${prefix}`, format.negativeSuffix ?? suffix]
}

const signOf = (format: NumberFormat) => minusSign.exec(negativeOf(format).join(''))?.[0] ?? '-'

/** Where the minus is, or undefined if it's done in another way. */
export function minusOf(format: NumberFormat): Minus | undefined {
  const parts = negativeOf(format)
  const choices: Minus[] = ['first', 'before', 'after', 'brackets']
  return choices.find((minus) => around(format, minus, signOf(format)).every((part, i) => part === parts[i]))
}

/** Changes some of it. What a new prefix or suffix is, numbers below 0 have as well. */
export function changeNumber(old: NumberFormat, { minus, ...change }: NumberChange): NumberFormat {
  const format = { ...old, ...change }
  const { decimals, decimalMark = '.', groupMark, grouping, shift, prefix = '', suffix = '', dropZeros, zeroDigit } = format
  const isSame = !minus && prefix === (old.prefix ?? '') && suffix === (old.suffix ?? '')
  const parts = isSame ? negativeOf(old) : around(format, minus ?? minusOf(old) ?? 'first', signOf(old))
  const [negativePrefix, negativeSuffix] = parts
  // Only what differs from the usual is written down, as in all formats.
  return {
    type: 'number',
    ...(decimals !== undefined && { decimals }),
    ...(dropZeros && decimals && { dropZeros }),
    ...(decimalMark !== '.' && { decimalMark }),
    ...(groupMark && { groupMark }),
    ...(groupMark && grouping === 'indian' && { grouping }),
    ...(shift && { shift }),
    ...(prefix && { prefix }),
    ...(suffix && { suffix }),
    ...(negativePrefix !== `-${prefix}` && { negativePrefix }),
    ...(negativeSuffix !== suffix && { negativeSuffix }),
    ...(zeroDigit && { zeroDigit }),
  }
}

export type NumberMarks = Pick<NumberFormat, 'decimalMark' | 'groupMark' | 'grouping'>

/** What is written between the digits in different countries. */
export const commonMarks: NumberMarks[] = [
  { groupMark: ',' },
  { decimalMark: ',', groupMark: '.' },
  { decimalMark: ',', groupMark: '\u00A0' },
  { groupMark: '\u00A0' },
  { groupMark: '’' },
  { groupMark: ',', grouping: 'indian' },
  {},
  { decimalMark: ',' },
]

export function marksOf({ decimalMark, groupMark, grouping }: NumberFormat): NumberMarks {
  return { ...(decimalMark && { decimalMark }), ...(groupMark && { groupMark }), ...(grouping === 'indian' && { grouping }) }
}
