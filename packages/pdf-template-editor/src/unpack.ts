/** Restores a file that `scripts/generate.mjs` has put into a JavaScript module. */
export async function unpack(file: string): Promise<Uint8Array<ArrayBuffer>> {
  const packed = Uint8Array.from(atob(file), (letter) => letter.charCodeAt(0))
  const stream = new Blob([packed]).stream().pipeThrough(new DecompressionStream('gzip'))
  return new Uint8Array(await new Response(stream).arrayBuffer())
}

/** Loads something on first use and keeps it. After a failure, such as a lost connection, the next use tries again. */
export function once<T>(load: () => Promise<T>): () => Promise<T> {
  let result: Promise<T> | undefined
  return () => {
    result ??= load().catch((error: unknown) => {
      result = undefined
      throw error
    })
    return result
  }
}
