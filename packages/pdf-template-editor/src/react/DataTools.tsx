import type { ReactElement } from 'react'
import { ConditionForm } from './ConditionForm.js'
import { FormatForm } from './FormatForm.js'
import { Dropdown, Separator } from './parts.js'
import { RepeatForm } from './RepeatForm.js'
import type { ToolProps } from './tools.js'

/** What the data decides: how often something is there, whether it's there at all, and how a value is written. */
export function DataTools({ editor, snapshot }: ToolProps): ReactElement {
  const { question, repeats, conditions, variable } = snapshot
  const isRepeated = repeats.targets.some(({ repeat }) => repeat !== null)
  const isConditional = conditions.targets.some(({ when }) => when !== null)
  const requestFor = (about: 'repeat' | 'condition') => (question?.about === about ? question : undefined)
  return (
    <div className="pte-data" role="group" aria-label="Data">
      <Separator />
      <Dropdown
        icon="repeat"
        label="Repeat"
        title="Repeat something for each entry of a list"
        className={isRepeated ? 'pte-on' : ''}
        text={<span className="pte-text pte-needed">Repeat</span>}
        request={requestFor('repeat')}
      >
        <RepeatForm editor={editor} snapshot={snapshot} />
      </Dropdown>
      <Dropdown
        icon="condition"
        label="Show if"
        title="Show something only if the data fits"
        className={isConditional ? 'pte-on' : ''}
        text={<span className="pte-text">Show if</span>}
        request={requestFor('condition')}
      >
        <ConditionForm editor={editor} snapshot={snapshot} />
      </Dropdown>
      <Dropdown
        icon="format"
        label="Format"
        title={variable ? 'How the selected value is written' : 'To choose how a number or a date is written, click on it first.'}
        text={<span className="pte-text">Format</span>}
        disabled={!variable}
      >
        {variable && <FormatForm editor={editor} snapshot={snapshot} variable={variable} />}
      </Dropdown>
    </div>
  )
}
