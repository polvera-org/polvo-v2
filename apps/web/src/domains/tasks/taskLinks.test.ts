import { expect, it } from 'vitest'
import type { Doc } from '../../shared/model'
import { addLink, filesOfTask, filesToLink, linkedPath, linkTo } from './taskLinks'

const docs = (...paths: string[]) => paths.map((path) => ({ path, text: '' }) as Doc)
const projects = [{ alias: 'site', path: '/Users/ana/my site' }]

it.each([
  'tasks/a/files/after.png',
  'tasks/a/my notes #2 (50%) [x] é 🎉.md',
  'tasks/b/b.md',
  'wiki/Über uns.md',
  'projects/site/src/a b.ts',
])('links to %s and finds it again', (path) => {
  const href = linkTo(path, 'a', projects)
  expect(href).not.toMatch(/[\s()<>#]/)
  expect(linkedPath(href, 'tasks/a/a.md', projects)).toBe(path)
  const [file] = filesOfTask(addLink('', path.split('/').at(-1)!, href), 'a', docs(path), projects)
  expect(file).toMatchObject({ path, missing: false })
})

it('writes links that people and agents can read', () => {
  expect(linkTo('tasks/a/files/after.png', 'a', projects)).toBe('files/after.png')
  expect(linkTo('wiki/Über uns.md', 'a', projects)).toBe('../../wiki/Über%20uns.md')
  expect(linkTo('projects/site/src/x.ts', 'a', projects)).toBe('/Users/ana/my%20site/src/x.ts')
})

it('reads the paths that agents write', () => {
  const from = 'tasks/a/a.md'
  expect(linkedPath('/workspace/tasks/a/research.md', from, projects)).toBe('tasks/a/research.md')
  expect(linkedPath('/Users/ana/my site/x.ts', from, projects)).toBe('projects/site/x.ts')
  expect(linkedPath('/etc/passwd', from, projects)).toBeNull()
  expect(linkedPath('../../../outside.md', from, projects)).toBeNull()
})

it('adds a link at the end, as one of a list', () => {
  expect(addLink('', 'a.png', 'files/a.png')).toBe('- [a.png](files/a.png)')
  expect(addLink('Text\n', 'a.png', 'files/a.png')).toBe('Text\n\n- [a.png](files/a.png)')
  expect(addLink('Text\n\n- one', 'a.png', 'files/a.png')).toBe('Text\n\n- one\n- [a.png](files/a.png)')
  expect(addLink('', '[a]_b_c.png', 'x')).toBe('- [\\[a\\]\\_b_c.png](x)')
})

it('lists what the description links to, then what is in the folder', () => {
  const body = `See [the page](https://www.example.com/a/), https://example.com/b and [it](files/after.png).

![](files/after.png) [gone](files/gone.pdf) [part](#part) [mail](mailto:a@example.com) [folder](files)

\`[code](files/code.md)\``
  const all = docs('tasks/a/a.md', 'tasks/a/comments.jsonl', 'tasks/a/research.md', 'tasks/a/files/after.png', 'tasks/b/b.md')
  expect(filesOfTask(body, 'a', all, [])).toEqual([
    { name: 'the page', url: 'https://www.example.com/a/' },
    { name: 'example.com/b', url: 'https://example.com/b' },
    { name: 'after.png', path: 'tasks/a/files/after.png', missing: false, inFolder: 'files/after.png' },
    { name: 'gone.pdf', path: 'tasks/a/files/gone.pdf', missing: true, inFolder: undefined },
    { name: 'research.md', path: 'tasks/a/research.md', missing: false, inFolder: 'research.md' },
  ])
})

it('offers the files of the task first, and those of agents last', () => {
  const all = docs(
    'agents/polvo/SOUL.md',
    'notes.md',
    'projects/site/x.ts',
    'skills/a/SKILL.md',
    'tasks/a/a.md',
    'tasks/a/comments.jsonl',
    'tasks/a/research.md',
    'tasks/b/b.md',
    'wiki/Home.md',
  )
  expect(filesToLink(all, 'a').map(({ path }) => path)).toEqual([
    'tasks/a/research.md',
    'wiki/Home.md',
    'projects/site/x.ts',
    'tasks/b/b.md',
    'notes.md',
    'skills/a/SKILL.md',
    'agents/polvo/SOUL.md',
  ])
})
