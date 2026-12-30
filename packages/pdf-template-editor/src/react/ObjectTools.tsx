import type { ReactElement } from 'react'
import { barcodeKinds } from '../editor/barcodes.js'
import { allLists, findInput, listsAround, namesForText, textTypes, usableInputs } from '../editor/inputs.js'
import { canInsertVariable, insertVariable } from '../editor/insert.js'
import * as objects from '../editor/objects.js'
import { findObject, setFixed, setPosition, setWrap } from '../editor/placing.js'
import type { ObjectLook } from '../editor/snapshot.js'
import { hasInside } from '../editor/typing.js'
import { lengthUnit, point } from '../editor/units.js'
import { textToWords, wordsToText } from '../editor/words.js'
import type { Anchor, Barcode, BarcodeKind, Image, Line, VerticalAlign } from '../types.js'
import { ColorButton } from './colors.js'
import { FieldTools } from './FieldTools.js'
import type { IconName } from './icons.js'
import { Button, Check, Choice, Dropdown, FileButton, Menu, MenuItem, Separator, TextField, useClose, ValueField } from './parts.js'
import { lineWidths, runner, usedColors, type ToolProps } from './tools.js'
import { WordsField } from './WordsField.js'

interface ObjectToolProps extends ToolProps {
  object: ObjectLook
}

const wraps: [objects.Wrap & IconName, label: string][] = [
  ['inline', 'In a line of text'],
  ['block', 'In a line of its own'],
  ['square', 'Text beside it'],
  ['top-bottom', 'Text above and below'],
  ['behind', 'Behind the text'],
  ['front', 'In front of the text'],
]

/** Tools for the selected image, barcode, field or shape, or the text box with the cursor. */
export function ObjectTools({ editor, snapshot, object }: ObjectToolProps): ReactElement {
  const run = runner(editor)
  const { type, look, field, hasText, wrap, isSelected, isOnPdf } = object
  const isShape = type === 'shape'
  const isBox = isShape && hasInside(look.shape!)
  const isFloating = wrap !== 'inline' && wrap !== 'block'
  const isFixed = look.placement?.origin === 'page'
  const isDescribed = type !== 'image' || look.decorative || Boolean(wordsToText(look.alt).trim())
  // The text on pages of PDFs stays where it is.
  const isPossible = (value: objects.Wrap) =>
    (!isShape || value !== 'inline') && (!isOnPdf || ['inline', 'behind', 'front'].includes(value))
  const pick = (action: () => void) => () => {
    action()
    editor.focus()
  }
  const [, wrapName] = wraps.find(([value]) => value === wrap)!
  const textAction = hasText ? 'Edit text' : 'Add text'
  return (
    <div className="pte-context" role="group" aria-label={titles[type]}>
      <Dropdown
        isMenu={!isFloating}
        icon={wrap}
        text={<span className="pte-text">{wrapName}</span>}
        title="Text around it"
        aria-label={`Text around it: ${wrapName}`}
      >
        <Menu label="Text around it">
          {wraps
            .filter(([value]) => isPossible(value))
            .map(([value, label]) => (
              <MenuItem key={value} icon={value} isOn={wrap === value} onPick={pick(() => setWrap(editor, value))}>
                {label}
              </MenuItem>
            ))}
        </Menu>
        {isFloating && (
          <div className="pte-form">
            <Check
              isOn={isFixed}
              title={`Otherwise it moves along with ${isOnPdf ? 'what is above it' : 'the paragraph that it belongs to'}.`}
              onChange={(isOn) => setFixed(editor, isOn)}
            >
              Stays at its place on the page
            </Check>
          </div>
        )}
      </Dropdown>
      {isFloating && (
        <>
          <Button icon="forward" label="Bring forward" onClick={run(objects.arrange(1))} />
          <Button icon="backward" label="Send backward" onClick={run(objects.arrange(-1))} />
        </>
      )}
      <Separator />
      {type === 'barcode' && <BarcodeTools editor={editor} snapshot={snapshot} code={look as Barcode} />}
      {type === 'image' && (
        <Dropdown icon="image" title="Another image, or one from the data" text={look.variable ?? 'Image'} className={look.variable && 'pte-on'}>
          <ImageForm editor={editor} snapshot={snapshot} image={look as Image} />
        </Dropdown>
      )}
      {field && <FieldTools editor={editor} snapshot={snapshot} field={field} />}
      {(isBox || field) && (
        <ColorButton
          icon="shading"
          label="Fill"
          value={look.fill}
          none="No fill"
          used={usedColors(editor)}
          onPick={(fill) => run(objects.changeObject({ fill: fill ?? undefined }))()}
        />
      )}
      {(isShape || field) && <OutlineTools editor={editor} border={look.border ?? null} canBeNone={isBox || Boolean(field)} />}
      <Dropdown icon="size" label="Size and spacing">
        <SizeForm editor={editor} snapshot={snapshot} object={object} />
      </Dropdown>
      {!field && (
        <Dropdown
          icon="description"
          label="Description"
          className={isDescribed ? '' : 'pte-missing'}
          text={<span className="pte-text">Description</span>}
          title={isDescribed ? undefined : 'People who can’t see the image need a description. PDF/UA requires it.'}
        >
          <DescriptionForm editor={editor} snapshot={snapshot} object={object} />
        </Dropdown>
      )}
      {isBox && isSelected && (
        <Button icon="textBox" label={textAction} onClick={run(objects.editShape)}>
          <span className="pte-text">{textAction}</span>
        </Button>
      )}
      {isSelected && (
        <Button icon="trash" label="Delete" onClick={pick(() => editor.removeSelected())} />
      )}
    </div>
  )
}

