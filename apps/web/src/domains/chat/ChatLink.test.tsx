import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import type { MessageRecord } from '../../api/types'
import { chatFile } from './ChatLink'
import { MessageText } from './ChatMarkdown'

const projects = [{ alias: 'site', path: '/Users/ana/my site' }]

it.each([
  ['agents/ada/deliverables/a.md', 'agents/ada/deliverables/a.md'],
  ['/workspace/self/deliverables/a.md', 'agents/ada/deliverables/a.md'],
  ['deliverables/a.md', 'agents/ada/deliverables/a.md'],
  ['./deliverables/%C3%BCber%20uns.md', 'agents/ada/deliverables/über uns.md'],
  ['self/deliverables/a.md', 'agents/ada/deliverables/a.md'],
  ['/workspace/self/skills/charts/SKILL.md', 'skills/charts/SKILL.md'],
  ['/workspace/tasks/report/plan.md#steps', 'tasks/report/plan.md'],
  ['tasks/report/plan.md', 'tasks/report/plan.md'],
  ['../wiki/Home.md', 'wiki/Home.md'],
  ['/Users/ana/my%20site/src/x.ts:12', 'projects/site/src/x.ts'],
  ['/Users/ana/my%20site/src/x.ts:12:4', 'projects/site/src/x.ts'],
])('a link to %s opens %s', (href, path) => expect(chatFile(href, 'ada', projects)).toBe(path))

it.each(['', '#part', 'https://example.com/wiki/a.md', '//example.com/a', '/etc/passwd', 'src/x.ts', '/workspace/self/../../x', '/workspace/wiki/../../x'])(
  'a link to "%s" opens no file',
  (href) => expect(chatFile(href, 'ada', projects)).toBeNull(),
)

it('does not guess whose folder is meant when the writer is not known', () => {
  expect(chatFile('/workspace/self/deliverables/a.md', undefined, projects)).toBeNull()
  expect(chatFile('agents/ada/deliverables/a.md', undefined, projects)).toBe('agents/ada/deliverables/a.md')
})

it('makes links only of what an agent wrote', () => {
  const html = (message: Partial<MessageRecord>) =>
    renderToStaticMarkup(
      <MessageText
        message={{ id: 'm', text: '[Report](deliverables/a.md) [Site](https://example.com)', ...message } as MessageRecord}
        outside={false}
        author="ada"
        open={() => {}}
      />,
    )
  expect(html({ role: 'assistant' })).toContain('title="agents/ada/deliverables/a.md"')
  expect(html({ role: 'assistant' })).toContain('href="https://example.com"')
  expect(html({ role: 'outside' })).toContain('[Report](deliverables/a.md)')
})
