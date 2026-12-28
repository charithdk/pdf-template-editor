// Puts the engine from engine/pkg and the licences into the packages for Python and Go, which can only contain files from
// their own folders. The others take them from engine/pkg when they are built.
import { copyFileSync } from 'node:fs'

const root = new URL('../', import.meta.url)
const engines = ['python/src/pdf_template_engine/', 'go/pdftemplate/']
const packages = ['python/', 'go/pdftemplate/']

for (const folder of engines) copyFileSync(new URL('engine/pkg/engine.wasm', root), new URL(`${folder}engine.wasm`, root))
for (const folder of packages) {
  copyFileSync(new URL('LICENSE', root), new URL(`${folder}LICENSE`, root))
  copyFileSync(new URL('engine/pkg/THIRD-PARTY-NOTICES.txt', root), new URL(`${folder}THIRD-PARTY-NOTICES.txt`, root))
}
