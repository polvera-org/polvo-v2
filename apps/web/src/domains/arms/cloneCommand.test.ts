import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { expect, it } from 'vitest'
import { cloneCommand, folderName } from './arms'

it('clones a space with the command of the docs, which a test of the server runs', () => {
  const docs = readFileSync('docs/install.md', 'utf8')
  // The docs leave the folder to the reader.
  const command = cloneCommand('https://polvo.example.com', { id: 'ID', name: 'NAME' })
    .replace('ID', '<space id>')
    .replace(" 'NAME'", '')
  expect(docs.split('\n')).toContain(command)
})

it('stays one command of the same words, whatever the address and the space id hold', () => {
  const words = (hub: string, id: string, name = 'First') => {
    const script = `git() { printf '%s\\n' "$@"; }\n${cloneCommand(hub, { id, name })}`
    return execFileSync('sh', ['-c', script], { encoding: 'utf8' }).trimEnd().split('\n')
  }
  for (const nasty of [`a'b`, 'a b', `'; echo out; '`, '$(echo out)`echo out`', 'a"b\\', '../x?y#z', '-x', 'a\nb']) {
    const [clone, , , , , address, folder, ...more] = words('https://h', nasty, nasty)
    expect([clone, folder, more]).toEqual(['clone', folderName({ id: nasty, name: nasty }), []])
    expect(address).toBe(`https://h/git/${encodeURIComponent(nasty)}`)
  }
  const hub = `https://a'b c$(echo out)`
  expect(words(hub, 'x')).toEqual([
    'clone',
    '-c',
    `credential.${hub}.helper=`,
    '-c',
    `credential.${hub}.helper=!PATH="$HOME/.local/bin:$PATH" polvo arm git-credential`,
    `${hub}/git/x`,
    'First',
  ])
})

it.each([
  ['Home lab', 'Home-lab'],
  ["Ana's space", 'Ana-s-space'],
  ['$(rm -rf ~)', 'rm-rf'],
  ['../work/notes', 'work-notes'],
  ['--upload-pack=x', 'upload-pack-x'],
  ['Café 2', 'Café-2'],
  ['Cafe\u0301', 'Cafe\u0301'],
  ['Проект 東京', 'Проект-東京'],
  ['हिन्दी', 'हिन्दी'],
  ['Love ❤️', 'Love'],
  ['!?*. ❤️', 'space-id'],
  ['', 'space-id'],
  // A file name holds 255 bytes, and a letter can take four.
  [`${'𠀋'.repeat(59)} more`, '𠀋'.repeat(59)],
])('names the folder of the space %j %j', (name, folder) => {
  expect(folderName({ id: 'space-id', name })).toBe(folder)
})
