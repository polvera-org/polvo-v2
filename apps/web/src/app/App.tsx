import { useContext, useState } from 'react'
import { useStored, SpacePrefix } from '../shared/model'
import type { Theme } from '../domains/settings/Settings'
import { useModelAccounts } from '../domains/credentials/useModelAccounts'
import { BackendContext } from '../domains/chat/ChatPane'
import { updateSpace } from '../api'
import { SpaceApp } from './SpaceApp'
import { FirstUseProvider } from './FirstUseProvider'
import { FirstUseSpace } from './FirstUseSpace'
import { PairingScreen } from './PairingScreen'
import { BackendUnavailable } from './BackendUnavailable'

export function App() {
  const backend = useContext(BackendContext)
  const [theme, changeTheme] = useStored<Theme>('theme', 'light')

  if (backend.status === 'checking') {
    return (
      <main className="overview">
        <p>Connecting to Polvo…</p>
      </main>
    )
  }

  if (backend.status === 'absent') return <BackendUnavailable />
  if (backend.status === 'unauthed') return <PairingScreen />

  return <AuthedApp theme={theme} changeTheme={changeTheme} />
}

function AuthedApp({
  theme,
  changeTheme,
}: {
  theme: Theme
  changeTheme: (theme: Theme) => void
}) {
  const backend = useContext(BackendContext)
  const { accounts, ready: accountsReady } = useModelAccounts(true)
  const [skipProvider, setSkipProvider] = useState(false)
  const [openCredentials, setOpenCredentials] = useState(false)
  const liveSpaces = backend.spaces.map((s) => ({ id: s.id, name: s.name }))
  const current = backend.space?.id ?? liveSpaces[0]?.id ?? ''
  const switchSpace = (id: string) => backend.selectSpace(id)
  const createSpace = (name: string) => {
    void name
  }
  const rename = (name: string) => {
    if (!current) return
    void updateSpace(current, { name }).then(() => backend.refresh())
  }
  if (!liveSpaces.length) {
    return (
      <FirstUseSpace
        onCreated={async (id) => {
          backend.selectSpace(id)
          await backend.refresh()
        }}
      />
    )
  }
  if (!current) return null
  if (!accountsReady) {
    return (
      <main className="overview">
        <p>Loading accounts…</p>
      </main>
    )
  }
  if (backend.health?.runtime_mode === 'live' && !accounts.length && !skipProvider) {
    return (
      <FirstUseProvider
        onConnect={() => {
          setSkipProvider(true)
          setOpenCredentials(true)
        }}
        onSkip={() => setSkipProvider(true)}
      />
    )
  }
  return (
    <SpacePrefix.Provider value={current + ':'}>
      <SpaceApp
        key={`${current}-${openCredentials ? 'creds' : 'home'}`}
        accounts={accounts}
        setAccounts={() => {}}
        spaces={liveSpaces}
        current={current}
        demo={false}
        switchSpace={switchSpace}
        createSpace={createSpace}
        rename={rename}
        theme={theme}
        changeTheme={changeTheme}
        initialPage={openCredentials ? 'Settings' : undefined}
        initialSection={openCredentials ? 'Credentials' : undefined}
      />
    </SpacePrefix.Provider>
  )
}
