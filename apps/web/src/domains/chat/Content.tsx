import { useContext } from 'react'
import type { ReactNode } from 'react'
import { FileTextIcon } from '@phosphor-icons/react'
import { SpacePrefix, type Agent, type Doc, type Item, type SaveFile } from '../../shared/model'
import { sessionKey, type Chat } from '../../shared/chats'
import './content.css'
import './chatMarkdown.css'
import { LiveBackendContext, PairingChatPane } from './LiveChatPane'
import { LiveAgentChat } from './LiveAgentChat'
import { FileView } from './FileView'
import { MockChatView as ChatView } from './MockChatView'

export type ContentProps = {
  record: (chat: Chat, createOnly?: boolean) => void
  item: Item
  paneKey: string
  header: (tools?: ReactNode) => ReactNode
  agents: Agent[]
  docs: Doc[]
  save: SaveFile
  open: (item: Item, split?: boolean, keep?: boolean) => void
  previewPlan: (path: string) => void
  createSkill: (agent: Agent, name: string, body: string) => string
  loadFile?: (path: string) => Promise<void>
  reloadFile?: (path: string) => Promise<void>
  createFile?: (path: string, text?: string) => Promise<unknown>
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
        loadFile={props.loadFile}
        onReloadFile={props.reloadFile ?? props.loadFile}
        createFile={props.createFile}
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
  if (backend.status === 'unauthed' && agent.id === 'polvo' && thread === 'main') {
    return <PairingChatPane key={`pair-${key}`} agent={agent} header={header} />
  }
  if (backend.status === 'authed' && backend.space) {
    return (
      <LiveAgentChat
        key={`live-${backend.space.id}-${agent.id}-${thread}`}
        agent={agent}
        threadId={thread}
        header={header}
        previewPlan={props.previewPlan}
      />
    )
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