import { redo, undo } from 'prosemirror-history'
import { useId, useState, type ReactElement } from 'react'
import type { Editor } from '../editor/editor.js'
import * as format from '../editor/format.js'
import { isMac } from '../editor/keys.js'
import { changeObject } from '../editor/objects.js'
import * as paragraphs from '../editor/paragraphs.js'
import { BODY } from '../editor/places.js'
import { setAlign } from '../editor/tabs.js'
import { count, lengthUnit, lines, point } from '../editor/units.js'
import type { Align } from '../types.js'
import { ColorButton } from './colors.js'
import { DataTools } from './DataTools.js'
import { moveFocus } from './focus.js'
import { InsertTools } from './InsertTools.js'
import { ObjectTools } from './ObjectTools.js'
import {
  Button,
  Choice,
  Dropdown,
  Field,
  FileButton,
  Menu,
  MenuItem,
  Separator,
  useClose,
  ValueField,
  ValueInput,
} from './parts.js'
import { StoryMenus, StoryTools } from './StoryTools.js'
import { TableTools } from './TableTools.js'
import { ToolRow } from './ToolRow.js'
import { runner, usedColors, type ToolProps } from './tools.js'
import { ViewTools } from './ViewTools.js'

export function Toolbar({ editor, snapshot, onFind }: ToolProps & { onFind: () => void }): ReactElement {
  const run = runner(editor)
  const { table, object } = snapshot
  return (
    <div className="pte-toolbar">
      <ToolRow label="Formatting">
        <Button icon="undo" label="Undo" shortcut="Mod-z" disabled={!snapshot.canUndo} onClick={run(undo)} />
        <Button
          icon="redo"
          label="Redo"
          shortcut={isMac ? 'Shift-Mod-z' : 'Mod-y'}
          disabled={!snapshot.canRedo}
          onClick={run(redo)}
        />
        <Separator />
        <TextTools editor={editor} snapshot={snapshot} />
        <Separator />
        <ParagraphTools editor={editor} snapshot={snapshot} />
        <Separator />
        <Button icon="find" label="Find and replace" shortcut="Mod-f" onClick={onFind} />
      </ToolRow>
      <ToolRow label="Insert, data and view">
        {/* First, so that they stay where they are when other tools come and go in a header. */}
        <StoryMenus editor={editor} snapshot={snapshot} />
        <InsertTools editor={editor} snapshot={snapshot} />
        <DataTools editor={editor} snapshot={snapshot} />
        {table && !object?.isSelected && <TableTools editor={editor} snapshot={snapshot} table={table} />}
        {object && <ObjectTools editor={editor} snapshot={snapshot} object={object} />}
        <ViewTools editor={editor} snapshot={snapshot} />
      </ToolRow>
      {snapshot.toolsFor !== BODY && <StoryTools editor={editor} snapshot={snapshot} />}
    </div>
  )
}

// Text

const toggles: [format.Toggle, label: string, key: string, letter: ReactElement][] = [
  ['bold', 'Bold', 'Mod-b', <b>B</b>],
  ['italic', 'Italic', 'Mod-i', <i>I</i>],
  ['underline', 'Underline', 'Mod-u', <u>U</u>],
  ['strike', 'Strikethrough', 'Shift-Mod-x', <s>S</s>],
]

