import { useMemo, useState, type ReactElement } from 'react'
import { currencyOf, knownCurrencies, plainFormats, usualFormats } from '../editor/formats.js'
import { isValue } from '../editor/inputs.js'
import { changeNumber, commonMarks, marksOf, minusOf, type Minus, type NumberChange } from '../editor/number-parts.js'
import { isSame } from '../editor/schema.js'
import { setFormat, type VariableInfo } from '../editor/variables.js'
import type { BooleanFormat, DateFormat, Format, NumberFormat } from '../types.js'
import { Button, Check, Choice, Menu, MenuItem, TextField } from './parts.js'
import { runner, type ToolProps } from './tools.js'

/** What is shown if the sample data has no value. */
const examples: Record<Format['type'], unknown> = { number: 1234.5, date: '2026-12-24', boolean: true }

/** What the usual formats for numbers are, in their order. */
const numberNames = ['Money', 'Money without decimals', 'Two decimals', 'Whole number', 'Percentage']

const currencyNames = new Intl.DisplayNames(['en'], { type: 'currency' })
const currencies = knownCurrencies.map((currency) => [currency, `${currency} – ${currencyNames.of(currency)}`] as const)

/** Chooses how the selected numbers, dates or yes/no values are written. */
export function FormatForm({ editor, snapshot, variable }: ToolProps & { variable: VariableInfo }): ReactElement {
  const run = runner(editor)
  const { language } = snapshot.settings
  const { type } = variable
  const plain = plainFormats[type]
  const format = isSame(variable.format, plain) ? null : variable.format
  const value = isValue(type, variable.value) ? variable.value : examples[type]
  const [currency, setCurrency] = useState(() => currencyIn(format, language))
  const usual = useMemo(() => usualFormats(type, language, currency), [type, language, currency])
  const isUsual = !format || usual.some((other) => isSame(other, format))
  const [isOpen, setOpen] = useState(!isUsual)
  const textFor = (format: Format) => {
    if (format.type === 'boolean') return `${format.yes || 'nothing'} or ${format.no || 'nothing'}`
    return editor.print(value, format).text ?? ''
  }
  const set = (format: Format) => editor.run(setFormat(format))
  const chooseCurrency = (next: string) => {
    setCurrency(next)
    // An amount of money gets the new currency at once.
    const current = format ? usual.findIndex((other) => isSame(other, format)) : -1
    if (current === 0 || current === 1) set(usualFormats(type, language, next)[current]!)
  }
  return (
    <>
      <Menu label="Format">
        {usual.map((other, i) => (
          <MenuItem
            key={i}
            isOn={isSame(other, format)}
            hint={type === 'number' ? numberNames[i] : undefined}
            onPick={run(setFormat(other))}
          >
            {textFor(other)}
          </MenuItem>
        ))}
        <MenuItem isOn={format === null} hint={type === 'boolean' ? undefined : 'As in the data'} onPick={run(setFormat(null))}>
          {textFor(plain)}
        </MenuItem>
      </Menu>
      <div className="pte-form pte-wide pte-below">
        {type === 'number' && <Choice label="Currency" value={currency} options={currencies} onPick={chooseCurrency} />}
        <Button icon={isOpen ? 'previous' : 'next'} className="pte-more" aria-expanded={isOpen} onClick={() => setOpen(!isOpen)}>
          Your own format
        </Button>
        {isOpen && (
          <p className="pte-now">
            Now: <strong>{textFor(format ?? plain)}</strong>
          </p>
        )}
        {isOpen && type === 'number' && <NumberForm editor={editor} format={numberOr(format)} onChange={set} />}
        {isOpen && type === 'date' && <DateForm editor={editor} value={value} format={dateOr(format)} onChange={set} />}
        {isOpen && type === 'boolean' && <BooleanForm format={booleanOr(format)} onChange={set} />}
      </div>
    </>
  )
}

type Current = Format | null | undefined
const numberOr = (format: Current) => (format?.type === 'number' ? format : (plainFormats.number as NumberFormat))
const dateOr = (format: Current) => (format?.type === 'date' ? format : (plainFormats.date as DateFormat))
const booleanOr = (format: Current) => (format?.type === 'boolean' ? format : (plainFormats.boolean as BooleanFormat))

