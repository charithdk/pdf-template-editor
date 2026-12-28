import type { ReactElement } from 'react'
import { describeCondition } from '../editor/conditions.js'
import * as fields from '../editor/fields.js'
import { listsAround, namesForText, tidyName, usableInputs } from '../editor/inputs.js'
import { usualFormat } from '../editor/insert.js'
import type { FieldInfo } from '../editor/snapshot.js'
import { conditionOf, wordsToText } from '../editor/words.js'
import type { Condition, FieldKind, InputType, Words } from '../types.js'
import { Button, Check, Choice, Dropdown, TextField } from './parts.js'
import type { ToolProps } from './tools.js'
import { WordsField } from './WordsField.js'

interface FieldToolProps extends ToolProps {
  field: FieldInfo
}

/** What the settings are called, depending on the kind of field. */
export const fieldTexts: Record<FieldKind, { label: string; required: string }> = {
  text: { label: 'What people fill in', required: 'Has to be filled in' },
  checkbox: { label: 'What the box means', required: 'Has to be ticked' },
  radio: { label: 'The question', required: 'One of them has to be chosen' },
  dropdown: { label: 'What people choose', required: 'Has to be filled in' },
  signature: { label: 'What people sign, or who signs', required: 'Has to be signed' },
}

/** The settings of the selected field. */
export function FieldTools({ editor, snapshot, field }: FieldToolProps): ReactElement {
  const { question } = snapshot
  const { look, around } = field
  const hasOption = look.kind !== 'radio' || !fields.isNumbered(look.option ?? around.option ?? '')
  const isComplete = (look.label ?? around.label) !== null && hasOption
  return (
    <Dropdown
      icon="field"
      label="Settings of the field"
      text={<span className="pte-text">Settings</span>}
      className={isComplete ? '' : 'pte-missing'}
      title={isComplete ? undefined : `Nothing says yet what ${hasOption ? 'the field is for' : 'the button stands for'}. People who can’t see it need that.`}
      request={question?.about === 'field' ? question : undefined}
    >
      <FieldForm editor={editor} snapshot={snapshot} field={field} />
    </Dropdown>
  )
}

function FieldForm({ editor, snapshot, field }: FieldToolProps): ReactElement {
  const { look, around, count } = field
  const { kind, name, label, required, readOnly } = look
  const { inputs } = snapshot.settings
  const usable = namesForText(inputs, listsAround(editor.state.selection.$from, inputs))
  const set = (change: fields.FieldChange) => editor.run(fields.changeField(change))
  const words = { editor, names: usable }
  return (
    <div className="pte-form pte-wide">
      {kind === 'radio' && <OptionField editor={editor} field={field} />}
      <WordsField
        {...words}
        autoFocus={kind !== 'radio' && kind !== 'dropdown'}
        label={fieldTexts[kind].label}
        placeholder={wordsToText(around.label)}
        value={label}
        onCommit={(label) => editor.run(fields.setLabel(label))}
      />
      <LabelHint field={field} />
      {kind === 'dropdown' && <OptionsField editor={editor} field={field} />}
      {(kind === 'text' || (kind === 'dropdown' && look.editable)) && (
        <WordsField
          {...words}
          label="What’s already in it"
          {...(look.multiline && { rows: 3 })}
          value={look.value}
          check={(value) => lengthProblem(value, look.maxLength)}
          onCommit={(value) => set({ value })}
        />
      )}
      {kind === 'dropdown' && !look.editable && <FirstChoice {...words} field={field} />}
      {(kind === 'checkbox' || kind === 'radio') && <FirstState editor={editor} snapshot={snapshot} field={field} />}
      {(kind === 'text' || kind === 'dropdown') && (
        <div className="pte-columns">
          <Choice
            label="Alignment"
            value={look.textAlign ?? 'start'}
            options={alignments}
            onPick={(textAlign) => set({ textAlign })}
          />
          {kind === 'text' && (
            <TextField
              label="Characters at most"
              placeholder="No limit"
              value={look.maxLength ? String(look.maxLength) : ''}
              check={(text) => {
                if (!/^\s*([1-9]\d{0,5})?\s*$/.test(text)) return 'Write a number, or nothing.'
                return text.trim() ? lengthProblem(look.value, Number(text)) : undefined
              }}
              // The same as in a template without this setting.
              onCommit={(text) => set({ maxLength: text.trim() ? Number(text) : undefined })}
            />
          )}
        </div>
      )}
      {kind === 'text' && (
        <Check isOn={look.multiline ?? false} onChange={(multiline) => set({ multiline })}>
          Can have several lines
        </Check>
      )}
      <Check isOn={required ?? false} onChange={(required) => set({ required })}>
        {fieldTexts[kind].required}
      </Check>
      {kind !== 'signature' && (
        <Check isOn={readOnly ?? false} onChange={(readOnly) => set({ readOnly })}>
          Nobody can change it in the PDF
        </Check>
      )}
      <TextField
        label="Name, for programs that read the filled in form"
        value={name}
        check={(name) => fields.fieldNameProblem(editor.state, tidyName(name))}
        onCommit={(name) => editor.run(fields.setName(tidyName(name)))}
      />
      {(count > 1 || kind === 'radio') && <Places editor={editor} kind={kind} count={count} />}
    </div>
  )
}

