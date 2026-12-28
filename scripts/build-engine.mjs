// Compiles the engine to engine/pkg/engine.wasm, the file that every library carries, and the reader for existing PDFs
// to engine/pkg/reader.wasm. Puts the licences of what is inside next to them, and copies for Python and Go into their
// folders.
// ENGINE_PROFILE=quick builds faster, but the results are larger and slower.
import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { gzipSync } from 'node:zlib'
import { notices } from './notices.mjs'

const engine = fileURLToPath(new URL('../engine/', import.meta.url))
const profile = process.env.ENGINE_PROFILE ?? 'release'
const target = 'wasm32-unknown-unknown'

mkdirSync(`${engine}pkg`, { recursive: true })
// One after the other, because together they would use the same options for the crates that both need.
for (const name of ['engine', 'reader']) {
  const options = ['build', '--locked', '--profile', profile, '--target', target, '--package', `pdf-template-${name}`]
  execFileSync('cargo', options, { cwd: engine, stdio: 'inherit' })
  copyFileSync(`${engine}target/${target}/${profile}/pdf_template_${name}.wasm`, `${engine}pkg/${name}.wasm`)
  const file = readFileSync(`${engine}pkg/${name}.wasm`)
  const imports = WebAssembly.Module.imports(new WebAssembly.Module(file))
  if (imports.length > 0) {
    throw new Error(`The ${name} must not import anything, but it needs ${imports.map((i) => i.name).join(', ')}.`)
  }
  const size = (bytes) => `${(bytes / 1e6).toFixed(2)} MB`
  console.log(`engine/pkg/${name}.wasm: ${size(file.length)}, ${size(gzipSync(file).length)} compressed`)
}
writeFileSync(`${engine}pkg/THIRD-PARTY-NOTICES.txt`, notices([engine], target))
writeFileSync(`${engine}pkg/THIRD-PARTY-NOTICES-with-reader.txt`, notices([engine, `${engine}reader/`], target))
await import('./copy-engine.mjs')
