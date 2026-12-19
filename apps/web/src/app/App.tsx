import { useStored, SpacePrefix } from '../shared/model'
import type { Theme } from '../domains/settings/Settings'
import { initialAccounts, type Account } from '../domains/credentials/Models'
import { SpaceApp } from './SpaceApp'

export function App() {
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