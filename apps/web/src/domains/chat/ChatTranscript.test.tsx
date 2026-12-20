import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import { createInitialThreadState } from '../../api/reducer'
import type { MessageRecord, RunOutcome, RunRecord } from '../../api/types'
import type { Agent } from '../../shared/model'
import { ChatTranscript } from './ChatTranscript'

const message = (run: string, id: string, role: 'user' | 'assistant') =>
  ({ id, run_id: run, role, text: id }) as MessageRecord
const run = (id: string, outcome: RunOutcome) => ({ id, outcome }) as RunRecord
const files = (run_id: string) => ({
  run_id,
  agent_id: 'ada',
  items: [{ kind: 'memory' as const, action: 'saved' as const, path: `memory/${run_id}.md` }],
})
const tool = (run_id: string) => ({
  run_id,
  tool_call_id: `tool-${run_id}`,
  name: `tool-${run_id}`,
  summary: '',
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
    tools: [tool('long'), tool('silent')] as never[],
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
    '<strong>tool-long',
    '<strong>tool-silent',
    'data-outcome="cancelled"',
    'data-outcome="failed"',
  ]) {
    expect(shown(text), text).toBe(1)
  }
  expect(html.indexOf('memory/long.md')).toBeLessThan(html.indexOf('memory/silent.md'))
  // Two answers, and one block each for the silent and the failed run.
  expect(shown('class="pv-content-agent-message"')).toBe(4)
})
