import { defineConfig } from 'tsdown'

export default defineConfig({
  entry: { index: 'src/index.ts', generate: 'src/generate.ts' },
  format: 'esm',
  platform: 'neutral',
  target: 'es2022',
  dts: true,
  sourcemap: false,
  copy: [{ from: 'src/styles.css', to: 'dist' }],
})
