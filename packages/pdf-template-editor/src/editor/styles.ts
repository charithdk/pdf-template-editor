import type { Command, EditorState } from 'prosemirror-state'
import { PDF_STYLE } from '../blank.js'
import type { Style } from '../types.js'
import { sharedLook, styleLook, type TextLook } from './format.js'
import { formatOf, styleFormat } from './paragraphs.js'
import { isSame, marks, type Settings } from './schema.js'
import { eachParagraph, settingsOf } from './select.js'

/** Every document has this one. Paragraphs whose style goes get it. */
const NORMAL = 'normal'

/** Whether a style can be removed. Without the one of text from PDFs, that text would move. */
export const isRemovable = (key: string): boolean => key !== NORMAL && key !== PDF_STYLE

export function changeSettings(change: (settings: Settings) => Partial<Settings>): Command {
  return (state, dispatch) => {
    const settings = settingsOf(state)
    dispatch?.(state.tr.setDocAttribute('settings', { ...settings, ...change(settings) }))
    return true
  }
}

export const changeStyle = (key: string, change: Partial<Style>): Command =>
  changeSettings(({ styles }) => ({ styles: { ...styles, [key]: tidy({ ...styles[key]!, ...change }) } }))

/** Leaves out what is the same as without it. */
function tidy(style: Style): Style {
  const entries = Object.entries(style).filter(([name, value]) => {
    if (name === 'indent') return Object.values(value as object).some((distance) => distance !== 0)
    return !(value === false || value === undefined || (['spaceBefore', 'spaceAfter'].includes(name) && value === 0))
  })
  return Object.fromEntries(entries) as unknown as Style
}

/** What the first selected paragraph looks like, as a style. */
export function styleFromSelection(state: EditorState): Style {
  const { styles } = settingsOf(state)
  let found: Style | undefined
  eachParagraph(state, (node) => {
    if (found) return
    const { style, list: _list, lineSpacing, ...format } = formatOf(node, styles)
    const { highlight: _highlight, position: _position, link: _link, ...look } = lookOfText(state, style)
    // In text from a PDF, spaces and indents only say where it was.
    const kept = lineSpacing === undefined ? { align: format.align } : { ...format, lineSpacing }
    found = tidy({ ...styles[style]!, ...look, ...kept })
  })
  return found ?? styles[NORMAL]!
}

function lookOfText(state: EditorState, style: string): TextLook {
  return { ...styleLook(settingsOf(state).styles[style]), ...sharedLook(state) }
}

/** Makes a style that looks like the selected text, and applies it there. */
export function addStyle(name: string): Command {
  return (state, dispatch) => {
    const { styles } = settingsOf(state)
    const key = freeKey(name, styles)
    return applyLook(state, key, { ...styleFromSelection(state), name }, dispatch)
  }
}

/** Changes the style of the selected text so that it looks like the text does now. */
export const updateStyle: Command = (state, dispatch) => {
  const key: string | undefined = state.selection.$from.parent.attrs.style
  const style = key === undefined ? undefined : settingsOf(state).styles[key]
  return style !== undefined && applyLook(state, key!, { ...styleFromSelection(state), name: style.name }, dispatch)
}

function applyLook(state: EditorState, key: string, style: Style, dispatch: Parameters<Command>[1]): boolean {
  const settings = settingsOf(state)
  const { tr } = state
  const [look, format] = [styleLook(style), styleFormat(style)]
  eachParagraph(state, (node, pos) => {
    // The style says all this now.
    for (const [name, value] of Object.entries(look) as [keyof TextLook, unknown][]) {
      tr.removeMark(pos + 1, pos + 1 + node.content.size, marks[name].create({ value }))
    }
    const { style: _style, ...attrs } = node.attrs
    const rest = Object.entries(attrs).filter(([name, value]) => name === 'list' || !isSame(value, format[name as 'align']))
    tr.setNodeMarkup(pos, null, { ...Object.fromEntries(rest), style: key })
  })
  tr.setDocAttribute('settings', { ...settings, styles: { ...settings.styles, [key]: style } })
  dispatch?.(tr)
  return true
}

function freeKey(name: string, styles: Record<string, Style>): string {
  const words = name.normalize('NFKD').replace(/[^\p{L}\p{N}]+/gu, ' ').trim().split(' ')
  const [first = '', ...others] = words.map((word) => word.toLowerCase())
  const base = first + others.map((word) => word.charAt(0).toUpperCase() + word.slice(1)).join('') || 'style'
  let key = base
  for (let i = 2; key in styles; i++) key = `${base}${i}`
  return key
}

export function removeStyle(key: string): Command {
  return (state, dispatch) => {
    if (!isRemovable(key)) return false
    const { tr } = state
    state.doc.descendants((node, pos) => {
      if (node.isTextblock && node.attrs.style === key) tr.setNodeAttribute(pos, 'style', NORMAL)
      return !node.isTextblock
    })
    const { [key]: _removed, ...styles } = settingsOf(state).styles
    dispatch?.(tr.setDocAttribute('settings', { ...settingsOf(state), styles }))
    return true
  }
}
