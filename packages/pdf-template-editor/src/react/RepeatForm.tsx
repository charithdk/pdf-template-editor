import { useState, type ReactElement } from 'react'
import { addInput } from '../editor/input-commands.js'
import { freeName } from '../editor/inputs.js'
import { insertEntryNumber } from '../editor/insert.js'
import { countEntries, repeatNeeds, repeatTargets, setNewPage, setRepeat } from '../editor/repeating.js'
import { Button, Check, Choice, useClose } from './parts.js'
import { nameOfTarget, runner, type ToolProps } from './tools.js'

/** Chooses what is repeated for each entry of which list. */
export function RepeatForm({ editor, snapshot }: ToolProps): ReactElement {
  const close = useClose()
  const { question, repeats } = snapshot
  const { targets, likely } = repeats
  const [chosen, setChosen] = useState(question?.about === 'repeat' ? question.target : undefined)
  const [problem, setProblem] = useState<string>()
  const index = Math.min(chosen ?? likely, targets.length - 1)
  const target = targets[index]
  if (!target) {
    const add = () => {
      const name = freeName('items', snapshot.settings.inputs.map((input) => input.name))
      editor.run(addInput(undefined, { name, type: 'list', fields: [{ name: 'name', type: 'text' }] }))
    }
    return (
      <div className="pte-form pte-wide">
        <p>
          Parts of a document can repeat for each entry of a list, such as the rows of an invoice. This template has no
          list yet.
        </p>
        <Button icon="plus" className="pte-add" onClick={add}>
          Add a list
        </Button>
      </div>
    )
  }
  const { kind, repeat, lists, newPage } = target
  const choose = (list: string | null) => {
    const [missing] = repeatNeeds(editor.state, index, list)
    if (missing !== undefined) {
      const isInside = missing === list
      return setProblem(
        isInside ? `Something in it already repeats for ${list}.` : `It uses fields of ${missing}, so it has to repeat for ${missing}.`,
      )
    }
    setProblem(undefined)
    editor.run(setRepeat(index, list))
    // What was a paragraph or a table before is now a part of the document of its own.
    const section = repeatTargets(editor.state).targets.findIndex(({ kind }) => kind === 'section')
    if (kind !== 'rows') setChosen(list === null || section < 0 ? undefined : section)
  }
  const count = repeat ? countEntries(editor.state, repeat) : 0
  return (
    <div className="pte-form pte-wide">
      {targets.length > 1 && (
        <Choice
          label="What"
          value={String(index)}
          options={targets.map((target, i) => [String(i), nameOfTarget(target, target.repeat)])}
          onPick={(index) => {
            setProblem(undefined)
            setChosen(Number(index))
          }}
        />
      )}
      <Choice
        label={targets.length > 1 ? 'Repeats for each of' : `${nameOfTarget(target)} repeats for each of`}
        value={repeat === undefined ? undefined : (repeat ?? '')}
        options={[['', 'Nothing. It’s there once.'], ...lists.map((list) => [list, list] as const)]}
        onPick={(list) => choose(list || null)}
      />
      {problem && (
        <p className="pte-problem" role="alert">
          {problem}
        </p>
      )}
      {count > 1 && <p className="pte-explanation">Here you see the first of {count} entries in the sample data.</p>}
      {kind === 'section' && (
        <Check isOn={newPage ?? false} onChange={(isOn) => editor.run(setNewPage(index, isOn))}>
          Start each one on a new page
        </Check>
      )}
      {snapshot.canInsert.entryNumber && (
        <Button
          icon="numbers"
          className="pte-add"
          title="Counts the entries: 1, 2, 3 and so on"
          onClick={() => {
            close()
            runner(editor)(insertEntryNumber)()
          }}
        >
          Insert the number of the entry
        </Button>
      )}
    </div>
  )
}
