import { useEffect, useMemo, useState } from 'react'
import type { PdfTemplate, Standard } from 'pdf-template-editor/generate'
import { Elsewhere } from './Elsewhere.js'
import type { Data } from './files.js'
import { Generate } from './Generate.js'
import { optionsFor, whatIsPossible, type Choices } from './options.js'
import type { Language } from './snippets.js'

interface OutputProps {
  page: 'generate' | 'elsewhere'
  template: PdfTemplate
  data: Data
  choices: Choices
  language: Language
  onData: (data: Data | undefined) => void
  onChoices: (choices: Choices) => void
  onLanguage: (language: Language) => void
}

/** The pages that make PDFs. The code on the second one does what people have chosen on the first one. */
export function Output({ page, template, data, choices, language, onData, onChoices, onLanguage }: OutputProps) {
  const standards = useStandards(template)
  const possible = useMemo(() => whatIsPossible(template, choices, standards), [template, choices, standards])
  const options = useMemo(() => optionsFor(choices, possible, data), [choices, possible, data])
  if (page === 'elsewhere') {
    return <Elsewhere template={template} data={data} options={options} language={language} onLanguage={onLanguage} />
  }
  return (
    <Generate
      template={template}
      data={data}
      choices={choices}
      possible={possible}
      options={options}
      onData={onData}
      onChoices={onChoices}
    />
  )
}

const all: Standard[] = ['PDF/A-3a', 'PDF/A-4', 'PDF/A-4f', 'PDF/UA-1', 'PDF/UA-2']

/** The standards that PDFs from the template can meet. Until that is known, it could be all of them. */
function useStandards(template: PdfTemplate): Standard[] {
  const [known, setKnown] = useState<{ template: PdfTemplate; standards: Standard[] }>()
  useEffect(() => {
    let isCurrent = true
    template.review().then(
      ({ standards }) => isCurrent && setKnown({ template, standards }),
      // What is wrong then comes up when the PDF is made.
      () => {},
    )
    return () => {
      isCurrent = false
    }
  }, [template])
  return known?.template === template ? known.standards : all
}
