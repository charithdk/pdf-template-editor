import type { Page } from '@playwright/test'

/** Something that shows a page and can run functions in it. */
export interface Screen {
  evaluate<Result>(run: () => Result): Promise<Result>
}

/** What a person does at the computer. Playwright does it in most browsers, and Apple's own driver in Safari. */
export interface Hands extends Screen {
  /** A key such as `Enter`, or several at once such as `Mod+Shift+z`. `Mod` is ⌘ on a Mac and Ctrl elsewhere. */
  press(keys: string): Promise<void>
  /** `pause` is the time between two letters, in milliseconds. */
  type(text: string, pause?: number): Promise<void>
  click(x: number, y: number, times?: number): Promise<void>
  /** Moves the mouse from the first point to all others with the button down. */
  drag(points: [x: number, y: number][]): Promise<void>
  evaluate<Argument, Result>(run: (argument: Argument) => Result, argument: Argument): Promise<Result>
  evaluate<Result>(run: () => Result): Promise<Result>
}

export const handsOn = (page: Page): Hands => ({
  press: (keys) => page.keyboard.press(keys.replace('Mod', 'ControlOrMeta')),
  type: (text, pause) => page.keyboard.type(text, { delay: pause }),
  click: (x, y, times) => page.mouse.click(x, y, { clickCount: times }),
  async drag([start, ...points]) {
    await page.mouse.move(...start!)
    await page.mouse.down()
    for (const point of points) await page.mouse.move(...point, { steps: 3 })
    await page.mouse.up()
  },
  evaluate: (run: (argument?: unknown) => unknown, argument?: unknown) => page.evaluate(run, argument) as never,
})
