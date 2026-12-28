import { expect, test } from 'vitest'
import { changeFile, attachFiles, detachFile, fileNameProblem, setDetail } from '../src/editor/details.js'
import { fromNode } from '../src/editor/schema.js'
import { open, run } from './notation.js'

const documentOf = (state: ReturnType<typeof open>) => fromNode(state.doc)

test('says what a PDF is about', () => {
  const title = [{ text: 'For ' }, { variable: 'name' }]
  const state = run(open('a'), setDetail('keywords', 'sailing'), setDetail('title', title), setDetail('subject', 'x'))
  const { details } = documentOf(run(state, setDetail('subject', null)))
  expect(details).toEqual({ title, keywords: 'sailing' })
  // The order is always the same, so the same details make the same file.
  expect(Object.keys(details!)).toEqual(['title', 'keywords'])
  expect(documentOf(run(state, ...(['title', 'keywords', 'subject'] as const).map((name) => setDetail(name, null)))).details).toBeUndefined()
})

test('attaches files', () => {
  const all = (state: ReturnType<typeof open>) => documentOf(state).attachments
  let state = run(open('a'), attachFiles(['attachments/terms.pdf', 'attachments/2/terms.pdf', 'attachments/2/terms.pdf', 'attachments/.env']))
  expect(all(state)).toEqual([
    { file: 'attachments/terms.pdf' },
    { file: 'attachments/2/terms.pdf', name: 'terms (2).pdf' },
    { file: 'attachments/.env' },
  ])
  state = run(state, attachFiles(['attachments/3/terms.pdf', 'attachments/2/.env', 'attachments/terms.pdf']))
  expect(all(state)!.slice(3)).toEqual([
    { file: 'attachments/3/terms.pdf', name: 'terms (3).pdf' },
    { file: 'attachments/2/.env', name: '.env (2)' },
  ])

  state = run(state, detachFile(4), detachFile(3), detachFile(2))
  state = run(state, changeFile(1, { name: 'old.pdf', description: 'Until 2026', relationship: 'supplement' }))
  expect(all(state)![1]).toEqual({ file: 'attachments/2/terms.pdf', name: 'old.pdf', description: 'Until 2026', relationship: 'supplement' })
  // What is as usual isn't written down.
  expect(all(run(state, changeFile(1, { description: undefined, relationship: 'unspecified' })))![1]).toEqual({
    file: 'attachments/2/terms.pdf',
    name: 'old.pdf',
  })
  // A new version keeps a name that somebody has chosen. Otherwise it has its own, if that's free.
  expect(all(run(state, changeFile(1, { file: 'attachments/new.pdf' })))![1]).toMatchObject({ file: 'attachments/new.pdf', name: 'old.pdf' })
  expect(all(run(state, changeFile(0, { file: 'attachments/new.pdf' })))![0]).toEqual({ file: 'attachments/new.pdf' })
  expect(all(run(state, changeFile(0, { file: 'attachments/old.pdf' })))![0]).toEqual({ file: 'attachments/old.pdf', name: 'old (2).pdf' })
  expect(all(run(state, detachFile(0), detachFile(0)))).toBeUndefined()
})

test('files need names of their own', () => {
  expect(['', 'a/b', 'a\\b', 'a\nb', 'terms.pdf', 'Größe 2.csv'].map((name) => fileNameProblem(name, ['terms.pdf']))).toEqual([
    'A file needs a name.',
    ...Array(3).fill('The name of a file can’t have slashes in it.'),
    'There is already a file with this name.',
    undefined,
  ])
})
