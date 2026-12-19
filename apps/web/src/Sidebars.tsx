import { useState, type DragEvent, type ReactNode } from 'react'
import {
  CaretRightIcon,
  ClockCounterClockwiseIcon,
  FileCodeIcon,
  FileTextIcon,
  FolderIcon,
  FolderOpenIcon,
  GitBranchIcon,
  PlusIcon,
  ChatCircleIcon,
  HouseIcon,
  ChatsIcon,
  SidebarSimpleIcon,
  FilePlusIcon,
  NotePencilIcon,
} from '@phosphor-icons/react'
import { Avatar } from './Avatar'
import type { Chat } from './chats'
import { useStored, type Agent, type Doc, type Item, type Open } from './model'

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
export function Roster({
  agents,
  chats,
  focus,
  open,
  add,
  close,
  fresh,
}: {
  agents: Agent[]
  chats: Chat[]
  focus: Item
  open: Open
  add: () => void
  close: () => void
  fresh: (id: string) => void
}) {
  const [folds, setFolds] = useStored<Record<string, boolean>>('chat-folds', { polvo: true })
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
                data-lead={a.id === 'polvo'}
                className={'agent-row ' + (focus.kind === 'chat' && focus.id === a.id ? 'chosen' : '')}
              >
                <button
                  {...draggable(item)}
                  className="open-agent"
                  onClick={(e) => {
                    toggleFold(true)
                    open(item, e.shiftKey, e.detail === 2)
                  }}
                  title={a.name + ' · ' + (a.active ? 'Working' : 'Idle')}
                >
                  <Avatar agent={a} size={a.id === 'polvo' ? 62 : 40} framed />
                  <span className="agent-copy">
                    <b>{a.name}</b>
                    <small>{a.role}</small>
                  </span>
                  <i className={a.active ? 'live-dot' : 'live-dot idle'} />
                </button>
                <div className="agent-tools">
                  <RailButton
                    title={'New chat with ' + a.name}
                    click={() => {
                      toggleFold(true)
                      fresh(a.id)
                    }}
                  >
                    <NotePencilIcon />
                  </RailButton>
                </div>
                <button
                  className="tool fold-toggle"
                  aria-label={`${a.name}: ${expanded ? 'hide' : 'show'} chats`}
                  aria-expanded={expanded}
                  onClick={() => toggleFold(!expanded)}
                >
                  <CaretRightIcon size={14} className={expanded ? 'turned' : ''} />
                </button>
              </div>
              {expanded && (
                <ul className="chat-tree" aria-label={a.name + ' chats'}>
                  {(showAll ? rows : rows.slice(0, 5)).map((c) => {
                    const chat = { ...item, thread: c.thread }
                    const selected =
                      focus.kind === 'chat' && focus.id === a.id && (focus.thread ?? 'main') === c.thread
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
                        {showAll ? 'Show recent' : 'All chats'}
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
        <span className="live-dot" />
        {agents.filter((a) => a.active).length} working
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
  focus: Item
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
        : path.endsWith('.md')
          ? FileTextIcon
          : FileCodeIcon
      const item: Item = { kind: 'file', id: path }
      return (
        <div key={path}>
          <div className={'tree-row ' + (focus.kind === 'file' && focus.id === path ? 'chosen' : '')}>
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
      <div className="side-scroll">{renderTree('', 0)}</div>
      {history && (
        <div className="history">
          <b>
            <GitBranchIcon />
            main
          </b>
          <p>Updated launch brief · 3m</p>
          <p>Added brand notes · 22m</p>
          <p>Created Atlas project · 2h</p>
        </div>
      )}
      <button className="side-foot" onClick={() => setHistory(!history)} aria-expanded={history}>
        <ClockCounterClockwiseIcon size={16} />
        History
        <span className="spacer" />
        <CaretRightIcon className={history ? 'turned' : ''} />
      </button>
    </aside>
  )
}
