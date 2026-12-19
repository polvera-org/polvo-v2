import type { ReactNode } from 'react'
import { planPath } from '../plans/flow'
import type { Agent, Doc } from '../../shared/model'
import type { ContentProps } from './Content'
import { MockChatCompose } from './MockChatCompose'
import { MockChatTranscript } from './MockChatTranscript'
import { useMockChatSession } from './useMockChatSession'

export function MockChatView({
  storageKey,
  paneKey,
  record,
  createSkill,
  agent,
  docs,
  previewPlan,
  header,
}: Pick<ContentProps, 'paneKey' | 'docs' | 'previewPlan' | 'header' | 'record' | 'createSkill'> & {
  storageKey: string
  agent: Agent
}) {
  const chat = useMockChatSession({ storageKey, paneKey, record, createSkill, agent, docs })
  const plan = docs.find((d) => d.path === planPath)
  return (
    <section className="pv-content" aria-label={`Chat with ${agent.name}`}>
      {header()}
      <MockChatTranscript
        agent={agent}
        messages={chat.messages}
        thinking={chat.thinking}
        plan={plan}
        previewPlan={previewPlan}
        scrollRef={chat.scroll}
      />
      <MockChatCompose
        agent={agent}
        model={chat.model}
        baseline={chat.baseline}
        disconnected={chat.disconnected}
        handoff={chat.handoff}
        thinking={chat.thinking}
        draft={chat.draft}
        files={chat.files}
        setSession={chat.setSession}
        upload={chat.upload}
        input={chat.input}
        send={chat.send}
        composeKey={chat.composeKey}
      />
    </section>
  )
}