const alignments = [
  ['start', 'At the start'],
  ['center', 'In the middle'],
  ['end', 'At the end'],
] as const

function lengthProblem(value: Words | null | undefined, maxLength: number | null | undefined): string | undefined {
  const isLonger = typeof value === 'string' && maxLength && [...value].length > maxLength
  return isLonger ? `“${value}” has more than ${maxLength} characters.` : undefined
}

/** Says where the text for screen readers comes from. */
function LabelHint({ field: { look, around } }: { field: FieldInfo }): ReactElement | null {
  if (look.label !== null) return null
  return around.label === null ? (
    <p className="pte-problem">People who can’t see the form need this. No text next to it says it.</p>
  ) : (
    <p className="pte-explanation">That’s the text next to it, for screen readers.</p>
  )
}

/** What a radio button stands for. */
function OptionField({ editor, field: { look, around } }: { editor: ToolProps['editor']; field: FieldInfo }): ReactElement {
  const isOwn = look.option !== null && !fields.isNumbered(look.option!)
  return (
    <TextField
      autoFocus
      label="The answer that this button stands for"
      placeholder={around.option ?? ''}
      value={isOwn ? look.option! : ''}
      check={(option) => fields.optionProblem(editor.state, option.trim())}
      onCommit={(option) => editor.run(fields.setOption(option.trim() || null))}
    />
  )
}

/** What people can choose from. */
function OptionsField({ editor, field: { look } }: { editor: ToolProps['editor']; field: FieldInfo }): ReactElement {
  const options = look.options ?? []
  const text = fields.optionsToText(options)
  const isNew = text === fields.optionsToText(fields.newFields.dropdown.attrs.options!)
  const editable = look.editable ?? false
  return (
    <>
      <TextField
        autoFocus
        isList
        rows={4}
        label="The options, one in each line"
        placeholder={isNew ? text : ''}
        value={isNew ? '' : text}
        check={(text) => (text.trim() ? undefined : 'A dropdown needs at least one option.')}
        onCommit={(text) => editor.run(fields.setOptions(fields.textToOptions(text, options), editable))}
      />
      <p className="pte-explanation">If programs get something else than people see, write both: Ireland = IE.</p>
      <Check isOn={editable} onChange={(editable) => editor.run(fields.setOptions([...options], editable))}>
        People can also write something else
      </Check>
    </>
  )
}

interface FirstChoiceProps {
  editor: ToolProps['editor']
  names: string[]
  field: FieldInfo
}

