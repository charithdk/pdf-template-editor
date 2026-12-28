import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { inflateSync } from 'node:zlib'
import { expect } from 'vitest'
import { builtInFonts, fontsIn } from '../src/fonts.js'
import type { PdfTemplate } from '../src/template.js'
import { unzip } from './unzip.js'

const root = new URL('../../../', import.meta.url)

/** A file of the repository. */
export const file = (path: string): Buffer => readFileSync(new URL(path, root))

/** One of the PDFs that `tests/pdfs/make.mjs` makes. */
export const pdf = (name: string): Buffer => file(`tests/pdfs/${name}.pdf`)

/** The images that the shared templates have in common, by the names that they use for them. */
export function sharedImages(): Record<string, Uint8Array> {
  const names = readdirSync(new URL('parity/images/', root))
  return Object.fromEntries(names.map((name) => [`images/${name}`, file(`parity/images/${name}`)]))
}

const latin1 = (bytes: Uint8Array) => Buffer.from(bytes).toString('latin1')

/** The PDF with everything that is compressed in it written out. */
export function contentOf(pdf: Uint8Array): string {
  const all = latin1(pdf)
  const streams = [...all.matchAll(/stream\r?\n(.*?)\r?\nendstream/gs)].map(([, stream]) => {
    try {
      return latin1(inflateSync(Buffer.from(stream!, 'latin1')))
    } catch {
      return ''
    }
  })
  return [all, ...streams].join('\n')
}

/** JSON whose small parts are in one line each. */
function written(value: unknown): string {
  const smallest = /([[{])\n\s*([^[\]{}]*)\n\s*([\]}])/g
  const inOne = (all: string, start: string, inside: string, end: string) => {
    const line = `${start} ${inside.replace(/\n\s*/g, ' ')} ${end}`
    return line.length < 120 ? line : all
  }
  return `${JSON.stringify(value, null, 1).replace(smallest, inOne)}\n`
}

/**
 * Compares a template with the one in a folder of `parity/templates`, from which the libraries for all languages make PDFs.
 * That one doesn't contain the fonts that come with the package, or the images that all templates there share.
 *
 * After a change that is supposed to change templates, run `UPDATE=1 pnpm test`, look at the differences, and go on with
 * `pnpm parity --update`.
 */
export async function expectSameTemplate(template: PdfTemplate, name: string): Promise<void> {
  const files = unzip(await template.toFile())
  const known = await Promise.all([...fontsIn(template.document)].map((family) => builtInFonts[family]?.() ?? []))
  for (const [path, content] of files) {
    if ([...known.flat(), ...Object.values(sharedImages())].some((shared) => content.equals(shared))) files.delete(path)
  }
  files.set('template.json', Buffer.from(written(template.document)))

  const folder = fileURLToPath(new URL(`parity/templates/${name}/`, root))
  if (process.env.UPDATE) {
    rmSync(folder, { recursive: true, force: true })
    for (const [path, file] of files) {
      mkdirSync(new URL('./', `file://${folder}${path}`), { recursive: true })
      writeFileSync(folder + path, file)
    }
  }
  const paths = existsSync(folder) ? (readdirSync(folder, { recursive: true }) as string[]) : []
  const expected = paths.filter((path) => path.includes('.')).map((path) => path.replaceAll('\\', '/'))
  expect([...files.keys()].sort()).toEqual(expected.sort())
  for (const [path, file] of files) {
    if (path.endsWith('.json')) expect(file.toString()).toBe(readFileSync(folder + path, 'utf8'))
    else expect(file.equals(readFileSync(folder + path)), `${path} is the same`).toBe(true)
  }
}
