import { expect, it } from 'vitest'
import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const srcRoot = fileURLToPath(new URL('.', import.meta.url))

// A prompt to look for a second responsibility, not a target. Never split a file only to pass.
const fileLimit = 800

it(`no source file exceeds ${fileLimit} lines`, () => {
  const offenders = readdirSync(srcRoot, { recursive: true, encoding: 'utf8' })
    .filter((path) => /\.(ts|tsx|css)$/.test(path))
    .map((path) => `${path} (${readFileSync(join(srcRoot, path), 'utf8').split('\n').length} lines)`)
    .filter((entry) => Number(/\((\d+) lines\)$/.exec(entry)![1]) > fileLimit)
  expect(offenders).toEqual([])
})
