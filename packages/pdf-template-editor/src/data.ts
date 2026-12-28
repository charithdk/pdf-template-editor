/**
 * The data for a template as JSON. Besides what JSON has, it can contain dates, which become the time on the clock here,
 * and files as bytes, which become Base64.
 */
export async function toJson(data: object | string): Promise<string> {
  if (typeof data === 'string') return data
  const files = new Map<Blob, string>()
  const write = () => {
    // Dates and Node's buffers have already become something else when they are passed on, so `this` is what counts.
    return JSON.stringify(data, function (this: Record<string, unknown>, key: string, value: unknown) {
      const original = this[key]
      if (typeof original === 'bigint') return String(original)
      // JSON would make nothing of it, and nobody would notice that something went wrong.
      if (typeof original === 'number') return Number.isFinite(original) ? original : String(original)
      if (typeof original !== 'object' || original === null) return value
      if (isDate(original)) return localTime(original)
      const bytes = bytesOf(original)
      if (bytes) return toBase64(bytes)
      if (!isBlob(original)) return value
      if (!files.has(original)) files.set(original, '')
      return files.get(original)
    })
  }
  const json = write()
  if (files.size > 0) {
    const load = async (file: Blob) => files.set(file, toBase64(new Uint8Array(await file.arrayBuffer())))
    await Promise.all([...files.keys()].map(load))
    return write()
  }
  // There's no JSON if the data is missing. Then the engine says what it should be.
  return json ?? 'null'
}

/** The content of a file as Base64. Text is written as UTF-8. */
export async function fileToBase64(content: Uint8Array | ArrayBuffer | Blob | string): Promise<string> {
  if (typeof content === 'string') return toBase64(new TextEncoder().encode(content))
  if (typeof content === 'object' && content !== null) {
    const bytes = isBlob(content) ? new Uint8Array(await content.arrayBuffer()) : bytesOf(content)
    if (bytes) return toBase64(bytes)
  }
  throw new TypeError('The content of an attachment has to be a text, a Uint8Array, an ArrayBuffer or a Blob.')
}

// Objects from another window or worker aren't instances of the classes here.
const kindOf = (value: object) => Object.prototype.toString.call(value).slice(8, -1)

const isDate = (value: object): value is Date => kindOf(value) === 'Date'
const isBlob = (value: object): value is Blob => ['Blob', 'File'].includes(kindOf(value))

function bytesOf(value: object): Uint8Array | undefined {
  if (ArrayBuffer.isView(value)) return new Uint8Array(value.buffer, value.byteOffset, value.byteLength)
  return ['ArrayBuffer', 'SharedArrayBuffer'].includes(kindOf(value)) ? new Uint8Array(value as ArrayBuffer) : undefined
}

/** A date like `2026-12-24T14:30:05`. The time zone is that of the computer, as in everything else that shows dates. */
function localTime(date: Date): string {
  if (Number.isNaN(date.getTime())) return String(date)
  const [year, ...others] = [date.getFullYear(), date.getMonth() + 1, date.getDate(), date.getHours(), date.getMinutes(), date.getSeconds()]
  const [month, day, hour, minute, second] = others.map((number) => String(number).padStart(2, '0'))
  return `${String(year).padStart(4, '0')}-${month}-${day}T${hour}:${minute}:${second}`
}

export function toBase64(bytes: Uint8Array): string {
  let text = ''
  // Functions can only have so many arguments.
  for (let i = 0; i < bytes.length; i += 8192) text += String.fromCharCode(...bytes.subarray(i, i + 8192))
  return btoa(text)
}
