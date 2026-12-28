import { useEffect, useRef, useState, type ChangeEvent } from 'react'
import { PdfTemplateEditor } from 'pdf-template-editor'
import { createTemplate, loadTemplate, PdfTemplateError, type PdfTemplate } from 'pdf-template-editor/generate'
import 'pdf-template-editor/styles.css'
import { fileName, save, type Data } from './files.js'
import { usual } from './options.js'
import { Output } from './Output.js'
import { Password } from './Password.js'
import { openSample, samples, type Sample } from './samples.js'
import type { Language } from './snippets.js'

const pages = { design: 'Design', generate: 'Generate', elsewhere: 'Use elsewhere' }
type Page = keyof typeof pages

export function App() {
  const [page, setPage] = useState<Page>('design')
  const [template, setTemplate] = useState<PdfTemplate>()
  const [isChanged, setChanged] = useState(false)
  // Until somebody fills in the form, it shows the sample data.
  const [data, setData] = useState<Data>()
  const [choices, setChoices] = useState(usual)
  /** For the code on the page "Use elsewhere". */
  const [language, setLanguage] = useState<Language>('JavaScript')
  const [problem, setProblem] = useState<string>()
  /** A PDF that needs a password, and what to say about it. */
  const [locked, setLocked] = useState<{ file: File; message: string }>()
  /** How many templates people have opened, and which of them is shown. */
  const opened = useRef({ count: 0, shown: 0 })

  const mayLeave = () => !isChanged || confirm('Changes to this template that aren’t saved will be lost.')
  const show = async (loading: Promise<PdfTemplate>) => {
    const number = ++opened.current.count
    const next = await loading
    // One that was opened later can be there sooner.
    if (number < opened.current.shown) return
    opened.current.shown = number
    setTemplate(next)
    setChanged(false)
    setData(undefined)
    setProblem(undefined)
  }
  /** Says why something can't be opened. */
  const explain = (what: string, error: unknown) => {
    const advice = 'If you have changed something, save your file. Then reload the page and try again.'
    // Parts of this page load later. That fails without a connection, or if the site has a new version by then.
    if (error instanceof TypeError) setProblem(`${what} can't be opened right now. ${advice}`)
    else setProblem(`${what} can't be opened. ${error instanceof Error ? error.message : ''}`)
  }
  const open = async (what: string, load: () => Promise<PdfTemplate>) => {
    if (mayLeave()) await show(load()).catch((error) => explain(what, error))
  }
  /** Opens a saved template or any PDF. */
  const openFile = async (file: File, password?: string) => {
    try {
      await show(loadTemplate(file, { password }))
      setLocked(undefined)
    } catch (error) {
      const isLocked = error instanceof PdfTemplateError && error.code === 'password-needed'
      setLocked(isLocked ? { file, message: error.message } : undefined)
      if (!isLocked) explain('This file', error)
    }
  }
  const change = (next: PdfTemplate) => {
    setTemplate(next)
    setChanged(true)
  }
  const chooseFile = (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.currentTarget.files?.[0]
    event.currentTarget.value = ''
    if (file && mayLeave()) void openFile(file)
  }
  const saveFile = async () => {
    try {
      save(await template!.toFile(), `${fileName(template!)}.pdftemplate`)
      setChanged(false)
      setProblem(undefined)
    } catch (error) {
      setProblem(`This template can't be saved. ${error instanceof Error ? error.message : ''}`)
    }
  }
  useEffect(() => {
    void open('This sample', () => openSample('Invoice'))
  }, [])

  return (
    <>
      <header className="bar">
        <h1>PDF template demo</h1>
        <nav>
          {(Object.keys(pages) as Page[]).map((name) => (
            <button key={name} aria-current={page === name ? 'page' : undefined} onClick={() => setPage(name)}>
              {pages[name]}
            </button>
          ))}
        </nav>
        <div className="actions">
          <button onClick={() => open('A blank page', createTemplate)}>Blank page</button>
          <select
            aria-label="Open a sample"
            value=""
            onChange={(event) => {
              const name = event.currentTarget.value as Sample
              void open('This sample', () => openSample(name))
            }}
          >
            <option value="" hidden>
              Samples
            </option>
            {Object.keys(samples).map((name) => (
              <option key={name}>{name}</option>
            ))}
          </select>
          <label className="button">
            Open file
            <input type="file" accept=".pdftemplate,.pdf,application/pdf" onChange={chooseFile} />
          </label>
          <button disabled={!template} onClick={saveFile}>
            Save file
          </button>
        </div>
      </header>
      {problem && (
        <p className="problem" role="alert">
          {problem}
        </p>
      )}
      {locked && (
        <Password
          message={locked.message}
          onPassword={(password) => openFile(locked.file, password)}
          onCancel={() => setLocked(undefined)}
        />
      )}
      {template && (
        <main>
          <div className="page" hidden={page !== 'design'}>
            <PdfTemplateEditor template={template} onChange={change} />
          </div>
          {page !== 'design' && (
            <Output
              page={page}
              template={template}
              data={data ?? template.sample}
              choices={choices}
              language={language}
              onData={setData}
              onChoices={setChoices}
              onLanguage={setLanguage}
            />
          )}
        </main>
      )}
    </>
  )
}
