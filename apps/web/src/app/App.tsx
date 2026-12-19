import { useContext } from 'react'
import { useStored, SpacePrefix } from '../shared/model'
import type { Theme } from '../domains/settings/Settings'
import { initialAccounts, type Account } from '../domains/credentials/Models'
import { LiveBackendContext } from '../domains/chat/LiveChatPane'
import { updateSpace } from '../api'
import { SpaceApp } from './SpaceApp'
import { FirstUseSpace } from './FirstUseSpace'

export function App() {
  const backend = useContext(LiveBackendContext)
  const [originalName] = useStored('space', 'Atlas Studio')
  const [registry, setRegistry] = useStored('spaces', {
    current: 'atlas',
    spaces: [{ id: 'atlas', name: originalName }],
  })
  const { current, spaces } = registry
  const demo = current === 'atlas'
  const [theme, changeTheme] = useStored<Theme>('theme', 'light')
  const [legacyFee] = useStored('fee', 20)
  const [accounts, setAccounts] = useStored<Account[]>(
    'provider-accounts',
    initialAccounts.map((a) => ({ ...a, fee: legacyFee })),
  )
  const switchSpace = (id: string) => setRegistry({ ...registry, current: id })
  const createSpace = (name: string) => {
    const id = crypto.randomUUID()
    setRegistry({ current: id, spaces: [...spaces, { id, name }] })
  }
  const rename = (name: string) =>
    setRegistry({
      ...registry,
      spaces: spaces.map((s) => (s.id === current ? { ...s, name } : s)),
    })

  if (backend.status === 'checking') {
    return (
      <main className="overview">
        <p>Connecting to Polvo…</p>
      </main>
    )
  }

  if (backend.status === 'authed') {
    return (
      <LiveAuthedApp
        accounts={accounts}
        setAccounts={setAccounts}
        theme={theme}
        changeTheme={changeTheme}
      />
    )
  }

  return (
    <SpacePrefix.Provider value={demo ? '' : current + ':'}>
      <SpaceApp
        key={current}
        accounts={accounts}
        setAccounts={setAccounts}
        spaces={spaces}
        current={current}
        demo={demo}
        switchSpace={switchSpace}
        createSpace={createSpace}
        rename={rename}
        theme={theme}
        changeTheme={changeTheme}
      />
    </SpacePrefix.Provider>
  )
}

function LiveAuthedApp({
  accounts,
  setAccounts,
  theme,
  changeTheme,
}: {
  accounts: Account[]
  setAccounts: (a: Account[]) => void
  theme: Theme
  changeTheme: (theme: Theme) => void
}) {
  const backend = useContext(LiveBackendContext)
  const liveSpaces = backend.spaces.map((s) => ({ id: s.id, name: s.name }))
  const current = backend.space?.id ?? liveSpaces[0]?.id ?? ''
  const demo = current === 'atlas'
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
  return (
    <SpacePrefix.Provider value={demo ? '' : current + ':'}>
      <SpaceApp
        key={current}
        accounts={accounts}
        setAccounts={setAccounts}
        spaces={liveSpaces}
        current={current}
        demo={demo}
        switchSpace={switchSpace}
        createSpace={createSpace}
        rename={rename}
        theme={theme}
        changeTheme={changeTheme}
      />
    </SpacePrefix.Provider>
  )
}
