import { Assets } from '../src/assets.js'
import { printer, type Print } from '../src/editor/formats.js'
import { Engine } from '../src/engine.js'

const engine = await Engine.start(new Assets(), { withPdfs: false })

/** Prints values in English, unless it's another language. */
export const print: Print = printer(engine, 'en')

export const printIn = (language: string): Print => printer(engine, language)
