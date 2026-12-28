// Fetches the PDFs of the collection from published packages, where they are test files. They have many different owners, so
// they aren't in this repository. Files that are already here stay.
import { createHash } from 'node:crypto'
import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { gunzipSync } from 'node:zlib'

const here = fileURLToPath(new URL('./', import.meta.url))
const packages = JSON.parse(readFileSync(`${here}packages.json`, 'utf8'))
const sha256 = (bytes) => createHash('sha256').update(bytes).digest('hex')

/** The files in a TAR archive. */
function* filesIn(tar) {
  let longName
  let next
  for (let at = 0; tar[at]; at = next) {
    const text = (start, length) => tar.toString('utf8', at + start, at + start + length).replace(/\0.*$/s, '')
    const size = parseInt(text(124, 12), 8)
    const content = tar.subarray(at + 512, at + 512 + size)
    next = at + 512 + Math.ceil(size / 512) * 512
    // Names with more than 100 letters come in front of the file, in one of two ways.
    const kind = text(156, 1)
    if (kind === 'L') longName = content.toString('utf8').replace(/\0.*$/s, '')
    else if (kind === 'x') longName = /\d+ path=(.*)\n/.exec(content.toString('utf8'))?.[1]
    else {
      const start = text(257, 5) === 'ustar' && text(345, 155)
      if (kind === '0' || kind === '') yield { name: longName ?? (start ? `${start}/${text(0, 100)}` : text(0, 100)), content }
      longName = undefined
    }
  }
}

/** The PDFs in a package. Those of Ruby have another archive inside. */
function* pdfsIn(archive) {
  for (const { name, content } of filesIn(archive)) {
    if (name === 'data.tar.gz') yield* pdfsIn(gunzipSync(content))
    else if (/\.pdf$/i.test(name) && content.length < 12e6) yield { name, content }
  }
}

async function download({ name, url, sha256: expected }) {
  const folder = `${here}files/${name}/`
  if (existsSync(folder)) return
  const response = await fetch(url)
  if (!response.ok) throw new Error(`${url} answered with ${response.status}`)
  const archive = Buffer.from(await response.arrayBuffer())
  if (sha256(archive) !== expected) throw new Error(`${url} has changed`)
  const unpacked = archive[0] === 0x1f ? gunzipSync(archive) : archive
  const part = `${here}files/.${name}/`
  rmSync(part, { recursive: true, force: true })
  mkdirSync(part, { recursive: true })
  const known = new Set()
  for (const { name, content } of pdfsIn(unpacked)) {
    const sum = sha256(content)
    if (known.has(sum)) continue
    known.add(sum)
    // Without the folder that has the name of the package.
    writeFileSync(part + name.split('/').slice(1).join('_').replace(/[^\w.-]/g, '_'), content)
  }
  renameSync(part, folder)
  console.log(`${name}: ${known.size} files`)
}

const waiting = [...packages]
await Promise.all(
  Array.from({ length: 6 }, async () => {
    for (let next; (next = waiting.shift()); ) await download(next)
  }),
)
