import { Mark, type Attrs, type Node } from 'prosemirror-model'
import { NodeSelection, type Command, type EditorState } from 'prosemirror-state'
import { PDF_STYLE } from '../blank.js'
import type {
  Barcode,
  BarcodeBlock,
  BarcodeKind,
  FormFieldBlock,
  ImageBlock,
  Placement,
  Shape,
  ShapeKind,
} from '../types.js'
import { barcodeKinds } from './barcodes.js'
import { whenOf } from './inputs.js'
import {
  blockDepth,
  blocksOf,
  boxAround,
  canHaveFields,
  frameAround,
  isFloating,
  storyNode,
  storyStart,
  withSections,
  type Story,
} from './places.js'
import { fieldLooks, isBarcode, isField, marks, nodes } from './schema.js'
import { cursorAt, selectedNode, selectedPart, settingsOf } from './select.js'
import { hasInside, makeRoom, makeRoomForText, startWithObjects } from './typing.js'
import { partsOf, wordsToText } from './words.js'

const { figure, shape, image, barcode, barcode_block, form_field, form_field_block, paragraph } = nodes

export interface ObjectInfo {
  node: Node
  pos: number
  /** Whether it is selected itself, and not the text in it. */
  isSelected: boolean
}

/** The selected image, barcode or shape, or the text box with the cursor. */
export function currentObject(state: EditorState): ObjectInfo | undefined {
  const { doc, selection } = state
  const selected = selectedNode(state)
  if (selected) return selectedPart(state) ? undefined : { ...selected, isSelected: true }
  const pos = boxAround(selection.$from)
  return pos === undefined ? undefined : { node: doc.nodeAt(pos)!, pos, isSelected: false }
}

type Changes<T> = Partial<Omit<T, 'type' | 'kind'>>

export type ObjectChange = { kind?: BarcodeKind } & Changes<Omit<Shape, 'content'>> &
  Changes<ImageBlock> &
  Changes<BarcodeBlock> &
  Changes<FormFieldBlock>

/** Changes the current object. What is undefined gets its usual value. */
export function changeObject(change: ObjectChange): Command {
  return (state, dispatch) => {
    const object = currentObject(state)
    if (!object) return false
    const { tr } = state
    for (const [name, value] of Object.entries(change)) tr.setNodeAttribute(object.pos, name, value)
    dispatch?.(tr)
    return true
  }
}

/** Selects the text box with the cursor. */
export const selectBox: Command = (state, dispatch) => {
  const pos = state.selection instanceof NodeSelection ? undefined : boxAround(state.selection.$from)
  if (pos === undefined) return false
  dispatch?.(state.tr.setSelection(NodeSelection.create(state.doc, pos)))
  return true
}

/** Lets people type in the selected shape. */
export const editShape: Command = (state, dispatch) => {
  const object = currentObject(state)
  if (object?.node.type !== shape || !object.isSelected || !hasInside(object.node.attrs.shape)) return false
  dispatch?.(makeRoomForText(state)!.scrollIntoView())
  return true
}

// Where objects are

/** A place for an object with text around it. */
export interface Spot {
  story: Story
  /** The number of the block that it belongs to, in its story. */
  block: number
  /**
   * From the edge of the text and the top of the block, in points. On a page of a PDF, it's the place there from which it
   * would come here together with the text, if there's one.
   */
  inText: { x: number; y: number } | undefined
  /** From the top left corner of the page. */
  onPage: { x: number; y: number }
  /** Whether it's on a page of a PDF. No text flows around objects there. */
  isOnPdf: boolean
}

function placementAt({ inText, onPage, isOnPdf }: Spot, { wrap, origin }: Pick<Placement, 'wrap' | 'origin'>): Placement {
  const isFixed = origin === 'page' || !inText
  const { x, y } = isFixed ? onPage : inText
  const next = isOnPdf && wrap !== 'behind' ? 'front' : wrap
  return { wrap: next, x: round(x), y: round(y), ...(isFixed && { origin: 'page' }) }
}

/** How an object goes together with the text. */
export type Wrap = Placement['wrap'] | 'inline' | 'block'

export function wrapOf({ isInline, attrs }: Node): Wrap {
  return isInline ? 'inline' : (attrs.placement?.wrap ?? 'block')
}

/** Whether an object looks wrong if only its width or only its height changes. */
export function keepsProportions({ shape, kind }: Attrs): boolean {
  return shape === undefined && (kind === undefined || ['qr', 'checkbox', 'radio'].includes(kind))
}

