import { readFileSync } from 'node:fs'
import react from '@vitejs/plugin-react'
import { defineConfig, type Plugin } from 'vite'

const notices = 'THIRD-PARTY-NOTICES.txt'

/** Vite collects the licences of the npm packages. This adds those of the fonts and of the software in the engine. */
const addNotices: Plugin = {
  name: 'notices',
  generateBundle: {
    order: 'post',
    handler(_options, files) {
      const file = files[notices]
      if (file?.type !== 'asset') throw new Error(`Vite hasn't made ${notices}.`)
      file.source += '\n' + readFileSync(new URL(`../../packages/pdf-template-editor/${notices}`, import.meta.url), 'utf8')
    },
  },
}

export default defineConfig({
  plugins: [react(), addNotices],
  // Works in any folder of a web server.
  base: './',
  build: { license: { fileName: notices } },
})
