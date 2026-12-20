import { useState } from 'react'
import type { Agent } from '../../shared/model'
import type { Service } from './serviceMap'
import { CredentialsServices } from './CredentialsServices'
import { ProviderAccounts } from './ProviderAccounts'
import { ConnectedServiceEditor } from './ConnectedServiceEditor'
import { useCredentials } from './useCredentials'

export function CredentialsPanel({ spaceId, agents }: { spaceId: string; agents: Agent[] }) {
  const live = useCredentials(spaceId)
  const [service, setService] = useState<Service | null>()
  return (
    <div data-testid="credentials-panel">
      {live.status && <p role="status">{live.status}</p>}
      <ProviderAccounts spaceId={spaceId} live={live} />
      <CredentialsServices agents={agents} services={live.services} pick={(next) => setService(next)} />
      {service !== undefined && (
        <ConnectedServiceEditor
          initial={service ?? undefined}
          status={live.status}
          close={() => setService(undefined)}
          save={async (input) => {
            if (await live.saveService(input)) setService(undefined)
          }}
          remove={async (id) => {
            if (await live.deleteService(id)) setService(undefined)
          }}
        />
      )}
    </div>
  )
}
