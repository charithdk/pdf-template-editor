import { useEffect, useMemo, useState } from 'react'
import type { PdfTemplate, RenderOptions } from 'pdf-template-editor/generate'
import { fileName, save, type Data } from './files.js'
import { languages, type Language } from './snippets.js'

const repository = 'https://github.com/charithdk/pdf-template-editor'

interface ElsewhereProps {
  template: PdfTemplate
  data: Data
  options: RenderOptions
  language: Language
  onLanguage: (language: Language) => void
}

/** How to make the same PDF in another program. */
export function Elsewhere({ template, data, options, language, onLanguage }: ElsewhereProps) {
  const name = fileName(template)
  /** If people want to compare files, all of them have to say that they were made at this time. */
  const [date, setDate] = useState<Date>()
  const isLocked = options.password !== undefined || options.permissions !== undefined
  const chosen = useMemo(() => (date && !isLocked ? { ...options, date } : options), [options, date, isLocked])
  const code = languages[language](name, chosen)
  return (
    <div className="page elsewhere">
      <section>
        <h2>1. Download the template and the data</h2>
        <p>The template file holds everything, including the fonts. The data is what you filled in on the Generate page.</p>
        <button className="primary" onClick={async () => save(await template.toFile(), `${name}.pdftemplate`)}>
          {name}.pdftemplate
        </button>{' '}
        <button className="primary" onClick={() => save(JSON.stringify(data, null, 2), `${name}.json`)}>
          {name}.json
        </button>
      </section>
      <section>
        <h2>2. Make the PDF</h2>
        <p>
          There is a library for each of these languages. They all make the same PDFs. None is published yet, but the{' '}
          <a href={`${repository}#use-it-in-your-language`} target="_blank" rel="noreferrer">
            README
          </a>{' '}
          says how to build them.
        </p>
        <figure>
          <figcaption className="tabs">
            {(Object.keys(languages) as Language[]).map((name) => (
              <button key={name} aria-pressed={name === language} onClick={() => onLanguage(name)}>
                {name}
              </button>
            ))}
            <span />
            <CopyButton key={code} text={code} />
          </figcaption>
          <pre>{code}</pre>
        </figure>
        {isLocked ? (
          <p>A PDF with a password or permissions is different every time, so its file can’t be compared.</p>
        ) : (
          <label>
            <input
              type="checkbox"
              checked={date !== undefined}
              onChange={(event) => setDate(event.currentTarget.checked ? new Date() : undefined)}
            />
            Compare the file with the one from this page
          </label>
        )}
        {chosen.date && <Comparison template={template} data={data} options={chosen} />}
      </section>
      {/* The file with the licences is only there when the demo has been built. */}
      {import.meta.env.PROD && (
        <footer>
          The{' '}
          <a href={repository} target="_blank" rel="noreferrer">
            source code
          </a>{' '}
          of this page has the MIT licence. The software and fonts from others have{' '}
          <a href="THIRD-PARTY-NOTICES.txt" target="_blank">
            their own licences
          </a>
          .
        </footer>
      )}
    </div>
  )
}

/** Lets people check that their program makes the same file. */
function Comparison({ template, data, options }: { template: PdfTemplate; data: Data; options: RenderOptions }) {
  const [hash, setHash] = useState<string>()
  useEffect(() => {
    let isCurrent = true
    const compare = async () => {
      const digest = await crypto.subtle.digest('SHA-256', await template.render(data, options))
      if (isCurrent) setHash(Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, '0')).join(''))
    }
    // There is nothing to compare while the data has mistakes.
    compare().catch(() => isCurrent && setHash(''))
    return () => {
      isCurrent = false
    }
  }, [template, data, options])
  if (hash === undefined) return null
  if (hash === '') return <p>First correct the data. The Generate page shows what is wrong with it.</p>
  const file = `${fileName(template)}.pdf`
  return (
    <>
      <p>
        A PDF contains the time when it was made. Now that time is in the code, too, so every library makes exactly the same
        file. Its SHA-256 sum is:
      </p>
      <p>
        <code>{hash}</code>
      </p>
      <p>
        To see the sum of your file, use <code>sha256sum {file}</code> on Linux, <code>shasum -a 256 {file}</code> on a Mac,
        or <code>Get-FileHash {file}</code> in PowerShell on Windows.
      </p>
    </>
  )
}

function CopyButton({ text }: { text: string }) {
  const [isCopied, setCopied] = useState(false)
  const copy = async () => {
    await navigator.clipboard.writeText(text)
    setCopied(true)
    setTimeout(() => setCopied(false), 2000)
  }
  return <button onClick={copy}>{isCopied ? 'Copied' : 'Copy'}</button>
}
