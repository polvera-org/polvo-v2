import { useEffect, useRef } from 'react'
import { mockChatReply, type MockMessage, type MockSession } from './mockChatDemo'

export function useMockChatSessionEffects({
  storageKey,
  paneKey,
  record,
  agent,
  agentIndex,
  docs,
  session,
  setSession,
  messages,
  scroll,
}: {
  storageKey: string
  paneKey: string
  record: (chat: import('../../shared/chats').Chat, fresh?: boolean) => void
  agent: import('../../shared/model').Agent
  agentIndex: number
  docs: import('../../shared/model').Doc[]
  session: MockSession
  setSession: React.Dispatch<React.SetStateAction<MockSession>>
  messages: MockMessage[]
  scroll: React.RefObject<HTMLDivElement | null>
}) {
  useEffect(() => {
    if (paneKey.startsWith('new-'))
      record({ agent: agent.id, thread: paneKey, title: 'New chat', updated: Date.now() }, true)
  }, [record, paneKey, agent.id])
  useEffect(() => {
    try {
      localStorage.setItem(storageKey, JSON.stringify(session))
    } catch {
      /* Keep this session usable without storage. */
    }
  }, [session, storageKey])
  const last = messages.at(-1)
  useEffect(() => {
    if (last?.from !== 'user') return
    const timer = window.setTimeout(() => {
      setSession((current) => {
        if (current.messages.at(-1)?.id !== last.id) return current
        const planDocs = current.messages.some((message) => message.plan) ? docs : undefined
        const reply: MockMessage = {
          id: `${last.id}-reply`,
          from: 'agent',
          text: mockChatReply(last, agentIndex, planDocs),
        }
        return { ...current, messages: [...current.messages, reply] }
      })
    }, 850)
    return () => window.clearTimeout(timer)
  }, [agentIndex, last, docs, setSession])
  const previousMessages = useRef(messages)
  useEffect(() => {
    if (previousMessages.current !== messages && scroll.current)
      scroll.current.scrollTop = scroll.current.scrollHeight
    previousMessages.current = messages
  }, [messages, scroll])
}