import type { PointerEvent } from 'react'
import { type Agent, type Doc, type Item } from '../shared/model'
import { type Section } from '../domains/settings/Settings'
import { type Chat } from '../shared/chats'
import { type Modal } from './SpaceDialogs'
import type { ContentProps } from '../domains/chat/Content'
import type { SpacePage, SpaceRequest } from './useSpaceApp'

export type SpaceAppWorkspaceShellProps = {
  drawer: 'left' | 'right' | null
  setDrawer: (d: 'left' | 'right' | null) => void
  left: boolean
  setLeft: (show: boolean) => void
  right: boolean
  setRight: (show: boolean) => void
  widths: { left: number; right: number }
  setWidths: (w: { left: number; right: number }) => void
  resize: (e: PointerEvent<HTMLDivElement>, side: 'left' | 'right') => void
  agents: Agent[]
  chats: Chat[]
  open: (item: Item, split?: boolean, keep?: boolean, fresh?: boolean) => void
  focus: Item | null
  toggle: (m: Modal) => void
  select: (id: string) => void
  choose: (s: Section) => void
  go: (page: SpacePage) => void
  width: number
  docs: Doc[]
  request: SpaceRequest | null
  onFocus: (item: Item | null) => void
  createSkill: (agent: Agent, name: string, body: string) => string
  save: ContentProps['save']
  record: ContentProps['record']
  loadFile?: ContentProps['loadFile']
  reloadFile?: ContentProps['reloadFile']
  createFile?: ContentProps['createFile']
}