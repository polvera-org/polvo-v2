import { useContext, useId, useRef, useState, type DragEvent, type ReactNode } from 'react'
import {
  CaretRightIcon,
  ClockCounterClockwiseIcon,
  FileCodeIcon,
  FileTextIcon,
  FolderIcon,
  FolderOpenIcon,
  GitBranchIcon,
  GraphIcon,
  PlusIcon,
  ChatCircleIcon,
  HouseIcon,
  ChatsIcon,
  SidebarSimpleIcon,
  FilePlusIcon,
  DotsThreeIcon,
  PencilSimpleIcon,
} from '@phosphor-icons/react'
import { Avatar } from '../../shared/Avatar'
import type { Chat } from '../../shared/chats'
import { useStored, type Agent, type Doc, type Item, type Open } from '../../shared/model'
import { LiveBackendContext } from '../chat/LiveChatPane'
import { LiveHistoryBody, LiveWikiSearchBox } from '../wiki/LiveWorkspacePanels'

function draggable(item: Item) {
  return {
    draggable: true,
    onDragStart: (e: DragEvent) => {
      e.dataTransfer.setData('application/x-polvo-item', JSON.stringify(item))
      e.dataTransfer.effectAllowed = 'copyMove'
    },
  }
}
export function RailButton({
  title,
  click,
  children,
}: {
  title: string
  click: () => void
  children: ReactNode
}) {
  return (
    <button className="tool" aria-label={title} title={title} onClick={click}>
      {children}
    </button>
  )
}
function age(updated: number) {
  if (!updated) return ''
  const min = Math.floor((Date.now() - updated) / 60000)
  return min < 1
    ? 'now'
    : min < 60
      ? `${min}m`
      : min < 1440
        ? `${Math.floor(min / 60)}h`
        : `${Math.floor(min / 1440)}d`
}
const statusLabels = {
  working: 'Working',
  ready: 'Ready',
  attention: 'Needs your attention',
  idle: 'Idle',
}
function Status({ status }: { status: Agent['status'] }) {
  const label = statusLabels[status]
  return (
    <span className="agent-status" data-status={status} role="img" title={label} aria-label={label}>
      {status === 'working' && (
        <>
          <i />
          <i />
          <i />
        </>
      )}
    </span>
  )
}
function AgentMenu({ name, create, edit }: { name: string; create: () => void; edit: () => void }) {
  const id = useId()
  const menu = useRef<HTMLDivElement>(null)
  return (
    <>
      <button
        className="tool agent-more"
        aria-label={`Actions for ${name}`}
        popoverTarget={id}
        onClick={(event) => {
          const rect = event.currentTarget.getBoundingClientRect()
          const popup = menu.current!
          popup.style.left = `${Math.max(6, Math.min(rect.right - 192, innerWidth - 198))}px`
          popup.style.top = `${rect.bottom + 98 > innerHeight ? rect.top - 94 : rect.bottom + 3}px`
        }}
      >
        <DotsThreeIcon size={20} weight="bold" />
      </button>
      <div ref={menu} id={id} popover="auto" className="agent-menu" aria-label={`${name} actions`}>
        <button
          onClick={() => {
            menu.current?.hidePopover()
            create()
          }}
        >
          <PlusIcon />
          Create new chat
        </button>
        <button
          onClick={() => {
            menu.current?.hidePopover()
            edit()
          }}
        >
          <PencilSimpleIcon />
          <span>Edit {name}</span>
        </button>
      </div>
    </>
  )
}
export function Roster({
  agents,
  chats,
  focus,
  open,
  add,
  close,
  fresh,
  edit,
}: {
  agents: Agent[]
  chats: Chat[]
  focus: Item | null
  open: Open
  add: () => void
  close: () => void
  fresh: (id: string) => void
  edit: (id: string) => void
}) {
  const working = agents.filter((a) => a.status === 'working').length
  const [folds, setFolds] = useStored<Record<string, boolean>>('chat-folds', { [agents[0].id]: true })
  const [all, setAll] = useState<string[]>([])
  return (
    <aside className="side roster">
      <div className="side-head">
        <strong>Agents</strong>
        <span className="count">{agents.length}</span>
        <span className="spacer" />
        <RailButton title="Create agent" click={add}>
          <PlusIcon />
        </RailButton>
        <RailButton title="Hide agents" click={close}>
          <SidebarSimpleIcon />
        </RailButton>
      </div>
      <div className="side-scroll">
        {agents.map((a) => {
          const item: Item = { kind: 'chat', id: a.id }
          const rows = chats.filter((c) => c.agent === a.id)
          const expanded = !!folds[a.id]
          const showAll = all.includes(a.id)
          const toggleFold = (value: boolean) => setFolds((old) => ({ ...old, [a.id]: value }))
          return (
            <div key={a.id} className="agent-branch">
              <div
                data-lead={a === agents[0]}
                className={'agent-row ' + (focus?.kind === 'chat' && focus.id === a.id ? 'chosen' : '')}
              >
                <button
                  {...draggable(item)}
                  className="open-agent"
                  onClick={(e) => {
                    toggleFold(true)
                    open(item, e.shiftKey, e.detail === 2)
                  }}
                  title={`${a.name} · ${statusLabels[a.status]}`}
                >
                  <span className="agent-portrait">
                    <Avatar agent={a} size={a === agents[0] ? 62 : 40} framed />
                    <Status status={a.status} />
                  </span>
                  <span className="agent-copy">
                    <b>{a.name}</b>
                    <small>{a.role}</small>
                  </span>
                </button>
                <div className="agent-tools">
                  <AgentMenu
                    name={a.name}
                    create={() => {
                      toggleFold(true)
                      fresh(a.id)
                    }}
                    edit={() => edit(a.id)}
                  />
                  <button
                    className="tool fold-toggle"
                    aria-label={`${a.name}: ${expanded ? 'hide' : 'show'} chats`}
                    aria-expanded={expanded}
                    onClick={() => toggleFold(!expanded)}
                  >
                    <CaretRightIcon size={14} className={expanded ? 'turned' : ''} />
                  </button>
                </div>
              </div>
              {expanded && (
                <ul className="chat-tree" aria-label={a.name + ' chats'}>
                  {(showAll ? rows : rows.slice(0, 5)).map((c) => {
                    const chat = { ...item, thread: c.thread }
                    const selected =
                      focus?.kind === 'chat' &&
                      focus.id === a.id &&
                      (focus.thread ?? 'main') === c.thread
                    const Mark = c.thread === 'main' ? HouseIcon : ChatCircleIcon
                    return (
                      <li key={c.thread}>
                        <button
                          {...draggable(chat)}
                          aria-current={selected ? 'page' : undefined}
                          title={c.title}
                          onClick={(e) => open(chat, e.shiftKey, e.detail === 2)}
                        >
                          <Mark size={15} weight={selected ? 'fill' : 'regular'} />
                          <span>{c.title}</span>
                          <time>{age(c.updated)}</time>
                        </button>
                      </li>
                    )
                  })}
                  {rows.length > 5 && (
                    <li>
                      <button
                        className="all-chats"
                        aria-expanded={showAll}
                        onClick={() =>
                          setAll((ids) => (showAll ? ids.filter((id) => id !== a.id) : [...ids, a.id]))
                        }
                      >
                        <ChatsIcon size={15} />
                        {showAll ? 'Show less' : 'Show more'}
                        <small>{rows.length}</small>
                      </button>
                    </li>
                  )}
                </ul>
              )}
            </div>
          )
        })}
      </div>
      <div className="side-foot">
        {working > 0 && <Status status="working" />}
        {working} working
      </div>
    </aside>
  )
}
const labels: Record<string, string> = {
  projects: 'Projects',
  wiki: 'Wiki',
  skills: 'Skills',
  agents: 'Agents',
}
export function Files({
  docs,
  open,
  focus,
  close,
  create,
}: {
  docs: Doc[]
  open: Open
  focus: Item | null
  close: () => void
  create: () => void
}) {
  const [expanded, setExpanded] = useStored('expanded', ['projects', 'projects/Atlas', 'wiki'])
  const [history, setHistory] = useState(false)
  const paths = docs.map((d) => d.path)
  function renderTree(prefix: string, depth: number): ReactNode {
    const names = [
      ...new Set(
        paths.filter((p) => p.startsWith(prefix)).map((p) => p.slice(prefix.length).split('/')[0]),
      ),
    ]
    return names.map((name) => {
      const path = prefix + name
      const folder = !paths.includes(path)
      const opened = expanded.includes(path)
      const Icon = folder
        ? opened
          ? FolderOpenIcon
          : FolderIcon
        : /\.plan$/i.test(path)
          ? GraphIcon
          : path.endsWith('.md')
            ? FileTextIcon
            : FileCodeIcon
      const item: Item = { kind: 'file', id: path }
      return (
        <div key={path}>
          <div className={'tree-row ' + (focus?.kind === 'file' && focus.id === path ? 'chosen' : '')}>
            <button
              className="tree-open"
              style={{ paddingLeft: 6 + depth * 14 }}
              {...(folder ? {} : draggable(item))}
              title={path}
              aria-expanded={folder ? opened : undefined}
              onClick={(e) =>
                folder
                  ? setExpanded((old) =>
                      old.includes(path) ? old.filter((x) => x !== path) : [...old, path],
                    )
                  : open(item, e.shiftKey, e.detail === 2)
              }
            >
              {folder ? (
                <CaretRightIcon size={12} weight="bold" className={opened ? 'turned' : ''} />
              ) : (
                <span style={{ width: 12 }} />
              )}
              <Icon
                size={17}
                weight={folder ? 'duotone' : 'regular'}
                className={folder ? 'folder-icon' : ''}
              />
              <span>{depth === 0 ? labels[name] || name : name}</span>
            </button>
          </div>
          {folder && opened && renderTree(path + '/', depth + 1)}
        </div>
      )
    })
  }
  const backend = useContext(LiveBackendContext)
  const liveSpaceId = backend.status === 'authed' ? backend.space?.id ?? null : null
  return (
    <aside className="side explorer">
      <div className="side-head">
        <strong>Files</strong>
        <span className="spacer" />
        <RailButton title="Create file" click={create}>
          <FilePlusIcon />
        </RailButton>
        <RailButton title="Hide files" click={close}>
          <SidebarSimpleIcon mirrored />
        </RailButton>
      </div>
      {liveSpaceId && <LiveWikiSearchBox spaceId={liveSpaceId} open={open} />}
      <div className="side-scroll">{renderTree('', 0)}</div>
      {history &&
        (liveSpaceId ? (
          <LiveHistoryBody spaceId={liveSpaceId} />
        ) : (
          <div className="history">
            <b>
              <GitBranchIcon />
              main
            </b>
            <p>Updated launch brief · 3m</p>
            <p>Added brand notes · 22m</p>
            <p>Created Atlas project · 2h</p>
          </div>
        ))}
      <button className="side-foot" onClick={() => setHistory(!history)} aria-expanded={history}>
        <ClockCounterClockwiseIcon size={16} />
        History
        <span className="spacer" />
        <CaretRightIcon className={history ? 'turned' : ''} />
      </button>
    </aside>
  )
}
