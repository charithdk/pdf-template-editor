// Checks the PDFs in parity/out with veraPDF, the reference checker for PDF/A and PDF/UA: each one for the standards
// that cases.json asks for. Then opens them all with Poppler, which must not complain about anything.
// Needs Java and pdftoppm (from poppler-utils). Make the PDFs first, with: pnpm parity
import { execFile } from 'node:child_process'
import { createHash } from 'node:crypto'
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { promisify } from 'node:util'

const profiles = { 'PDF/A-3a': '3a', 'PDF/A-4': '4', 'PDF/A-4f': '4f', 'PDF/UA-1': 'ua1', 'PDF/UA-2': 'ua2' }
const run = promisify(execFile)
const version = '1.28.2'
const checksum = '687d4d8bcfec48c9f7e931cf78ed061f1eeccfba55d4cdc000ba9b4d8aa46ce6'

const here = fileURLToPath(new URL('./', import.meta.url))
const cache = fileURLToPath(new URL('../node_modules/.cache/verapdf/', import.meta.url))
const jar = `${cache}greenfield-apps-${version}.jar`
const expected = JSON.parse(readFileSync(`${here}expected.json`, 'utf8'))
const cases = JSON.parse(readFileSync(`${here}cases.json`, 'utf8')).cases.filter(({ name }) => expected[name].sha256)
const pdf = ({ name }) => `${here}out/${name}.pdf`

if (!existsSync(jar)) await download()

const results = await Promise.all(
  Object.entries(profiles).map(async ([standard, profile]) => {
    const files = cases.filter(({ options }) => options?.standards?.includes(standard))
    if (files.length === 0) throw new Error(`No case makes a ${standard} file.`)
    // It only uses a password for the first file, so files with one get a run of their own.
    const open = files.filter(({ options }) => !options.password)
    const locked = files.filter(({ options }) => options.password)
    const runs = [check(profile, open), ...locked.map((file) => check(profile, [file], '--password', file.options.password))]
    const report = (await Promise.all(runs)).join('\n')
    const passed = files.filter((file) => report.includes(`PASS ${pdf(file)} ${profile}`))
    console.log(`${standard}: ${passed.length} of ${files.length} files pass`)
    if (passed.length < files.length) console.error(report)
    return passed.length === files.length
  }),
)

// veraPDF once accepted a damaged colour profile that only Poppler noticed.
const complaints = await Promise.all(
  cases.map(async (test) => {
    const file = pdf(test)
    const unlock = test.options?.password ? ['-upw', test.options.password] : []
    const { stderr } = await run('pdftoppm', ['-r', '20', ...unlock, file], { encoding: 'buffer', maxBuffer: 1e9 })
    if (stderr.length > 0) console.error(`${file}: ${stderr}`)
    return stderr.length
  }),
)
console.log(`Poppler: ${complaints.filter((length) => length === 0).length} of ${cases.length} files open without a warning`)

process.exitCode = results.every(Boolean) && complaints.every((length) => length === 0) ? 0 : 1

async function check(profile, files, ...unlock) {
  const about = ['--format', 'text', '-v', '-f', profile, ...unlock, ...files.map(pdf)]
  const args = ['-cp', jar, 'org.verapdf.apps.GreenfieldCliWrapper', ...about]
  // It creates its settings when it runs for the first time. If several do that at once, they need a folder each.
  const env = { ...process.env, APPDATA: `${cache}settings/${profile}-${files[0].name}` }
  try {
    const { stdout } = await run('java', args, { maxBuffer: 1e8, env })
    return stdout
  } catch (error) {
    // It also ends with an error code when a file doesn't pass. Then its report says why.
    if (error.stdout) return error.stdout
    throw error
  }
}

async function download() {
  const url = `https://repo1.maven.org/maven2/org/verapdf/apps/greenfield-apps/${version}/greenfield-apps-${version}.jar`
  console.log(`Loading ${url}`)
  const response = await fetch(url)
  if (!response.ok) throw new Error(`${url}: ${response.status} ${response.statusText}`)
  const file = new Uint8Array(await response.arrayBuffer())
  const actual = createHash('sha256').update(file).digest('hex')
  if (actual !== checksum) throw new Error(`${url} has the checksum ${actual} instead of ${checksum}.`)
  mkdirSync(cache, { recursive: true })
  writeFileSync(jar, file)
}