function TextTools({ editor, snapshot }: ToolProps): ReactElement {
  const run = runner(editor)
  const { look } = snapshot
  return (
    <>
      <StyleMenu editor={editor} snapshot={snapshot} />
      <FontMenu editor={editor} snapshot={snapshot} />
      <span className="pte-joined">
        <ValueInput
          className="pte-font-size"
          label="Font size"
          value={look.size}
          unit={point}
          least={1}
          most={1638}
          onCommit={(size) => editor.run(format.setLook({ size }))}
          onEnter={() => editor.focus()}
        />
        <Dropdown isMenu label="Font sizes" className="pte-narrow">
          <Menu label="Font size">
            {format.fontSizes.map((size) => (
              <MenuItem key={size} isOn={size === look.size} onPick={run(format.setLook({ size }))}>
                {size}
              </MenuItem>
            ))}
          </Menu>
        </Dropdown>
      </span>
      {toggles.map(([name, label, shortcut, letter]) => (
        <Button key={name} label={label} shortcut={shortcut} isOn={look[name] === true} onClick={run(format.toggle(name))}>
          {letter}
        </Button>
      ))}
      <Button
        icon="subscript"
        label="Subscript"
        shortcut="Mod-="
        isOn={look.position === 'subscript'}
        onClick={run(format.togglePosition('subscript'))}
      />
      <Button
        icon="superscript"
        label="Superscript"
        shortcut="Shift-Mod-="
        isOn={look.position === 'superscript'}
        onClick={run(format.togglePosition('superscript'))}
      />
      <ColorButton
        icon="color"
        label="Text colour"
        value={look.color}
        used={usedColors(editor)}
        onPick={(color) => run(format.setLook({ color: color! }))()}
      />
      <ColorButton
        icon="highlight"
        label="Highlight"
        value={look.highlight}
        none="No highlight"
        used={usedColors(editor)}
        onPick={(highlight) => run(format.setLook({ highlight }))()}
      />
      <LinkTool editor={editor} snapshot={snapshot} />
      <Button icon="clear" label="Clear formatting" shortcut="Mod-\" onClick={run(format.clearFormatting)} />
    </>
  )
}

function StyleMenu({ editor, snapshot }: ToolProps): ReactElement {
  const { settings, format: shared } = snapshot
  const styles = Object.entries(settings.styles)
  const { name = '' } = (shared.style !== undefined && settings.styles[shared.style]) || {}
  return (
    <Dropdown
      isMenu
      className="pte-style"
      text={<span className="pte-cut">{name}</span>}
      title="Paragraph style"
      aria-label={`Paragraph style: ${name || 'several'}`}
    >
      <Menu label="Paragraph style">
        {styles.map(([key, { name }]) => (
          <MenuItem key={key} isOn={key === shared.style} onPick={runner(editor)(paragraphs.setStyle(key))}>
            {name}
          </MenuItem>
        ))}
      </Menu>
    </Dropdown>
  )
}

function FontMenu({ editor, snapshot }: ToolProps): ReactElement {
  const { look, fonts } = snapshot
  const choose = (family: string) => {
    void editor.setFont(family)
    editor.focus()
  }
  return (
    <Dropdown className="pte-font" text={<span className="pte-cut">{look.font ?? ' '}</span>} title="Font" aria-label={`Font: ${look.font ?? 'several'}`}>
      <Menu label="Font">
        {fonts.map(({ family, twin }) => (
          <MenuItem key={family} isOn={family === look.font} hint={twin && `like ${twin}`} onPick={() => choose(family)}>
            {family}
          </MenuItem>
        ))}
      </Menu>
      <AddFont editor={editor} />
    </Dropdown>
  )
}

function AddFont({ editor }: { editor: Editor }): ReactElement {
  const close = useClose()
  return (
    <FileButton
      icon="plus"
      className="pte-below"
      accept=".ttf,.otf"
      onPick={(files) => {
        close()
        void editor.addFonts(files)
        editor.focus()
      }}
    >
      Add font files (TTF or OTF)…
    </FileButton>
  )
}

function LinkTool({ editor, snapshot }: ToolProps): ReactElement {
  const { question, look } = snapshot
  return (
    <Dropdown
      icon="link"
      label="Link"
      shortcut="Mod-k"
      className={look.link ? 'pte-on' : ''}
      request={question?.about === 'link' ? question : undefined}
    >
      <LinkForm editor={editor} />
    </Dropdown>
  )
}

