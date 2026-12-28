import { useId, useState, type ReactElement } from 'react'
import { addInput, changeInput, countUses, removeInput, setSample, usesAgainst } from '../editor/input-commands.js'
import { entriesAt, freeName, fullName, isValue, nameProblem, sampleOf, tidyName } from '../editor/inputs.js'
import { canInsertList, canInsertVariable, insertList } from '../editor/insert.js'
import { inputFromSelection, makeInput } from '../editor/new-inputs.js'
import { readTexts } from '../editor/readings.js'
import type { Input, InputType } from '../types.js'
import { Icon } from './icons.js'
import { Button, Check, Choice, Details, EntryName, Field, FileButton, TextField } from './parts.js'
import type { ToolProps } from './tools.js'

/** What a template needs from the data. */
export function InputsPanel({ editor, snapshot }: ToolProps): ReactElement {
  const [opened, setOpened] = useState<string>()
  const { canMakeInput, settings } = snapshot
  const makeFromSelection = () => {
    const input = inputFromSelection(editor.state, editor.print)
    if (!input) return
    editor.run(makeInput(input))
    setOpened(fullName(input.list, input.name))
  }
  return (
    <>
      <p className="pte-explanation">
        What changes from one PDF to the next. Insert an input to show it in the text, or select text that should be one.
      </p>
      <Button
        className="pte-make"
        disabled={!canMakeInput}
        title={canMakeInput ? 'It becomes the sample value of a new input.' : 'Select some text or an image first.'}
        onClick={makeFromSelection}
      >
        Make the selected {canMakeInput ?? 'text'} an input
      </Button>
      <InputList editor={editor} snapshot={snapshot} inputs={settings.inputs} opened={opened} setOpened={setOpened} />
    </>
  )
}

interface InputListProps extends ToolProps {
  inputs: Input[]
  /** The full name of the list that these are the fields of. */
  list?: string
  /** The full name of the input whose details are shown. */
  opened: string | undefined
  setOpened: (name: string | undefined) => void
}

function InputList({ inputs, list, ...props }: InputListProps): ReactElement {
  const { editor, setOpened } = props
  const names = inputs.map((input) => input.name)
  const add = () => {
    const name = freeName(list === undefined ? 'input' : 'field', names)
    editor.run(addInput(list, { name, type: 'text' }))
    setOpened(fullName(list, name))
  }
  return (
    <ul className="pte-inputs">
      {inputs.map((input, i) => (
        <InputItem key={i} input={input} list={list} others={names.filter((_, other) => other !== i)} {...props} />
      ))}
      <li>
        <Button icon="plus" className="pte-add" aria-label={list && `Add field to ${list}`} onClick={add}>
          {list === undefined ? 'Add input' : 'Add field'}
        </Button>
      </li>
    </ul>
  )
}

const types: [InputType, label: string][] = [
  ['text', 'Text'],
  ['number', 'Number'],
  ['date', 'Date'],
  ['boolean', 'Yes or no'],
  ['image', 'Image'],
  ['list', 'List'],
]

interface InputItemProps extends Omit<InputListProps, 'inputs'> {
  input: Input
  others: string[]
}

function InputItem({ input, others, list, ...props }: InputItemProps): ReactElement {
  const { editor, opened, setOpened } = props
  const name = fullName(list, input.name)
  const isOpen = opened === name
  const isList = input.type === 'list'
  const canInsert = isList ? canInsertList(editor.state, name) : canInsertVariable(editor.state, name)
  const insert = () => {
    if (isList) editor.run(insertList(name))
    else editor.insertVariable(name)
    editor.focus()
  }
  return (
    <li className="pte-input-item">
      <div className="pte-input-row">
        <EntryName className="pte-input-name" isOpen={isOpen} onToggle={() => setOpened(isOpen ? undefined : name)}>
          <Icon name={input.type} />
          <span>{input.name}</span>
          {input.required && (
            <span className="pte-required" title="Required">
              *
            </span>
          )}
        </EntryName>
        <Button
          disabled={!canInsert}
          title={canInsert ? undefined : whyNot(input, list, props.snapshot.canInsert.table)}
          aria-label={isList ? `Insert table for ${name}` : `Insert ${name}`}
          onClick={insert}
        >
          {isList ? 'Insert table' : 'Insert'}
        </Button>
      </div>
      {isOpen && <InputDetails input={input} list={list} others={others} {...props} />}
      {isList && <InputList inputs={input.fields ?? []} list={name} {...props} />}
    </li>
  )
}

function whyNot({ name, type, fields = [] }: Input, list: string | undefined, canHaveTable: boolean): string {
  if (type !== 'list') return `To insert this, place the cursor in something that repeats for each of ${list}, or in a row that can.`
  if (!canHaveTable) return 'A table can’t be inside another table or a text box.'
  return fields.some(({ type }) => type !== 'list') ? `Everything here already repeats for each of ${name}.` : `Add a field to ${name} first.`
}