const titles: Record<ObjectLook['type'], string> = { image: 'Image', barcode: 'Barcode', field: 'Field', shape: 'Shape' }

const fits: [NonNullable<Image['fit']>, label: string][] = [
  ['contain', 'Show all of it'],
  ['cover', 'Fill the room, and cut off the rest'],
  ['stretch', 'Stretch it'],
]

const anchors: [Anchor, label: string][] = [
  ['center', 'In the middle'],
  ['top-left', 'Top left'],
  ['top', 'Top'],
  ['top-right', 'Top right'],
  ['left', 'Left'],
  ['right', 'Right'],
  ['bottom-left', 'Bottom left'],
  ['bottom', 'Bottom'],
  ['bottom-right', 'Bottom right'],
]

/** Where an image comes from: from a file, or from the data. */
function ImageForm({ editor, snapshot, image }: ToolProps & { image: Image }): ReactElement {
  const close = useClose()
  const { inputs } = snapshot.settings
  const { variable, fit = 'contain', anchor = 'center' } = image
  const images = usableInputs(inputs, listsAround(editor.state.selection.$from, inputs)).filter(({ type }) => type === 'image')
  const set = (change: Parameters<typeof objects.changeObject>[0]) => editor.run(objects.changeObject(change))
  return (
    <div className="pte-form pte-wide">
      <FileButton
        icon="image"
        accept="image/*"
        single
        onPick={([file]) => {
          close()
          void editor.replaceImage(file!)
          editor.focus()
        }}
      >
        Choose another image…
      </FileButton>
      {images.length > 0 ? (
        <Choice
          label="From the data"
          value={variable ?? ''}
          options={[...(variable ? [] : [['', 'No, it’s always the same'] as const]), ...images.map(({ name }) => [name, name] as const)]}
          onPick={(name) => name && set({ variable: name, source: undefined, fit: undefined, anchor: undefined })}
        />
      ) : (
        <p className="pte-explanation">To get another one from the data each time, make it an input in the panel on the right.</p>
      )}
      {variable && <Choice label="If it has other proportions" value={fit ?? 'contain'} options={fits} onPick={(fit) => set({ fit })} />}
      {variable && fit !== 'stretch' && (
        <Choice label={fit === 'cover' ? 'What always stays' : 'Position'} value={anchor ?? 'center'} options={anchors} onPick={(anchor) => set({ anchor })} />
      )}
    </div>
  )
}

