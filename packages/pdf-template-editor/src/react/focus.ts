import type { KeyboardEvent } from 'react'

// How the keyboard goes through the tools, the small windows and the parts of the editor.

const focusable = 'button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled)'

/** What belongs together, so that Tab only stops there once, and the arrow keys go through it. */
const groups = '[role=menu], .pte-swatches, .pte-grid, .pte-tiles'

const isUsable = (element: Element) => element.matches(focusable) && element.getClientRects().length > 0

export function focus(element: HTMLElement | null | undefined): void {
  element?.focus()
  if (element instanceof HTMLInputElement) element.select()
}

/** Starts with what is chosen in a small window, or else with the first thing in it. If there's only text, that's read. */
export function focusFirst(element: HTMLElement): void {
  const chosen = element.querySelector<HTMLElement>('[data-autofocus], [aria-checked=true], [aria-pressed=true]')
  focus(chosen ?? [...element.querySelectorAll<HTMLElement>(focusable)].find(isUsable) ?? element)
}

/**
 * If what has the focus disappears with a click, such as an entry of a list with its button "Remove", the focus goes to what
 * comes next. Otherwise it would be nowhere, and Tab would start at the top of the page again.
 */
export function keepFocus(root: Element, goToText: () => void): void {
  const focused = document.activeElement as HTMLElement | null
  if (!focused || !root.contains(focused)) return
  const part = focused.closest<HTMLElement>('.pte-popover, .pte-find, .pte-panel')
  const controls = part ? [...part.querySelectorAll<HTMLElement>(focusable)] : []
  const details = focused.closest('.pte-details')
  const entry = details?.closest('li')
  const entries = entry?.parentElement?.children
  const place = entry ? [...entries!].indexOf(entry) : -1
  // By then, everything has changed that changes with the click.
  requestAnimationFrame(() => {
    if (isUsable(focused) || ![focused, document.body, null].includes(document.activeElement as HTMLElement | null)) return
    const index = controls.indexOf(focused)
    // When an entry of a list goes, the next one is in its place.
    const instead = details?.isConnected === false ? entries![place] : undefined
    const others = [...controls.slice(index + 1), ...controls.slice(0, index).reverse()]
    const next = [...(instead?.querySelectorAll<HTMLElement>(focusable) ?? []), ...others].find(isUsable)
    if (next) focus(next)
    else if (part?.matches(':popover-open')) focusFirst(part)
    else goToText()
  })
}

// In a menu or grid

/**
 * Lets the arrow keys go from one button to the next. In a grid, up and down go to other rows. In a menu, a letter goes to
 * the next entry that starts with it.
 */
export function moveFocus(event: KeyboardEvent<HTMLElement>, columns: number = 1): void {
  const { key, altKey, ctrlKey, metaKey } = event
  const buttons = [...event.currentTarget.querySelectorAll<HTMLElement>('button:not(:disabled)')]
  const current = buttons.indexOf(event.target as HTMLElement)
  if (current < 0 || altKey || ctrlKey || metaKey) return
  const steps: Record<string, number> = { ArrowUp: -columns, ArrowDown: columns }
  if (columns > 1) Object.assign(steps, { ArrowLeft: -1, ArrowRight: 1 })
  const step = steps[key]
  let next = key === 'Home' ? 0 : key === 'End' ? buttons.length - 1 : step && current + step
  if (columns === 1 && /^[\p{L}\p{N}]$/u.test(key)) {
    const startsWithIt = (button: HTMLElement) => button.textContent!.trim().toLowerCase().startsWith(key.toLowerCase())
    const found = [...buttons.slice(current + 1), ...buttons.slice(0, current)].find(startsWithIt)
    next = found && buttons.indexOf(found)
  }
  if (next === undefined) return
  event.preventDefault()
  buttons[Math.max(0, Math.min(buttons.length - 1, next))]!.focus()
}

// In a small window

