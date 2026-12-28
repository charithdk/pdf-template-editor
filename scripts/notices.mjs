// Collects the licences of everything that is compiled into the engine and the reader.
import { execFileSync } from 'node:child_process'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'

const allowed = ['MIT', 'Apache-2.0', 'Unicode-3.0', 'BSD-2-Clause', 'BSD-3-Clause', 'Zlib', '0BSD', 'Unlicense']
/** These come without a licence file, but from the same repository as another one. */
const sameAs = { 'alloc-stdlib': 'alloc-no-stdlib' }
/** Parts of our own code follow these, which have the same licence as the crate next to them. */
const followed = { 'hayro-interpret': 'hayro-svg' }

const read = (path) => readFileSync(path, 'utf8').replaceAll('\r\n', '\n').trim()
const mit = read(new URL('../LICENSE', import.meta.url))
const cldr = read(new URL('../engine/src/names.LICENSE', import.meta.url))

/** The notices as one text. `folders` are those with a Cargo.toml, and `target` is what they are compiled for. */
export function notices(folders, target) {
  const used = new Map(folders.flatMap((folder) => dependencies(folder, target)).map((crate) => [crate.id, crate]))

  /** Many have the same text, so each text appears once. */
  const texts = new Map([
    [mit.replace(/Copyright.*/, 'Copyright (c) The Rust Project Contributors'), ['the Rust standard library']],
    [cldr, ['the names of months and weekdays from Unicode CLDR']],
  ])
  for (const crate of [...used.values()].sort((a, b) => (a.name < b.name ? -1 : 1))) {
    const unknown = crate.license.split(/ OR | AND |\/|[()]/).filter((name) => name && !allowed.includes(name))
    if (unknown.length > 0) throw new Error(`Check whether ${crate.name} can be used. Its licence is ${crate.license}.`)
    const text = licence(dirname(crate.source.manifest_path))
    const names = [`${crate.name} ${crate.version}`, followed[crate.name]].filter(Boolean)
    texts.set(text, [...(texts.get(text) ?? []), ...names])
  }
  return [...texts].map(([text, names]) => section(names.join(', '), text)).join('\n')
}

/** What ends up in the compiled file. */
function dependencies(folder, target) {
  const options = ['metadata', '--locked', '--format-version', '1', '--filter-platform', target]
  const { packages, resolve } = JSON.parse(execFileSync('cargo', options, { cwd: folder, maxBuffer: 1e9 }))
  const byId = new Map(packages.map((crate) => [crate.id, crate]))
  const needs = new Map(resolve.nodes.map((node) => [node.id, node.deps]))

  // What is only used for building doesn't end up in it.
  const used = new Set()
  const add = (id) => {
    if (used.has(id) || byId.get(id).targets.some(({ kind }) => kind.includes('proc-macro'))) return
    used.add(id)
    for (const { pkg, dep_kinds: kinds } of needs.get(id)) if (kinds.some(({ kind }) => kind === null)) add(pkg)
  }
  add(resolve.root)
  used.delete(resolve.root)
  return [...used].map((id) => {
    const crate = byId.get(id)
    const source = sameAs[crate.name] ? packages.find(({ name }) => name === sameAs[crate.name]) : crate
    return { ...crate, source }
  })
}

export function section(title, text) {
  return `${'='.repeat(80)}\n${title}\n${'='.repeat(80)}\n\n${text.trim()}\n`
}

function licence(folder) {
  const files = readdirSync(folder).filter((name) => /^(licen[cs]e|copying|copyright|notice)/i.test(name)).sort()
  // With a choice of licences, we take MIT. Files about parts with a licence of their own always count.
  const hasChoice = files.some((name) => /mit/i.test(name))
  const chosen = hasChoice ? files.filter((name) => !/apache|zlib|0bsd|^licen[cs]e$/i.test(name)) : files
  if (chosen.length === 0) return licenceInSource(folder)
  const data = existsSync(join(folder, 'assets')) ? readdirSync(join(folder, 'assets')).sort() : []
  chosen.push(...data.filter((name) => /licen[cs]e|copying|notice/i.test(name)).map((name) => `assets/${name}`))
  return chosen.map((name) => read(join(folder, name))).join('\n\n')
}

/** Some only have their licence at the top of the source. */
function licenceInSource(folder) {
  const [, comment = ''] = /^\/\*(.*?)\*\//s.exec(readFileSync(join(folder, 'src/lib.rs'), 'utf8')) ?? []
  if (!/copyright.*permission is hereby granted/is.test(comment)) throw new Error(`There is no licence in ${folder}.`)
  return comment.replace(/^ \* ?/gm, '').trim()
}
