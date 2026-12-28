import { useState, type CSSProperties, type ReactElement } from 'react'
import { setStyle, styleFormat } from '../editor/paragraphs.js'
import { addStyle, changeStyle, isRemovable, removeStyle, updateStyle } from '../editor/styles.js'
import { lengthUnit, lines, point } from '../editor/units.js'
import type { Align, Role, Style } from '../types.js'
import { ColorButton } from './colors.js'
import { Button, Check, Choice, Details, TextField, ValueField } from './parts.js'
import { runner, usedColors, type ToolProps } from './tools.js'

/** The looks for paragraphs. A click uses one, and its details change it everywhere. */
export function StylesPanel({ editor, snapshot }: ToolProps): ReactElement {
  const [opened, setOpened] = useState<string>()
  const { settings, format } = snapshot
  const { styles } = settings
  const add = () => {
    const names = Object.values(styles).map(({ name }) => name)
    let name = 'New style'
    for (let i = 2; names.includes(name); i++) name = `New style ${i}`
    editor.run(addStyle(name))
    setOpened(Object.keys(editor.getSnapshot().settings.styles).at(-1))
  }
  return (
    <>
      <p className="pte-explanation">Changing a style changes all paragraphs that have it.</p>
      <ul className="pte-styles">
        {Object.entries(styles).map(([key, style]) => (
          <li key={key}>
            <div className="pte-style-row">
              <Button
                className="pte-style-name"
                isOn={format.style === key}
                title="Use this style for the selected paragraphs"
                style={previewOf(style)}
                onClick={runner(editor)(setStyle(key))}
              >
                <span className="pte-cut">{style.name}</span>
              </Button>
              <Button
                icon="edit"
                label={`Change ${style.name}`}
                aria-expanded={opened === key}
                className={opened === key ? 'pte-on' : ''}
                onClick={() => setOpened(opened === key ? undefined : key)}
              />
            </div>
            {opened === key && (
              <StyleDetails
                editor={editor}
                snapshot={snapshot}
                styleKey={key}
                style={style}
                onRemove={() => {
                  setOpened(undefined)
                  editor.run(removeStyle(key))
                }}
              />
            )}
          </li>
        ))}
      </ul>
      <Button icon="plus" className="pte-add" onClick={add}>
        New style from the selected text
      </Button>
    </>
  )
}

function previewOf({ size, color, bold, italic, underline, strike }: Style): CSSProperties {
  // White text on dark tables is hard to read here.
  const [red = 0, green = 0, blue = 0] = (color.match(/[\da-f]{2}/gi) ?? []).map((part) => parseInt(part, 16))
  const isPale = red * 0.3 + green * 0.6 + blue * 0.1 > 190
  return {
    fontSize: Math.max(12, Math.min(20, size * 1.1)),
    color: isPale ? undefined : color,
    fontWeight: bold ? 600 : undefined,
    fontStyle: italic ? 'italic' : undefined,
    textDecoration: [underline && 'underline', strike && 'line-through'].filter(Boolean).join(' ') || undefined,
  }
}

const roles: [Role, label: string][] = [
  ['paragraph', 'Text'],
  ...([1, 2, 3, 4, 5, 6] as const).map((level): [Role, string] => [`heading${level}`, `Heading, level ${level}`]),
]

const alignments: [Align, label: string][] = [
  ['start', 'At the start'],
  ['center', 'Centered'],
  ['end', 'At the end'],
  ['justify', 'Justified'],
]

const looks: [name: 'bold' | 'italic' | 'underline' | 'strike', label: string, letter: ReactElement][] = [
  ['bold', 'Bold', <b>B</b>],
  ['italic', 'Italic', <i>I</i>],
  ['underline', 'Underline', <u>U</u>],
  ['strike', 'Strikethrough', <s>S</s>],
]

interface StyleDetailsProps extends ToolProps {
  styleKey: string
  style: Style
  onRemove: () => void
}

function StyleDetails({ editor, snapshot, styleKey, style, onRemove }: StyleDetailsProps): ReactElement {
  const { settings, fonts, format } = snapshot
  const { align, lineSpacing, spaceBefore, spaceAfter, indent } = styleFormat(style)
  const unit = lengthUnit(settings.page)
  const change = (next: Partial<Style>) => editor.run(changeStyle(styleKey, next))
  const others = Object.entries(settings.styles).flatMap(([key, { name }]) => (key === styleKey ? [] : name))
  const families = fonts.map(({ family, twin }) => [family, twin ? `${family} (like ${twin})` : family] as const)
  return (
    <Details>
      <TextField
        label="Name"
        value={style.name}
        check={(name) =>
          !name.trim() ? 'A style needs a name.' : others.includes(name.trim()) ? 'There is already a style with this name.' : undefined
        }
        onCommit={(name) => change({ name: name.trim() })}
      />
      <Choice
        label="What it is"
        title="Headings become the outline of the PDF, and screen readers can jump between them."
        value={style.role ?? 'paragraph'}
        options={roles}
        onPick={(role) => change({ role })}
      />
      <Choice label="Font" value={style.font} options={families} onPick={(font) => change({ font })} />
      <div className="pte-row">
        <ValueField label="Size" value={style.size} unit={point} least={1} most={1638} onCommit={(size) => change({ size })} />
        <div className="pte-buttons">
          {looks.map(([name, label, letter]) => (
            <Button key={name} label={label} isOn={style[name] === true} onClick={() => change({ [name]: !style[name] })}>
              {letter}
            </Button>
          ))}
          <ColorButton
            icon="color"
            label="Text colour"
            value={style.color}
            used={usedColors(editor)}
            onPick={(color) => change({ color: color! })}
          />
        </div>
      </div>
      <div className="pte-columns">
        <Choice label="Alignment" value={align} options={alignments} onPick={(align) => change({ align })} />
        <ValueField label="Line spacing" value={lineSpacing} unit={lines} least={0.5} most={10} onCommit={(lineSpacing) => change({ lineSpacing })} />
        <ValueField label="Space before" value={spaceBefore} unit={point} most={1000} onCommit={(spaceBefore) => change({ spaceBefore })} />
        <ValueField label="Space after" value={spaceAfter} unit={point} most={1000} onCommit={(spaceAfter) => change({ spaceAfter })} />
        <ValueField
          label="Indent"
          value={indent.start}
          unit={unit}
          most={1000}
          onCommit={(start) => change({ indent: { ...indent, start } })}
        />
        <ValueField
          label="First line"
          value={indent.firstLine}
          unit={unit}
          least={-indent.start}
          most={1000}
          onCommit={(firstLine) => change({ indent: { ...indent, firstLine } })}
        />
      </div>
      <Check
        isOn={style.keepWithNext ?? false}
        title="Useful for headings, so that they don’t stand alone at the bottom of a page"
        onChange={(keepWithNext) => change({ keepWithNext })}
      >
        Same page as the next paragraph
      </Check>
      {format.style === styleKey && (
        <Button onClick={runner(editor)(updateStyle)}>Make it look like the selected text</Button>
      )}
      {isRemovable(styleKey) && (
        <Button icon="trash" className="pte-danger" onClick={onRemove}>
          Delete
        </Button>
      )}
    </Details>
  )
}
