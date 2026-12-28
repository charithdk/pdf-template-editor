import { readdirSync, readFileSync } from 'node:fs'
import type { Command } from 'prosemirror-state'
import { afterEach, describe, expect, test, vi } from 'vitest'

// The list of keyboard shortcuts says what the keys do, and nobody would notice if it were wrong.

/** What works outside of the text, or is left to the browser. The tests in the browser try these keys. */
const elsewhere = [
  ['F1', 'Alt-0', 'Alt-F10', 'Mod-F6', 'Shift-Mod-F6', 'ArrowLeft', 'ArrowRight', 'ArrowDown', 'Escape'],
  ['Mod-x', 'Mod-c', 'Mod-v'],
  ['Shift', 'Arrows', 'Shift-Arrows'],
].flat()

/** Keys that aren't in the list, because another one that does the same is. */
const secondNames: Record<string, string> = {
  'Shift-Mod-_': 'Shift-Mod--',
  'Shift-Mod-+': 'Shift-Mod-=',
  'Mod-,': 'Mod-=',
  'Mod-.': 'Shift-Mod-=',
  'Shift-Mod-,': 'Shift-Mod-<',
  'Shift-Mod-.': 'Shift-Mod->',
  'Mod-m': 'Mod-]',
  'Shift-Mod-m': 'Mod-[',
  'Shift-Mod-l': 'Shift-Mod-8',
  // In some browsers, it opens a window.
  'Shift-Mod-n': 'Mod-Alt-0',
  'Shift-Mod-Alt-%': 'Shift-Mod-Alt-5',
}

/** Only in some browsers, everybody knows them, or they are for text fields in general. */
const unlisted = ['Mod-q', 'Shift-Backspace', 'Backspace', 'Mod-Backspace', 'Alt-Backspace', 'Mod-Delete', 'Alt-Delete']

const systems = {
  Windows: { platform: 'Win32', others: ['Shift-Mod-z', 'Mod-Alt-f'] },
  Mac: { platform: 'MacIntel', others: ['Ctrl-h', 'Ctrl-d', 'Mod-y', 'Mod-h', 'Mod-Space'] },
}

afterEach(() => {
  vi.unstubAllGlobals()
  vi.resetModules()
})

describe.each(Object.entries(systems))('on %s', (_, { platform, others }) => {
  const load = async () => {
    vi.resetModules()
    vi.stubGlobal('navigator', { platform })
    const { commandKeys, moveFor } = await import('../src/editor/keys.js')
    const { shortcuts } = await import('../src/editor/shortcuts.js')
    const command = (): Command => () => true
    const keys = Object.keys(commandKeys({ ask: command, selectNext: command }))
    const listed = shortcuts.flatMap(([, entries]) => entries.flatMap(([, ...keys]) => keys))
    const isMac = platform.startsWith('Mac')
    /** Whether a key moves the cursor. */
    const moves = (name: string) => {
      const parts = name.split('-')
      const holds = (key: string) => parts.includes(key)
      const event = { key: parts.at(-1)!, altKey: holds('Alt'), ctrlKey: !isMac && holds('Mod'), metaKey: isMac && holds('Mod') }
      return moveFor(event as KeyboardEvent) !== undefined
    }
    return { keys, listed, moves }
  }

  test('all keys in the list do something', async () => {
    const { keys, listed, moves } = await load()
    expect(listed.filter((key) => !keys.includes(key) && !elsewhere.includes(key) && !moves(key))).toEqual([])
  })

  test('the list has everything that keys can do', async () => {
    const { keys, listed } = await load()
    const missing = keys.filter((key) => !listed.includes(secondNames[key] ?? key) && !unlisted.includes(key))
    expect(missing).toEqual(others)
  })

  test('the tools name only keys from the list', async () => {
    const { listed } = await load()
    const folder = new URL('../src/react/', import.meta.url)
    const sources = readdirSync(folder).map((name) => readFileSync(new URL(name, folder), 'utf8'))
    const named = sources.flatMap((source) => [...source.matchAll(/'((?:Shift-|Mod-|Alt-)+[^']+)'|shortcut="([^"]+)"/g)])
    const keys = named.map(([, first, second]) => first ?? second!)
    expect(keys.length).toBeGreaterThan(15)
    // Some tools name another key on a Mac.
    expect(keys.filter((key) => !listed.includes(key) && !others.includes(key))).toEqual([])
  })
})

test.each([
  ['Win32', 'Shift-Mod-x', 'Ctrl+Shift+X', 'Ctrl Shift X'],
  ['Win32', 'Shift-Mod--', 'Ctrl+Shift+-', 'Ctrl Shift Hyphen'],
  ['Win32', 'Mod-Alt-ArrowLeft', 'Ctrl+Alt+←', 'Ctrl Alt Left arrow'],
  ['MacIntel', 'Shift-Mod-x', '⇧⌘X', 'Shift Command X'],
  ['MacIntel', 'Mod-Alt-5', '⌥⌘5', 'Option Command 5'],
  ['MacIntel', 'Ctrl-Space', '⌃Space', 'Control Space'],
])('writes and says keys on %s: %s', async (platform, key, shown, said) => {
  vi.resetModules()
  vi.stubGlobal('navigator', { platform })
  const { nameKey } = await import('../src/editor/shortcuts.js')
  expect(nameKey(key)).toEqual({ shown, said })
})
