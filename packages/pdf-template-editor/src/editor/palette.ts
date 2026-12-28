/** From light to dark. */
const hues: Record<string, [string, string, string, string, string]> = {
  grey: ['#FFFFFF', '#D9D9D9', '#7F7F7F', '#404040', '#000000'],
  red: ['#FDE2E1', '#F5A3A0', '#D92D20', '#A11B12', '#5E0F0A'],
  orange: ['#FDE8D4', '#F9BE85', '#E8710A', '#A84F04', '#5F2D02'],
  yellow: ['#FFF7CC', '#FFE066', '#F2C200', '#9A7B00', '#574500'],
  green: ['#DCF2E0', '#9AD7A6', '#2E9E4B', '#1D6B32', '#0F3B1B'],
  teal: ['#D5F1F1', '#8AD4D4', '#0E9494', '#0A6363', '#053838'],
  blue: ['#DCE6F2', '#9DBDE6', '#2563EB', '#1F3A5F', '#12233A'],
  violet: ['#ECE3FA', '#C5A9EF', '#7C3AED', '#5B21B6', '#2E1065'],
}
const shades = ['Very light', 'Light', '', 'Dark', 'Very dark']

/** How many colours are next to each other in the palette. Below them are the same ones, but darker. */
export const HUES: number = Object.keys(hues).length

function nameOf(hue: string, shade: number): string {
  if (hue === 'grey' && (shade === 0 || shade === 4)) return shade === 0 ? 'White' : 'Black'
  const name = shades[shade] ? `${shades[shade]} ${hue}` : hue
  return name.charAt(0).toUpperCase() + name.slice(1)
}

/** The colours that people can choose from. */
export const palette: { color: string; name: string }[] = shades.flatMap((_, shade) => {
  return Object.entries(hues).map(([hue, colors]) => ({ color: colors[shade]!, name: nameOf(hue, shade) }))
})

/** The hue in degrees, and saturation and lightness from 0 to 1. */
function lookOf(color: string): { hue: number; saturation: number; lightness: number } {
  const parts = [1, 3, 5].map((start) => parseInt(color.slice(start, start + 2), 16) / 255)
  const [red, green, blue] = parts as [number, number, number]
  const most = Math.max(...parts)
  const range = most - Math.min(...parts)
  const lightness = most - range / 2
  if (range === 0) return { hue: 0, saturation: 0, lightness }
  const side = most === red ? (green - blue) / range : most === green ? 2 + (blue - red) / range : 4 + (red - green) / range
  return { hue: (side * 60 + 360) % 360, saturation: range / (1 - Math.abs(2 * lightness - 1)), lightness }
}

function closest<T>(choices: T[], distance: (choice: T) => number): T {
  return choices.reduce((best, choice) => (distance(choice) < distance(best) ? choice : best))
}

/** What a colour is called. For those that aren't in the palette, it's the name of a similar one, and their code. */
export function nameOfColor(color: string): string {
  const known = palette.find((entry) => entry.color === color.toUpperCase())
  if (known) return known.name
  const { hue, saturation, lightness } = lookOf(color)
  const turn = (other: string) => Math.abs(lookOf(hues[other]![2]).hue - hue)
  const colorful = Object.keys(hues).filter((other) => other !== 'grey')
  const name = saturation < 0.15 ? 'grey' : closest(colorful, (other) => Math.min(turn(other), 360 - turn(other)))
  // Only white itself is called white.
  const possible = name === 'grey' ? [1, 2, 3, 4] : [0, 1, 2, 3, 4]
  const shade = closest(possible, (other) => Math.abs(lookOf(hues[name]![other]!).lightness - lightness))
  return `${nameOf(name, shade)}, ${color.toUpperCase()}`
}
