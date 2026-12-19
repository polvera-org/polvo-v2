import { useCallback, useContext, useMemo } from 'react'
import { SpacePrefix, useStored, type Agent } from './model'

export type Chat = { agent: string; thread: string; title: string; updated: number }

// Older Atlas conversations are fixtures; their replies and drafts are saved like any other chat.
const examples: Record<string, [string, string, string][]> = {
  polvo: [
    [
      'Launch checklist',
      'What’s left before launch?',
      'Check the signup flow, review the final copy and send the first invitations.',
    ],
    [
      'Weekly priorities',
      'What should the team focus on this week?',
      'Finish onboarding first. The landing page and invitation emails can move forward together.',
    ],
    [
      'Research handoff',
      'What did we learn from the interviews?',
      'Teams want to see the next action and its owner without opening another tool. Nova has the notes.',
    ],
    [
      'Beta invitations',
      'How should we invite the beta cohort?',
      'Start with ten teams, then adjust the welcome message based on their feedback.',
    ],
    [
      'Studio wiki',
      'How should we organize our wiki?',
      'Keep a short index and link to research, decisions and working agreements.',
    ],
    [
      'Meet the team',
      'Who is working on Atlas?',
      'Ada handles engineering, Nova leads strategy, and Milo owns design. I coordinate the work.',
    ],
  ],
  ada: [
    [
      'Signup flow',
      'Which fields do we need?',
      'Start with an email address alone. Ask for team details once the invitation is accepted.',
    ],
    [
      'Mobile testing',
      'What needs testing on mobile?',
      'Check the keyboard, narrow layouts, and the signup confirmation state.',
    ],
  ],
  nova: [
    ['Audience research', 'Who is Atlas for?', 'Small teams coordinating work across several tools.'],
  ],
  milo: [
    [
      'Brand direction',
      'How should Atlas feel?',
      'Calm and approachable, with paper tones and one cool accent.',
    ],
  ],
}
export function sampleChat(agent: string, thread: string) {
  return thread.startsWith('sample-') ? examples[agent]?.[Number(thread.slice(7))] : undefined
}
const mainTitles: Record<string, string> = {
  polvo: 'Atlas launch plan',
  ada: 'Landing page scope',
  nova: 'Launch positioning',
  milo: 'Landing page design',
}
export function legacyMain(prefix: string, agent: string) {
  return !prefix ? localStorage.getItem(`polvo:v2:demo:${agent}`) : null
}
export const sessionKey = (prefix: string, agent: string, thread: string) =>
  `${prefix}polvo:v2:content:${encodeURIComponent(thread === 'main' ? legacyMain(prefix, agent) || thread : thread)}:${encodeURIComponent(agent)}`

// Recover sessions created by the original pane-keyed prototype, including closed tabs.
function existing(prefix: string): Chat[] {
  const start = prefix + 'polvo:v2:content:'
  const rows: Chat[] = []
  for (const key of Object.keys(localStorage)) {
    if (!key.startsWith(start)) continue
    try {
      const [thread, agent] = key.slice(start.length).split(':').map(decodeURIComponent)
      const { messages } = JSON.parse(localStorage.getItem(key)!)
      const first = messages.find((m: { from: string }) => m.from === 'user')
      if (!first || !agent || !thread) continue
      rows.push({
        agent,
        thread: thread === legacyMain(prefix, agent) ? 'main' : thread,
        title:
          first.id === 'intro-user' ? mainTitles[agent] || 'Main chat' : first.text || 'Conversation',
        updated:
          Number(messages.findLast((m: { from: string }) => m.from === 'user')?.id.split('-')[1]) ||
          Date.now(),
      })
    } catch {
      /* Ignore malformed preview data. */
    }
  }
  return rows
}
export function useChats(agents: Agent[]) {
  const prefix = useContext(SpacePrefix)
  const initial = useMemo(() => {
    if (localStorage.getItem('pv2.' + prefix + 'chat-index')) return []
    const rows = existing(prefix)
    if (!prefix)
      for (const [agent, samples] of Object.entries(examples)) {
        if (!rows.some((c) => c.agent === agent && c.thread === 'main'))
          rows.push({ agent, thread: 'main', title: mainTitles[agent], updated: Date.now() - 120000 })
        samples.forEach(([title], i) =>
          rows.push({
            agent,
            thread: `sample-${i}`,
            title,
            updated: Date.now() - [22, 89, 240, 1440, 2880, 7200][i] * 60000,
          }),
        )
      }
    return rows
  }, [prefix])
  const [records, setRecords] = useStored('chat-index', initial)
  const chats = useMemo(() => {
    const rows = [...records]
    for (const a of agents) {
      if (!rows.some((c) => c.agent === a.id && c.thread === 'main'))
        rows.unshift({
          agent: a.id,
          thread: 'main',
          title: (!prefix && mainTitles[a.id]) || 'Main chat',
          updated: 0,
        })
    }
    return rows.sort((a, b) => b.updated - a.updated)
  }, [agents, records, prefix])
  const record = useCallback(
    (chat: Chat, createOnly = false) =>
      setRecords((old) => {
        const existing = old.find((c) => c.thread === chat.thread && c.agent === chat.agent)
        if (existing && createOnly) return old
        const title = (chat.thread === 'main' && !prefix && mainTitles[chat.agent]) || chat.title
        return [{ ...chat, title }, ...old.filter((c) => c !== existing)]
      }),
    [setRecords, prefix],
  )
  return { chats, record }
}
