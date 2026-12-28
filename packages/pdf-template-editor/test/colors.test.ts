import { expect, test } from 'vitest'
import { nameOfColor } from '../src/editor/palette.js'

test.each([
  // In the palette
  ['#ffffff', 'White'],
  ['#2563eb', 'Blue'],
  // From templates of the demo
  ['#1C2733', 'Very dark blue, #1C2733'],
  ['#5F6B7A', 'Grey, #5F6B7A'],
  ['#F8F4EC', 'Very light yellow, #F8F4EC'],
  // From Word
  ['#0563C1', 'Dark blue, #0563C1'],
  ['#0f4761', 'Dark teal, #0F4761'],
  ['#C00000', 'Dark red, #C00000'],
  ['#FFC000', 'Yellow, #FFC000'],
  ['#00B050', 'Green, #00B050'],
  ['#7030A0', 'Dark violet, #7030A0'],
  ['#F4B183', 'Light orange, #F4B183'],
  // Nearly white, and nearly black
  ['#EEEEEE', 'Light grey, #EEEEEE'],
  ['#0A0A0A', 'Black, #0A0A0A'],
])('%s has a name', (color, name) => expect(nameOfColor(color)).toBe(name))
