import { readFileSync } from 'node:fs'
import { expect, test } from 'vitest'

// The text field has all paragraphs of the document. If any element can match a rule that counts children, WebKit looks at
// all of them again after each new line, which takes 10 to 45 ms in a document with 100 pages.
test('no rule counts children', () => {
  const css = readFileSync(new URL('../src/styles.css', import.meta.url), 'utf8').replace(/\/\*.*?\*\//gs, '')
  expect(css.match(/[^{}]*:(empty|(nth|first|last|only)-)[^{}]*(?=\{)/g) ?? []).toEqual([])
})
