import { useEffect, useState, type ReactNode } from 'react'
import { PdfTemplateError, type PdfTemplate, type Problem, type RenderOptions } from 'pdf-template-editor/generate'
import { DataForm } from './DataForm.js'
import { fileName, save, type Data } from './files.js'
import { rights, type Choices, type Possible } from './options.js'

interface GenerateProps {
  template: PdfTemplate
  data: Data
  choices: Choices
  possible: Possible
  /** What the choices mean for `render`. */
  options: RenderOptions
  onData: (data: Data | undefined) => void
  onChoices: (choices: Choices) => void
}

/** Fills in a template with a form or JSON, and shows the PDF. */
export function Generate({ template, data, choices, possible, options, onData, onChoices }: GenerateProps) {
  const [tab, setTab] = useState<'form' | 'json'>('form')
  const { pdf, problems, failure } = usePdf(template, data, options)
  const url = useAddress(pdf)
  const choose = (change: Partial<Choices>) => onChoices({ ...choices, ...change })
  // The PDF is made once more, because the one on the page can be a moment older than the data or the password.
  const download = () =>
    template.render(data, options).then(
      (latest) => save(latest, `${fileName(template)}.pdf`),
      // The page says what is wrong.
      () => {},
    )
  return (
    <div className="page generate">
      <section className="data">
        <div className="tabs">
          <button aria-pressed={tab === 'form'} onClick={() => setTab('form')}>
            Form
          </button>
          <button aria-pressed={tab === 'json'} onClick={() => setTab('json')}>
            JSON
          </button>
          <span />
          <button onClick={() => onData(undefined)}>Use sample data</button>
          <button onClick={() => onData({})}>Clear</button>
        </div>
        {template.inputs.length === 0 && <p>This template has no inputs yet. Add some on the Design page.</p>}
        {tab === 'form' ? (
          <DataForm inputs={template.inputs} data={data} sample={template.sample} problems={problems} onChange={onData} />
        ) : (
          <JsonField data={data} onChange={onData} />
        )}
      </section>
      <section className="result">
        <div className="tabs">
          <select
            aria-label="PDF version"
            value={choices.version}
            onChange={(event) => choose({ version: event.currentTarget.value as Choices['version'] })}
          >
            <option value="1.7">PDF 1.7</option>
            <option value="2.0">PDF 2.0</option>
          </select>
          <Check
            isOn={choices.isArchivable && possible.archivable !== undefined}
            isPossible={possible.archivable !== undefined}
            onChange={(isArchivable) => choose({ isArchivable })}
          >
            Archivable (PDF/A)
          </Check>
          <Check
            isOn={choices.isAccessible && possible.accessible !== undefined}
            isPossible={possible.accessible !== undefined}
            onChange={(isAccessible) => choose({ isAccessible })}
          >
            Accessible (PDF/UA)
          </Check>
          <span />
          {url && (
            <a href={url} target="_blank" rel="noreferrer">
              Open in a new tab
            </a>
          )}
          <button className="primary" disabled={!pdf} onClick={download}>
            Download PDF
          </button>
        </div>
        <div className="tabs more">
          <Check
            title="“Open file” can then open the PDF as a template. Everybody who gets the PDF gets the template too."
            isOn={choices.includeTemplate}
            onChange={(includeTemplate) => choose({ includeTemplate })}
          >
            Include the template
          </Check>
          <Check
            title="As a file inside the PDF, so that other programs can read it."
            isOn={choices.attachData}
            onChange={(attachData) => choose({ attachData })}
          >
            Attach the data
          </Check>
          <label title="People need it to open the PDF.">
            Password
            <input
              value={choices.password}
              placeholder="None"
              autoComplete="off"
              spellCheck={false}
              onChange={(event) => choose({ password: event.currentTarget.value })}
            />
          </label>
          <select
            aria-label="What people can do with the PDF"
            value={choices.rights}
            onChange={(event) => choose({ rights: event.currentTarget.value as Choices['rights'] })}
          >
            {Object.keys(rights).map((name) => (
              <option key={name}>{name}</option>
            ))}
          </select>
        </div>
        {possible.note && <p className="note">{possible.note}</p>}
        {problems.length > 0 || failure ? (
          <div className="problems" role="status">
            <h2>{failure ?? 'To make the PDF, fix this first:'}</h2>
            <ul>
              {problems.map(({ message }, i) => (
                <li key={i}>{message}</li>
              ))}
            </ul>
          </div>
        ) : (
          url && <iframe title="Preview" src={`${url}#navpanes=0`} />
        )}
      </section>
    </div>
  )
}

interface CheckProps {
  title?: string
  isOn: boolean
  isPossible?: boolean
  onChange: (isOn: boolean) => void
  children: ReactNode
}

function Check({ title, isOn, isPossible = true, onChange, children }: CheckProps) {
  return (
    <label title={title}>
      <input
        type="checkbox"
        checked={isOn}
        disabled={!isPossible}
        onChange={(event) => onChange(event.currentTarget.checked)}
      />
      {children}
    </label>
  )
}

interface Result {
  pdf?: Uint8Array<ArrayBuffer>
  problems: Problem[]
  failure?: string
}

/** Makes the PDF again whenever something changes. */
function usePdf(template: PdfTemplate, data: Data, options: RenderOptions): Result {
  const [result, setResult] = useState<Result>({ problems: [] })
  useEffect(() => {
    let isCurrent = true
    const timer = setTimeout(async () => {
      let next: Result
      try {
        next = { pdf: await template.render(data, options), problems: [] }
      } catch (error) {
        const problems = error instanceof PdfTemplateError ? error.problems : []
        next = { problems, failure: problems.length === 0 ? (error as Error).message : undefined }
      }
      if (isCurrent) setResult(next)
    }, 200)
    return () => {
      isCurrent = false
      clearTimeout(timer)
    }
  }, [template, data, options])
  return result
}

/** The address of the PDF inside this page. */
function useAddress(pdf?: Uint8Array<ArrayBuffer>): string | undefined {
  const [url, setUrl] = useState<string>()
  useEffect(() => {
    if (!pdf) return setUrl(undefined)
    const next = URL.createObjectURL(new Blob([pdf], { type: 'application/pdf' }))
    setUrl(next)
    return () => URL.revokeObjectURL(next)
  }, [pdf])
  return url
}

function JsonField({ data, onChange }: { data: Data; onChange: (data: Data) => void }) {
  const [text, setText] = useState(() => JSON.stringify(data, null, 2))
  const [problem, setProblem] = useState<string>()
  // Shows data that was changed elsewhere, such as with "Use sample data".
  const [shown, setShown] = useState(data)
  if (data !== shown) {
    setShown(data)
    setText(JSON.stringify(data, null, 2))
    setProblem(undefined)
  }
  const change = (next: string) => {
    setText(next)
    try {
      const parsed = JSON.parse(next)
      setShown(parsed)
      onChange(parsed)
      setProblem(undefined)
    } catch (error) {
      setProblem(error instanceof Error ? error.message : String(error))
    }
  }
  return (
    <>
      <textarea
        className="json"
        aria-label="Data as JSON"
        spellCheck={false}
        value={text}
        onChange={(event) => change(event.currentTarget.value)}
      />
      {problem && <p className="problem">{problem}</p>}
    </>
  )
}
