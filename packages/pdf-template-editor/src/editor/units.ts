import { paperOf } from './document.js'
import type { PageSetup } from '../types.js'

/** How a value is shown and typed. */
export interface Unit {
  name: string
  /** One of these in the unit of the template, which is points for lengths. */
  size: number
  /** How far the arrow keys go. */
  step: number
  digits: number
}

export const point: Unit = { name: 'pt', size: 1, step: 1, digits: 1 }
export const centimetre: Unit = { name: 'cm', size: 72 / 2.54, step: 0.1, digits: 2 }
export const inch: Unit = { name: 'in', size: 72, step: 0.1, digits: 2 }
export const percent: Unit = { name: '%', size: 0.01, step: 5, digits: 0 }
export const lines: Unit = { name: '', size: 1, step: 0.05, digits: 2 }
export const count: Unit = { name: '', size: 1, step: 1, digits: 0 }

const lengths = new Map(Object.entries({ pt: 1, cm: 72 / 2.54, mm: 7.2 / 2.54, in: 72, '"': 72, '″': 72, px: 0.75 }))

/** Inches where people use American paper, and centimetres everywhere else. */
export function lengthUnit(page: PageSetup): Unit {
  return ['Letter', 'Legal'].includes(paperOf(page)?.name ?? '') ? inch : centimetre
}

export function toText(value: number, { size, digits }: Unit): string {
  return String(Number((value / size).toFixed(digits)))
}

/** Reads a number, which can have a unit of its own, such as `2.5 cm` or `1"`. */
export function parse(text: string, unit: Unit): number | undefined {
  const [, number, name = ''] = /^([-+]?(?:\d+(?:[.,]\d*)?|[.,]\d+))\s*(\p{L}*|["″%])$/u.exec(text.trim()) ?? []
  if (number === undefined) return undefined
  const isUsual = name === '' || name === unit.name
  const size = isUsual ? unit.size : lengths.has(unit.name) ? lengths.get(name.toLowerCase()) : undefined
  // Nobody needs more than two decimals, and a template is easier to read without them.
  return size === undefined ? undefined : Math.round(Number(number.replace(',', '.')) * size * 100) / 100
}
