import { useContext, useEffect, useState } from 'react'
import { useStored, SpacePrefix, type LayoutMode } from '../shared/model'
import type { Theme } from '../domains/settings/Settings'
import { useModelAccounts } from '../domains/credentials/useModelAccounts'
import { BackendContext } from '../domains/backend/BackendProvider'
import { Onboarding } from '../domains/onboarding/Onboarding'
import { updateSpace } from '../api'
import { SpaceApp } from './SpaceApp'
import { SignInScreen } from './SignInScreen'
import { BackendUnavailable } from './BackendUnavailable'

export function App() {
  const backend = useContext(BackendContext)
  // Until the owner picks one, the screens follow the system.
  const [theme, changeTheme] = useStored<Theme>('theme', 'system')
  const [layout, changeLayout] = useStored<LayoutMode>('layout', 'technical')

  useEffect(() => {
    document.documentElement.dataset.theme = theme
    for (const meta of document.querySelectorAll<HTMLMetaElement>('meta[name="theme-color"]')) {
      const scheme = meta.dataset.scheme
      if (theme === 'system') meta.media = `(prefers-color-scheme: ${scheme})`
      else meta.media = theme === scheme ? 'all' : 'not all'
    }
  }, [theme])

  if (backend.status === 'checking') {
    return (
      <main className="overview">
        <p>Connecting to Polvo…</p>
      </main>
    )
  }

  if (backend.status === 'absent') return <BackendUnavailable />
  if (backend.status === 'unauthed') return <SignInScreen />

  return <AuthedApp theme={theme} changeTheme={changeTheme} layout={layout} changeLayout={changeLayout} />
}

function AuthedApp({
  theme,
  changeTheme,
  layout,
  changeLayout,
}: {
  theme: Theme
  changeTheme: (theme: Theme) => void
  layout: LayoutMode
  changeLayout: (layout: LayoutMode) => void
}) {
  const backend = useContext(BackendContext)
  const { accounts, ready: accountsReady } = useModelAccounts()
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
    return (
      <main className="overview">
        <p>Loading accounts…</p>
      </main>
    )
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
        layout={layout}
        changeLayout={changeLayout}
      />
    </SpacePrefix.Provider>
  )
}