function LinkForm({ editor }: { editor: Editor }): ReactElement {
  const id = useId()
  const close = useClose()
  const [{ address }] = useState(() => format.linkRange(editor.state))
  const [text, setText] = useState(address ?? '')
  const [problem, setProblem] = useState<string>()
  const set = (address: string | null) => {
    close()
    runner(editor)(format.setLink(address))()
  }
  const apply = () => {
    // Links from PDFs can also lead to another page.
    if (text === address) return close()
    const next = format.toAddress(text)
    if (next) set(next)
    else setProblem('Write an address like https://example.com or me@example.com.')
  }
  return (
    <div className="pte-form pte-wide">
      <Field label="Web or mail address" id={id} problem={problem}>
        <input
          id={id}
          className="pte-text-input"
          value={text}
          placeholder="https://example.com"
          aria-invalid={problem !== undefined}
          onChange={(event) => setText(event.currentTarget.value)}
          onKeyDown={(event) => {
            if (event.key !== 'Enter') return
            event.preventDefault()
            apply()
          }}
        />
      </Field>
      <div className="pte-form-buttons">
        <Button className="pte-primary" onClick={apply}>
          Apply
        </Button>
        {address && <Button onClick={() => set(null)}>Remove link</Button>}
      </div>
    </div>
  )
}

// Paragraphs

const alignments: [Align, label: string, key: string][] = [
  ['start', 'Align at the start', 'Mod-l'],
  ['center', 'Center', 'Mod-e'],
  ['end', 'Align at the end', 'Mod-r'],
  ['justify', 'Justify', 'Mod-j'],
]

const bullets = ['•', '◦', '▪', '–', '→']
const numberings: [label: string, example: string][] = [
  ['1.', '1.  2.  3.'],
  ['1)', '1)  2)  3)'],
  ['1.1.', '1.  1.1.  1.1.1.'],
  ['a.', 'a.  b.  c.'],
  ['a)', 'a)  b)  c)'],
  ['A.', 'A.  B.  C.'],
  ['i.', 'i.  ii.  iii.'],
  ['I.', 'I.  II.  III.'],
]

function ParagraphTools({ editor, snapshot }: ToolProps): ReactElement {
  const run = runner(editor)
  const { format: shared, object } = snapshot
  const { list } = shared
  // Objects with a line of their own are aligned like text.
  const isBlock = object?.isSelected && object.wrap === 'block'
  const align = isBlock ? object.look.align : shared.align
  const pick = (align: Align) => run(isBlock ? changeObject({ align }) : setAlign(align))
  return (
    <>
      <span className="pte-joined">
        <Button
          icon="bullets"
          label="Bulleted list"
          shortcut="Shift-Mod-8"
          isOn={list?.type === 'bullet'}
          onClick={run(paragraphs.toggleList('bullet'))}
        />
        <Dropdown isMenu label="Kinds of bullets" className="pte-narrow">
          <BulletMenu editor={editor} list={list} />
        </Dropdown>
      </span>
      <span className="pte-joined">
        <Button
          icon="numbers"
          label="Numbered list"
          shortcut="Shift-Mod-7"
          isOn={list?.type === 'number'}
          onClick={run(paragraphs.toggleList('number'))}
        />
        <Dropdown isMenu={list?.type !== 'number'} label="Kinds of numbers" className="pte-narrow">
          <NumberMenu editor={editor} list={list} />
        </Dropdown>
      </span>
      <Button icon="indentLess" label="Move out" shortcut="Mod-[" onClick={run(paragraphs.changeIndent(-1))} />
      <Button icon="indentMore" label="Move in" shortcut="Mod-]" onClick={run(paragraphs.changeIndent(1))} />
      <Separator />
      {alignments.map(([value, label, key]) => (
        <Button
          key={value}
          icon={value}
          label={label}
          shortcut={key}
          disabled={isBlock && value === 'justify'}
          isOn={align === value}
          onClick={pick(value)}
        />
      ))}
      <Dropdown icon="spacing" label="Spacing and indents">
        <SpacingForm editor={editor} snapshot={snapshot} />
      </Dropdown>
    </>
  )
}