/** What a dropdown starts with: nothing, an option, or what an input has. */
function FirstChoice({ editor, names, field: { look } }: FirstChoiceProps): ReactElement {
  const options = (look.options ?? []).map((choice) => (typeof choice === 'string' ? { text: choice, value: choice } : choice))
  const current = wordsToText(look.value)
  const chosen = options.find(({ text, value }) => [text, value].some((option) => option.trim() === current.trim()))
  const pick = (picked: string) => {
    const name = names.find((name) => picked === `{${name}}`)
    if (name === undefined) return editor.run(fields.changeField({ value: picked || null }))
    const type = usableTypes(editor).get(name) ?? 'text'
    editor.run(fields.fillFrom(name, type, usualFormat(editor.state, name)))
  }
  const fromData = [...new Set([...(current && !chosen ? [current] : []), ...names.map((name) => `{${name}}`)])]
  return (
    <Choice
      label="Chosen at first"
      value={chosen?.value ?? current}
      options={[
        ['', 'Nothing'],
        ...options.map(({ text, value }) => [value, text] as const),
        ...fromData.map((name) => [name, `From the data: ${name}`] as const),
      ]}
      onPick={pick}
    />
  )
}

function usableTypes({ state }: ToolProps['editor']): Map<string, InputType> {
  const { inputs } = state.doc.attrs.settings
  const lists = listsAround(state.selection.$from, inputs)
  return new Map(usableInputs(inputs, lists).map(({ name, type }) => [name, type]))
}

/** Whether a box is ticked or a radio button is on before anybody has filled in the form. */
function FirstState({ editor, snapshot, field: { look } }: FieldToolProps): ReactElement | null {
  const { inputs } = snapshot.settings
  const field = fields.currentField(editor.state)
  if (!field) return null
  const current = conditionOf(look.checked ?? undefined)
  const conditions = new Map<string, { when: Condition; pick: () => void }>()
  const add = (when: Condition, pick = () => editor.run(fields.changeField({ checked: when }))) => {
    const key = `If ${describeCondition(when, inputs)}`
    if (!conditions.has(key)) conditions.set(key, { when, pick })
  }
  for (const [name, type] of usableTypes(editor)) {
    const when = fields.conditionFrom(editor.state, field, name, type)
    if (!when) continue
    // If an input has the answer, it decides about all buttons.
    if (type !== 'boolean') add(when, () => editor.run(fields.fillFrom(name, type, null)))
    else for (const is of ['yes', 'no'] as const) add({ all: [{ input: name, is }] })
  }
  if (current) add(current)
  return (
    <Choice
      label={look.kind === 'radio' ? 'Is it on at first?' : 'Is it ticked at first?'}
      value={current ? `If ${describeCondition(current, inputs)}` : look.checked ? 'yes' : 'no'}
      options={[['no', 'No'], ['yes', 'Yes'], ...[...conditions.keys()].map((key) => [key, key] as const)]}
      onPick={(picked) => {
        const condition = conditions.get(picked)
        if (condition) condition.pick()
        else editor.run(fields.changeField({ checked: picked === 'yes' }))
      }}
    />
  )
}

/** Says what the same name means for a field, and lets it have one of its own. */
function Places({ editor, kind, count }: { editor: ToolProps['editor']; kind: FieldKind; count: number }): ReactElement {
  const isRadio = kind === 'radio'
  const others = count === 1 ? 'So far, this is the only one.' : `There are ${count}.`
  return (
    <>
      <p className="pte-explanation">
        {isRadio
          ? `Buttons with this name belong together. Only one of them can be on. ${others}`
          : `The field is in ${count} places. What people fill in at one of them is in all of them.`}
      </p>
      {count > 1 && (
        <Button className="pte-more" onClick={() => editor.run(fields.separateField)}>
          {isRadio ? 'Take this one out of the group' : 'Make this place a field of its own'}
        </Button>
      )}
    </>
  )
}