const kindNames = Object.entries(barcodeKinds).map(([kind, { name }]) => [kind as BarcodeKind, name] as const)

interface BarcodeToolsProps extends ToolProps {
  code: Barcode
}

function BarcodeTools({ editor, snapshot, code }: BarcodeToolsProps): ReactElement {
  const { question } = snapshot
  const problem = findObject(editor)?.drawing?.problem ?? undefined
  return (
    <>
      <Dropdown
        icon="barcode"
        label="Content"
        text={<span className="pte-text">Content</span>}
        className={problem ? 'pte-missing' : ''}
        title={problem}
        request={question?.about === 'barcode' ? question : undefined}
      >
        <BarcodeForm editor={editor} snapshot={snapshot} code={code} problem={problem} />
      </Dropdown>
      <ColorButton
        icon="shading"
        label="Colour of the bars"
        value={code.color}
        used={usedColors(editor)}
        onPick={(color) => runner(editor)(objects.changeObject({ color: color ?? undefined }))()}
      />
    </>
  )
}

function BarcodeForm({ editor, snapshot, code, problem }: BarcodeToolsProps & { problem?: string }): ReactElement {
  const { kind, content, showText = false } = code
  const { inputs } = snapshot.settings
  const names = namesForText(inputs, allLists(inputs))
  /** What's wrong with a text, as far as that's known without data. */
  const problemWith = (kind: BarcodeKind, text: string): string | undefined => {
    const variables = textToWords(text).flatMap((part) => ('variable' in part ? [part.variable] : []))
    for (const name of variables) {
      const type = findInput(inputs, name)?.input.type
      if (!type) return `There is no input called ${name}.`
      if (!textTypes.includes(type)) return `${name} is ${type === 'image' ? 'an image' : 'a list'}, which can’t be in a barcode.`
    }
    if (variables.length > 0) return undefined
    return text === '' ? 'Write something, or add an input.' : (editor.layout.barcodeProblem(kind, text) ?? undefined)
  }
  const usable = names.filter((name) => canInsertVariable(editor.state, name))
  return (
    <div className="pte-form pte-wide">
      <Choice
        label="Kind"
        value={kind}
        options={kindNames}
        onPick={(next) => editor.run(objects.changeKind(next, !problemWith(next, wordsToText(content))))}
      />
      <TextField
        autoFocus
        label={`Content: ${barcodeKinds[kind].holds}`}
        value={wordsToText(content)}
        check={(text) => problemWith(kind, text)}
        onCommit={(text) => editor.run(objects.changeObject({ content: textToWords(text, content) }))}
        names={usable}
        onAdd={(name) => editor.run(insertVariable(name))}
      />
      <Check isOn={showText} onChange={(showText) => editor.run(objects.changeObject({ showText }))}>
        Show the content below the bars
      </Check>
      {problem && <p className="pte-problem">With the sample data: {problem}.</p>}
    </div>
  )
}

interface OutlineToolsProps {
  editor: ToolProps['editor']
  border: Line | null
  canBeNone: boolean
}

function OutlineTools({ editor, border, canBeNone }: OutlineToolsProps): ReactElement {
  const run = runner(editor)
  const color = border?.color ?? '#000000'
  const width = border?.width ?? 0
  const set = (border: Line | null) => run(objects.changeObject({ border: border ?? undefined }))
  return (
    <>
      <ColorButton
        icon="edit"
        label="Line colour"
        value={width > 0 ? color : null}
        none={canBeNone ? 'No line' : undefined}
        used={usedColors(editor)}
        onPick={(color) => set(color === null ? null : { color, width: width || 1 })()}
      />
      <Dropdown isMenu icon="outline" label="Line width">
        <Menu label="Line width">
          {canBeNone && (
            <MenuItem isOn={width === 0} onPick={set(null)}>
              No line
            </MenuItem>
          )}
          {lineWidths.map(([value, label]) => (
            <MenuItem key={value} isOn={Number(value) === width} onPick={set({ color, width: Number(value) })}>
              {label}
            </MenuItem>
          ))}
        </Menu>
      </Dropdown>
    </>
  )
}