interface ListMenuProps {
  editor: Editor
  list: paragraphs.SharedFormat['list']
}

function BulletMenu({ editor, list }: ListMenuProps): ReactElement {
  const run = runner(editor)
  const close = useClose()
  return (
    <div className="pte-choices" role="menu" aria-label="Bullets" onKeyDown={(event) => moveFocus(event, bullets.length)}>
      {bullets.map((label) => (
        <Button
          key={label}
          role="menuitemradio"
          aria-checked={list?.type === 'bullet' && list.label === label}
          onClick={() => {
            close()
            run(paragraphs.setListLabel('bullet', label))()
          }}
        >
          {label}
        </Button>
      ))}
    </div>
  )
}

function NumberMenu({ editor, list }: ListMenuProps): ReactElement {
  const run = runner(editor)
  const isNumbered = list?.type === 'number'
  return (
    <>
      <Menu label="Numbers">
        {numberings.map(([label, example]) => (
          <MenuItem
            key={label}
            isOn={isNumbered && list.label === label}
            onPick={run(paragraphs.setListLabel('number', label))}
          >
            {example}
          </MenuItem>
        ))}
        {isNumbered && (
          <>
            <MenuItem isOn={list.start === 1} onPick={run(paragraphs.setListStart(1))}>
              Start again at 1
            </MenuItem>
            <MenuItem isOn={list.start === 'continue'} onPick={run(paragraphs.setListStart('continue'))}>
              Go on from the list above
            </MenuItem>
          </>
        )}
      </Menu>
      {isNumbered && (
        <div className="pte-form">
          <ValueField
            label="Start at"
            value={typeof list.start === 'number' ? list.start : undefined}
            unit={count}
            most={99999}
            onCommit={(start) => editor.run(paragraphs.setListStart(Math.round(start)))}
          />
        </div>
      )}
    </>
  )
}

const lineSpacings = ['1', '1.08', '1.15', '1.5', '2', '2.5', '3']

function SpacingForm({ editor, snapshot }: ToolProps): ReactElement {
  const { format: shared, settings } = snapshot
  const { lineSpacing, spaceBefore, spaceAfter, indent } = shared
  const unit = lengthUnit(settings.page)
  const set = (format: Parameters<typeof paragraphs.setFormat>[0]) => editor.run(paragraphs.setFormat(format))
  const presets = lineSpacings.map((value) => [value, value === '1' ? 'Single' : value === '2' ? 'Double' : value] as const)
  return (
    <div className="pte-form pte-columns">
      <Choice
        label="Line spacing"
        value={lineSpacing === undefined ? undefined : String(lineSpacing)}
        options={presets}
        onPick={(value) => set({ lineSpacing: Number(value) })}
      />
      <ValueField label="Exactly, in lines" value={lineSpacing} unit={lines} least={0.5} most={10} onCommit={(lineSpacing) => set({ lineSpacing })} />
      <ValueField label="Space before" value={spaceBefore} unit={point} most={1000} onCommit={(spaceBefore) => set({ spaceBefore })} />
      <ValueField label="Space after" value={spaceAfter} unit={point} most={1000} onCommit={(spaceAfter) => set({ spaceAfter })} />
      <ValueField label="Indent at the start" value={indent?.start} unit={unit} most={1000} onCommit={(start) => set({ indent: { start } })} />
      <ValueField label="Indent at the end" value={indent?.end} unit={unit} most={1000} onCommit={(end) => set({ indent: { end } })} />
      <ValueField
        label="Indent of the first line"
        value={indent?.firstLine}
        unit={unit}
        least={-(indent?.start ?? 0)}
        most={1000}
        onCommit={(firstLine) => set({ indent: { firstLine } })}
      />
    </div>
  )
}
