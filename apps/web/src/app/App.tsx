import { useContext, useEffect, useState } from 'react'
import { useStored, SpacePrefix } from '../shared/model'
import type { Theme } from '../domains/settings/Settings'
import { useModelAccounts } from '../domains/credentials/useModelAccounts'
import { BackendContext } from '../domains/backend/BackendProvider'
import { Onboarding } from '../domains/onboarding/Onboarding'
import { updateSpace } from '../api'
import { SpaceApp } from './SpaceApp'
import { SignInScreen } from './SignInScreen'
import { BackendUnavailable } from './BackendUnavailable'
import { LoadingScreen } from './LoadingScreen'

export function App() {
  const backend = useContext(BackendContext)
  // Until the owner picks one, the screens follow the system.
  const [theme, changeTheme] = useStored<Theme>('theme', 'system')
  // Asked for while Polvo still connects, so that a space does not wait for them once more.
  const accounts = useModelAccounts(backend.status === 'checking' || backend.status === 'authed')

  useEffect(() => {
    document.documentElement.dataset.theme = theme
    for (const meta of document.querySelectorAll<HTMLMetaElement>('meta[name="theme-color"]')) {
      const scheme = meta.dataset.scheme
      if (theme === 'system') meta.media = `(prefers-color-scheme: ${scheme})`
      else meta.media = theme === scheme ? 'all' : 'not all'
    }
  }, [theme])

  if (backend.status === 'checking') {
    return <LoadingScreen status="Connecting to Polvo…" />
  }

  if (backend.status === 'absent') return <BackendUnavailable />
  if (backend.status === 'unauthed') return <SignInScreen />

  return <AuthedApp {...accounts} theme={theme} changeTheme={changeTheme} />
}

function AuthedApp({
  accounts,
  ready: accountsReady,
  theme,
  changeTheme,
}: ReturnType<typeof useModelAccounts> & { theme: Theme; changeTheme: (theme: Theme) => void }) {
  const backend = useContext(BackendContext)
  // An owner with no space gets the first run. The space it creates keeps it open until Finish.
  const [firstRun, setFirstRun] = useState(false)
  const liveSpaces = backend.spaces.map((s) => ({ id: s.id, name: s.name }))
  const current = backend.space?.id ?? liveSpaces[0]?.id ?? ''
  const switchSpace = (id: string) => backend.selectSpace(id)
  const rename = (name: string) => {
    if (!current) return
    void updateSpace(current, { name }).then(() => backend.refresh())
  }
  if (firstRun || !liveSpaces.length) {
    return (
      <Onboarding
        created={async (space) => {
          setFirstRun(true)
          backend.selectSpace(space.id)
          await backend.refresh()
        }}
        done={() => setFirstRun(false)}
      />
    )
  }
  if (!current) return null
  if (!accountsReady) {
    return <LoadingScreen status="Loading accounts…" />
  }
  return (
    <SpacePrefix.Provider value={current + ':'}>
      <SpaceApp
        key={current}
        accounts={accounts}
        spaces={liveSpaces}
        current={current}
        switchSpace={switchSpace}
        rename={rename}
        theme={theme}
        changeTheme={changeTheme}
      />
    </SpacePrefix.Provider>
  )
}
