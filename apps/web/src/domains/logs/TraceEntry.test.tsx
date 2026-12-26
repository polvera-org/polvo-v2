import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import type { TraceMessage } from '../../api'
import type { Doc } from '../../shared/model'
import { FilesContext } from '../chat/filesContext'
import { TraceEntry } from './TraceEntry'

const IMAGE = '**see** ![x](https://images.example/x.png)'

const shown = (message: Partial<TraceMessage>, outside = false) =>
  renderToStaticMarkup(
    <TraceEntry
      entry={{ kind: 'message', key: 'm', at: 0, message: { id: 'm', role: 'assistant', text: IMAGE, ...message } as TraceMessage }}
      start={0}
      over
      outside={outside}
      spaceId="space"
      threadId="thread"
      agentId="ada"
      agents={[]}
      show={() => {}}
      open={() => {}}
    />,
  )

it('shows what the owner wrote as typed, with its lines and its files', () => {
  const text = `${IMAGE}\nsecond line\n\n[notes.txt](/workspace/attachments/notes.txt)`
  const html = shown({ role: 'user', text })
  expect(html).toContain(`>${IMAGE}\nsecond line</p>`)
  expect(html).toContain('class="pv-chips"')
  expect(html).not.toMatch(/<img|<strong|<a |\/workspace\/attachments/)
})

it('renders what a teammate asked and what the agent answered, their links to files too', () => {
  for (const role of ['assistant', 'teammate'] as const) {
    expect(shown({ role, text: '[notes.txt](/workspace/attachments/notes.txt)' })).toContain('>notes.txt</span>')
  }
  for (const role of ['assistant', 'teammate'] as const) {
    expect(shown({ role })).toContain('<strong>see</strong>')
    expect(shown({ role })).toContain('<img')
  }
})

it('shows a text from outside as it was written', () => {
  for (const role of ['outside', 'teammate'] as const) {
    const html = shown({ role, source: { service: 'slack', sender: 'U1' } })
    expect(html).toContain(IMAGE)
    expect(html).not.toMatch(/<img|<strong|<a /)
  }
})

it('loads no remote image in a chat with text from outside, and shows its address as a link', () => {
  const html = shown({}, true)
  expect(html).not.toContain('<img')
  expect(html).toContain('href="https://images.example/x.png"')
  expect(html).toContain('<strong>see</strong>')
})

it('says of a file that is still to come what the chat says while the turn runs', () => {
  const card = (over: boolean) =>
    renderToStaticMarkup(
      <FilesContext value={[{ path: 'wiki/Home.md', revision: '1' } as Doc]}>
        <TraceEntry
          entry={{
            kind: 'message',
            key: 'm',
            at: 0,
            message: { id: 'm', role: 'assistant', text: '[Report](deliverables/a.md)' } as TraceMessage,
          }}
          start={0}
          over={over}
          outside={false}
          spaceId="space"
          threadId="thread"
          agentId="ada"
          agents={[]}
          show={() => {}}
          open={() => {}}
        />
      </FilesContext>,
    )
  expect(card(false)).toContain('Not there yet')
  expect(card(true)).toContain('Not found')
})
