import { useContext } from 'react'
import type { ReactNode } from 'react'
import { FileTextIcon } from '@phosphor-icons/react'
import { SpacePrefix, type Agent, type Doc, type Item } from '../../shared/model'
import { sessionKey, type Chat } from '../../shared/chats'
import './content.css'
import { LiveBackendContext, LiveChatPane, PairingChatPane } from './LiveChatPane'
import { FileView } from './FileView'
import { MockChatView as ChatView } from './MockChatView'

export type ContentProps = {
  record: (chat: Chat, createOnly?: boolean) => void
  item: Item
  paneKey: string
  header: (tools?: ReactNode) => ReactNode
  agents: Agent[]
  docs: Doc[]
  save: (path: string, text: string) => void
  open: (item: Item, split?: boolean, keep?: boolean) => void
  previewPlan: (path: string) => void
  createSkill: (agent: Agent, name: string, body: string) => string
}

export function Content(props: ContentProps) {
  const { item, paneKey, agents, docs, save, open, header } = props
  const thread = item.thread ?? 'main'
  const key = sessionKey(useContext(SpacePrefix), item.id, item.kind === 'chat' ? thread : paneKey)
  if (item.kind === 'file') {
    const doc = docs.find(({ path }) => path === item.id)
    return doc ? (
      <FileView
        key={key}
        doc={doc}
        save={save}
        header={header}
        agents={agents}
        open={open}
        docs={docs}
      />
    ) : (
      <section className="pv-content">
        {header()}
        <div className="pv-content-empty">
          <FileTextIcon size={24} />
          <strong>File not found</strong>
          <span>{item.id}</span>
        </div>
      </section>
    )
  }
  const backend = useContext(LiveBackendContext)
  const agent = agents.find(({ id }) => id === item.id)
  if (!agent) {
    return (
      <section className="pv-content">
        {header()}
        <div className="pv-content-empty">Agent not found.</div>
      </section>
    )
  }
  if (agent.id === 'polvo' && thread === 'main') {
    if (backend.status === 'unauthed') {
      return <PairingChatPane key={`pair-${key}`} agent={agent} header={header} />
    }
    if (backend.status === 'authed' && backend.space && backend.thread) {
      return (
        <LiveChatPane
          key={`live-${backend.space.id}-${backend.thread.id}`}
          agent={agent}
          space={backend.space}
          thread={backend.thread}
          header={header}
        />
      )
    }
  }
  return (
    <ChatView
      key={key}
      storageKey={key}
      header={header}
      paneKey={thread}
      record={props.record}
      createSkill={props.createSkill}
      agent={agent}
      docs={docs}
      previewPlan={props.previewPlan}
    />
  )
}