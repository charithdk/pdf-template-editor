import { spawn, type ChildProcess } from 'node:child_process'
import type { Hands } from './hands.js'

/** How the WebDriver standard writes keys that don't stand for a letter. */
const keys: Record<string, string> = {
  Mod: '\uE03D',
  Alt: '\uE00A',
  Shift: '\uE008',
  Enter: '\uE006',
  Tab: '\uE004',
  Escape: '\uE00C',
  Backspace: '\uE003',
  Delete: '\uE017',
  End: '\uE010',
  Home: '\uE011',
  ArrowLeft: '\uE012',
  ArrowUp: '\uE013',
  ArrowRight: '\uE014',
  ArrowDown: '\uE015',
}

const wait = (time: number) => new Promise((resolve) => setTimeout(resolve, time))

/**
 * Safari itself, through the driver that comes with macOS. Playwright only has its own build of WebKit, which takes keys
 * in another way. Safari has to allow this once: `sudo safaridriver --enable`.
 */
export class Safari implements Hands {
  readonly #driver: ChildProcess
  readonly #url: string

  private constructor(driver: ChildProcess, url: string) {
    this.#driver = driver
    this.#url = url
  }

  static async start(): Promise<Safari> {
    const port = 4175
    const url = `http://localhost:${port}`
    const driver = spawn('safaridriver', ['--port', String(port)], { stdio: 'inherit' })
    for (let i = 0; i < 50; i++) {
      if (await fetch(`${url}/status`).then((response) => response.ok, () => false)) break
      await wait(200)
    }
    const capabilities = { alwaysMatch: { browserName: 'safari' } }
    const { sessionId } = (await send(`${url}/session`, { capabilities })) as { sessionId: string }
    const safari = new Safari(driver, `${url}/session/${sessionId}`)
    await safari.#send('window/rect', { width: 1280, height: 1000 })
    return safari
  }

  async stop(): Promise<void> {
    await fetch(this.#url, { method: 'DELETE' })
    this.#driver.kill()
  }

  #send(command: string, body: object): Promise<unknown> {
    return send(`${this.#url}/${command}`, body)
  }

  async open(url: string): Promise<void> {
    await this.#send('url', { url })
  }

  async press(names: string): Promise<void> {
    // The driver swallows ⌘+Home. With ⌘+↑, the usual keys for this on a Mac, it doesn't.
    const usual = names === 'Mod+Home' ? 'Mod+ArrowUp' : names
    const values = usual.split('+').map((name) => keys[name] ?? name)
    const down = values.map((value) => ({ type: 'keyDown', value }))
    const up = [...values].reverse().map((value) => ({ type: 'keyUp', value }))
    await this.#act({ type: 'key', id: 'keyboard', actions: [...down, ...up] })
  }

  async type(text: string, pause: number = 0): Promise<void> {
    const actions = [...text].flatMap((value) => [
      { type: 'keyDown', value },
      { type: 'keyUp', value },
      ...(pause ? [{ type: 'pause', duration: pause }] : []),
    ])
    await this.#act({ type: 'key', id: 'keyboard', actions })
  }

  async click(x: number, y: number, times: number = 1): Promise<void> {
    const click = [
      { type: 'pointerDown', button: 0 },
      { type: 'pointerUp', button: 0 },
    ]
    await this.#point([moveTo([x, y]), ...Array.from({ length: times }, () => click).flat()])
  }

  async drag([start, ...points]: [x: number, y: number][]): Promise<void> {
    await this.#point([
      moveTo(start!),
      { type: 'pointerDown', button: 0 },
      ...points.map(moveTo),
      { type: 'pointerUp', button: 0 },
    ])
  }

  #point(actions: object[]): Promise<void> {
    return this.#act({ type: 'pointer', id: 'mouse', parameters: { pointerType: 'mouse' }, actions })
  }

  async #act(source: object): Promise<void> {
    await this.#send('actions', { actions: [source] })
  }

  async evaluate<Result>(run: (argument?: never) => Result, argument?: unknown): Promise<Result> {
    const script = `return (${run}).apply(null, arguments)`
    return (await this.#send('execute/sync', { script, args: argument === undefined ? [] : [argument] })) as Result
  }
}

const moveTo = ([x, y]: [x: number, y: number]) => ({
  type: 'pointerMove',
  origin: 'viewport',
  duration: 50,
  x: Math.round(x),
  y: Math.round(y),
})

async function send(url: string, body: object): Promise<unknown> {
  const response = await fetch(url, { method: 'POST', body: JSON.stringify(body) })
  const { value } = (await response.json()) as { value: unknown }
  if (response.ok) return value
  const { error, message } = value as { error: string; message: string }
  throw new Error(`Safari says “${error}”: ${message}`)
}
