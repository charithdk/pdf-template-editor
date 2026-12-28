import { useId, useState, type KeyboardEvent, type ReactElement } from 'react'
import { ChecksPanel } from './ChecksPanel.js'
import { DocumentPanel } from './DocumentPanel.js'
import { InputsPanel } from './InputsPanel.js'
import { StylesPanel } from './StylesPanel.js'
import type { ToolProps } from './tools.js'

const tabs = { inputs: 'Inputs', styles: 'Styles', document: 'Document', checks: 'Checks' }
type Tab = keyof typeof tabs
const names = Object.keys(tabs) as Tab[]

/**
 * What isn't written in the text itself: the inputs, the styles, how the pages are, and what should be better. While
 * another template is being opened, there are no tools, but it still knows which tab was open.
 */
export function Panel({ tools }: { tools: ToolProps | undefined }): ReactElement {
  const id = useId()
  const [tab, setTab] = useState<Tab>('inputs')
  const handleKey = (event: KeyboardEvent<HTMLElement>) => {
    const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key]
    if (!step) return
    event.preventDefault()
    const next = names[(names.indexOf(tab) + step + names.length) % names.length]!
    setTab(next)
    event.currentTarget.querySelectorAll('button')[names.indexOf(next)]?.focus()
  }
  if (!tools) return <aside className="pte-panel" />
  return (
    <aside className="pte-panel" aria-label="Template">
      <div className="pte-tabs" role="tablist" onKeyDown={handleKey}>
        {names.map((name) => (
          <button
            key={name}
            type="button"
            id={`${id}-${name}`}
            role="tab"
            aria-selected={tab === name}
            aria-controls={`${id}-content`}
            tabIndex={tab === name ? 0 : -1}
            onClick={() => setTab(name)}
          >
            {tabs[name]}
          </button>
        ))}
      </div>
      <div id={`${id}-content`} className="pte-tab-content" role="tabpanel" aria-labelledby={`${id}-${tab}`}>
        {tab === 'inputs' && <InputsPanel {...tools} />}
        {tab === 'styles' && <StylesPanel {...tools} />}
        {tab === 'document' && <DocumentPanel {...tools} />}
        {tab === 'checks' && <ChecksPanel {...tools} />}
      </div>
    </aside>
  )
}
