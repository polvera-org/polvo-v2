import type { RefObject } from 'react'
import { type Agent, type Doc, type Item } from '../shared/model'
import { type Section } from '../domains/settings/Settings'
import type { Space } from '../shared/agentSpaces'
import { type Modal } from './SpaceDialogs'
import type { SpacePage, SpaceRequest } from './useSpaceApp'

export type UseSpaceAppNavigationArgs = {
  space: string
  page: SpacePage
  setPage: (p: SpacePage) => void
  spaceMenu: RefObject<HTMLDivElement | null>
  send: React.Dispatch<React.SetStateAction<SpaceRequest | null>>
  setDrawer: (d: 'left' | 'right' | null) => void
  modal: Modal
  toggle: (m: Modal) => void
  dialog: RefObject<HTMLDialogElement | null>
  type: (v: string) => void
  value: string
  rootPath: string
  setRootPath: (v: string) => void
  live: boolean
  createFile?: (path: string, text?: string) => Promise<unknown>
  spaces: Space[]
  demo: boolean
  createSpace: (name: string) => void
  agents: Agent[]
  defaultModel: { model: string }
  addAgent: (a: Agent) => void | Promise<string | void>
  select: (id: string) => void
  choose: (s: Section) => void
  files: Doc[]
  setFiles: (f: Doc[]) => void
  focus: Item | null
  docs: Doc[]
}