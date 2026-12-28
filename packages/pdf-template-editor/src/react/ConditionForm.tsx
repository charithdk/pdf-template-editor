import { useState, type ReactElement } from 'react'
import { comparisonsFor, setCondition, wordsFor, type Target } from '../editor/conditions.js'
import { addInput } from '../editor/input-commands.js'
import { isValue, needsValue, testsOf, usableInputs, type NamedInput } from '../editor/inputs.js'
import type { Comparison, InputType, Test } from '../types.js'
import { Button, Choice, TextField, useClose } from './parts.js'
import { nameOfTarget, type ToolProps } from './tools.js'

/** A test that may still lack something. */
interface Draft {
  input?: string
  is?: Comparison
  value?: string
}

/** Chooses when something is shown. */
export function ConditionForm({ editor, snapshot }: ToolProps): ReactElement {
  const { question, conditions } = snapshot
  const { targets, likely } = conditions
  const [chosen, setChosen] = useState((question?.about === 'condition' ? question.target : undefined) ?? likely)
  const index = Math.min(chosen, targets.length - 1)
  const target = targets[index]
  return (
    <div className="pte-form pte-condition">
      {targets.length > 1 && (
        <Choice
          label="What"
          value={String(index)}
          options={targets.map((target, i) => [String(i), nameOfTarget(target, target.list)])}
          onPick={(index) => setChosen(Number(index))}
        />
      )}
      {target && <Tests key={index} editor={editor} snapshot={snapshot} target={target} index={index} isAlone={targets.length === 1} />}
    </div>
  )
}

interface TestsProps extends ToolProps {
  target: Target
  index: number
  /** Whether there's nothing else that it could be about. */
  isAlone: boolean
}

function Tests({ editor, snapshot, target, index, isAlone }: TestsProps): ReactElement {
  const close = useClose()
  const { when } = target
  const inputs = usableInputs(snapshot.settings.inputs, target.lists)
  const [isAny, setAny] = useState(() => Boolean(when && 'any' in when))
  const [drafts, setDrafts] = useState<Draft[]>(() => {
    const tests = testsOf(when).map(({ value, ...test }) => ({ ...test, ...(value !== undefined && { value: String(value) }) }))
    return tests.length > 0 ? tests : [{}]
  })
  /** As soon as nothing is missing any more, the document changes. */
  const update = (drafts: Draft[], isAny: boolean) => {
    setDrafts(drafts)
    setAny(isAny)
    const tests = drafts.filter(({ input }) => input !== undefined).map((draft) => finish(draft, inputs))
    if (tests.length === 0 || tests.includes(undefined)) return
    editor.run(setCondition(index, isAny ? { any: tests as Test[] } : { all: tests as Test[] }))
  }
  const remove = () => {
    close()
    editor.run(setCondition(index, null))
    editor.focus()
  }
  const name = isAlone ? nameOfTarget(target, target.list) : 'It'
  if (inputs.length === 0) {
    return (
      <>
        <p>{name} can depend on the data. This template has no inputs yet.</p>
        <Button icon="plus" className="pte-add" onClick={() => editor.run(addInput(undefined, { name: 'shown', type: 'boolean' }))}>
          Add a yes/no input
        </Button>
      </>
    )
  }
  return (
    <>
      <p>
        {name} is only there if{' '}
        {drafts.length > 1 ? (
          <select
            className="pte-select"
            aria-label="How many have to be true"
            value={isAny ? 'any' : 'all'}
            onChange={(event) => update(drafts, event.currentTarget.value === 'any')}
          >
            <option value="all">all of these are true:</option>
            <option value="any">one of these is true:</option>
          </select>
        ) : (
          'this is true:'
        )}
      </p>
      {drafts.map((draft, i) => (
        <TestRow
          key={i}
          draft={draft}
          inputs={inputs}
          onChange={(next) => update(drafts.map((draft, other) => (other === i ? next : draft)), isAny)}
          onRemove={() => {
            if (drafts.length === 1) return when === null ? setDrafts([{}]) : remove()
            update(drafts.filter((_, other) => other !== i), isAny)
          }}
        />
      ))}
      <div className="pte-form-buttons">
        <Button icon="plus" className="pte-add" onClick={() => setDrafts([...drafts, {}])}>
          Add another
        </Button>
        {when !== null && <Button onClick={remove}>Always show it</Button>}
      </div>
      <p className="pte-explanation">
        {when === undefined && 'So far, they have different conditions. '}While you edit the template, everything is shown.
      </p>
    </>
  )
}

/** The test, if nothing is missing in it. */
function finish({ input, is, value = '' }: Draft, inputs: NamedInput[]): Test | undefined {
  const type = inputs.find(({ name }) => name === input)?.type
  if (input === undefined || is === undefined || !type || !comparisonsFor(type).includes(is)) return undefined
  if (!needsValue(is)) return { input, is }
  const text = type === 'text' ? value : value.trim()
  if (!isValue(type, text)) return undefined
  // Numbers that JavaScript can't write in the same way stay text.
  return { input, is, value: type === 'number' && String(Number(text)) === text ? Number(text) : text }
}

interface TestRowProps {
  draft: Draft
  inputs: NamedInput[]
  onChange: (draft: Draft) => void
  onRemove: () => void
}

function TestRow({ draft, inputs, onChange, onRemove }: TestRowProps): ReactElement {
  const { input = '', is, value = '' } = draft
  const typeOf = (input: string) => inputs.find(({ name }) => name === input)?.type
  const type = typeOf(input)
  const setInput = (input: string) => {
    const next = typeOf(input)!
    const canStay = is && comparisonsFor(next).includes(is)
    const usual = next === 'boolean' ? 'yes' : 'given'
    onChange({ input, is: canStay ? is : usual, ...(next === type && { value }) })
  }
  const hasValue = type && is && needsValue(is)
  const size = !type ? 'pte-test-one' : !hasValue ? 'pte-test-two' : ''
  return (
    <div className={`pte-test ${size}`}>
      <Choice
        label="Input"
        value={input}
        options={[...(input ? [] : [['', 'Choose an input…'] as const]), ...inputs.map(({ name }) => [name, name] as const)]}
        onPick={(input) => input && setInput(input)}
      />
      {type && (
        <Choice
          label="Comparison"
          value={is}
          options={comparisonsFor(type).map((is) => [is, wordsFor(is, type)])}
          onPick={(is) => onChange({ ...draft, is })}
        />
      )}
      {hasValue && <ValueToCompare type={type} value={value} onCommit={(value) => onChange({ ...draft, value })} />}
      <Button icon="close" label="Remove this" className="pte-remove-test" onClick={onRemove} />
    </div>
  )
}

function ValueToCompare({ type, value, onCommit }: { type: InputType; value: string; onCommit: (value: string) => void }): ReactElement {
  const check = (draft: string) => (isValue(type, draft) ? undefined : 'Write a number like 1234.5.')
  return (
    <TextField
      label="Value"
      placeholder={type === 'number' ? '100' : undefined}
      type={type === 'date' && /^(\d{4}-\d\d-\d\d)?$/.test(value) ? 'date' : 'text'}
      value={value}
      autoFocus={!value}
      check={type === 'number' ? check : undefined}
      onCommit={onCommit}
    />
  )
}
