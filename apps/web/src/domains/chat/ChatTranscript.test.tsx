import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import { createInitialThreadState } from '../../api/reducer'
import type { MessageRecord, RunOutcome, RunRecord, StepOutcome, ToolRecord } from '../../api/types'
import type { Agent } from '../../shared/model'
import type { PlanNodeSnapshot, PlanRunSnapshot } from '../../api/planTypes'
import { BackendContext, type BackendContextValue } from '../backend/BackendProvider'
import { PlanRunsContext } from '../plans/PlanRunsProvider'
import { ChatTranscript } from './ChatTranscript'

const team = { agents: [{ id: 'ada', name: 'Ada' }, { id: 'vero', name: 'Vero' }] as Agent[], open: () => {} }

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
      team={team}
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
    <ChatTranscript agent={{ id: 'ada', name: 'Ada' } as Agent} state={state} activeRun={undefined} activeRunId={null} team={team} />,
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

it('shows the attached pictures of the owner, and the other files by name', () => {
  const sent: MessageRecord = {
    ...message('r', 'u', 'user'),
    text: 'Look\n\n[shot.png](/workspace/attachments/shot.png)\n[logo.svg](/workspace/attachments/logo.svg)\n[notes.pdf](/workspace/attachments/notes.pdf)',
  }
  const state = { ...createInitialThreadState('s 1', 't1'), messages: [sent], runs: [run('r', 'succeeded')] }
  const html = renderToStaticMarkup(
    <ChatTranscript agent={{ id: 'ada', name: 'Ada' } as Agent} state={state} activeRun={undefined} activeRunId={null} team={team} />,
  )
  expect(html).toContain('<img src="/api/v1/spaces/s%201/threads/t1/attachments/shot.png" alt="shot.png"/>')
  expect(html.split('<img').length - 1).toBe(1)
  expect(html).toContain('<span>logo.svg</span>')
  expect(html).toContain('<span>notes.pdf</span>')
})

it('shows the pictures that tools returned under their line, also when it is folded', () => {
  const read = (n: number, images = [{ name: `hash${n}.png`, width: 1440, height: 900 }]): ToolRecord => ({
    ...tool('r', `read-${n}`, `${n}`),
    name: 'file_read',
    input: { path: `/tmp/shot-${n}.png` },
    images,
  })
  const htmlOf = (tools: ToolRecord[]) =>
    renderToStaticMarkup(
      <ChatTranscript
        agent={{ id: 'ada', name: 'Ada' } as Agent}
        state={{
          ...createInitialThreadState('s 1', 't1'),
          messages: [message('r', 'question', 'user', '0')],
          runs: [run('r', 'succeeded')],
          tools,
        }}
        activeRun={undefined}
        activeRunId={null}
        team={team}
      />,
    )
  const folded = htmlOf([read(1), read(2), read(3, []), read(4)])
  expect(folded).toContain('aria-expanded="false"')
  expect(folded).toContain('Read 4 files')
  const shown = [...folded.matchAll(/<img src="([^"]+)" alt="([^"]+)" width="1440" height="900"/g)]
  expect(shown.map(([, src, alt]) => [src, alt])).toEqual(
    [1, 2, 4].map((n) => [`/api/v1/spaces/s%201/threads/t1/tool-images/hash${n}.png`, `shot-${n}.png`]),
  )
  expect(htmlOf([read(1)]).split('<img').length - 1).toBe(1)
  expect(htmlOf([read(3, [])])).not.toContain('pv-tool-images')
})

const step = (node_id: string, agent_id: string, state: string, child_thread_id?: string) =>
  ({ node_id, agent_id, title: `Task ${node_id}`, state, child_thread_id, depends_on: [] }) as unknown as PlanNodeSnapshot
const delegated = (nodes: PlanNodeSnapshot[]) =>
  ({
    plan_run_id: 'p1',
    parent_thread_id: 'thread',
    parent_run_id: 'gave',
    nodes,
  }) as unknown as PlanRunSnapshot

it('shows the work given to teammates in the turn that gave it, and how many work now', () => {
  const state = {
    ...createInitialThreadState('space', 'thread'),
    messages: [message('gave', 'review this', 'user'), message('gave', 'Asked Vero.', 'assistant')],
    runs: [run('gave', 'succeeded')],
    tools: [tool('gave', 'delegate_task')],
  }
  const runs = [delegated([step('a', 'vero', 'running', 'child'), step('b', 'ada', 'succeeded', 'child2')])]
  const html = renderToStaticMarkup(
    <PlanRunsContext.Provider value={{ live: true, spaceId: 'space', runs }}>
      <ChatTranscript agent={{ id: 'polvo', name: 'Polvo' } as Agent} state={state} activeRun={undefined} activeRunId={null} team={team} />
    </PlanRunsContext.Provider>,
  )
  expect(html).toContain('1 of 2 done')
  expect(html).toContain('Task a')
  expect(html).toContain('Working')
  expect(html.split('Open chat').length - 1).toBe(2)
  expect(html).toContain('1 teammate working · Vero')
  // The card sits in the turn that gave the work, after what the agent said.
  expect(html.indexOf('Asked Vero.')).toBeLessThan(html.indexOf('Task a'))
})

