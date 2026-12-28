import type { BarcodeKind } from '../types.js'

export interface KindInfo {
  name: string
  /** What it can hold, in a few words. */
  holds: string
  /** What a new one has in it. */
  example: string
  /** Whether nothing fits in except a number of a certain length. */
  isNumber?: boolean
  /** How large a new one is, in points. */
  size: { width: number; height: number }
}

export const barcodeKinds: Record<BarcodeKind, KindInfo> = {
  qr: { name: 'QR code', holds: 'any text', example: 'https://example.com', size: { width: 72, height: 72 } },
  'code-128': { name: 'Code 128', holds: 'letters and digits', example: 'EXAMPLE', size: { width: 140, height: 45 } },
  'code-39': { name: 'Code 39', holds: 'capitals and digits', example: 'EXAMPLE', size: { width: 180, height: 45 } },
  'ean-13': { name: 'EAN-13', holds: '13 digits', example: '2000000000008', isNumber: true, size: { width: 90, height: 60 } },
  'ean-8': { name: 'EAN-8', holds: '8 digits', example: '20000004', isNumber: true, size: { width: 64, height: 50 } },
  'upc-a': { name: 'UPC-A', holds: '12 digits', example: '200000000004', isNumber: true, size: { width: 90, height: 60 } },
  'itf-14': { name: 'ITF-14', holds: '14 digits', example: '20000000000004', isNumber: true, size: { width: 160, height: 50 } },
}
