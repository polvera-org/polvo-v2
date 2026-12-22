import { GraphIcon, FileTextIcon, PlusIcon } from '@phosphor-icons/react'
import { Avatar } from '../../shared/Avatar'
import type { Agent, Item, Chat } from '../../shared/model'

export function workspaceAgent(agents: Agent[], i: Item) {
  return i.kind === 'chat' ? agents.find((a) => a.id === i.id) : undefined
}

export function workspaceLabel(agents: Agent[], chats: Chat[], i: Item) {
  const a = workspaceAgent(agents, i)
  if (i.kind === 'pick') return 'New pane'
  if (!a) return i.id.split('/').pop()!
  if (!i.thread || i.thread === 'main') return a.name
  const chat = chats.find((c) => c.agent === i.id && c.thread === i.thread)
  return `${a.name} · ${chat?.title ?? 'New chat'}`
}

export function workspaceIcon(agents: Agent[], i: Item) {
  const a = workspaceAgent(agents, i)
  if (i.kind === 'pick') return <PlusIcon size={17} color="var(--muted)" />
  if (i.kind === 'file' && /\.plan$/i.test(i.id)) return <GraphIcon size={17} color="var(--accent)" />
  return a ? <Avatar agent={a} size={21} /> : <FileTextIcon size={17} color="var(--accent)" />
}