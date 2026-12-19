import { useCallback, useContext, useMemo } from 'react'
import { SpacePrefix, useStored, type Agent } from './model'

export type Chat = { agent: string; thread: string; title: string; updated: number }

export function legacyMain(prefix: string, agent: string) {
  return !prefix ? localStorage.getItem(`polvo:v2:demo:${agent}`) : null
}
export const sessionKey = (prefix: string, agent: string, thread: string) =>
  `${prefix}polvo:v2:content:${encodeURIComponent(thread === 'main' ? legacyMain(prefix, agent) || thread : thread)}:${encodeURIComponent(agent)}`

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
        title: first.text || 'Conversation',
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
    return existing(prefix)
  }, [prefix])
  const [records, setRecords] = useStored('chat-index', initial)
  const chats = useMemo(() => {
    const rows = [...records]
    for (const a of agents) {
      if (!rows.some((c) => c.agent === a.id && c.thread === 'main'))
        rows.unshift({
          agent: a.id,
          thread: 'main',
          title: 'Main chat',
          updated: 0,
        })
    }
    return rows.sort((a, b) => b.updated - a.updated)
  }, [agents, records])
  const record = useCallback(
    (chat: Chat, createOnly = false) =>
      setRecords((old) => {
        const existing = old.find((c) => c.thread === chat.thread && c.agent === chat.agent)
        if (existing && createOnly) return old
        return [{ ...chat, title: chat.title }, ...old.filter((c) => c !== existing)]
      }),
    [setRecords],
  )
  return { chats, record }
}
