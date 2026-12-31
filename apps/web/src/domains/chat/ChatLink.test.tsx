import { renderToStaticMarkup } from 'react-dom/server'
import { useContext, type ContextType } from 'react'
import { expect, it } from 'vitest'
import type { MessageRecord } from '../../api/types'
import { BackendContext } from '../backend/BackendProvider'
import { ChatLink, chatFile, LinksContext } from './ChatLink'
import { fileKind, firstLines, previewKind, shortName, sizeWords } from './fileCards'
import { cardedFiles, MessageText } from './ChatMarkdown'

const projects = [{ alias: 'site', path: '/Users/ana/my site' }]
const agents = [{ id: 'ada' }, { id: 'bo' }]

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
])('a link to %s opens %s', (href, path) => expect(chatFile(href, 'ada', projects, agents)).toBe(path))

it.each(['', '#part', 'https://example.com/wiki/a.md', '//example.com/a', '/etc/passwd', 'src/x.ts', '/workspace/self/../../x', '/workspace/wiki/../../x'])(
  'a link to "%s" opens no file',
  (href) => expect(chatFile(href, 'ada', projects, agents)).toBeNull(),
)

it('does not guess whose folder is meant when the writer is not known', () => {
  expect(chatFile('/workspace/self/deliverables/a.md', undefined, projects, agents)).toBeNull()
  expect(chatFile('agents/ada/deliverables/a.md', undefined, projects, agents)).toBe('agents/ada/deliverables/a.md')
})

it.each([
  'agents/old/deliverables/a.md',
  '/workspace/agents/old/deliverables/a.md',
])('looks in the writer\'s folder for %s, whose agent is gone', (href) =>
  expect(chatFile(href, 'ada', projects, agents)).toBe('agents/ada/deliverables/a.md'),
)

it.each([
  ['agents/bo/deliverables/a.md', 'ada'],
  ['agents/old/deliverables/a.md', undefined],
  ['agents/old/deliverables/a.md', 'owner'],
  ['tasks/old/a.md', 'ada'],
  // An agent that the space cannot read is not in the list either, and its settings are not the writer's.
  ['agents/old/agent.yaml', 'ada'],
  ['agents/old/SOUL.md', 'ada'],
])('leaves %s of the writer %s as it is', (href, author) => expect(chatFile(href, author, projects, agents)).toBe(href))

it('does not look for a writer\'s link among the agents of another space', () => {
  // Just after a change of space: the space is the new one, the details are still the old one's.
  function AfterSwitch() {
    const backend = useContext(BackendContext)
    const stale = { ...backend, space: { id: 'new' }, detail: { id: 'old', agents, projects: [] } }
    return (
      <BackendContext.Provider value={stale as unknown as ContextType<typeof BackendContext>}>
        <LinksContext.Provider value={{ author: 'ada', open: () => {} }}>
          <ChatLink href="agents/cy/deliverables/a.md">Report</ChatLink>
        </LinksContext.Provider>
      </BackendContext.Provider>
    )
  }
  expect(renderToStaticMarkup(<AfterSwitch />)).toContain('title="agents/cy/deliverables/a.md"')
})

const answer = (text: string) =>
  renderToStaticMarkup(
    <MessageText
      message={{ id: 'm', role: 'assistant', text } as MessageRecord}
      outside={false}
      author="ada"
      open={() => {}}
    />,
  )

/** What the card says in its `part`. */
const text = (html: string, part: 'name' | 'about') =>
  new RegExp(`class="pv-file-card-${part}"[^>]*>(.*?)</(?:bdi|span)>(?=<span class="pv-file-card-|</span></button>|</span><span class="pv-file-card-preview")`)
    .exec(html)![1]
    .replace(/<[^>]+>/g, '')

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

it.each([
  '[Report](deliverables/a.md)',
  '- [Report](deliverables/a.md)\n- [Other](/workspace/self/deliverables/b.pdf)',
  '- [Report](deliverables/a.md)\n\n- [Other](deliverables/b.md)',
  'Done.\n\n[Report](agents/bo/deliverables/a.md)',
])('shows a card for a file made for the owner that stands alone: %j', (text) => {
  expect(answer(text)).toContain('pv-file-card')
})