/** Keeps Tab inside. If there's nothing but a menu, it closes. */
export function goRound(event: KeyboardEvent<HTMLElement>, close: () => void): void {
  const target = event.target as HTMLElement
  if (event.key !== 'Tab' || event.altKey || event.ctrlKey || event.metaKey) return
  // It can be in another small window.
  event.stopPropagation()
  // Tab also goes from the day to the month. There's always something behind a date.
  if (target.matches('[type=date], [type=datetime-local]')) return
  event.preventDefault()
  const stopOf = (element: HTMLElement) => element.closest<HTMLElement>(groups) ?? element
  const inside = [...event.currentTarget.querySelectorAll<HTMLElement>(focusable)].filter(isUsable)
  const stops = [...new Set(inside.map(stopOf))]
  if (stops.length === 1 && stops[0]!.matches('[role=menu]')) return close()
  const current = stops.indexOf(stopOf(target))
  const from = current < 0 && event.shiftKey ? 0 : current
  const next = stops[(from + (event.shiftKey ? -1 : 1) + stops.length) % stops.length]
  if (!next || next === stops[current]) return
  if (next.matches(groups)) focusFirst(next)
  else focus(next)
}

// In a row of tools

/** What is in the small windows below them doesn't count. */
const toolsIn = (row: Element) =>
  [...row.querySelectorAll<HTMLElement>('button, input, select')].filter((tool) => !tool.closest('.pte-popover'))

/** Whether it's the one tool of its row that Tab leads to. */
const isStop = (tool: HTMLElement) => tool.getAttribute('tabindex') === '0'

/** Lets Tab lead to only one tool of a row: the one that had the focus last, or else the first one. */
export function keepOneStop(row: Element, focused?: EventTarget): void {
  const tools = toolsIn(row)
  const wanted = tools.find((tool) => tool === focused) ?? tools.find(isStop)
  const stop = wanted && isUsable(wanted) ? wanted : tools.find(isUsable)
  for (const tool of tools) {
    const next = tool === stop ? '0' : '-1'
    if (tool.getAttribute('tabindex') !== next) tool.setAttribute('tabindex', next)
  }
}

/** Goes from one tool to the next. The arrow down opens a small window. */
export function goThroughTools(event: KeyboardEvent<HTMLElement>): void {
  const { key, altKey, ctrlKey, metaKey, shiftKey, currentTarget: row } = event
  const tool = event.target as HTMLElement
  if (tool.closest('.pte-popover') || altKey || ctrlKey || metaKey || shiftKey) return
  if (key === 'ArrowDown' && tool.hasAttribute('aria-haspopup')) {
    event.preventDefault()
    return tool.click()
  }
  // In a field, the keys go through what somebody has just typed.
  if (tool.matches('[data-changed]')) return
  const tools = toolsIn(row).filter(isUsable)
  const index = tools.indexOf(tool)
  const next = { ArrowLeft: index - 1, ArrowRight: index + 1, Home: 0, End: tools.length - 1 }[key]
  if (next === undefined || index < 0) return
  event.preventDefault()
  focus(tools[(next + tools.length) % tools.length])
}

// From one part of the editor to the next

/** Closes the small windows, because the focus goes somewhere else. */
function closeWindows(root: Element): void {
  for (const window of root.querySelectorAll<HTMLElement>('.pte-popover:popover-open')) window.hidePopover()
}

/** Goes to the tools for what is selected or for the header, or else to the first row. From there, it goes to the next row. */
export function goToTools(root: Element): void {
  const rows = [...root.querySelectorAll('.pte-tools')]
  const current = rows.findIndex((row) => row.contains(document.activeElement))
  closeWindows(root)
  const special = root.querySelector('.pte-context, .pte-story-tools')
  if (current < 0 && special) focus(toolsIn(special).find(isUsable))
  else focus(toolsIn(rows[(current + 1) % rows.length]!).find(isStop))
}

/** Goes to the next part of the editor, or to the one before: from the tools to the text, and on to the panel. */
export function goToPart(root: Element, direction: 1 | -1, goToText: () => void): void {
  const parts = [...root.querySelectorAll('.pte-tools, .pte-scroller, .pte-find, .pte-status, .pte-panel')]
  const current = parts.findIndex((part) => part.contains(document.activeElement))
  closeWindows(root)
  const from = current < 0 && direction < 0 ? 0 : current
  const next = parts[(from + direction + parts.length) % parts.length]!
  if (next.matches('.pte-scroller')) return goToText()
  const chosen = next.querySelector<HTMLElement>('[role=tab][aria-selected=true]')
  focus(chosen ?? toolsIn(next).find(next.matches('.pte-tools') ? isStop : isUsable))
}
