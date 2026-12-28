// Turns the engine, the reader and the fonts into JavaScript modules, so that the package works in every bundler and in
// Node.js without copying files or setting up paths. They are compressed, and only loaded when they are needed.
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { gzipSync } from 'node:zlib'
import { section } from '../../../scripts/notices.mjs'

const root = fileURLToPath(new URL('../../../', import.meta.url))
const here = `${root}packages/pdf-template-editor/`
const out = `${here}src/generated/`
const families = ['Carlito', 'Caladea', 'LiberationSans', 'LiberationSerif', 'LiberationMono']
const files = { engine: [`${root}engine/pkg/engine.wasm`], reader: [`${root}engine/pkg/reader.wasm`] }
for (const family of families) {
  files[family] = ['Regular', 'Bold', 'Italic', 'BoldItalic'].map((style) => `${here}fonts/${family}-${style}.ttf`)
}
// See `scripts/symbols-font.py`.
files.TemplateSymbols = ['Regular', 'Bold'].map((style) => `${here}fonts/TemplateSymbols-${style}.ttf`)

mkdirSync(out, { recursive: true })
for (const [name, paths] of Object.entries(files)) {
  const packed = paths.map((path) => gzipSync(readFileSync(path), { level: 9 }).toString('base64'))
  writeFileSync(`${out}${name}.js`, `export default ${JSON.stringify(packed)}\n`)
  writeFileSync(`${out}${name}.d.ts`, 'declare const files: string[]\nexport default files\n')
}

// What the package has to say about the software inside.
const read = (path) => readFileSync(path, 'utf8')
const software = read(`${root}engine/pkg/THIRD-PARTY-NOTICES-with-reader.txt`)
const notices = [section('Fonts', read(`${here}fonts/OFL.txt`)), software]
writeFileSync(`${here}THIRD-PARTY-NOTICES.txt`, notices.join('\n'))
copyFileSync(`${root}LICENSE`, `${here}LICENSE`)