const verticalAlignments: [VerticalAlign, label: string][] = [
  ['top', 'At the top'],
  ['middle', 'In the middle'],
  ['bottom', 'At the bottom'],
]

function SizeForm({ editor, snapshot, object }: ObjectToolProps): ReactElement {
  const { type, look, wrap } = object
  const { width = 0, height = 0, padding, verticalAlign, shape } = look
  const unit = lengthUnit(snapshot.settings.page)
  const isLine = shape != null && !hasInside(shape)
  const place = look.placement ? findObject(editor) : undefined
  const paper = place && editor.pages.sizeOf(place.page)
  const least = isLine ? 0 : 1
  const set = (change: Parameters<typeof objects.changeObject>[0]) => editor.run(objects.changeObject(change))
  /** Images and QR codes keep their proportions. */
  const setSide = (side: 'width' | 'height', value: number) => {
    const old = side === 'width' ? width : height
    const scale = objects.keepsProportions(look) && old > 0 ? value / old : undefined
    if (scale === undefined) return set({ [side]: value })
    const round = (value: number) => Math.max(1, Math.round(value * 100) / 100)
    set({ width: round(width * scale), height: round(height * scale) })
  }
  return (
    <div className="pte-form pte-columns">
      <ValueField label="Width" value={width} unit={unit} least={least} most={5000} onCommit={(value) => setSide('width', value)} />
      <ValueField label="Height" value={height} unit={unit} least={least} most={5000} onCommit={(value) => setSide('height', value)} />
      {place && paper && (
        <>
          <ValueField
            label="From the left edge"
            value={place.box[0]}
            unit={unit}
            most={Math.max(0, paper.width - place.box[2])}
            onCommit={(x) => setPosition(editor, { x })}
          />
          <ValueField
            label="From the top edge"
            value={place.box[1]}
            unit={unit}
            most={Math.max(0, paper.height - place.box[3])}
            onCommit={(y) => setPosition(editor, { y })}
          />
        </>
      )}
      {type === 'shape' && !isLine && padding && (
        <>
          <ValueField
            label="Space beside the text"
            value={padding.x}
            unit={unit}
            most={500}
            onCommit={(x) => set({ padding: { ...padding, x } })}
          />
          <ValueField
            label="Space above and below"
            value={padding.y}
            unit={unit}
            most={500}
            onCommit={(y) => set({ padding: { ...padding, y } })}
          />
          <Choice
            label="Text in the shape"
            value={verticalAlign ?? 'top'}
            options={verticalAlignments}
            onPick={(verticalAlign) => set({ verticalAlign })}
          />
        </>
      )}
      {wrap === 'block' && (
        <ValueField label="Space after" value={look.spaceAfter ?? 0} unit={point} most={1000} onCommit={(spaceAfter) => set({ spaceAfter })} />
      )}
    </div>
  )
}

export const descriptions: Record<Exclude<ObjectLook['type'], 'field'>, string> = {
  image: 'What the image shows, for people who can’t see it',
  barcode: 'What the code is for, for people who can’t see it',
  shape: 'What the shape means, if that matters without seeing it',
}

function DescriptionForm({ editor, snapshot, object: { type, look } }: ObjectToolProps): ReactElement | null {
  const set = (change: Parameters<typeof objects.changeObject>[0]) => editor.run(objects.changeObject(change))
  const { inputs } = snapshot.settings
  if (type === 'field') return null
  return (
    <div className="pte-form pte-wide">
      <WordsField
        editor={editor}
        rows={3}
        label={descriptions[type]}
        placeholder={type === 'barcode' ? 'Otherwise, they get its content.' : undefined}
        names={namesForText(inputs, listsAround(editor.state.selection.$from, inputs))}
        value={look.alt}
        onCommit={(alt) => set({ alt: alt ?? undefined })}
      />
      {type === 'image' && (
        <Check isOn={look.decorative ?? false} onChange={(decorative) => set({ decorative })}>
          Only decoration
        </Check>
      )}
    </div>
  )
}
