/** What a style sheet and the `style` of an element say. */
export type Css = Record<string, string>

const units = new Map(Object.entries({ pt: 1, px: 0.75, in: 72, cm: 72 / 2.54, mm: 7.2 / 2.54, pc: 12 }))
/** Nothing in a template can be larger. */
const MOST = 14_400

/** A CSS length in points, or undefined if there can't be one like that here. `em` is the size of the font. */
export function points(value: string | undefined, em = 12): number | undefined {
  const [, number, unit = ''] = /^(-?\d*\.?\d+)([a-z]*)$/i.exec(value?.trim() ?? '') ?? []
  if (number === undefined) return undefined
  if (Number(number) === 0) return 0
  const length = Number(number) * (unit === 'em' ? em : (units.get(unit.toLowerCase()) ?? NaN))
  return Math.abs(length) <= MOST ? length : undefined
}

/** Rounds to multiples of a step, without the long fractions that computers like to make of them. */
export function round(value: number, step = 0.1): number {
  return Math.round(Math.round(value / step) * step * 1000) / 1000
}

let probe: CanvasRenderingContext2D | null | undefined

/** Any CSS colour as `#RRGGBB`, or undefined if nobody could see it. */
export function hexColor(value: string | undefined): string | undefined {
  if (!value || /^(transparent|inherit|initial|unset|currentcolor|auto|none)$/i.test(value)) return undefined
  // A canvas understands all of the notations.
  probe ??= document.createElement('canvas').getContext('2d', { willReadFrequently: true })
  if (!probe) return undefined
  probe.fillStyle = '#000000'
  probe.fillStyle = value
  const color = String(probe.fillStyle)
  if (color.startsWith('#')) return color.toUpperCase()
  const [red, green, blue, alpha] = color.startsWith('rgba(') ? (color.match(/[\d.]+/g) ?? []).map(Number) : paint(probe)
  if (red === undefined || green === undefined || blue === undefined || !alpha) return undefined
  // How it looks on white paper.
  const parts = [red, green, blue].map((part) => Math.round(part * alpha + 255 * (1 - alpha)))
  return `#${parts.map((part) => part.toString(16).padStart(2, '0')).join('')}`.toUpperCase()
}

/** What becomes of a colour such as `oklch(0.6 0.2 30)`, for which the canvas has no simpler notation. */
function paint(probe: CanvasRenderingContext2D): number[] {
  probe.clearRect(0, 0, 1, 1)
  probe.fillRect(0, 0, 1, 1)
  const [red, green, blue, alpha] = probe.getImageData(0, 0, 1, 1).data
  return [red!, green!, blue!, alpha! / 255]
}
