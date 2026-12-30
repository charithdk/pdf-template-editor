import { useState, type ReactElement } from 'react'
import { currentList, makeList } from '../editor/new-inputs.js'
import { textWidth } from '../editor/objects.js'
import type { TableInfo } from '../editor/snapshot.js'
import * as tables from '../editor/tables.js'
import { removeTable } from '../editor/typing.js'
import { lengthUnit, percent, point } from '../editor/units.js'
import type { Align, Table, VerticalAlign } from '../types.js'
import { ColorButton } from './colors.js'
import type { IconName } from './icons.js'
import { Button, Check, Choice, Dropdown, Menu, MenuItem, Separator, useClose, ValueField } from './parts.js'
import { lineWidths, runner, usedColors, type ToolProps } from './tools.js'

interface TableToolProps extends ToolProps {
  table: TableInfo
}

const verticalAlignments: [VerticalAlign, label: string, IconName][] = [
  ['top', 'At the top of the cell', 'alignTop'],
  ['middle', 'In the middle', 'alignMiddle'],
  ['bottom', 'At the bottom', 'alignBottom'],
]

export function TableTools({ editor, snapshot, table }: TableToolProps): ReactElement {
  const run = runner(editor)
  const { isFromPdf } = table
  const vertical = verticalAlignments.find(([value]) => value === table.verticalAlign)
  return (
    <div className="pte-context" role="group" aria-label="Table">
      <Button icon="rowAbove" label="Add row above" onClick={run(tables.addRow('before'))} />
      <Button icon="rowBelow" label="Add row below" onClick={run(tables.addRow('after'))} />
      {!isFromPdf && (
        <>
          <Button icon="columnLeft" label="Add column before" onClick={run(tables.addColumn('before'))} />
          <Button icon="columnRight" label="Add column after" onClick={run(tables.addColumn('after'))} />
        </>
      )}
      <Dropdown isMenu icon="trash" label="Delete">
        <Menu label="Delete">
          <MenuItem onPick={run(tables.removeRows)}>Delete row</MenuItem>
          {!isFromPdf && <MenuItem onPick={run(tables.removeColumns)}>Delete column</MenuItem>}
          <MenuItem onPick={run(removeTable)}>Delete table</MenuItem>
        </Menu>
      </Dropdown>
      <Separator />
      {!isFromPdf && (
        <>
          <Button icon="merge" label="Merge cells" disabled={!table.canMerge} onClick={run(tables.mergeCells)} />
          <Button icon="split" label="Split cell" disabled={!table.canSplit} onClick={run(tables.splitCell)} />
          <Dropdown icon="all" label="Borders">
            <BorderForm editor={editor} snapshot={snapshot} table={table} />
          </Dropdown>
        </>
      )}
      <ColorButton
        icon="shading"
        label="Shading"
        value={table.background}
        none="No shading"
        used={usedColors(editor)}
        onPick={(background) => run(tables.setCells({ background }))()}
      />
      <Dropdown isMenu icon={vertical?.[2] ?? 'alignTop'} label="Position in the cell">
        <Menu label="Position in the cell">
          {verticalAlignments.map(([verticalAlign, label, icon]) => (
            <MenuItem
              key={verticalAlign}
              icon={icon}
              isOn={table.verticalAlign === verticalAlign}
              onPick={run(tables.setCells({ verticalAlign }))}
            >
              {label}
            </MenuItem>
          ))}
        </Menu>
      </Dropdown>
      {!isFromPdf && (
        <Dropdown text="Layout" title="Width, position and spacing of the table">
          <TableForm editor={editor} snapshot={snapshot} table={table} />
        </Dropdown>
      )}
      <Separator />
      <Button
        label="Heading row"
        isOn={table.hasHeading}
        title="The rows at the top are headings. They are repeated if the table goes on on the next page."
        disabled={!table.canToggleHeading}
        onClick={run(tables.toggleHeadingRow)}
      >
        <span className="pte-long">Heading row</span>
        <span className="pte-short">Heading</span>
      </Button>
      <Button
        icon="list"
        label="Make a list"
        title="Turns the rows into a list: only one stays, and repeats for each entry. The texts of all rows become its sample data."
        disabled={!table.canMakeList}
        onClick={() => {
          run(makeList(editor.print))()
          const list = currentList(editor.state)
          if (!list) return
          const count = list.count === 1 ? 'one' : list.count
          editor.notify(`This row now stands for each entry of ${list.name}. The sample data has ${count}.`)
        }}
      >
        <span className="pte-text">Make a list</span>
      </Button>
    </div>
  )
}

const borderChoices: [tables.BorderChoice | 'none', label: string][] = [
  ['all', 'All borders'],
  ['outside', 'Borders around the selected cells'],
  ['inside', 'Borders between the selected cells'],
  ['none', 'No borders'],
  ['top', 'Top border'],
  ['bottom', 'Bottom border'],
  ['left', 'Left border'],
  ['right', 'Right border'],
]

