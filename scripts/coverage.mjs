// Prints a table, as Markdown, of how much the tests cover. The workflow "Coverage" shows it on pull requests. It only
// informs: no result makes this fail.
//
// Takes a folder with the results of the tools for all languages. Those that are missing are shown as such.
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

const folder = process.argv[2]
if (!folder) throw new Error('Usage: node scripts/coverage.mjs <folder>')

/** What is measured, the file with the result, and how to find the numbers of covered lines and of all lines in it. */
const parts = [
  ['Engine (Rust)', 'rust.json', (text) => {
    const { covered, count } = JSON.parse(text).data[0].totals.lines
    return [covered, count]
  }],
  ['Editor and npm package', 'javascript.json', (text) => {
    const { covered, total } = JSON.parse(text).total.lines
    return [covered, total]
  }],
  ['Java', 'java.csv', (text) => {
    const [names, ...rows] = text.trim().split('\n').map((line) => line.trim().split(','))
    const sum = (name) => rows.reduce((total, row) => total + Number(row[names.indexOf(name)]), 0)
    return [sum('LINE_COVERED'), sum('LINE_COVERED') + sum('LINE_MISSED')]
  }],
  ['Python', 'python.json', (text) => {
    const { covered_lines: covered, num_statements: count } = JSON.parse(text).totals
    return [covered, count]
  }],
  ['.NET', 'dotnet.xml', (text) => {
    // The tests and the library that runs the engine are in there, too.
    const library = text.match(/<package [^>]*name="PdfTemplateEngine"[^>]*>.*?<\/package>/s)[0]
    // Every line is there twice: in its method and in its class.
    const lines = new Map()
    for (const [, file, body] of library.matchAll(/<class [^>]*filename="([^"]*)"[^>]*>(.*?)<\/class>/gs)) {
      for (const [, number, hits] of body.matchAll(/<line number="(\d+)" hits="(\d+)"/g)) {
        const line = `${file}:${number}`
        lines.set(line, lines.get(line) || hits !== '0')
      }
    }
    return [[...lines.values()].filter(Boolean).length, lines.size]
  }],
  ['Go', 'go.out', (text) => {
    let [covered, count] = [0, 0]
    // <file>:<start>,<end> <number of statements> <how often they ran>
    for (const line of text.trim().split('\n').slice(1)) {
      const [statements, runs] = line.split(' ').slice(-2).map(Number)
      count += statements
      if (runs > 0) covered += statements
    }
    return [covered, count]
  }],
]

const rows = parts.map(([name, file, read]) => {
  const path = join(folder, file)
  if (!existsSync(path)) return `| ${name} | no result | |`
  const [covered, count] = read(readFileSync(path, 'utf8'))
  if (!(count > 0)) throw new Error(`There are no lines in ${path}.`)
  // Rounded down, so that 100% means all of them.
  const percent = (Math.floor((covered / count) * 1000) / 10).toFixed(1)
  return `| ${name} | ${percent}% | ${covered.toLocaleString('en')} of ${count.toLocaleString('en')} |`
})

console.log(`### Test coverage

| | Covered | Lines |
| :-- | --: | --: |
${rows.join('\n')}

For information only: no pull request has to reach a certain number. For Go, these are statements. The tests in browsers
aren't measured, so the number for the editor is lower than what is tested.`)
