import { defineConfig } from 'vitest/config'

const parts = [0, 1, 2, 3]

/** Several processes share the files. */
export default defineConfig({
  test: {
    projects: parts.map((part) => ({
      test: { name: `part ${part + 1}`, env: { PART: `${part}/${parts.length}` }, testTimeout: 60_000 },
    })),
  },
})
