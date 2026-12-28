import { execFileSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { expect, test } from 'vitest'
import { createTemplate } from '../src/generate.js'
import type { Format, TemplateDocument } from '../src/types.js'
import { printIn } from './print.js'

// What the documentation shows has to work.

const root = new URL('../../../', import.meta.url)
const read = (name: string) => readFileSync(new URL(name, root), 'utf8')

/** The code in a text, in one of these languages. */
const codeIn = (text: string, languages: string): string[] =>
  [...text.matchAll(new RegExp(`^\`\`\`(?:${languages})\\n(.*?)^\`\`\``, 'gms'))].map(([, code]) => code!)

const reference = read('docs/template-format.md')
const examples = codeIn(reference, 'json').map((code) => JSON.parse(code))
const formats = ['number', 'date', 'boolean']

test('all examples of the template format can be printed', async () => {
  const [whole, ...parts] = examples as [TemplateDocument, ...{ type?: string }[]]
  const images = { 'images/logo.png': new Uint8Array(readFileSync(new URL('parity/images/logo.png', root))) }
  const attachments = { 'attachments/terms.pdf': new Uint8Array(readFileSync(new URL('parity/attachments/declaration.txt', root))) }
  const inputs = [...whole.inputs!, ...formats.map((type) => ({ name: `a_${type}`, type }))]
  // Some show a block, others a format, and the rest a part of the document itself.
  const around = (part: { type?: string }): unknown => {
    if (!part.type) return { ...whole, ...part }
    const isFormat = formats.includes(part.type)
    return { ...whole, inputs, body: [isFormat ? { type: 'paragraph', content: [{ variable: `a_${part.type}`, format: part }] } : part] }
  }
  expect(parts.length).toBeGreaterThan(10)
  for (const document of [whole, ...parts.map(around)]) {
    const template = await createTemplate(document as TemplateDocument, { images, attachments })
    const pdf = await template.render(template.sample)
    expect(new TextDecoder().decode(pdf.subarray(0, 5))).toBe('%PDF-')
  }
})

test('values are printed as the reference says', () => {
  const claims = [...reference.matchAll(/```json\n([^`]*)```\n\nThis prints (\S+) as (.+)\.\n/g)]
  expect(claims).toHaveLength(2)
  for (const [, format, value, text] of claims) {
    expect(printIn('en')(value!, JSON.parse(format!) as Format)).toEqual({ text })
  }
})

test('the code in the documentation fits the types', () => {
  // Has to be within the package for its imports to work.
  const folder = mkdtempSync(fileURLToPath(new URL('.docs-', import.meta.url)))
  try {
    const pages = ['README.md', 'packages/pdf-template-editor/README.md', 'docs/template-format.md']
    const snippets = pages.flatMap((name) => codeIn(read(name), 'ts|tsx'))
    expect(snippets.length).toBeGreaterThan(5)
    const names = snippets.map((_, i) => `${i}.tsx`)
    snippets.forEach((code, i) => writeFileSync(`${folder}/${names[i]}`, `${code}\nexport {}\n`))
    // What the text around the code or the code before it has introduced.
    const library = `import('../../src/generate.js')`
    const known = {
      readFile: `typeof import('node:fs/promises').readFile`,
      createTemplate: `typeof ${library}.createTemplate`,
      loadTemplate: `typeof ${library}.loadTemplate`,
      template: `${library}.PdfTemplate`,
      json: `${library}.TemplateDocument`,
      data: 'Record<string, unknown>',
      logo: 'Uint8Array',
      pdf: 'Uint8Array',
    }
    const declarations = Object.entries(known).map(([name, type]) => `declare const ${name}: ${type}`)
    writeFileSync(`${folder}/known.d.ts`, [`declare module '*.css'`, ...declarations].join('\n'))
    const files = ['known.d.ts', ...names]
    const compilerOptions = {
      noUnusedLocals: false,
      isolatedDeclarations: false,
      declaration: false,
      paths: { 'pdf-template-editor': ['../../src/index.ts'], 'pdf-template-editor/generate': ['../../src/generate.ts'] },
    }
    writeFileSync(`${folder}/tsconfig.json`, JSON.stringify({ extends: '../../tsconfig.json', compilerOptions, include: [], files }))
    const tsc = fileURLToPath(new URL('../node_modules/typescript/bin/tsc', import.meta.url))
    let mistakes = ''
    try {
      execFileSync(process.execPath, [tsc, '--project', folder], { encoding: 'utf8' })
    } catch (error) {
      mistakes = (error as { stdout: string }).stdout
    }
    expect(mistakes).toBe('')
  } finally {
    rmSync(folder, { recursive: true })
  }
}, 60_000)
