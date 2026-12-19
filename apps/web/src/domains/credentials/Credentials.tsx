import { useContext, useState } from 'react'
import { ModelContext, type Account, type Provider } from './Models'
import { AccountEditor } from './AccountEditor'
import { ServiceEditor } from './ServiceEditor'
import type { Agent } from '../../shared/model'
import { CredentialsProviders } from './CredentialsProviders'
import { CredentialsServices } from './CredentialsServices'

export type Service = {
  id: string
  name: string
  origin: string
  auth: 'Bearer token' | 'API key header' | 'Basic authentication'
  header: string
  username: string
}
export const demoServices: Service[] = [
  {
    id: 'linear',
    name: 'Linear',
    origin: 'https://api.linear.app',
    auth: 'Bearer token',
    header: '',
    username: '',
  },
]
export type Connections = {
  current: string
  setAccounts: (a: Account[]) => void
  services: Service[]
  saveService: (s: Service, ids: string[]) => void
  removeService: (s: Service) => void
  agents: Agent[]
}
export { ServiceEditor } from './ServiceEditor'

export function Credentials({
  agents,
  services,
  saveService,
  removeService,
  current,
  setAccounts,
}: Connections) {
  const { accounts } = useContext(ModelContext)
  const [editing, edit] = useState<{ account?: Account; login?: Provider }>(),
    [service, pick] = useState<Service | null>()
  const close = () => edit(undefined)
  return (
    <>
      <CredentialsProviders accounts={accounts} edit={edit} />
      <CredentialsServices agents={agents} services={services} pick={pick} />
      {editing && (
        <AccountEditor
          initial={editing.account}
          login={editing.login}
          current={current}
          setAccounts={setAccounts}
          close={close}
        />
      )}
      {service !== undefined && (
        <ServiceEditor
          initial={service ?? undefined}
          agents={agents}
          save={saveService}
          remove={removeService}
          close={() => pick(undefined)}
        />
      )}
    </>
  )
}