/** The currency that a format is for, or the usual one of the language. */
function currencyIn(format: Current, language: string): string {
  const isFor = (currency: string) => usualFormats('number', language, currency).slice(0, 2).some((other) => isSame(other, format))
  return (format?.type === 'number' && knownCurrencies.find(isFor)) || currencyOf(language)
}

interface FormProps<T extends Format> {
  format: T
  onChange: (format: T) => void
}

const decimals = [['', 'As in the data'], ...['0', '1', '2', '3', '4', '5', '6'].map((count) => [count, count])] as [string, string][]
const minuses: Minus[] = ['first', 'before', 'after', 'brackets']

function NumberForm({ editor, format, onChange }: FormProps<NumberFormat> & Pick<ToolProps, 'editor'>): ReactElement {
  const change = (change: NumberChange) => onChange(changeNumber(format, change))
  const print = (value: number, format: NumberFormat) => editor.print(value, format).text ?? ''
  const marks = marksOf(format)
  const isKnown = commonMarks.some((other) => isSame(other, marks))
  const allMarks = isKnown ? commonMarks : [marks, ...commonMarks]
  const minus = minusOf(format)
  const negatives = minuses.map((minus) => [minus, print(-5, changeNumber(format, { minus }))] as const)
  // Without a currency, some of them are the same.
  const different = negatives.filter(([minus], i) => negatives.findIndex(([, text]) => text === negatives[i]![1]) === i || minus === minusOf(format))
  // A line never ends between the number and what belongs to it.
  const tidy = (text: string) => text.replaceAll(' ', '\u00A0')
  return (
    <div className="pte-form pte-columns">
      <TextField label="In front" value={format.prefix ?? ''} onCommit={(prefix) => change({ prefix: tidy(prefix) })} />
      <TextField label="Behind" value={format.suffix ?? ''} onCommit={(suffix) => change({ suffix: tidy(suffix) })} />
      <Choice
        label="Decimals"
        value={String(format.decimals ?? '')}
        options={decimals}
        onPick={(count) => change({ decimals: count === '' ? undefined : Number(count) })}
      />
      <Choice
        label="Digits"
        value={String(allMarks.findIndex((other) => isSame(other, marks)))}
        options={allMarks.map((marks, i) => [String(i), print(1234567.89, { type: 'number', zeroDigit: format.zeroDigit, ...marks })])}
        onPick={(i) => change({ decimalMark: undefined, groupMark: undefined, grouping: undefined, ...allMarks[Number(i)] })}
      />
      <Choice label="Below zero" value={minus} options={different} onPick={(minus) => change({ minus })} />
      {Boolean(format.decimals) && (
        <Check isOn={format.dropZeros ?? false} onChange={(dropZeros) => change({ dropZeros })}>
          No zeros at the end
        </Check>
      )}
      <Check isOn={format.shift === 2} onChange={(isOn) => change({ shift: isOn ? 2 : 0 })}>
        The data has 0.19 for 19%
      </Check>
    </div>
  )
}

function DateForm({ editor, value, format, onChange }: FormProps<DateFormat> & { value: unknown } & Pick<ToolProps, 'editor'>): ReactElement {
  return (
    <div className="pte-form">
      <TextField
        label="Pattern"
        value={format.pattern}
        check={(pattern) => editor.print(value, { ...format, pattern }).problem}
        onCommit={(pattern) => onChange({ ...format, pattern })}
      />
      <p className="pte-explanation">
        d, M and y are the day, the month and the year, and H and mm the time: dd.MM.yyyy or d MMMM yyyy. The more letters, the
        longer it gets. Write words in 'single quotes'.
      </p>
    </div>
  )
}

function BooleanForm({ format, onChange }: FormProps<BooleanFormat>): ReactElement {
  return (
    <div className="pte-form pte-columns">
      <TextField label="For yes" value={format.yes} onCommit={(yes) => onChange({ ...format, yes })} />
      <TextField label="For no" value={format.no} onCommit={(no) => onChange({ ...format, no })} />
    </div>
  )
}