it.each([
  'See [the report](deliverables/a.md).',
  '[One](deliverables/a.md) [Two](deliverables/b.md)',
  '**[Report](deliverables/a.md)**',
  '| File |\n| --- |\n| [Report](deliverables/a.md) |',
  '[Plan](/workspace/tasks/launch/plan.md)',
  '[Home](/workspace/wiki/Home.md)',
  '[Site](https://example.com/agents/ada/deliverables/a.md)',
])('keeps a link as a link: %j', (text) => {
  expect(answer(text)).not.toContain('pv-file-card')
})

it.each([
  ['agents/ada/deliverables/20261226-1840-report.md', 'report.md'],
  ['agents/ada/deliverables/report-20261226-1840.md', 'report-20261226-1840.md'],
  ['agents/ada/deliverables/20261226-1840-.md', '20261226-1840-.md'],
])('names %s %s', (path, name) => expect(shortName(path)).toBe(name))

it('says the kind and the size in words', () => {
  expect(fileKind('a/B.PDF').words).toBe('PDF')
  expect(fileKind('a/md').words).toBe('File')
  expect([0, 999, 4012, 999_600, 2_500_000].map(sizeWords)).toEqual(['0 B', '999 B', '4 KB', '1.0 MB', '2.5 MB'])
})

it.each([
  ['Before the change', 'Before the change', 'chart.png · Picture'],
  ['**After** the `change`', 'After the change', 'chart.png · Picture'],
])('shows the words of the link %j over the name of the file', (words, shown, about) => {
  const html = answer(`[${words}](deliverables/20261226-1840-chart.png)`)
  expect(text(html, 'name')).toBe(shown)
  expect(html).toContain(`title="${shown}\nagents/ada/deliverables/20261226-1840-chart.png"`)
  expect(text(html, 'about')).toMatch(new RegExp(`^${about}`))
})

it.each([
  'chart.png',
  '20261226-1840-chart.png',
  'deliverables/20261226-1840-chart.png',
  '/workspace/self/deliverables/20261226-1840-chart.png',
  'agents/ada/deliverables/20261226-1840-chart.png',
  '',
])('names the file once when the words are %j', (words) => {
  const html = answer(`[${words}](deliverables/20261226-1840-chart.png)`)
  expect(text(html, 'name')).toBe('chart.png')
  expect(html).toContain('data-path="agents/ada/deliverables/20261226-1840-chart.png"')
  expect(text(html, 'about')).toMatch(/^Picture/)
})

it.each([
  ['a/chart.PNG', 'picture'],
  ['a/photo.jpeg', 'picture'],
  ['a/report.md', 'lines'],
  ['a/run.log', 'lines'],
  ['a/logo.svg', undefined],
  ['a/photo.heic', undefined],
  ['a/data.csv', undefined],
  ['a/main.rs', undefined],
  ['a/page.html', undefined],
])('previews %s as %s', (path, preview) => expect(previewKind(path)).toBe(preview))

it('takes the first lines that say something, as they are written', () => {
  expect(firstLines('---\ntitle: x\n---\n\n# Sales\r\n\n  - <b>up</b>\n\nthree\nfour')).toEqual([
    '# Sales',
    '  - <b>up</b>',
    'three',
  ])
  expect(firstLines('\n \n')).toEqual([])
  expect(firstLines('x'.repeat(100_000))[0]).toHaveLength(200)
})

it('makes a card with first lines taller before its file is known', () => {
  expect(answer('[A](deliverables/a.md)')).toContain('data-preview="lines"')
  expect(answer('[A](deliverables/a.png)')).not.toContain('data-preview')
  expect(answer('[A](deliverables/a.pdf)')).not.toContain('data-preview')
})

it('knows which files of an answer have a card', () => {
  const carded = (outside: boolean, ...texts: string[]) => [
    ...cardedFiles(
      texts.map((text) => ({ id: 'm', role: 'assistant', text }) as MessageRecord),
      outside,
      'ada',
      projects,
      agents,
    ),
  ]
  expect(
    carded(false, '- [A](deliverables/a.md)\n- see [B](deliverables/b.md)', '[C](/workspace/self/deliverables/c%20d.csv)'),
  ).toEqual(['agents/ada/deliverables/a.md', 'agents/ada/deliverables/c d.csv'])
  expect(carded(false, '- [ ] [A](deliverables/a.md)', '[Plan](/workspace/tasks/a/plan.md)')).toEqual([])
  // In a chat with outside text a picture is its address, which can be a card too.
  expect(carded(true, '![](deliverables/a.png)')).toEqual(['agents/ada/deliverables/a.png'])
  expect(carded(false, '![](deliverables/a.png)')).toEqual([])
})