/** Borders of the selected cells. The line is chosen first, and then where it goes. */
function BorderForm({ editor, table }: TableToolProps): ReactElement {
  const close = useClose()
  const run = runner(editor)
  const [color, setColor] = useState(table.look.borderColor)
  const [width, setWidth] = useState(table.look.borderWidth)
  const apply = (choice: tables.BorderChoice | 'none') => {
    close()
    run(choice === 'none' ? tables.setBorders('all', { width: 0 }) : tables.setBorders(choice, { color, width }))()
  }
  return (
    <div className="pte-form">
      <div className="pte-line-choice">
        <ColorButton icon="edit" label="Line colour" value={color} used={usedColors(editor)} onPick={(color) => setColor(color!)} />
        <Choice
          label="Line width"
          value={String(width)}
          options={lineWidths}
          onPick={(width) => setWidth(Number(width))}
        />
      </div>
      <div className="pte-choices pte-border-choices" role="menu" aria-label="Borders">
        {borderChoices.map(([choice, label]) => (
          <Button key={choice} icon={choice} label={label} role="menuitem" onClick={() => apply(choice)} />
        ))}
      </div>
      <Button
        onClick={() => {
          close()
          run(tables.setBorders('all', null))()
        }}
      >
        Same as the rest of the table
      </Button>
    </div>
  )
}

const tableBorders: [NonNullable<Table['borders']>, label: string][] = [
  ['grid', 'Around every cell'],
  ['rows', 'Between the rows'],
  ['none', 'None'],
]

const tableAlignments: [Align, label: string][] = [
  ['start', 'At the start'],
  ['center', 'In the middle'],
  ['end', 'At the end'],
]

function TableForm({ editor, snapshot, table }: TableToolProps): ReactElement {
  const { look, pos, column } = table
  const unit = lengthUnit(snapshot.settings.page)
  const set = (change: Parameters<typeof tables.setTable>[0]) => editor.run(tables.setTable(change))
  const setPadding = (change: Partial<typeof look.cellPadding>) => set({ cellPadding: { ...look.cellPadding, ...change } })
  const room = textWidth(editor.state)
  const widths = tables.columnWidths(look, room)
  const [least, most] = tables.columnLimits(widths, column ?? 0, room)
  return (
    <div className="pte-form pte-columns">
      {column === undefined ? (
        <Button onClick={() => editor.run(tables.evenColumns)}>Make these columns equally wide</Button>
      ) : (
        <>
          <ValueField
            label="Width of the column"
            value={widths[column]}
            unit={unit}
            least={least}
            most={most}
            onCommit={(width) => editor.run(tables.setColumnWidth(pos, column, width, room))}
          />
          <Button className="pte-beside" onClick={() => editor.run(tables.evenColumns)}>
            Make all equally wide
          </Button>
        </>
      )}
      <ValueField label="Width of the table" value={look.width} unit={percent} least={0.05} most={1} onCommit={(width) => set({ width })} />
      <Choice
        label="Position"
        value={look.align}
        options={tableAlignments}
        disabled={look.width === 1}
        title={look.width === 1 ? 'Only for tables that are narrower than the text' : undefined}
        onPick={(align) => set({ align })}
      />
      <Choice label="Lines" value={look.borders} options={tableBorders} onPick={(borders) => set({ borders })} />
      <Choice
        label="Line width"
        value={String(look.borderWidth)}
        options={lineWidths}
        onPick={(width) => set({ borderWidth: Number(width) })}
      />
      <ValueField label="Space beside the text" value={look.cellPadding.x} unit={unit} most={100} onCommit={(x) => setPadding({ x })} />
      <ValueField label="Space above and below" value={look.cellPadding.y} unit={unit} most={100} onCommit={(y) => setPadding({ y })} />
      <ValueField label="Space after the table" value={look.spaceAfter} unit={point} most={1000} onCommit={(spaceAfter) => set({ spaceAfter })} />
      <div className="pte-field">
        <span className="pte-field-name">Line colour</span>
        <ColorButton
          icon="edit"
          label="Line colour"
          value={look.borderColor}
          used={usedColors(editor)}
          onPick={(borderColor) => set({ borderColor: borderColor! })}
        />
      </div>
      <Check
        isOn={look.headerColumns > 0 && !look.layout}
        title="It says what each row is about. Screen readers read it together with the other cells of the row."
        onChange={(isOn) => set({ headerColumns: isOn ? 1 : 0, layout: false })}
      >
        The first column is a heading
      </Check>
      <Check
        isOn={look.layout}
        title="Screen readers then read what is in it one after the other, as if there were no table."
        onChange={(layout) => set({ layout })}
      >
        It only puts things next to each other
      </Check>
    </div>
  )
}
