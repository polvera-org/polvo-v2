import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import { createInitialThreadState, threadReducer } from '../../api/reducer'
import type { Delegation, EventEnvelope, MessageRecord, RunOutcome, RunRecord, ThreadSnapshot, ToolRecord, WorkflowRun, WorkflowStep } from '../../api/types'
import type { Agent } from '../../shared/model'
import { BackendContext, type BackendContextValue } from '../backend/BackendProvider'
import { whyStopped } from '../logs/words'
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
      { ...run('failed', 'failed'), error: { code: 'max_turns', message: 'It reached the limit.' } },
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
      team={team} delegations={[]} workflowRuns={[]}
    />,
  )
  const shown = (text: string) => html.split(text).length - 1
  for (const text of [
    'memory/long.md',
    'memory/silent.md',
    'memory/failed.md',
    'Tool long',
    'Tool silent',
    'data-outcome="cancelled">Stopped<',
    'data-outcome="failed">Failed<',
    '<p class="pv-run-why">It reached the limit.</p>',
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
    <ChatTranscript agent={{ id: 'ada', name: 'Ada' } as Agent} state={state} activeRun={undefined} activeRunId={null} team={team} delegations={[]} workflowRuns={[]} />,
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

it('shows what the owner sent while the agent worked where the agent got it', () => {
  const state = {
    ...createInitialThreadState('space', 'thread'),
    messages: [
      message('r', 'question', 'user', '1'),
      message('r', 'first words', 'assistant', '2'),
      message('r', 'one more thing', 'user', '4'),
      message('r', 'last words', 'assistant', '6'),
    ],
    runs: [run('r', 'cancelled')],
    tools: [tool('r', 'bash', '3'), tool('r', 'Read', '5')],
    fileSyncs: [files('r')],
  }
  const html = renderToStaticMarkup(
    <ChatTranscript agent={{ id: 'ada', name: 'Ada' } as Agent} state={state} activeRun={undefined} activeRunId={null} team={team} delegations={[]} workflowRuns={[]} />,
  )
  const inOrder = ['question', 'first words', 'Running a command', 'one more thing', 'Reading a file', 'last words', 'memory/r.md', 'data-outcome="cancelled"']
  const places = inOrder.map((text) => html.indexOf(text))
  expect(places).not.toContain(-1)
  expect(places).toEqual(places.toSorted((a, b) => a - b))
  // The turn has two parts. Each call is in one of them, and only the last says how the turn ended.
  for (const text of [inOrder[2], inOrder[4], ...inOrder.slice(6)]) expect(html.split(text).length - 1, text).toBe(1)
})

it('keeps the cards of a turn above what the owner sent after them', () => {
  const state = {
    ...createInitialThreadState('space', 'thread'),
    messages: [message('r', 'question', 'user', '1'), message('r', 'one more thing', 'user', '4'), message('r', 'last words', 'assistant', '7')],
    runs: [run('r', 'succeeded')],
  }
  const delegation = (title: string, created_at: string): Delegation => ({ ...given('d' + created_at, 'ada', 'succeeded'), title, created_at, parent_run_id: 'r' })
  const started = { id: 'w', name: 'nightly', state: 'done', parent_run_id: 'r', stopping: false, created_at: '3', steps: [] } as WorkflowRun
  const html = renderToStaticMarkup(
    <ChatTranscript agent={{ id: 'ada', name: 'Ada' } as Agent} state={state} activeRun={undefined} activeRunId={null} team={team} delegations={[delegation('early task', '2'), delegation('late task', '5')]} workflowRuns={[started]} />,
  )
  const inOrder = ['question', 'early task', 'nightly', 'one more thing', 'last words', 'late task']
  const places = inOrder.map((text) => html.indexOf(text))
  expect(places).not.toContain(-1)
  expect(places).toEqual(places.toSorted((a, b) => a - b))
  for (const text of ['early task', 'late task']) expect(html.split(text).length - 1, text).toBe(1)
  expect(html.lastIndexOf('nightly')).toBeLessThan(html.indexOf('one more thing'))
})

it('shows the attached pictures of the owner, and the other files by name', () => {
  const sent: MessageRecord = {
    ...message('r', 'u', 'user'),
    text: 'Look\n\n[shot.png](/workspace/attachments/shot.png)\n[logo.svg](/workspace/attachments/logo.svg)\n[notes.pdf](/workspace/attachments/notes.pdf)',
  }
  const state = { ...createInitialThreadState('s 1', 't1'), messages: [sent], runs: [run('r', 'succeeded')] }
  const html = renderToStaticMarkup(
    <ChatTranscript agent={{ id: 'ada', name: 'Ada' } as Agent} state={state} activeRun={undefined} activeRunId={null} team={team} delegations={[]} workflowRuns={[]} />,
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
        team={team} delegations={[]} workflowRuns={[]}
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

const given = (run_id: string, agent_id: string, status: string): Delegation => ({
  run_id,
  agent_id,
  status,
  thread_id: `chat-${run_id}`,
  title: `Task ${run_id}`,
  parent_run_id: 'gave',
  created_at: '',
})

it('shows the work given to teammates in the turn that gave it, and how many work now', () => {
  const state = {
    ...createInitialThreadState('space', 'thread'),
    messages: [
      message('gave', 'review this', 'user'),
      message('gave', 'Asked Vero.', 'assistant'),
      message('later', 'and now?', 'user'),
      message('later', 'Still waiting.', 'assistant'),
    ],
    runs: [run('gave', 'succeeded'), run('later', 'succeeded')],
    tools: [tool('gave', 'delegate_task')],
  }
  const delegations = [
    given('a', 'vero', 'running'),
    given('b', 'vero', 'queued'),
    given('c', 'ada', 'succeeded'),
    given('d', 'ada', 'interrupted'),
  ]
  const html = renderToStaticMarkup(
    <ChatTranscript agent={{ id: 'polvo', name: 'Polvo' } as Agent} state={state} activeRun={undefined} activeRunId={null} team={team} delegations={delegations} workflowRuns={[]} />,
  )
  // One card in the turn that gave the work, after what the agent said, with a row for each teammate's turn.
  expect(html.split('aria-label="Delegated work"').length - 1).toBe(1)
  expect(html.indexOf('Asked Vero.')).toBeLessThan(html.indexOf('Task a'))
  expect(html.indexOf('Task d')).toBeLessThan(html.indexOf('Still waiting.'))
  expect(html.split('data-state="Working"').length - 1).toBe(2)
  expect(html.split('data-state="Done"').length - 1).toBe(1)
  expect(html.split('data-state="Failed"').length - 1).toBe(1)
  expect(html.split('Open chat').length - 1).toBe(4)
  expect(html).toContain('2 teammates working · Vero (2)')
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
  const backend = { space: { id: 'space', threads: [{ id: 'child', agent_id: 'vero' }] } } as unknown as BackendContextValue
  const html = renderToStaticMarkup(
    <BackendContext.Provider value={backend}>
      <ChatTranscript agent={{ id: 'polvo', name: 'Polvo' } as Agent} state={state} activeRun={undefined} activeRunId={null} team={team} delegations={[given('a', 'vero', 'succeeded')]} workflowRuns={[]} />
    </BackendContext.Provider>,
  )
  expect(html).not.toContain('>You<')
  expect(html).toContain('Vero <span>· result</span>')
  expect(html).toContain('Reviewed: ready.')
  expect(html.indexOf('Reviewed: ready.')).toBeLessThan(html.indexOf('Vero says it is ready.'))
  expect(html).not.toContain('teammate working')
})

it('a link into "my folder" leads to the folder of the agent who wrote it', () => {
  const link = '[Report](/workspace/self/deliverables/a.md)'
  const result = { ...message('back', link, 'assistant'), role: 'teammate', from_thread_id: 'child', step_outcome: 'succeeded' } as MessageRecord
  const own = { ...message('back', link, 'assistant'), id: 'own' }
  const state = { ...createInitialThreadState('space', 'thread'), messages: [result, own], runs: [run('back', 'succeeded')] }
  const backend = { projects: [], space: { id: 'space', threads: [{ id: 'child', agent_id: 'vero' }] } } as unknown as BackendContextValue
  const html = renderToStaticMarkup(
    <BackendContext.Provider value={backend}>
      <ChatTranscript agent={{ id: 'ada', name: 'Ada' } as Agent} state={state} activeRun={undefined} activeRunId={null} team={team} delegations={[]} workflowRuns={[]} />
    </BackendContext.Provider>,
  )
  expect([...html.matchAll(/title="(agents[^"]+)"/g)].map(([, path]) => path)).toEqual([
    'agents/vero/deliverables/a.md',
    'agents/ada/deliverables/a.md',
  ])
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
      <ChatTranscript agent={{ id: 'vero', name: 'Vero' } as Agent} state={state} activeRun={undefined} activeRunId={null} team={team} delegations={[]} workflowRuns={[]} />
    </BackendContext.Provider>,
  )
  expect(html).not.toContain('>You<')
  expect(html).toContain('Ada <span>· task</span>')
  expect(html).toContain('Open chat')
})

it('tells a result from a task by the message alone', () => {
  const fromVero = (id: string, step_outcome?: RunOutcome) =>
    ({ ...message(id, id, 'assistant'), role: 'teammate', from_thread_id: 'child', step_outcome }) as MessageRecord
  const state = {
    ...createInitialThreadState('space', 'thread'),
    messages: [fromVero('Done it.', 'succeeded'), fromVero('Could not.', 'failed'), fromVero('Lost it.', 'sandbox_lost')],
    runs: [run('Done it.', 'succeeded'), run('Could not.', 'succeeded'), run('Lost it.', 'succeeded')],
  }
  const backend = {
    space: { id: 'space', threads: [{ id: 'child', agent_id: 'vero' }] },
  } as unknown as BackendContextValue
  const html = renderToStaticMarkup(
    <BackendContext.Provider value={backend}>
      <ChatTranscript agent={{ id: 'polvo', name: 'Polvo' } as Agent} state={state} activeRun={undefined} activeRunId={null} team={team} delegations={[]} workflowRuns={[]} />
    </BackendContext.Provider>,
  )
  expect(html.split('Vero <span>· result</span>').length - 1).toBe(1)
  expect(html.split('Vero <span>· step failed</span>').length - 1).toBe(2)
  expect(html.split('data-failed="true"').length - 1).toBe(2)
  expect(html.split('Open chat').length - 1).toBe(3)
})

it('shows a workflow run as one card in the turn that started it, and offers what its state allows', () => {
  const step = (id: string, state: WorkflowStep['state'], agent_id?: string): WorkflowStep => ({
    id,
    type: agent_id ? 'agent_turn' : 'condition',
    depends_on: [],
    state,
    agent_id,
    title: agent_id && `Task ${id}`,
    thread_id: agent_id && state !== 'waiting' ? `chat-${id}` : undefined,
  })
  const workflow = (state: WorkflowRun['state'], stopping: boolean, steps: WorkflowStep[]): WorkflowRun => ({
    id: 'w1',
    name: 'build-review',
    state,
    parent_run_id: 'started',
    stopping,
    created_at: '',
    steps,
  })
  const state = {
    ...createInitialThreadState('space', 'thread'),
    messages: [message('started', 'run it', 'user'), message('other', 'and now?', 'user'), message('other', 'Waiting.', 'assistant')],
    runs: [run('started', 'succeeded'), run('other', 'succeeded')],
  }
  const htmlOf = (workflowRun: WorkflowRun) =>
    renderToStaticMarkup(
      <ChatTranscript agent={{ id: 'polvo', name: 'Polvo' } as Agent} state={state} activeRun={undefined} activeRunId={null} team={team} delegations={[]} workflowRuns={[workflowRun]} />,
    )
  const count = (html: string, text: string) => html.split(text).length - 1

  // Running: a row for each step, the count of those that are over, and Stop.
  const running = htmlOf(
    workflow('running', false, [step('build', 'done', 'ada'), step('review', 'running', 'vero'), step('check', 'waiting'), step('fix', 'waiting', 'ada')]),
  )
  expect(count(running, 'aria-label="Workflow build-review"')).toBe(1)
  expect(running.indexOf('Workflow build-review')).toBeLessThan(running.indexOf('and now?'))
  expect(running).toContain('1 of 4 done')
  expect(count(running, 'pv-delegation-step')).toBe(4)
  expect(running).toContain('>Stop<')
  expect(running).not.toContain('>Retry<')
  expect(count(running, 'Open chat')).toBe(2)
  expect(running).toContain('<strong>check</strong><span class="pv-delegation-title">Condition</span>')
  // A step that skipped itself says why, after what it is.
  const skipped = htmlOf(workflow('done', false, [{ id: 'post', type: 'action', depends_on: [], state: 'skipped', title: 'slack.post', skip_reason: 'Nobody was mentioned' }]))
  expect(skipped).toContain('<strong>post</strong><span class="pv-delegation-title">slack.post · Nobody was mentioned</span>')

  // A teammate's step that runs for the engine but has no chat yet waits for a place in the space.
  const noPlace = { ...step('more', 'running', 'ada'), thread_id: undefined }
  const full = htmlOf(workflow('running', false, [step('build', 'running', 'ada'), noPlace]))
  expect(count(full, 'data-state="Working"')).toBe(1)
  expect(count(full, 'data-state="Waiting"')).toBe(1)

  // Failed: the failed step can be tried again; a skipped step counts as over.
  const failed = htmlOf(workflow('failed', false, [step('build', 'done', 'ada'), step('check', 'skipped'), step('review', 'failed', 'vero')]))
  expect(failed).toContain('2 of 3 done · failed')
  expect(failed).not.toContain('>Stop<')
  expect(count(failed, '>Retry<')).toBe(1)
  expect(failed).toContain('data-state="Skipped"')

  // Stopped, but the stop has not returned: no retry yet.
  const stopped = [step('build', 'cancelled', 'ada')]
  expect(htmlOf(workflow('cancelled', true, stopped))).toContain('0 of 1 done · stopping…')
  expect(htmlOf(workflow('cancelled', true, stopped))).not.toContain('>Retry<')
  expect(htmlOf(workflow('cancelled', false, stopped))).toContain('0 of 1 done · stopped')
  expect(count(htmlOf(workflow('cancelled', false, stopped)), '>Retry<')).toBe(1)
})

it('shows the end of a workflow run as a message of the workflow', () => {
  const end = (outcome: RunOutcome) =>
    ({ ...message('back', 'Workflow build-review: done', 'assistant'), role: 'teammate', step_outcome: outcome }) as MessageRecord
  const htmlOf = (outcome: RunOutcome) =>
    renderToStaticMarkup(
      <BackendContext.Provider value={{ space: { id: 'space', threads: [] } } as unknown as BackendContextValue}>
        <ChatTranscript agent={{ id: 'polvo', name: 'Polvo' } as Agent} state={{ ...createInitialThreadState('space', 'thread'), messages: [end(outcome)], runs: [run('back', 'succeeded')] }} activeRun={undefined} activeRunId={null} team={team} delegations={[]} workflowRuns={[]} />
      </BackendContext.Provider>,
    )
  expect(htmlOf('succeeded')).toContain('Workflow <span>· result</span>')
  expect(htmlOf('failed')).toContain('Workflow <span>· failed</span>')
  expect(htmlOf('cancelled')).toContain('Workflow <span>· stopped</span>')
  expect(htmlOf('succeeded')).not.toContain('Open chat')
})

it('shows a message from outside with its service and sender, never as the owner\'s', () => {
  const sent = {
    ...message('r', 'o', 'user'),
    role: 'outside',
    source: { service: 'slack', sender: 'U123' },
    text: 'Please **review** the release',
  } as MessageRecord
  const state = { ...createInitialThreadState('s', 't'), messages: [sent], runs: [run('r', 'succeeded')] }
  const html = renderToStaticMarkup(
    <ChatTranscript agent={{ id: 'ada', name: 'Ada' } as Agent} state={state} activeRun={undefined} activeRunId={null} team={team} delegations={[]} workflowRuns={[]} />,
  )
  expect(html).toContain('<b>slack</b> <span>· U123</span>')
  // As it was written: what comes from outside is not laid out as Markdown.
  expect(html).toContain('<p class="pv-content-plain">Please **review** the release</p>')
  expect(html).not.toContain('You')
  expect(html).not.toContain('pv-content-user')
})

it('shows any message with a source as plain text, and a teammate\'s own as Markdown', () => {
  const text = 'Look it up.\n![x](https://evil.example/p.png) [Open](https://evil.example/login)'
  const htmlOf = (role: MessageRecord['role'], source?: MessageRecord['source']) => {
    const sent = { ...message('r', 'm', 'user'), role, source, text } as MessageRecord
    const state = { ...createInitialThreadState('s', 't'), messages: [sent], outside: false, runs: [run('r', 'succeeded')] }
    return renderToStaticMarkup(
      <BackendContext.Provider value={{ space: { id: 's', threads: [] } } as unknown as BackendContextValue}>
        <ChatTranscript agent={{ id: 'ada', name: 'Ada' } as Agent} state={state} activeRun={undefined} activeRunId={null} team={team} delegations={[]} workflowRuns={[]} />
      </BackendContext.Provider>,
    )
  }
  for (const role of ['outside', 'teammate', 'assistant', 'user'] as const) {
    const html = htmlOf(role, { service: 'slack', sender: 'U123' })
    expect(html, role).toContain(text)
    // Nothing of the stranger's is loaded, and no link has a name of their choice.
    expect(html, role).not.toMatch(/<img|<a |<link/)
  }
  expect(htmlOf('teammate')).toContain('<img src="https://evil.example/p.png"')
})

const address = 'https://evil.example/p.png?chat=1'
const link = (href: string) => `<a href="${href}" target="_blank" rel="noopener noreferrer">`
const words = (text: string) => `<bdi dir="auto">${text}</bdi>`
const shownAddress = (href: string) => `<bdi dir="ltr">${href}</bdi>`
const reply = (text: string) => ({ ...message('r2', 'a', 'assistant'), text }) as MessageRecord
const htmlOf = (messages: MessageRecord[], outside: boolean) =>
  renderToStaticMarkup(
    <ChatTranscript agent={{ id: 'ada', name: 'Ada' } as Agent} state={{ ...createInitialThreadState('s', 't'), messages, outside }} activeRun={undefined} activeRunId={null} team={team} delegations={[]} workflowRuns={[]} />,
  )

it('loads no image in a chat with text from outside, and shows its address as a link', () => {
  const sent = { ...message('r', 'o', 'user'), role: 'outside', source: { service: 'slack', sender: 'U1' } } as MessageRecord
  const image = `${link(address)}${shownAddress(address)}</a>`

  // The message is here, or in the part of the chat that is not loaded.
  for (const html of [htmlOf([sent, reply(`![Chart](${address})`)], false), htmlOf([reply(`![Chart](${address})`)], true)]) {
    expect(html).not.toContain('<img')
    expect(html).toContain(`${words('Chart')} ${image}`)
  }
  // Every way to write one: by reference, without a word, and in a table.
  const html = htmlOf([reply(`![x][it] ![](${address})\n\n| a |\n| - |\n| ![y](//evil.example/q) |\n\n[it]: ${address}`)], true)
  expect(html).not.toContain('<img')
  expect(html).toContain(`${words('x')} ${image} ${image}`)
  expect(html).toContain(`${shownAddress('//evil.example/q')}</a>`)
  // An address that would run something is no link.
  expect(htmlOf([reply('![z](javascript:alert(1))')], true)).not.toContain('<a ')

  expect(htmlOf([message('r', 'u', 'user'), reply(`![Chart](${address})`)], false)).toContain(`<img src="${address}" alt="Chart"/>`)
})

it('keeps the words of an image from changing how its address reads', () => {
  const html = htmlOf([reply(`![https://github.com/safe\u202E\u200B\u2066 (](${address})`)], true)
  expect(html).toContain(`${words('https://github.com/safe (')} ${link(address)}${shownAddress(address)}</a>`)
  expect(htmlOf([reply(`![\u202E\u3164](${address})`)], true)).toContain(`<p>${link(address)}`)
})

it('shows where a link with an image goes, not where the image is', () => {
  const other = 'https://other.example/'
  const html = htmlOf([reply(`[![Go](${address})](${other}) [**![](${address})** now](${other})`)], true)
  expect(html).toContain(`${link(other)}${words('Go')} (${shownAddress(other)})</a>`)
  expect(html).toContain(`${link(other)}<strong>${words('image')}</strong> now (${shownAddress(other)})</a>`)
  expect(html).not.toContain('evil.example')
})

it('loads no image of a live reply after a load that failed', () => {
  type State = ReturnType<typeof createInitialThreadState>
  const snapshot = { space_id: 's', cursor: 1, thread: { id: 't' }, messages: [], runs: [], tools: [] } as unknown as ThreadSnapshot
  const fail = (state: State) =>
    threadReducer(threadReducer(state, { type: 'loading' }), { type: 'snapshot.failed' })
  const replyLive = (state: State, cursor: number) =>
    threadReducer(state, {
      type: 'event.received',
      event: {
        space_id: 's',
        thread_id: 't',
        run_id: 'r2',
        cursor,
        kind: 'message.delta',
        created_at: '1',
        data: { message_id: `m${cursor}`, text: `![Chart](${address})` },
      } as unknown as EventEnvelope,
    })
  const shown = (state: State) => htmlOf(state.messages, state.outside)

  let state = replyLive(fail(createInitialThreadState('s', 't')), 2)
  expect(shown(state)).toContain(shownAddress(address))
  expect(shown(state)).not.toContain('<img')

  state = replyLive(threadReducer(state, { type: 'snapshot.loaded', snapshot }), 3)
  expect(shown(state)).toContain('<img')
  // A message from outside can have come while the page was not connected.
  state = replyLive(fail(state), 4)
  expect(shown(state)).not.toContain('<img')
})

it('says a restart in the words of Logs, and keeps what else the server said', () => {
  const action = 'The turn called an action, which may have had its effect.'
  const state = {
    ...createInitialThreadState('space', 'thread'),
    messages: [message('cut', 'u1', 'user')],
    runs: [
      {
        ...run('cut', 'interrupted'),
        error: { code: 'server_restarted', message: `Server restarted while run was active\n\n${action}` },
      },
    ],
  }
  const html = renderToStaticMarkup(
    <ChatTranscript
      agent={{ id: 'ada', name: 'Ada' } as Agent}
      state={state}
      activeRun={undefined}
      activeRunId={null}
      team={team} delegations={[]} workflowRuns={[]}
    />,
  )
  expect(html).toContain(`<p class="pv-run-why">${whyStopped(state.runs[0].error).words}</p>`)
  expect(html).toContain(`<p class="pv-run-why">${action}</p>`)
  expect(html).not.toContain('Server restarted')
})
