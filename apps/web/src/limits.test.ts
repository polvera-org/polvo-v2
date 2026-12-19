import { describe, expect, it } from 'vitest'
import { readdirSync, readFileSync } from 'node:fs'
import { join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'

const srcRoot = fileURLToPath(new URL('.', import.meta.url))

function walk(dir: string, out: string[] = []) {
  for (const ent of readdirSync(dir, { withFileTypes: true })) {
    const p = join(dir, ent.name)
    if (ent.isDirectory()) walk(p, out)
    else if (/\.(ts|tsx|css)$/.test(ent.name)) out.push(p)
  }
  return out
}

const limit = 500

describe('apps/web/src file line limits', () => {
  it(`no file under src exceeds ${limit} lines`, () => {
    const offenders: string[] = []
    for (const file of walk(srcRoot)) {
      const lines = readFileSync(file, 'utf8').split('\n').length
      if (lines > limit) offenders.push(`${relative(srcRoot, file)} (${lines} lines)`)
    }
    expect(offenders).toEqual([])
  })
})