import { expect, it } from 'vitest'
import type { ToolRecord } from '../../api/types'
import { groupWords, inputLines, toolTime, toolWords } from './toolWords'

const tool = (name: string, input: unknown = {}, start = 0, end = 0): ToolRecord => ({
  tool_call_id: `${name}-${start}`,
  run_id: 'r',
  name,
  input,
  started_at: new Date(start).toISOString(),
  finished_at: new Date(end).toISOString(),
})

it.each([
  ['bash', { command: 'git diff --stat' }, 'Checking what changed'],
  ['Bash', { command: 'ls', description: 'list the notes' }, 'List the notes'],
  ['bash', { command: 'python3 x.py' }, 'Running a command'],
  ['file_read', { path: '/workspace/wiki/index.md' }, 'Reading index.md'],
  ['Read', { file_path: 'index.md' }, 'Reading index.md'],
  ['edit', { description: 'Edit notes' }, 'Edit notes'],
  ['list_dir', { path: 'wiki/' }, 'Looking in wiki'],
  ['grep', { pattern: 'invoice' }, 'Searching the files for “invoice”'],
  ['WebFetch', { url: 'https://example.com/a?b' }, 'Reading example.com'],
  ['mcp__polvo__wiki_search', { query: 'pricing' }, 'Searching the wiki for “pricing”'],
  ['file_delete', { path: 'old/notes.md' }, 'Delete notes.md'],
  ['create_agent', { name: 'Ada' }, 'Create agent'],
  // A call saved before Polvo kept the input.
  ['list_dir', null, 'Looking through the files'],
])('%s %j reads as "%s"', (name, input, words) => {
  expect(toolWords(tool(name, input))).toBe(words)
})

it('says what a group of calls did', () => {
  const read = (path: string, start: number) => tool('Read', { file_path: path }, start)
  expect(groupWords([tool('bash'), tool('bash'), read('a', 1), read('a', 2), read('b', 3)])).toBe(
    'Ran 2 commands, read 2 files',
  )
})

it('says how long calls took', () => {
  expect(toolTime([tool('bash', {}, 0, 20)])).toBe('<0.1s')
  expect(toolTime([tool('bash', {}, 0, 1_000), tool('bash', {}, 2_000, 13_200)])).toBe('13s')
  expect(toolTime([tool('bash', {}, 0, 95_000)])).toBe('1m 35s')
})

it('shows an input as lines, not as JSON', () => {
  expect(inputLines({ query: 'a', max_results: 2, tags: ['x', 'y'], plan: 'one\ntwo' })).toBe(
    'query: a\nmax results: 2\ntags:\n  - x\n  - y\nplan:\n  one\n  two',
  )
})
