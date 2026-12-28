import { StrictMode, useState, type ChangeEvent } from 'react'
import { createRoot } from 'react-dom/client'
import { PdfTemplateEditor } from 'pdf-template-editor'
import { loadTemplate, type PdfTemplate } from 'pdf-template-editor/generate'
import 'pdf-template-editor/styles.css'

function App() {
  const [template, setTemplate] = useState<PdfTemplate>()
  const [pdf, setPdf] = useState('')
  const open = async ({ target }: ChangeEvent<HTMLInputElement>) => setTemplate(await loadTemplate(target.files![0]!))
  const make = async () => setPdf(new TextDecoder('latin1').decode(await template?.render({})))
  return (
    <>
      <input id="open" type="file" onChange={open} />
      <button onClick={make}>Make PDF</button>
      <output>
        {pdf.slice(0, 8)}, {pdf.length} bytes
      </output>
      <div style={{ height: 600 }}>
        <PdfTemplateEditor template={template} onChange={setTemplate} />
      </div>
    </>
  )
}

createRoot(document.getElementById('app')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
)
