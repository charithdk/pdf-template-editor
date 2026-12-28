// Writes engine/src/names.txt: the names of months and weekdays, and AM and PM, in all languages that Unicode's CLDR
// covers at least in its basic form. The file is part of the repository, so this only has to run for a new version.
//
// Each line has the languages, and then nine lists: months, abbreviated months, weekdays from Sunday on and abbreviated
// weekdays, each as in a date and then as on their own, and AM and PM. What is on its own is empty if it's the same.
import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const version = '49.1.0'
const levels = ['modern', 'moderate', 'basic']
const weekdays = ['sun', 'mon', 'tue', 'wed', 'thu', 'fri', 'sat']
/** Some languages have other spellings as well, with keys such as `10-alt-variant`. */
const numbers = Array.from({ length: 12 }, (_, index) => String(index + 1))

const folder = mkdtempSync(join(tmpdir(), 'cldr-'))
for (const name of ['cldr-core', 'cldr-dates-full']) {
  execFileSync('npm', ['pack', '--silent', `${name}@${version}`], { cwd: folder, stdio: ['ignore', 'ignore', 'inherit'] })
  execFileSync('tar', ['-xzf', `${name}-${version}.tgz`, `--one-top-level=${name}`], { cwd: folder })
}
const read = (path) => JSON.parse(readFileSync(join(folder, path), 'utf8'))
const main = 'cldr-dates-full/package/main'
const coverage = read('cldr-core/package/coverageLevels.json').effectiveCoverageLevels
const supplemental = (name) => read(`cldr-core/package/supplemental/${name}.json`).supplemental
const likely = supplemental('likelySubtags').likelySubtags
const parents = supplemental('parentLocales').parentLocales.parentLocale
/** Old codes, such as iw for he, which Java still used for a long time. */
const aliases = Object.entries(supplemental('aliases').metadata.alias.languageAlias).filter(([tag]) => /^[a-z]{2}$/.test(tag))

/** One line of the file without its languages, or nothing if a language has no names of its own. */
function names(locale) {
  const { months, days, dayPeriods } = read(`${main}/${locale}/ca-gregorian.json`).main[locale].dates.calendars.gregorian
  if (/^M?0?1$/.test(months.format.wide[1])) return undefined
  const inOrder = (names, keys) => keys.map((key) => names[key]).join('|')
  const lists = [
    [months, 'wide', numbers],
    [months, 'abbreviated', numbers],
    [days, 'wide', weekdays],
    [days, 'abbreviated', weekdays],
  ].flatMap(([names, width, keys]) => {
    const [inDate, alone] = ['format', 'stand-alone'].map((form) => inOrder(names[form][width], keys))
    return [inDate, alone === inDate ? '' : alone]
  })
  const line = [...lists, inOrder(dayPeriods.format.abbreviated, ['am', 'pm'])]
  if (line.some((list) => /[\t\n]|undefined/.test(list))) throw new Error(`Some names of ${locale} can't be used.`)
  // Few fonts have the narrow space that stands in "a. m.", so a usual one takes its place.
  return line.join('\t').replaceAll('\u202F', '\u00A0')
}

const known = new Map()
for (const locale of readdirSync(join(folder, main))) {
  const isCovered = [locale, locale.split('-')[0], parents[locale]].some((tag) => levels.includes(coverage[tag]))
  const line = isCovered ? names(locale) : undefined
  if (line) known.set(locale, line)
}
/** Finds the names as the engine does: a language without an entry has those of the more general one. */
function find(tag) {
  for (let parts = tag.split('-'); parts.length > 0; parts.pop()) {
    const line = known.get(parts.join('-'))
    if (line) return line
  }
  return undefined
}
for (const [tag, { _replacement: name }] of aliases) if (find(name) && !known.has(tag)) known.set(tag, find(name))
// People write zh-TW, but the data only knows zh-Hant.
for (const [tag, full] of Object.entries(likely)) {
  const [language, region] = tag.split('-')
  if (region?.length !== 2 && !/^\d/.test(region ?? '')) continue
  const line = find(full)
  if (language !== 'und' && line && find(tag) !== line) known.set(tag, line)
}
// Those that don't differ from the more general one can be left out. The longest ones come first.
for (const tag of [...known.keys()].sort((a, b) => b.length - a.length)) {
  const parent = tag.split('-').slice(0, -1).join('-')
  if (parent && find(parent) === known.get(tag)) known.delete(tag)
}
const languages = Map.groupBy([...known.keys()].sort(), (tag) => known.get(tag))
const lines = [...languages].map(([line, tags]) => `${tags.join(',')}\t${line}\n`)
const source = fileURLToPath(new URL('../engine/src/', import.meta.url))
writeFileSync(`${source}names.txt`, lines.join(''))
copyFileSync(join(folder, 'cldr-dates-full/package/LICENSE'), `${source}names.LICENSE`)
rmSync(folder, { recursive: true })
console.log(`${known.size} languages with ${languages.size} different sets of names`)
