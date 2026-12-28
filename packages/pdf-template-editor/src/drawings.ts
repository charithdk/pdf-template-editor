/** The fonts that the engine takes for others in drawings. */
const fonts: [RegExp, string][] = [
  [/arial|helvetica|liberation sans|sans-serif/i, 'Liberation Sans'],
  [/times|georgia|liberation serif|(^|[^-])serif/i, 'Liberation Serif'],
  [/courier|liberation mono|monospace/i, 'Liberation Mono'],
  [/calibri|carlito/i, 'Carlito'],
  [/cambria|caladea/i, 'Caladea'],
]

/** Whether a file is an SVG image. It can also be packed. */
export function isDrawing(file: Uint8Array): boolean {
  const isPacked = file[0] === 0x1f && file[1] === 0x8b
  return isPacked || startOf(file).trimStart().startsWith('<')
}

/** The kind of an image that the engine has, as browsers call it. */
export function typeOf(image: Uint8Array): string {
  if (image[0] === 0x89) return 'image/png'
  return image[0] === 0xff ? 'image/jpeg' : 'image/svg+xml'
}

/**
 * Those of the fonts that come with the package which an image may need. The engine turns text in drawings into outlines
 * as soon as it gets them, so the fonts have to be there before.
 */
export function fontsInDrawing(file: Uint8Array): string[] {
  if (!startOf(file).trimStart().startsWith('<')) return []
  const text = new TextDecoder().decode(file)
  if (!/<([\w-]+:)?text[\s>]/.test(text)) return []
  return fonts.filter(([name]) => name.test(text)).map(([, font]) => font)
}

const startOf = (file: Uint8Array) => new TextDecoder().decode(file.subarray(0, 1000))
