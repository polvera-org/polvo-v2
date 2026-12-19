import type { Agent, Doc, Open } from '../../shared/model'
import type { Account, Selection } from '../credentials/Models'
import type { Service } from '../credentials/Credentials'
import type { Membership } from '../../shared/agentSpaces'
import { SettingsContent } from './SettingsContent'

export const sections = ['Space', 'Agents', 'Skills', 'Credentials', 'Appearance'] as const
export type Section = (typeof sections)[number]
export type Theme = 'light' | 'dark' | 'system'

export type SettingsProps = {
  agents: Agent[]
  update: (a: Agent, access?: string[]) => void | Promise<void>
  memberships: (a: Agent) => Membership[]
  makeMain: (id: string) => void
  deleteAgent: (id: string) => void
  space: string
  rename: (v: string) => void
  theme: Theme
  changeTheme: (v: Theme) => void
  section: Section
  choose: (v: Section) => void
  create: () => void
  selected: string
  select: (v: string) => void
  current: string
  files: Doc[]
  setFiles: (f: Doc[]) => void
  save?: (path: string, text: string) => unknown
  createFile?: (path: string, text?: string) => Promise<unknown>
  open: Open
  setAccounts: (a: Account[]) => void
  services: Service[]
  setServices: (s: Service[]) => void
  setDefaultModel: (s: Selection) => void
}

export function Settings(props: SettingsProps) {
  return <SettingsContent {...props} />
}