/** The same image, barcode or field, but as a part of a line of text. Shapes can't be there. */
export function inLine({ type, attrs }: Node): Node | undefined {
  const { align: _align, spaceAfter: _spaceAfter, placement: _placement, when, ...others } = attrs
  const set = when ? [marks.when.create({ value: when })] : []
  if (type === figure) return image.create(others, null, set)
  if (type === barcode_block) return barcode.create(others, null, set)
  if (type !== form_field_block) return undefined
  // There, the text in a field looks like any other text in the line.
  const looks = fieldLooks.flatMap((name) => (attrs[name] === null ? [] : [marks[name].create({ value: attrs[name] })]))
  const field = Object.fromEntries(Object.entries(others).filter(([name]) => !(fieldLooks as string[]).includes(name)))
  return form_field.create(field, null, [...looks, ...set].reduce((all, mark) => mark.addToSet(all), Mark.none))
}

/** The opposite of `inLine`. */
export function onItsOwn(node: Node, place: Attrs): Node {
  const attrs = { ...node.attrs, when: whenOf(node), ...place }
  if (node.type !== form_field) return (node.type === image ? figure : barcode_block).create(attrs)
  const looks = fieldLooks.map((name) => [name, marks[name].isInSet(node.marks)?.attrs.value ?? null])
  return form_field_block.create({ ...attrs, ...Object.fromEntries(looks) })
}

/** Puts the current object somewhere on the page. */
export function moveObject(spot: Spot, change: Pick<Placement, 'wrap' | 'origin'>): Command {
  return (state, dispatch) => {
    const object = currentObject(state)
    if (!object) return false
    const { node, pos } = object
    const placement = placementAt(spot, change)
    const { tr, doc } = state
    const target = blockPosition(doc, spot)
    const isBeside = pos <= target && doc.resolve(pos).sameParent(doc.resolve(target))
    const between = isBeside && pos < target ? doc.slice(pos, target).content.content.slice(1) : []
    const belongsThere = isBeside && !node.isInline && between.every(isFloating)
    if (belongsThere) {
      tr.setNodeAttribute(pos, 'placement', placement)
    } else {
      const place = { align: 'start', spaceAfter: 0, placement }
      const next = node.isInline ? onItsOwn(node, place) : node.type.create({ ...node.attrs, ...place }, node.content)
      tr.delete(...withSections(doc, pos, pos + node.nodeSize))
      const at = tr.mapping.map(target, -1)
      tr.insert(at, next).setSelection(NodeSelection.create(tr.doc, at))
    }
    dispatch?.(tr)
    return true
  }
}

const round = (value: number) => Math.round(value * 100) / 100

/**
 * Where a block starts. Objects with text around them can't have others, so then it's the next block. On a page of a PDF,
 * objects come after everything else.
 */
function blockPosition(doc: Node, { story, block, isOnPdf }: Spot): number {
  const [start, blocks] = [storyStart(doc, story), blocksOf(storyNode(doc, story))]
  if (isOnPdf) return start + blocks[block]!.pos + blocks[block]!.node.nodeSize - 1
  while (block < blocks.length && isFloating(blocks[block]!.node)) block++
  return start + (blocks[block]?.pos ?? storyNode(doc, story).content.size)
}

/** Puts a new object on the page, with text around it. */
export function insertFloating(node: Node, spot: Spot): Command {
  return (state, dispatch) => {
    const { tr, doc } = state
    const pos = blockPosition(doc, spot)
    const placement = placementAt(spot, node.attrs.placement)
    tr.insert(pos, node.type.create({ ...node.attrs, placement }, node.content))
    // The cursor goes into an empty text box. Text there looks like that around the cursor before.
    const isEmptyBox = node.childCount === 1 && node.firstChild!.content.size === 0
    tr.setSelection(isEmptyBox ? cursorAt(tr.doc, pos + 1) : NodeSelection.create(tr.doc, pos))
    if (isEmptyBox && spot.isOnPdf) tr.ensureMarks(lookBeside(state))
    dispatch?.(tr.scrollIntoView())
    return true
  }
}

/** The font, size and color of the text at the cursor. */
function lookBeside({ storedMarks, selection: { $from } }: EditorState): Mark[] {
  if (!$from.parent.isTextblock) return []
  return (storedMarks ?? $from.marks()).filter(({ type: { name } }) => ['font', 'size', 'color'].includes(name))
}

