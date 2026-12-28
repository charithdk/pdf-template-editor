import type { TemplateDocument } from './types.js'
import { once, unpack } from './unpack.js'

type Files = () => Promise<Uint8Array[]>

/** A family that comes with the package, usually in four files: regular, bold, italic, and bold italic. */
function family(load: () => Promise<{ default: string[] }>): Files {
  return once(async () => Promise.all((await load()).default.map(unpack)))
}

/** The fonts that come with the package. */
export const builtInFonts: Record<string, Files> = {
  Carlito: family(() => import('./generated/Carlito.js')),
  'Liberation Sans': family(() => import('./generated/LiberationSans.js')),
  'Liberation Serif': family(() => import('./generated/LiberationSerif.js')),
  Caladea: family(() => import('./generated/Caladea.js')),
  'Liberation Mono': family(() => import('./generated/LiberationMono.js')),
  'Template Symbols': family(() => import('./generated/TemplateSymbols.js')),
}

/** The fallback for signs that the other fonts lack, such as ₺, ✓ and ☐. It has no letters. */
export const SYMBOLS = 'Template Symbols'

/** Fonts of Microsoft Office, and the ones that come with the package whose letters are just as wide. */
export const twins: Record<string, string> = {
  Calibri: 'Carlito',
  Arial: 'Liberation Sans',
  'Times New Roman': 'Liberation Serif',
  Cambria: 'Caladea',
  'Courier New': 'Liberation Mono',
}

type Part = { font?: string; original?: unknown } & Partial<TemplateDocument>

/** The names of all fonts that a template uses, or a part of one. */
export function fontsIn(part: unknown, found: Set<string> = new Set()): Set<string> {
  if (typeof part !== 'object' || part === null) return found
  if (Array.isArray(part)) for (const entry of part) fontsIn(entry, found)
  else {
    const { font, fallbackFonts = [], fontSubstitutes = {}, sample: _sample, original: _original, ...rest } = part as Part
    for (const name of [font, ...fallbackFonts, ...Object.values(fontSubstitutes)]) {
      if (typeof name === 'string') found.add(name)
    }
    fontsIn(Object.values(rest), found)
  }
  return found
}
