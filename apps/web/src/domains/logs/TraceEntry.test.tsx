import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import type { TraceMessage } from '../../api'
import { TraceEntry } from './TraceEntry'

const IMAGE = '**see** ![x](https://images.example/x.png)'

const shown = (message: Partial<TraceMessage>, outside = false) =>
  renderToStaticMarkup(
    <TraceEntry
      entry={{ kind: 'message', key: 'm', at: 0, message: { id: 'm', role: 'assistant', text: IMAGE, ...message } as TraceMessage }}
      start={0}
      over
      outside={outside}
      agentId="ada"
      agents={[]}
      show={() => {}}
    />,
  )

it('renders what was asked and what the agent answered', () => {
  for (const role of ['user', 'assistant', 'teammate'] as const) {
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
