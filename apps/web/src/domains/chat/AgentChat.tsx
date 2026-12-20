import { useContext, useEffect, useRef, useState } from 'react'
import type { ReactNode } from 'react'
import { createThread, type ThreadInfo } from '../../api'
import type { Agent } from '../../shared/model'
import { BackendContext } from '../backend/BackendProvider'
import { unsavedThread } from '../workspace/tree'
import { ChatPane } from './ChatPane'

function portableAgentId(spaceId: string, agentId: string) {
  const prefix = `${spaceId}:`
  return agentId.startsWith(prefix) ? agentId.slice(prefix.length) : agentId
}

function threadForAgent(
  spaceId: string,
  threads: ThreadInfo[],
  agentId: string,
  requested?: string,
) {
  const mine = threads.filter((thread) => portableAgentId(spaceId, thread.agent_id) === agentId)
  if (requested && requested !== 'main') {
    return mine.find((thread) => thread.id === requested) ?? null
  }
  return mine.find((thread) => thread.title === 'Main') ?? mine[0] ?? null
}

export function AgentChat({
  agent,
  threadId,
  header,
  previewPlan,
  threadCreated,
}: {
  agent: Agent
  threadId?: string
  header: (tools?: ReactNode) => ReactNode
  previewPlan: (path: string) => void
  threadCreated: (thread: string) => void
}) {
  const live = useContext(BackendContext)
  const space = live.space
  const [thread, setThread] = useState<ThreadInfo | null>(null)
  const [error, setError] = useState<string | null>(null)
  const lookedUp = useRef<string | null>(null)

  useEffect(() => {
    if (!space) return
    const existing = threadForAgent(space.id, space.threads, agent.id, threadId)
    if (existing) {
      setThread(existing)
      setError(null)
      lookedUp.current = null
      return
    }
    if (threadId?.startsWith(unsavedThread)) {
      if (lookedUp.current === threadId) return
      lookedUp.current = threadId
      void createThread(space.id, agent.id)
        .then(async (created) => {
          await live.refresh()
          threadCreated(created.id)
        })
        .catch((err) => setError(err instanceof Error ? err.message : 'Could not start a chat'))
      return
    }
    if (threadId && threadId !== 'main') {
      if (lookedUp.current === threadId) {
        setError('Conversation not found')
        return
      }
      lookedUp.current = threadId
      void live.refresh()
      return
    }
    let cancelled = false
    void createThread(space.id, agent.id, 'Main')
      .then(async (created) => {
        if (cancelled) return
        setThread(created)
        await live.refresh()
      })
      .catch((err) => {
        if (!cancelled) setError(err instanceof Error ? err.message : 'Could not open a thread')
      })
    return () => {
      cancelled = true
    }
  }, [agent.id, live.refresh, space, threadId])

  if (!space) {
    return (
      <section className="pv-content" aria-label={`Chat with ${agent.name}`}>
        {header()}
        <div className="pv-content-empty">
          <strong>No space selected</strong>
          <span>Create or open a space to start chatting.</span>
        </div>
      </section>
    )
  }
  if (error) {
    return (
      <section className="pv-content" aria-label={`Chat with ${agent.name}`}>
        {header()}
        <div className="pv-content-empty">
          <strong>Chat unavailable</strong>
          <span>{error}</span>
        </div>
      </section>
    )
  }
  if (!thread) {
    return (
      <section className="pv-content" aria-label={`Chat with ${agent.name}`}>
        {header()}
        <div className="pv-content-empty">
          <strong>Opening conversation…</strong>
        </div>
      </section>
    )
  }
  return (
    <ChatPane
      agent={agent}
      space={space}
      thread={thread}
      header={header}
      previewPlan={previewPlan}
    />
  )
}
