import { useEffect } from 'react'
import { type Account } from '../domains/credentials/Models'
import { type Theme } from '../domains/settings/Settings'
import { type Space } from '../shared/agentSpaces'
import { useSpaceApp } from './useSpaceApp'
import { SpaceAppView } from './SpaceAppView'

export function SpaceApp(props: {
  accounts: Account[]
  setAccounts: (a: Account[]) => void
  spaces: Space[]
  current: string
  demo: boolean
  switchSpace: (id: string) => void
  createSpace: (name: string) => void
  rename: (name: string) => void
  theme: Theme
  changeTheme: (theme: Theme) => void
  initialPage?: import('./useSpaceApp').SpacePage
  initialSection?: import('../domains/settings/Settings').Section
}) {
  const app = useSpaceApp({
    accounts: props.accounts,
    spaces: props.spaces,
    current: props.current,
    demo: props.demo,
    switchSpace: props.switchSpace,
    createSpace: props.createSpace,
    theme: props.theme,
    initialPage: props.initialPage,
    initialSection: props.initialSection,
  })
  useEffect(() => {
    document.documentElement.dataset.theme = props.theme
  }, [props.theme])
  return <SpaceAppView {...props} app={app} />
}