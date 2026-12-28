// Gives all packages a new version, also where a README or an example names it:
//   node scripts/version.mjs 1.1.0
// With --check in front of the version, it only makes sure that they have it.
import { readFileSync, writeFileSync } from 'node:fs'

const maven = /(?<=<artifactId>pdf-template<\/artifactId>\s*<version>)[^<]+/g
const places = {
  'packages/pdf-template-editor/package.json': [/(?<="version": ")[^"]+/g],
  'java/pom.xml': [maven],
  'java/README.md': [maven],
  'python/pyproject.toml': [/(?<=^version = ")[^"]+/gm],
  'dotnet/Directory.Build.props': [/(?<=<Version>)[^<]+/g],
  'examples/javascript/package.json': [/(?<="pdf-template-editor": ")[^"]+/g],
  'examples/java/pom.xml': [maven],
  'examples/dotnet/MakePdf.csproj': [/(?<="PdfTemplateEngine" Version=")[^"]+/g],
  'examples/go/go.mod': [/(?<=\/pdftemplate v)\S+/g],
  'README.md': [/(?<=pdf-template-editor-)[\d.]+(?=\.tgz)/g, /(?<=\/pdftemplate@v)\S+/g],
}

const isCheck = process.argv[2] === '--check'
const version = process.argv.at(-1)
if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error('Give it a version like 1.1.0.')

for (const [name, patterns] of Object.entries(places)) {
  const file = new URL(`../${name}`, import.meta.url)
  const before = readFileSync(file, 'utf8')
  let after = before
  for (const pattern of patterns) {
    if (after.search(pattern) < 0) throw new Error(`${name} doesn't have a version where it used to be.`)
    after = after.replace(pattern, version)
  }
  if (isCheck && after !== before) throw new Error(`${name} has another version than ${version}.`)
  if (!isCheck) writeFileSync(file, after)
}
console.log(isCheck ? `Everything has the version ${version}.` : `Everything has the version ${version} now.`)
