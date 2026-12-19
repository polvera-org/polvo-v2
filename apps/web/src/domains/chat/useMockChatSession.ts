import { useContext, useRef, useState } from 'react'
import { ModelContext, routeId } from '../credentials/Models'
import { SpacePrefix, team, type Agent, type Doc } from '../../shared/model'
import { readMockSession } from './mockChatDemo'
import { useMockChatSessionEffects } from './useMockChatSession.effects'
import { mockChatComposeKey, mockChatSendMessage } from './mockChatSendMessage'

export function useMockChatSession({
  storageKey,
  paneKey,
  record,
  createSkill,
  agent,
  docs,
}: {
  storageKey: string
  paneKey: string
  record: (chat: import('../../shared/chats').Chat, fresh?: boolean) => void
  createSkill: (agent: Agent, name: string, body: string) => string
  agent: Agent
  docs: Doc[]
}) {
  const agentIndex = team.findIndex(({ id }) => id === agent.id)
  const demoSpace = !useContext(SpacePrefix)
  const [session, setSession] = useState(() => readMockSession(storageKey, agent, agentIndex, paneKey, demoSpace))
  const scroll = useRef<HTMLDivElement>(null)
  const upload = useRef<HTMLInputElement>(null)
  const input = useRef<HTMLTextAreaElement>(null)
  useMockChatSessionEffects({
    storageKey,
    paneKey,
    record,
    agent,
    agentIndex,
    docs,
    session,
    setSession,
    messages: session.messages,
    scroll,
  })
  const { messages, draft, files } = session
  const baseline = `${routeId(agent)}:${agent.handoff ?? 0}`
  const model = session.baseline === baseline && session.override ? session.override : agent
  const { accounts } = useContext(ModelContext)
  const disconnected = Boolean(
    model.account && model.account !== 'crab' && !accounts.some((a) => a.id === model.account),
  )
  const handoff =
    !!messages.length && (session.pending || (agent.handoff ?? 0) > (session.transferred ?? 0))
  const thinking = messages.at(-1)?.from === 'user'
  const send = mockChatSendMessage({
    disconnected,
    thinking,
    draft,
    files,
    agent,
    createSkill,
    messages,
    record,
    paneKey,
    setSession,
    input,
  })
  return {
    session,
    setSession,
    scroll,
    upload,
    input,
    messages,
    draft,
    files,
    model,
    baseline,
    disconnected,
    handoff,
    thinking,
    send,
    composeKey: mockChatComposeKey(send),
    agent,
  }
}