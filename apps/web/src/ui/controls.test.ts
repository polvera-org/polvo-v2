import { expect, it } from 'vitest'
import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const srcRoot = fileURLToPath(new URL('..', import.meta.url))

// The themed controls live in ui/. Anywhere else, use them: a native control ignores the theme.
it('uses the controls in ui/ instead of raw buttons, inputs, textareas, selects and labels', () => {
  const offenders = readdirSync(srcRoot, { recursive: true, encoding: 'utf8' })
    .filter((path) => path.endsWith('.tsx') && !path.startsWith('ui/'))
    .flatMap((path) =>
      readFileSync(join(srcRoot, path), 'utf8')
        .split('\n')
        .flatMap((line, index) => (/<(button|input|textarea|select|label)[\s>]/.test(line) ? [`${path}:${index + 1}`] : [])),
    )
  expect(offenders).toEqual([])
})