function InputDetails({ input, others, list, ...props }: InputItemProps): ReactElement {
  const { editor, snapshot, setOpened } = props
  const id = useId()
  const [problem, setProblem] = useState<string>()
  const { name, type, required = false } = input
  const full = fullName(list, name)

  const setType = (next: InputType) => {
    const uses = usesAgainst(editor.state.doc, full, next)
    const [use] = uses
    if (use) {
      const way = typeof use.as === 'object' ? 'in a condition' : use.as === 'image' ? 'as an image' : 'in the text'
      return setProblem(`${use.name} is used ${way}, and that doesn’t work with this type. Remove it there first.`)
    }
    setProblem(undefined)
    const { fields: _fields, ...rest } = input
    const changed: Input = { ...rest, type: next, ...(next === 'list' && { fields: [{ name: 'name', type: 'text' }] }) }
    /** Amounts and dates that were written as text. */
    const read = (value: unknown) => {
      const reading = readTexts([String(value)], snapshot.settings.language, editor.print)
      return reading?.type === next ? { value: reading.values[0], format: reading.format } : undefined
    }
    editor.run(changeInput(list, name, changed, read))
  }
  const remove = () => {
    // Otherwise there would be holes in the text.
    const uses = countUses(editor.state.doc, full)
    if (uses > 0) return setProblem(`${name} is used ${uses === 1 ? 'once' : `${uses} times`} in the document. Remove it there first.`)
    editor.run(removeInput(list, name))
    setOpened(undefined)
  }
  return (
    <Details kind={type}>
      <TextField
        label="Name"
        value={name}
        autoFocus
        check={(draft) => nameProblem(tidyName(draft), others)}
        onCommit={(draft) => {
          const next = tidyName(draft)
          editor.run(changeInput(list, name, { ...input, name: next }))
          setOpened(fullName(list, next))
        }}
      />
      <Field label="Type" id={id} problem={problem}>
        <select id={id} className="pte-select" value={type} onChange={(event) => setType(event.currentTarget.value as InputType)}>
          {types.map(([value, label]) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
        </select>
      </Field>
      <Sample editor={editor} snapshot={snapshot} input={input} list={list} />
      <Check isOn={required} onChange={(required) => editor.run(changeInput(list, name, { ...input, required }))}>
        Required
      </Check>
      <Button icon="trash" className="pte-danger" onClick={remove}>
        Delete
      </Button>
    </Details>
  )
}

/** The value that the pages show for an input. Of a list, they show the first entry. */
function Sample({ editor, snapshot, input, list }: ToolProps & Pick<InputItemProps, 'input' | 'list'>): ReactElement {
  const { name, type } = input
  const value = sampleOf(snapshot.settings, fullName(list, name))
  const text = value === undefined || value === null ? '' : String(value)
  const set = (value: unknown) => editor.run(setSample(list, name, value))
  switch (type) {
    case 'text':
      return <TextField label="Sample" rows={1} value={text} onCommit={set} />
    case 'number':
      return (
        <TextField
          label="Sample"
          value={text}
          check={(draft) => (draft.trim() && !isValue('number', draft) ? 'Write a number like 1234.5.' : undefined)}
          onCommit={(draft) => set(draft.trim())}
        />
      )
    case 'date':
      return <SampleDate value={text} onChange={set} />
    case 'boolean':
      return (
        <Choice
          label="Sample"
          value={text}
          options={[['', 'None'], ['true', 'Yes'], ['false', 'No']]}
          onPick={(answer) => set(answer === '' ? '' : answer === 'true')}
        />
      )
    case 'image':
      return (
        <div className="pte-field">
          <span className="pte-field-name">Sample</span>
          <div className="pte-sample-image">
            {text && <img src={editor.files.addressOf(text)} alt={`Sample of ${name}`} />}
            <FileButton icon="image" accept="image/*" single onPick={([file]) => void editor.setSampleImage(list, name, file!)}>
              {text ? 'Choose another one…' : 'Choose an image…'}
            </FileButton>
            {text && <Button icon="trash" label="Remove the sample" onClick={() => set('')} />}
          </div>
        </div>
      )
    case 'list': {
      const count = entriesAt({ value }, 'value').length
      const entries = count === 0 ? 'no entries' : count === 1 ? 'one entry' : `${count} entries`
      return (
        <p className="pte-explanation">
          The sample data has {entries}.{count > 1 && ' The pages show the first one.'}
        </p>
      )
    }
  }
}

const day = /^\d{4}-\d\d-\d\d$/
const dayAndTime = /^\d{4}-\d\d-\d\dT\d\d:\d\d$/

/** Browsers have fields for a day, with or without a time. Everything else is written as it is in the data. */
function SampleDate({ value, onChange }: { value: string; onChange: (value: string) => void }): ReactElement {
  const [wantsTime, setWantsTime] = useState(false)
  const hasTime = value ? dayAndTime.test(value) : wantsTime
  const isKnown = value === '' || day.test(value) || hasTime
  const check = (draft: string) =>
    draft.trim() && !isValue('date', draft) ? 'Write a date like 2026-12-24 or 2026-12-24T18:30.' : undefined
  return (
    <>
      <TextField
        key={String(hasTime)}
        label="Sample"
        type={isKnown ? (hasTime ? 'datetime-local' : 'date') : 'text'}
        value={value}
        check={check}
        onCommit={(draft) => onChange(draft.trim())}
      />
      {isKnown && (
        <Check
          isOn={hasTime}
          onChange={(isOn) => {
            setWantsTime(isOn)
            if (value) onChange(isOn ? `${value}T12:00` : value.slice(0, 10))
          }}
        >
          With a time
        </Check>
      )}
    </>
  )
}
