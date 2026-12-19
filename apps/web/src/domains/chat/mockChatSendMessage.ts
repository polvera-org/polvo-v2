import type { FormEvent, KeyboardEvent } from 'react'
import type { Agent } from '../../shared/model'
import { sampleChat } from '../../shared/chats'
import type { MockMessage, MockSession } from './mockChatDemo'

export function mockChatSendMessage({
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
}: {
  disconnected: boolean
  thinking: boolean
  draft: string
  files: string[]
  agent: Agent
  createSkill: (agent: Agent, name: string, body: string) => string
  messages: MockMessage[]
  record: (chat: import('../../shared/chats').Chat) => void
  paneKey: string
  setSession: React.Dispatch<React.SetStateAction<MockSession>>
  input: React.RefObject<HTMLTextAreaElement | null>
}) {
  return (event?: FormEvent) => {
    event?.preventDefault()
    if (disconnected || thinking || (!draft.trim() && !files.length)) return
    const message: MockMessage = { id: `message-${Date.now()}`, from: 'user', text: draft.trim(), files }
    const skill = message.text.match(/^create (?:a )?skill (?:called |named )?([^:\n]{1,70}):\s*([\s\S]+)$/i)
    if (skill) message.skillResult = createSkill(agent, skill[1].trim(), skill[2].trim())
    const first = messages.find((m) => m.from === 'user') ?? message
    record({
      agent: agent.id,
      thread: paneKey,
      title: sampleChat(agent.id, paneKey)?.[0] || first.text.slice(0, 70) || first.files?.[0] || 'Conversation',
      updated: Date.now(),
    })
    setSession((current) => ({
      ...current,
      messages: [...current.messages, message],
      transferred: agent.handoff,
      pending: false,
      draft: '',
      files: [],
    }))
    input.current?.focus()
  }
}

export function mockChatComposeKey(send: (event?: FormEvent) => void) {
  return (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
      event.preventDefault()
      send()
    }
  }
}