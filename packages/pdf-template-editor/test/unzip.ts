import { inflateRawSync } from 'node:zlib'

/** The files in a ZIP archive by their names. */
export function unzip(archive: Uint8Array): Map<string, Buffer> {
  const zip = Buffer.from(archive)
  const files = new Map<string, Buffer>()
  // The list of all files comes at the end. The last thing in the archive says where.
  for (let at = zip.readUInt32LE(zip.length - 6); zip.toString('latin1', at, at + 4) === 'PK\x01\x02'; ) {
    const [length, extra, comment] = [28, 30, 32].map((offset) => zip.readUInt16LE(at + offset)) as [number, number, number]
    const start = zip.readUInt32LE(at + 42)
    const from = start + 30 + zip.readUInt16LE(start + 26) + zip.readUInt16LE(start + 28)
    const data = zip.subarray(from, from + zip.readUInt32LE(at + 20))
    files.set(zip.toString('utf8', at + 46, at + 46 + length), zip.readUInt16LE(at + 10) === 0 ? data : inflateRawSync(data))
    at += 46 + length + extra + comment
  }
  return files
}
