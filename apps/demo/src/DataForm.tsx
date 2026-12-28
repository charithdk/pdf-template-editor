import type { ChangeEvent } from 'react'
import type { Input, Problem } from 'pdf-template-editor/generate'
import type { Data } from './files.js'

interface DataFormProps {
  inputs: Input[]
  data: Data
  /** The template's own example of the data. If a date in it has a time, people can enter one. */
  sample: Data
  problems: Problem[]
  /** Where this data is, such as `items[2].` for an entry of a list. */
  path?: string
  onChange: (data: Data) => void
}

/** A form with a field for everything that a template needs. */
export function DataForm({ inputs, data, sample, problems, path = '', onChange }: DataFormProps) {
  return (
    <div className="form">
      {inputs.map((input) => {
        const id = path + input.name
        const [value, example] = [data, sample].map((values) => valueAt(values, input.name))
        const problem = problems.find((problem) => problem.path === id)
        const explanation = problem && `${id}-problem`
        const change = (next: unknown) => onChange(withValue(data, input.name, next))
        const label = labelOf(input)
        const title = input.required ? `${label} *` : label
        if (input.type !== 'list') {
          return (
            <div className={`field ${input.type}`} key={input.name}>
              <label htmlFor={id}>{title}</label>
              <ValueField input={input} id={id} value={value} example={example} explanation={explanation} onChange={change} />
              {problem && (
                <p className="problem" id={explanation}>
                  {problem.message}
                </p>
              )}
            </div>
          )
        }
        const [entries, examples] = [value, example].map((list) => (Array.isArray(list) ? (list as Data[]) : []))
        return (
          <fieldset key={input.name}>
            <legend>{title}</legend>
            {problem && <p className="problem">{problem.message}</p>}
            {entries!.map((entry, i) => (
              <div className="entry" key={i}>
                <DataForm
                  inputs={input.fields ?? []}
                  data={entry}
                  sample={examples![0] ?? {}}
                  problems={problems}
                  path={`${id}[${i}].`}
                  onChange={(next) => change(entries!.map((old, j) => (j === i ? next : old)))}
                />
                <button
                  aria-label={`Remove entry ${i + 1} of ${label}`}
                  title="Remove this entry"
                  onClick={() => change(entries!.filter((_, j) => j !== i))}
                >
                  ×
                </button>
              </div>
            ))}
            <button aria-label={`Add an entry to ${label}`} onClick={() => change([...entries!, {}])}>
              Add an entry
            </button>
          </fieldset>
        )
      })}
    </div>
  )
}

interface ValueFieldProps {
  input: Input
  id: string
  value: unknown
  example: unknown
  /** The element that says what is wrong with the value. */
  explanation?: string
  onChange: (value: unknown) => void
}

const decisions: Record<string, boolean | undefined> = { '': undefined, true: true, false: false }

/** The field for one value, depending on its type. */
function ValueField({ input, id, value, example, explanation, onChange }: ValueFieldProps) {
  const text = value === undefined || value === null ? '' : String(value)
  const field = {
    id,
    value: text,
    'aria-required': input.required,
    'aria-invalid': explanation !== undefined,
    'aria-describedby': explanation,
    onChange: (event: { currentTarget: { value: string } }) => onChange(event.currentTarget.value),
  }
  switch (input.type) {
    case 'number':
      return <input inputMode="decimal" {...field} />
    case 'date':
      return <input type={`${text}${example}`.includes('T') ? 'datetime-local' : 'date'} {...field} />
    case 'boolean':
      return (
        <select {...field} onChange={(event) => onChange(decisions[event.currentTarget.value])}>
          <option value="" />
          <option value="true">Yes</option>
          <option value="false">No</option>
        </select>
      )
    case 'image':
      return <ImageField id={id} value={text} onChange={onChange} />
    default:
      return <textarea dir="auto" rows={text.split('\n').length} {...field} />
  }
}

/** An image is text in the data: the content of the file, or the name of an image that is in the template. */
function ImageField({ id, value, onChange }: { id: string; value: string; onChange: (value?: string) => void }) {
  const choose = (event: ChangeEvent<HTMLInputElement>) => {
    const reader = new FileReader()
    reader.onload = () => onChange(reader.result as string)
    const file = event.currentTarget.files?.[0]
    // Otherwise, choosing the same file again later would do nothing.
    event.currentTarget.value = ''
    if (file) reader.readAsDataURL(file)
  }
  return (
    <div className="chooser">
      {value.startsWith('data:') ? <img src={value} alt="" /> : value && <span>{value}</span>}
      <label className="button">
        Choose an image
        <input id={id} type="file" accept="image/png,image/jpeg,image/svg+xml" onChange={choose} />
      </label>
      {value && (
        <button aria-label="Remove the image" title="Remove the image" onClick={() => onChange()}>
          ×
        </button>
      )}
    </div>
  )
}

/** `customer.name` becomes `Customer name`. */
function labelOf({ name }: Input): string {
  const words = name.replace(/[._-]+/g, ' ')
  return words.charAt(0).toUpperCase() + words.slice(1)
}

const isData = (value: unknown): value is Data => typeof value === 'object' && value !== null && !Array.isArray(value)

/** Dots in names lead into groups: `customer.name` is `{ customer: { name: … } }`. */
function valueAt(data: unknown, name: string): unknown {
  // Every object in JavaScript also has things that nobody put there, such as `constructor`.
  const next = (value: unknown, part: string) => (isData(value) && Object.hasOwn(value, part) ? value[part] : undefined)
  return name.split('.').reduce<unknown>(next, data)
}

function withValue(data: unknown, name: string, value: unknown): Data {
  const [part, ...rest] = name.split('.') as [string, ...string[]]
  const old = isData(data) ? data : {}
  return { ...old, [part]: rest.length > 0 ? withValue(old[part], rest.join('.'), value) : value }
}
