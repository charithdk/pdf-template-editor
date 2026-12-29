import { useState, type ReactElement } from 'react'
import { barcodeKinds } from '../editor/barcodes.js'
import { newFields, type NewField } from '../editor/fields.js'
import { insertTable } from '../editor/insert.js'
import { shapeNames } from '../editor/names.js'
import type { NewObject } from '../editor/objects.js'
import { insertObject } from '../editor/placing.js'
import { insertPageBreak } from '../editor/typing.js'
import type { BarcodeKind, ShapeKind } from '../types.js'
import { moveFocus } from './focus.js'
import type { IconName } from './icons.js'
import { Button, Dropdown, FileButton, Menu, MenuItem, useClose } from './parts.js'
import { PdfTools } from './PdfTools.js'
import { runner, type ToolProps } from './tools.js'

const shapes = Object.entries(shapeNames) as [ShapeKind, label: string][]

const fieldIcons: Record<NewField, IconName> = {
  line: 'field',
  lines: 'fieldWithLines',
  checkbox: 'boolean',
  radio: 'radio',
  dropdown: 'dropdown',
  signature: 'signature',
}

export function InsertTools({ editor, snapshot }: ToolProps): ReactElement {
  const run = runner(editor)
  const { canInsert, pdf } = snapshot
  return (
    <>
      <div className="pte-insert">
        <Dropdown
          icon="table"
          label="Insert a table"
          text={<span className="pte-text pte-known">Table</span>}
          disabled={!canInsert.table}
        >
          <TablePicker onPick={(rows, columns) => run(insertTable(rows, columns))()} />
        </Dropdown>
        <FileButton
          icon="image"
          label="Insert an image"
          accept="image/*"
          onPick={(files) => {
            void editor.insertImages(files)
            editor.focus()
          }}
        >
          <span className="pte-text pte-known">Image</span>
        </FileButton>
        <Dropdown
          isMenu
          icon="barcode"
          label="Insert a QR code or barcode"
          text={<span className="pte-text pte-clear">Barcode</span>}
        >
          <Menu label="Kinds of codes">
            {Object.entries(barcodeKinds).map(([kind, { name, holds }]) => (
              <MenuItem
                key={kind}
                hint={holds}
                onPick={() => {
                  editor.focus()
                  editor.insertBarcode(kind as BarcodeKind)
                }}
              >
                {name}
              </MenuItem>
            ))}
          </Menu>
        </Dropdown>
        <Dropdown
          isMenu
          icon="shapes"
          label="Insert a shape"
          text={<span className="pte-text pte-clear">Shape</span>}
          disabled={!canInsert.shape}
        >
          <ShapePicker
            onPick={(shape) => {
              insertObject(editor, shape)
              editor.focus()
            }}
          />
        </Dropdown>
        <Button
          icon="textBox"
          label="Insert a text box"
          disabled={!canInsert.shape}
          onClick={() => {
            insertObject(editor, 'text-box')
            editor.focus()
          }}
        >
          <span className="pte-text pte-clear">Text box</span>
        </Button>
        <Dropdown
          isMenu
          icon="field"
          label="Insert a form field"
          title={canInsert.formField ? 'Insert something to fill in' : 'Fields to fill in only work in the text of the pages'}
          text={<span className="pte-text">Form field</span>}
          disabled={!canInsert.formField}
        >
          <Menu label="Kinds of fields">
            {Object.entries(newFields).map(([kind, { name, holds }]) => (
              <MenuItem
                key={kind}
                icon={fieldIcons[kind as NewField]}
                hint={holds}
                onPick={() => {
                  editor.focus()
                  editor.insertFormField(kind as NewField)
                }}
              >
                {name}
              </MenuItem>
            ))}
          </Menu>
        </Dropdown>
        {!pdf && (
          <Button
            icon="pageBreak"
            label="Insert a page break"
            shortcut="Mod-Enter"
            disabled={!canInsert.pageBreak}
            onClick={run(insertPageBreak)}
          >
            <span className="pte-text">Page break</span>
          </Button>
        )}
      </div>
      {pdf && <PdfTools editor={editor} snapshot={snapshot} pdf={pdf} />}
    </>
  )
}

function ShapePicker({ onPick }: { onPick: (shape: NewObject) => void }): ReactElement {
  const close = useClose()
  return (
    <div className="pte-choices" role="menu" aria-label="Shapes" onKeyDown={(event) => moveFocus(event, shapes.length)}>
      {shapes.map(([shape, label]) => (
        <Button
          key={shape}
          icon={shape}
          label={label}
          role="menuitem"
          onClick={() => {
            close()
            onPick(shape)
          }}
        />
      ))}
    </div>
  )
}

const [ROWS, COLUMNS] = [8, 8]

const sizeName = (rows: number, columns: number) =>
  `${rows} ${rows === 1 ? 'row' : 'rows'}, ${columns} ${columns === 1 ? 'column' : 'columns'}`

function TablePicker({ onPick }: { onPick: (rows: number, columns: number) => void }): ReactElement {
  const close = useClose()
  const [[rows, columns], setSize] = useState<[number, number]>([1, 1])
  return (
    <>
      <div className="pte-grid" onKeyDown={(event) => moveFocus(event, COLUMNS)}>
        {Array.from({ length: ROWS * COLUMNS }, (_, i) => {
          const [row, column] = [Math.floor(i / COLUMNS) + 1, (i % COLUMNS) + 1]
          const choose = () => setSize([row, column])
          return (
            <button
              key={i}
              type="button"
              className={row <= rows && column <= columns ? 'pte-chosen' : ''}
              aria-label={sizeName(row, column)}
              tabIndex={row === rows && column === columns ? 0 : -1}
              onMouseEnter={choose}
              onFocus={choose}
              onClick={() => {
                close()
                onPick(row, column)
              }}
            />
          )
        })}
      </div>
      <p className="pte-grid-size">{sizeName(rows, columns)}</p>
    </>
  )
}
