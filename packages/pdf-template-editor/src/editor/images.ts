import { toBase64 } from '../data.js'
import { isDrawing } from '../drawings.js'

/** In points. */
export interface ImageSize {
  width: number
  height: number
}

/** An image in a format that the engine knows. */
export interface ImageFile {
  file: Uint8Array
  /** Only if the file itself doesn't say it. */
  size?: ImageSize
}

/** The most pixels in one direction if an image has to be drawn anew. */
const MOST_PIXELS = 4000
/** How much finer drawings are than the screen, so that they still look sharp in print. */
const DRAWING_SCALE = 3
/** One pixel in points. */
const PIXEL = 0.75
/** The most bytes that a packed drawing can hold, as in the engine. A small file could fill all of the memory otherwise. */
const MOST_UNPACKED = 100_000_000

/** Reads an image file. PNG, JPEG and SVG files stay as they are, and all others are converted. */
export async function readImage(blob: Blob): Promise<ImageFile> {
  const file = await unpacked(blob)
  const isPng = file[0] === 0x89 && file[1] === 0x50
  const isJpeg = file[0] === 0xff && file[1] === 0xd8
  return isPng || isJpeg || isDrawing(file) ? { file } : drawImage(blob)
}

/** Lets the browser draw an image, because it can show more than PDFs can have. It may also know the size already. */
export async function drawImage(blob: Blob, size?: ImageSize): Promise<ImageFile> {
  const original = await unpacked(blob)
  const isSvg = isDrawing(original)
  // Chrome and Safari don't give out drawings with parts in HTML if they have an address of the other kind.
  const address = isSvg ? `data:image/svg+xml;base64,${toBase64(original)}` : URL.createObjectURL(blob)
  try {
    const image = new Image()
    image.src = address
    await image.decode()
    const width = size ? size.width / PIXEL : image.naturalWidth || 300
    const height = size ? size.height / PIXEL : image.naturalHeight || 150
    const scale = Math.min(isSvg ? DRAWING_SCALE : 1, MOST_PIXELS / Math.max(width, height, 1))
    const canvas = document.createElement('canvas')
    canvas.width = Math.max(1, Math.round(width * scale))
    canvas.height = Math.max(1, Math.round(height * scale))
    const context = canvas.getContext('2d')!
    context.drawImage(image, 0, 0, canvas.width, canvas.height)
    const isPhoto = /jpe?g|webp|avif|hei[cf]/.test(blob.type) && isOpaque(context)
    const type = isPhoto ? 'image/jpeg' : 'image/png'
    const result = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, type, 0.92))
    if (!result) throw new Error('This image can’t be read.')
    const file = new Uint8Array(await result.arrayBuffer())
    return { file, size: { width: width * PIXEL, height: height * PIXEL } }
  } finally {
    if (!isSvg) URL.revokeObjectURL(address)
  }
}

/** The content of an image file. SVG files can be packed. */
async function unpacked(blob: Blob): Promise<Uint8Array> {
  const file = new Uint8Array(await blob.arrayBuffer())
  if (file[0] !== 0x1f || file[1] !== 0x8b) return file
  const content = new Blob([file]).stream().pipeThrough(new DecompressionStream('gzip')).getReader()
  const parts: Uint8Array<ArrayBuffer>[] = []
  let length = 0
  for (let part = await content.read(); !part.done; part = await content.read()) {
    parts.push(part.value)
    length += part.value.length
    if (length > MOST_UNPACKED) {
      void content.cancel()
      throw new Error('This image is too large.')
    }
  }
  return new Uint8Array(await new Blob(parts).arrayBuffer())
}

function isOpaque(context: CanvasRenderingContext2D): boolean {
  const { data } = context.getImageData(0, 0, context.canvas.width, context.canvas.height)
  for (let i = 3; i < data.length; i += 4) if (data[i]! < 255) return false
  return true
}

/** Gets the image that pasted text refers to. */
export async function loadImage(address: string): Promise<Blob> {
  const [, type, isBase64, data] = /^data:([^;,]*)[^,]*?(;base64)?,(.*)$/s.exec(address) ?? []
  if (data !== undefined && isBase64) {
    return new Blob([Uint8Array.from(atob(data), (letter) => letter.charCodeAt(0))], { type })
  }
  if (data !== undefined) {
    const parts = data.split(/%([\da-f]{2})/i)
    return new Blob(parts.map((part, i) => (i % 2 === 1 ? Uint8Array.of(parseInt(part, 16)) : part)), { type })
  }
  const response = await fetch(address, { credentials: 'omit', signal: AbortSignal.timeout(5000) })
  if (!response.ok) throw new Error(`The image could not be loaded: ${response.status}`)
  return response.blob()
}

/**
 * The images in a text that was copied in Word. Its HTML only has the names of files that web pages can't read, but it
 * also puts the same text into the clipboard as RTF, with the images in it. Formats that browsers don't know are left
 * undefined.
 */
export function imagesFromRtf(rtf: string): (Blob | undefined)[] {
  return rtf
    .split('\\shppict')
    .slice(1)
    .map((part) => {
      const [, type, data] = /\\(png|jpeg)blip[^{}]*?(?:\{[^{}]*\}\s*)*([\da-f\s]{16,})\}/i.exec(part) ?? []
      const bytes = data?.replace(/\s+/g, '').match(/../g)
      if (!bytes) return undefined
      return new Blob([Uint8Array.from(bytes, (byte) => parseInt(byte, 16))], { type: `image/${type}` })
    })
}
