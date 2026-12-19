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

const fileLimit = 500
const bodyLimit = 100

function functionBodyOffenders(file: string): string[] {
  const src = readFileSync(file, 'utf8')
  const lines = src.split('\n')
  const out: string[] = []
  const patterns = [
    /export\s+function\s+(\w+)/g,
    /export\s+const\s+(\w+)\s*=\s*(?:async\s*)?\(/g,
    /function\s+(\w+)\s*\(/g,
  ]
  const seen = new Set<string>()
  for (let i = 0; i < lines.length; i++) {
    for (const pat of patterns) {
      pat.lastIndex = 0
      const m = pat.exec(lines[i])
      if (!m) continue
      const name = m[1]
      const key = `${i}:${name}`
      if (seen.has(key)) continue
      seen.add(key)
      let j = i
      let depth = 0
      let started = false
      let parens = 0
      let bodyStarted = false
      for (; j < lines.length; j++) {
        for (const ch of lines[j]) {
          if (!bodyStarted) {
            if (ch === '(') parens++
            else if (ch === ')') parens = Math.max(0, parens - 1)
            else if (ch === '{' && parens === 0) bodyStarted = true
            if (!bodyStarted) continue
          }
          if (ch === '{') {
            depth++
            started = true
          }
          if (ch === '}') depth--
        }
        if (started && depth === 0) break
      }
      const len = j - i + 1
      if (len > bodyLimit) out.push(`${relative(srcRoot, file)}:${i + 1} ${name} (${len} lines)`)
    }
  }
  return out
}

describe('apps/web/src file line limits', () => {
  it(`no file under src exceeds ${fileLimit} lines`, () => {
    const offenders: string[] = []
    for (const file of walk(srcRoot)) {
      const lines = readFileSync(file, 'utf8').split('\n').length
      if (lines > fileLimit) offenders.push(`${relative(srcRoot, file)} (${lines} lines)`)
    }
    expect(offenders).toEqual([])
  })

  it(`no function body under src exceeds ${bodyLimit} lines`, () => {
    const offenders: string[] = []
    for (const file of walk(srcRoot)) {
      if (!/\.(ts|tsx)$/.test(file)) continue
      offenders.push(...functionBodyOffenders(file))
    }
    expect(offenders).toEqual([])
  })
})