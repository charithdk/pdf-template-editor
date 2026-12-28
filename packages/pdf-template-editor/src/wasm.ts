import { PdfTemplateError } from './error.js'
import { once, unpack } from './unpack.js'

type Argument = number | boolean | string | Uint8Array

const encoder = new TextEncoder()
const decoder = new TextDecoder()

/** Compiles a WebAssembly file that comes with the package, when it's needed for the first time. */
export function compiled(load: () => Promise<{ default: string[] }>): () => Promise<WebAssembly.Module> {
  return once(async () => {
    const [file] = (await load()).default
    return WebAssembly.compile(await unpack(file!))
  })
}

/** A running WebAssembly module. See `engine/src/wire.rs` for how data goes in and out. */
export class Module {
  /** Whether it has made a mistake of its own. It can't be used any more then. */
  hasFailed = false
  readonly #name: string
  readonly #wasm: Record<string, (...args: number[]) => number>
  readonly #memory: WebAssembly.Memory

  /** The names of all functions start with that of the module. */
  constructor(name: string, { exports }: WebAssembly.Instance) {
    this.#name = name
    this.#wasm = exports as Record<string, (...args: number[]) => number>
    this.#memory = exports.memory as WebAssembly.Memory
  }

  /** Calls the module. It throws a `PdfTemplateError` for mistakes, and any other error if the module itself failed. */
  call(name: string, ...args: Argument[]): Uint8Array<ArrayBuffer> {
    let reply: number
    try {
      const numbers = args.flatMap((arg) => {
        if (typeof arg === 'number') return arg
        if (typeof arg === 'boolean') return Number(arg)
        return this.#give(typeof arg === 'string' ? encoder.encode(arg) : arg)
      })
      reply = this.#run(name, ...numbers) >>> 0
    } catch (cause) {
      this.hasFailed = true
      const reason = this.#run(`${this.#name}_failure`) >>> 0
      const message = reason ? decoder.decode(this.#read(reason).content) : ''
      throw new Error(`The PDF ${this.#name} failed. ${message}`, { cause })
    }
    const { content, failed } = this.#read(reply)
    this.#run(`${this.#name}_free`, reply, content.length + 8)
    if (failed) {
      const { code, message, problems } = JSON.parse(decoder.decode(content))
      throw new PdfTemplateError(code, message, problems)
    }
    return content
  }

  text(name: string, ...args: Argument[]): string {
    return decoder.decode(this.call(name, ...args))
  }

  json<T>(name: string, ...args: Argument[]): T {
    return JSON.parse(this.text(name, ...args)) as T
  }

  #run(name: string, ...numbers: number[]): number {
    return this.#wasm[name]!(...numbers)
  }

  #give(content: Uint8Array): number[] {
    const pointer = this.#run(`${this.#name}_alloc`, content.length) >>> 0
    new Uint8Array(this.#memory.buffer, pointer, content.length).set(content)
    return [pointer, content.length]
  }

  #read(reply: number): { content: Uint8Array<ArrayBuffer>; failed: boolean } {
    const header = new DataView(this.#memory.buffer, reply, 8)
    const content = new Uint8Array(this.#memory.buffer, reply + 8, header.getUint32(0, true)).slice()
    return { content, failed: header.getUint32(4, true) !== 0 }
  }
}
