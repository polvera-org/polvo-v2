import type { ReactNode } from 'react'
import { FileTextIcon } from '@phosphor-icons/react'
import type { Agent, Doc, Item, SaveFile } from '../shared/model'
import './content.css'
import '../domains/chat/chatMarkdown.css'
import { AgentChat } from '../domains/chat/AgentChat'
import { FileView } from '../domains/files/FileView'

export type ContentProps = {
  item: Item
  paneKey: string
  header: (tools?: ReactNode) => ReactNode
  agents: Agent[]
  docs: Doc[]
  save: SaveFile
  open: (item: Item, split?: boolean, keep?: boolean) => void
  previewPlan: (path: string) => void
  threadCreated: (thread: string) => void
  loadFile: (path: string) => Promise<void>
  reloadFile: (path: string) => Promise<void>
  createFile: (path: string, text?: string) => Promise<unknown>
}

export function Content(props: ContentProps) {
  const { item, agents, docs, header } = props
  if (item.kind === 'file') {
    const doc = docs.find(({ path }) => path === item.id)
    if (doc) return <FileView {...props} key={`${item.id}:${props.paneKey}`} doc={doc} />
    return (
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
  const agent = agents.find(({ id }) => id === item.id)
  if (!agent) {
    return (
      <section className="pv-content">
        {header()}
        <div className="pv-content-empty">Agent not found.</div>
      </section>
    )
  }
  const thread = item.thread ?? 'main'
  return (
    <AgentChat
      key={`${agent.id}-${thread}`}
      agent={agent}
      threadId={thread}
      header={header}
      previewPlan={props.previewPlan}
      threadCreated={props.threadCreated}
    />
  )
}
