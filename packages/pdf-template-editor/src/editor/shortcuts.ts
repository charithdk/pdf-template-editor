import { isMac } from './keys.js'

// What the keys are called, and the list of what they do

/** Keys that are held while another one is pressed, in the usual order: how they are written, and how they are said. */
const held: [key: string, sign: string, word: string][] = isMac
  ? [
      ['Ctrl', '⌃', 'Control'],
      ['Alt', '⌥', 'Option'],
      ['Shift', '⇧', 'Shift'],
      ['Mod', '⌘', 'Command'],
    ]
  : [
      ['Mod', 'Ctrl+', 'Ctrl'],
      ['Alt', 'Alt+', 'Alt'],
      ['Shift', 'Shift+', 'Shift'],
    ]

/** Screen readers leave out many of these signs. */
const others: Record<string, [sign: string, word: string]> = {
  Arrows: ['Arrow keys', 'Arrow keys'],
  ArrowLeft: ['←', 'Left arrow'],
  ArrowRight: ['→', 'Right arrow'],
  ArrowUp: ['↑', 'Up arrow'],
  ArrowDown: ['↓', 'Down arrow'],
  PageUp: ['Page Up', 'Page Up'],
  PageDown: ['Page Down', 'Page Down'],
  Escape: ['Esc', 'Escape'],
  '=': ['=', 'Equals'],
  '-': ['-', 'Hyphen'],
  '<': ['<', 'Less than'],
  '>': ['>', 'Greater than'],
  '[': ['[', 'Left bracket'],
  ']': [']', 'Right bracket'],
  '\\': ['\\', 'Backslash'],
}

/** What a key is called that has a name like in ProseMirror's keymaps, such as `Shift-Mod-x`. */
export function nameKey(key: string): { shown: string; said: string } {
  const parts = key.split(/-(?!$)/)
  const last = parts.pop()!
  const name = last.length === 1 ? last.toUpperCase() : last
  const [sign, word] = others[last] ?? [name, name]
  const before = held.filter(([name]) => parts.includes(name))
  return { shown: before.map(([, sign]) => sign).join('') + sign, said: [...before.map(([, , word]) => word), word].join(' ') }
}

/** Something that one of these keys does. If they do different things, the text names them in the same order. */
export type Shortcut = [does: string, ...keys: string[]]

/** On a Mac, the browser or the system needs some keys itself, and others are usual. */
const on = (keys: string[], macKeys: string[]): string[] => (isMac ? macKeys : keys)

export const shortcuts: [group: string, Shortcut[]][] = [
  [
    'Getting around',
    [
      ['This list', ...on(['F1', 'Alt-0'], ['F1'])],
      ['To the tools, and to the next row of them', 'Alt-F10'],
      ['To the next or previous part of the editor', 'Mod-F6', 'Shift-Mod-F6'],
      ['From one tool to the next', 'ArrowLeft', 'ArrowRight'],
      ['Open what is below a tool', 'ArrowDown'],
      ['Out of the tools, a shape, a header or a footer', 'Escape'],
    ],
  ],
  [
    'Everywhere in the text',
    [
      ['Undo or redo', 'Mod-z', ...on(['Mod-y'], ['Shift-Mod-z'])],
      ['Cut, copy or paste', 'Mod-x', 'Mod-c', 'Mod-v'],
      ['Find or replace', 'Mod-f', ...on(['Mod-h'], ['Mod-Alt-f'])],
      ['Select everything', 'Mod-a'],
      ['Page break', 'Mod-Enter'],
    ],
  ],
  [
    'Moving the cursor',
    [
      ['By a word', ...on(['Mod-ArrowLeft', 'Mod-ArrowRight'], ['Alt-ArrowLeft', 'Alt-ArrowRight'])],
      ['By a paragraph', ...on(['Mod-ArrowUp', 'Mod-ArrowDown'], ['Alt-ArrowUp', 'Alt-ArrowDown'])],
      ['To the start or end of the line', ...on(['Home', 'End'], ['Mod-ArrowLeft', 'Mod-ArrowRight'])],
      ['To the start or end of the text', ...on(['Mod-Home', 'Mod-End'], ['Mod-ArrowUp', 'Mod-ArrowDown'])],
      ['One screen up or down', 'PageUp', 'PageDown'],
      ['Select on the way', 'Shift'],
      ['To the next or previous cell of a table', 'Tab', 'Shift-Tab'],
      ['To the middle or end of a line in a header, or back', 'Tab', 'Shift-Tab'],
    ],
  ],
  [
    'Letters',
    [
      ['Bold', 'Mod-b'],
      ['Italic', 'Mod-i'],
      ['Underline', 'Mod-u'],
      ['Strikethrough', 'Shift-Mod-x'],
      ['Subscript', 'Mod-='],
      ['Superscript', 'Shift-Mod-='],
      ['Larger or smaller', 'Shift-Mod->', 'Shift-Mod-<'],
      ['Link', 'Mod-k'],
      ['As the style says', ...on(['Mod-Space'], ['Ctrl-Space'])],
      ['Clear formatting', 'Mod-\\'],
      ['Space or hyphen that keeps words together', 'Shift-Mod-Space', 'Shift-Mod--'],
    ],
  ],
  [
    'Paragraphs',
    [
      ['Heading 1, 2 or 3', 'Mod-Alt-1', 'Mod-Alt-2', 'Mod-Alt-3'],
      ['Normal text', 'Mod-Alt-0'],
      ['Align at the start or end', 'Mod-l', 'Mod-r'],
      ['Center', 'Mod-e'],
      ['Justify', 'Mod-j'],
      ['Bulleted list', 'Shift-Mod-8'],
      ['Numbered list', 'Shift-Mod-7'],
      ['Next or previous level of a list', 'Tab', 'Shift-Tab'],
      ['Move in or out', 'Mod-]', 'Mod-['],
      ['Move the first line in, or leave a gap further on', 'Tab'],
      ['Line spacing of 1, 1.5 or 2', 'Mod-1', 'Mod-5', 'Mod-2'],
      ['New line without a new paragraph', 'Shift-Enter'],
    ],
  ],
  [
    'Images, codes, shapes and fields',
    [
      ['Select the next or previous one', 'Mod-Alt-5', 'Shift-Mod-Alt-5'],
      ['Go on from there', 'Tab', 'Shift-Tab'],
      ['Move it by 1 or 10 points, if text flows around it', 'Arrows', 'Shift-Arrows'],
      ['Write in a shape', 'Enter'],
      ['Delete it', 'Delete'],
      ['Back to the text', 'Escape'],
    ],
  ],
]
