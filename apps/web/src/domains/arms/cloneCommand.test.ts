import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { expect, it } from 'vitest'
import { cloneCommand } from './arms'

it('clones a space with the command of the docs, which a test of the server runs', () => {
  const docs = readFileSync('docs/install.md', 'utf8')
  const command = cloneCommand('https://polvo.example.com', 'ID').replace('ID', '<space id>')
  expect(docs.split('\n')).toContain(command)
})

it('stays one command of the same words, whatever the address and the space id hold', () => {
  const words = (hub: string, id: string) => {
    const script = `git() { printf '%s\\n' "$@"; }\n${cloneCommand(hub, id)}`
    return execFileSync('sh', ['-c', script], { encoding: 'utf8' }).trimEnd().split('\n')
  }
  for (const nasty of [`a'b`, 'a b', `'; echo out; '`, '$(echo out)`echo out`', 'a"b\\', '../x?y#z', '-x', 'a\nb']) {
    const [clone, , , , , address, ...more] = words('https://h', nasty)
    expect([clone, more]).toEqual(['clone', []])
    expect(address).toBe(`https://h/git/${encodeURIComponent(nasty)}`)
  }
  const hub = `https://a'b c$(echo out)`
  expect(words(hub, 'x')).toEqual([
    'clone',
    '-c',
    `credential.${hub}.helper=`,
    '-c',
    `credential.${hub}.helper=!PATH="$PATH:$HOME/.local/bin" polvo arm git-credential`,
    `${hub}/git/x`,
  ])
})