it("shows a result as the teammate's message, not as the owner's", () => {
  const result = {
    ...message('back', 'Reviewed: ready.', 'assistant'),
    role: 'teammate',
    from_thread_id: 'child',
    step_outcome: 'succeeded',
  } as MessageRecord
  const state = {
    ...createInitialThreadState('space', 'thread'),
    messages: [result, message('back', 'Vero says it is ready.', 'assistant')],
    runs: [run('back', 'succeeded')],
  }
  const runs = [delegated([step('a', 'vero', 'succeeded', 'child')])]
  const backend = { space: { id: 'space', threads: [{ id: 'child', agent_id: 'vero' }] } } as unknown as BackendContextValue
  const html = renderToStaticMarkup(
    <BackendContext.Provider value={backend}>
      <PlanRunsContext.Provider value={{ live: true, spaceId: 'space', runs }}>
        <ChatTranscript agent={{ id: 'polvo', name: 'Polvo' } as Agent} state={state} activeRun={undefined} activeRunId={null} team={team} />
      </PlanRunsContext.Provider>
    </BackendContext.Provider>,
  )
  expect(html).not.toContain('>You<')
  expect(html).toContain('Vero <span>· result</span>')
  expect(html).toContain('Reviewed: ready.')
  expect(html.indexOf('Reviewed: ready.')).toBeLessThan(html.indexOf('Vero says it is ready.'))
  expect(html).not.toContain('teammate working')
})

it("shows a task given by another agent as that agent's message", () => {
  const task = {
    ...message('work', 'Task `review`: Review PR #76', 'assistant'),
    role: 'teammate',
    from_thread_id: 'parent',
  } as MessageRecord
  const state = { ...createInitialThreadState('space', 'child'), messages: [task], runs: [run('work', 'succeeded')] }
  const backend = {
    space: { id: 'space', threads: [{ id: 'parent', agent_id: 'ada' }] },
  } as unknown as BackendContextValue
  const html = renderToStaticMarkup(
    <BackendContext.Provider value={backend}>
      <ChatTranscript agent={{ id: 'vero', name: 'Vero' } as Agent} state={state} activeRun={undefined} activeRunId={null} team={team} />
    </BackendContext.Provider>,
  )
  expect(html).not.toContain('>You<')
  expect(html).toContain('Ada <span>· task</span>')
  expect(html).toContain('Open chat')
})

// The plan list holds only the newest plan runs, so the chat can't rely on it.
it('tells a result from a task by the message, also when its plan run is not listed', () => {
  const fromVero = (id: string, step_outcome?: StepOutcome) =>
    ({ ...message(id, id, 'assistant'), role: 'teammate', from_thread_id: 'child', step_outcome }) as MessageRecord
  const state = {
    ...createInitialThreadState('space', 'thread'),
    messages: [fromVero('Done it.', 'succeeded'), fromVero('Could not.', 'failed')],
    runs: [run('Done it.', 'succeeded'), run('Could not.', 'succeeded')],
  }
  const backend = {
    space: { id: 'space', threads: [{ id: 'child', agent_id: 'vero' }] },
  } as unknown as BackendContextValue
  const html = renderToStaticMarkup(
    <BackendContext.Provider value={backend}>
      <PlanRunsContext.Provider value={{ live: true, spaceId: 'space', runs: [] }}>
        <ChatTranscript agent={{ id: 'polvo', name: 'Polvo' } as Agent} state={state} activeRun={undefined} activeRunId={null} team={team} />
      </PlanRunsContext.Provider>
    </BackendContext.Provider>,
  )
  expect(html).toContain('Vero <span>· result</span>')
  expect(html).toContain('Vero <span>· step failed</span>')
  expect(html).toContain('data-failed="true"')
  expect(html.split('Open chat').length - 1).toBe(2)

  // A task from a chat that is itself a step's chat, listed in the plan list, stays a task.
  const task = { ...fromVero('Review it.'), from_thread_id: 'parent' } as MessageRecord
  const child = { ...createInitialThreadState('space', 'child'), messages: [task], runs: [run('Review it.', 'succeeded')] }
  const given = renderToStaticMarkup(
    <BackendContext.Provider
      value={{ space: { id: 'space', threads: [{ id: 'parent', agent_id: 'ada' }] } } as unknown as BackendContextValue}
    >
      <PlanRunsContext.Provider value={{ live: true, spaceId: 'space', runs: [delegated([step('p', 'ada', 'running', 'parent')])] }}>
        <ChatTranscript agent={{ id: 'vero', name: 'Vero' } as Agent} state={child} activeRun={undefined} activeRunId={null} team={team} />
      </PlanRunsContext.Provider>
    </BackendContext.Provider>,
  )
  expect(given).toContain('Ada <span>· task</span>')
})