/** Gives a new object a line of its own, above the cursor if it's at the start of a paragraph, and otherwise below. */
export function insertInLine(node: Node): Command {
  return (state, dispatch) => {
    const tr = makeRoom(state)
    if (!tr) return false
    const { $from } = tr.selection
    const depth = blockDepth($from)
    const isBelow = $from.depth === depth && $from.parentOffset > 0
    const pos = isBelow ? $from.after(depth) : startWithObjects(tr.doc, $from.before(depth))
    dispatch?.(tr.insert(pos, node).setSelection(NodeSelection.create(tr.doc, pos)).scrollIntoView())
    return true
  }
}

/** Puts an object in a line of its own, or an image or barcode into a line of text. */
export function putInText(wrap: 'inline' | 'block'): Command {
  return (state, dispatch) => {
    const object = currentObject(state)
    if (!object || wrapOf(object.node) === wrap) return false
    const { node, pos } = object
    const { tr } = state
    let at = pos
    if (wrap === 'block' && node.isInline) {
      const $pos = tr.doc.resolve(pos)
      at = startWithObjects(tr.doc, $pos.before(blockDepth($pos)))
      tr.delete(pos, pos + 1).insert(at, onItsOwn(node, { spaceAfter: 8 }))
    } else if (wrap === 'block') {
      tr.setNodeAttribute(pos, 'placement', null).setNodeAttribute(pos, 'spaceAfter', 8)
    } else {
      const picture = inLine(node)
      if (!picture) return false
      const next = tr.doc.resolve(pos + 1).nodeAfter
      if (isFloating(node) && next?.type === paragraph) {
        tr.delete(pos, pos + 1).insert(pos + 1, picture)
      } else {
        const align = node.attrs.align === 'start' ? null : node.attrs.align
        tr.replaceWith(pos, pos + 1, paragraph.create({ align }, picture))
      }
      at = pos + 1
    }
    dispatch?.(tr.setSelection(NodeSelection.create(tr.doc, at)).scrollIntoView())
    return true
  }
}

/** Whether something can be moved to a place in the text. Fields don't work everywhere. */
function canBeAt({ doc }: EditorState, { type }: Node, target: number): boolean {
  return !isField(type) || canHaveFields(doc.resolve(target))
}

/** Puts an image, barcode or field that lies on a page of a PDF into the text there. */
export function putIntoLine(target: number): Command {
  return (state, dispatch) => {
    const object = currentObject(state)
    const picture = object && inLine(object.node)
    if (!picture || !canBeAt(state, picture, target)) return false
    const { node, pos } = object
    const tr = state.tr.insert(target, picture)
    const at = tr.mapping.map(pos)
    tr.delete(at, at + node.nodeSize)
    dispatch?.(tr.setSelection(NodeSelection.create(tr.doc, tr.mapping.map(target, -1))).scrollIntoView())
    return true
  }
}

/** Moves something to another place in the text, or an object that has a line of its own between other blocks. */
export function moveInText(target: number): Command {
  return (state, dispatch) => {
    const object = currentObject(state)
    if (!object) return false
    const { node, pos } = object
    const { tr, doc } = state
    if ((target >= pos && target <= pos + node.nodeSize) || !canBeAt(state, node, target)) return false
    let at = target
    if (!node.isInline) {
      const $target = doc.resolve(target)
      const depth = blockDepth($target)
      const isSecondHalf = $target.parentOffset > $target.parent.content.size / 2
      at = isSecondHalf ? $target.after(depth) : startWithObjects(doc, $target.before(depth))
    }
    tr.delete(...withSections(doc, pos, pos + node.nodeSize))
    at = tr.mapping.map(at)
    dispatch?.(tr.insert(at, node).setSelection(NodeSelection.create(tr.doc, at)).scrollIntoView())
    return true
  }
}

/** Moves an object with text around it a little. */
export function nudgeObject(x: number, y: number): Command {
  return (state, dispatch) => {
    const object = currentObject(state)
    if (!object?.isSelected || !isFloating(object.node)) return false
    const { placement } = object.node.attrs
    return changeObject({ placement: { ...placement, x: round((placement.x ?? 0) + x), y: round((placement.y ?? 0) + y) } })(
      state,
      dispatch,
    )
  }
}

