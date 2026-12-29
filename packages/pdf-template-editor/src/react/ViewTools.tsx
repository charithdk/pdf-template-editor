import type { ReactElement } from 'react'
import { Button } from './parts.js'
import type { ToolProps } from './tools.js'

/** What people see of the data on the pages. */
export function ViewTools({ editor, snapshot }: ToolProps): ReactElement {
  const { showNames } = snapshot
  return (
    <div className="pte-switch pte-view" role="group" aria-label="Show in the text">
      <Button label="Sample data" isOn={!showNames} onClick={() => editor.setShowNames(false)}>
        <span className="pte-long">Sample data</span>
        <span className="pte-short">Data</span>
      </Button>
      <Button label="Input names" isOn={showNames} onClick={() => editor.setShowNames(true)}>
        <span className="pte-long">Input names</span>
        <span className="pte-short">Names</span>
      </Button>
    </div>
  )
}
