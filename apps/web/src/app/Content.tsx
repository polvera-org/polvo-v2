import { FileTextIcon } from '@phosphor-icons/react'
import type { Agent, Doc, Item, Open, SaveFile } from '../shared/model'
import './content.css'
import '../domains/chat/chatMarkdown.css'
import { AgentChat } from '../domains/chat/AgentChat'
import { FileView } from '../domains/files/FileView'
import { useStillComing } from '../domains/chat/useStillComing'
import { isPicture } from '../domains/chat/FileChips'
import { PictureView } from '../domains/files/PictureView'

export type ContentProps = {
  item: Item
  paneKey: string
  agents: Agent[]
  docs: Doc[]
  save: SaveFile
  open: Open
  /** Shows a turn in Logs. A page without chats has no use for it. */
  openLog?: (runId: string) => void
  threadCreated: (thread: string) => void
  loadFile: (path: string) => Promise<void>
  createFile: (path: string, text?: string) => Promise<unknown>
}

function MissingFile({ path, listed, live }: { path: string; listed: boolean; live: boolean }) {
  const coming = useStillComing(live)
  return (
    <section className="pv-content">
      <div className="pv-content-empty">
        <FileTextIcon size={24} />
        <strong>{!listed ? 'Loading file…' : coming ? 'Not here yet' : 'File not found'}</strong>
        <span>{path}</span>
        {listed && (
          <span>If an agent is still working on it, it shows here when the turn ends. If not, it was moved, deleted or not saved.</span>
        )}
      </div>
    </section>
  )
}

export function Content(props: ContentProps) {
  const { item, agents, docs } = props
  if (item.kind === 'file') {
    const doc = docs.find(({ path }) => path === item.id)
    // The server sends the pictures of agents' folders only.
    if (doc && doc.path.startsWith('agents/') && isPicture(doc.path))
      return <PictureView key={item.id} doc={doc} loadFile={props.loadFile} />
    if (doc) return <FileView {...props} key={`${item.id}:${props.paneKey}`} doc={doc} />
    // An agent's own folder gets its files when the turn ends. Any other file shows as soon as it is written.
    const owner = /^agents\/([^/]+)\//.exec(item.id)?.[1]
    const live = agents.some(({ id, status }) => id === owner && status === 'working')
    return <MissingFile key={item.id} path={item.id} listed={docs.length > 0} live={live} />
  }
  const agent = agents.find(({ id }) => id === item.id)
  if (!agent) {
    return (
      <section className="pv-content">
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
      draft={item.draft}
      title={item.title}
      threadCreated={props.threadCreated}
      team={{ agents, open: props.open, openLog: props.openLog }}
    />
  )
}