/** Puts an object in front of the next one that belongs to the same block, or behind the one before. */
export function arrange(direction: 1 | -1): Command {
  return (state, dispatch) => {
    const object = currentObject(state)
    if (!object || !isFloating(object.node)) return false
    const { node, pos } = object
    const $pos = state.doc.resolve(pos)
    const neighbour = $pos.parent.maybeChild($pos.index() + direction)
    if (!neighbour || !isFloating(neighbour)) return false
    const { tr } = state
    const at = pos + direction * neighbour.nodeSize
    tr.delete(pos, pos + node.nodeSize).insert(at, node).setSelection(NodeSelection.create(tr.doc, at))
    dispatch?.(tr)
    return true
  }
}

// New objects

export type NewObject = ShapeKind | 'text-box'

/** Shapes as they are when they are new, for text that is this wide. A line goes from one edge of the text to the other. */
export function newShape(kind: NewObject, room: number, isOnPdf: boolean = false): Node {
  if (!hasInside(kind as ShapeKind)) {
    const border = { color: '#000000', width: 1 }
    return shape.create({ shape: kind, width: room, height: 0, border, spaceAfter: 8 })
  }
  const placement = { wrap: 'square' }
  if (kind === 'text-box') {
    const attrs = { shape: 'rectangle', height: 36, width: Math.min(200, room), placement }
    // It should look like a part of the PDF.
    if (isOnPdf) return shape.create({ ...attrs, height: 18, padding: { x: 0, y: 0 } }, paragraph.create({ style: PDF_STYLE }))
    return shape.create({ ...attrs, border: { color: '#BFC7D1', width: 0.75 } }, paragraph.create())
  }
  const border = { color: '#1F3A5F', width: 1 }
  return shape.create({ shape: kind, width: Math.min(120, room), height: 80, fill: '#DCE6F2', border, placement })
}

export interface Size {
  width: number
  height: number
}

export function newImage(source: string, size: Size): Node {
  return image.create({ source, ...size })
}

/** The room for an image from the data, before anybody makes it larger. */
export const IMAGE_ROOM: Size = { width: 72, height: 54 }

export function imageFor(variable: string, size: Size = IMAGE_ROOM): Node {
  return image.create({ variable, ...size })
}

export function newBarcode(kind: BarcodeKind, size: Size): Node {
  return barcode.create({ kind, content: [{ text: barcodeKinds[kind].example }], ...size, showText: kind !== 'qr' })
}

// Barcodes

/** Shows an input in the selected barcode: after what is already in it, or instead of an example. */
export function addToBarcode(variable: string): Command {
  return (state, dispatch) => {
    const { node } = currentObject(state) ?? {}
    if (!node || !isBarcode(node.type)) return false
    const { kind, content } = node.attrs as Barcode
    const { example, isNumber } = barcodeKinds[kind]
    const kept = isNumber || wordsToText(content) === example ? [] : partsOf(content)
    return changeObject({ content: [...kept, { variable }] })(state, dispatch)
  }
}

/** Makes the current barcode one of another kind. `keepsContent` says whether what is in it also fits into that one. */
export function changeKind(kind: BarcodeKind, keepsContent: boolean): Command {
  return (state, dispatch) => {
    const { node } = currentObject(state) ?? {}
    if (!node || !isBarcode(node.type)) return false
    const { kind: oldKind, content, width, height, showText } = node.attrs as Barcode
    const [old, next] = [barcodeKinds[oldKind], barcodeKinds[kind]]
    const isNew = !keepsContent || wordsToText(content) === old.example
    const isSquare = oldKind === 'qr' || kind === 'qr'
    const isResized = width !== old.size.width || height !== old.size.height
    return changeObject({
      kind,
      content: isNew ? [{ text: next.example }] : content,
      // QR codes are squares. All others are wide, but short.
      ...(isSquare || !isResized ? next.size : { width, height }),
      showText: isSquare ? kind !== 'qr' : showText,
    })(state, dispatch)
  }
}

/** The width of the text at the cursor, as far as the document knows it. Table cells are narrower. */
export function textWidth(state: EditorState): number {
  const { width, margins } = settingsOf(state).page
  const { $from } = state.selection
  const box = boxAround($from)
  if (box === undefined) return frameAround($from)?.node.attrs.width ?? width - margins.left - margins.right
  const { attrs } = state.doc.nodeAt(box)!
  return Math.max(1, attrs.width - 2 * attrs.padding.x)
}
