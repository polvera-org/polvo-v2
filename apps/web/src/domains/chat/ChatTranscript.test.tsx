import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import { createInitialThreadState } from '../../api/reducer'
import type { MessageRecord, RunOutcome, RunRecord, ToolRecord } from '../../api/types'
import type { Agent } from '../../shared/model'
import { ChatTranscript } from './ChatTranscript'

const message = (run: string, id: string, role: 'user' | 'assistant', created_at = '') =>
  ({ id, run_id: run, role, text: id, created_at }) as MessageRecord
const run = (id: string, outcome: RunOutcome) => ({ id, outcome }) as RunRecord
const files = (run_id: string) => ({
  run_id,
  agent_id: 'ada',
  items: [{ kind: 'memory' as const, action: 'saved' as const, path: `memory/${run_id}.md` }],
})
const tool = (run_id: string, name = `tool-${run_id}`, started_at = '1'): ToolRecord => ({
  run_id,
  tool_call_id: name,
  name,
  input: {},
  started_at,
  finished_at: started_at,
})

it('shows the rows and outcome of every run once, with or without an answer', () => {
  const state = {
    ...createInitialThreadState('space', 'thread'),
    messages: [
      message('long', 'u1', 'user'),
      message('long', 'a1', 'assistant'),
      message('long', 'a2', 'assistant'),
      message('silent', 'u2', 'user'),
      message('failed', 'u3', 'user'),
      message('plain', 'u4', 'user'),
    ],
    runs: [
      run('long', 'cancelled'),
      run('silent', 'succeeded'),
      run('failed', 'failed'),
      run('plain', 'succeeded'),
    ],
    tools: [tool('long'), tool('silent')],
    fileSyncs: [files('long'), files('silent'), files('failed')],
  }
  const html = renderToStaticMarkup(
    <ChatTranscript
      agent={{ id: 'ada', name: 'Ada' } as Agent}
      state={state}
      activeRun={undefined}
      activeRunId={null}
    />,
  )
  const shown = (text: string) => html.split(text).length - 1
  for (const text of [
    'memory/long.md',
    'memory/silent.md',
    'memory/failed.md',
    'Tool long',
    'Tool silent',
    'data-outcome="cancelled"',
    'data-outcome="failed"',
  ]) {
    expect(shown(text), text).toBe(1)
  }
  expect(html.indexOf('memory/long.md')).toBeLessThan(html.indexOf('memory/silent.md'))
  // One block for each run with something to show.
  expect(shown('class="pv-content-agent-message"')).toBe(3)
})

it('shows what the agent said and did in order, and folds the calls between two messages', () => {
  const state = {
    ...createInitialThreadState('space', 'thread'),
    messages: [
      message('r', 'question', 'user', '1'),
      message('r', 'first words', 'assistant', '2'),
      message('other', 'next question', 'user', '3'),
      message('r', 'last words', 'assistant', '6'),
    ],
    runs: [run('r', 'succeeded')],
    tools: [tool('r', 'bash', '4'), tool('r', 'Read', '5'), tool('r', 'wiki_search', '7')],
  }
  const html = renderToStaticMarkup(
    <ChatTranscript agent={{ id: 'ada', name: 'Ada' } as Agent} state={state} activeRun={undefined} activeRunId={null} />,
  )
  const places = [
    'question',
    'first words',
    'Ran a command, read a file',
    'last words',
    'Searching the wiki',
    'next question',
  ].map((text) => html.indexOf(text))
  expect(places).not.toContain(-1)
  expect(places).toEqual(places.toSorted((a, b) => a - b))
})
