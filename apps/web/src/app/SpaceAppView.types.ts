import type { useSpaceApp } from './useSpaceApp'
import { type Account } from '../domains/credentials/Models'
import type { Space } from '../shared/agentSpaces'
import { type Theme } from '../domains/settings/Settings'

export type SpaceAppViewProps = {
  app: ReturnType<typeof useSpaceApp>
  accounts: Account[]
  setAccounts: (a: Account[]) => void
  spaces: Space[]
  current: string
  demo: boolean
  switchSpace: (id: string) => void
  rename: (name: string) => void
  theme: Theme
  changeTheme: (theme: Theme) => void
}