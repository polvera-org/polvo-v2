import { useState } from 'react'
import type { Agent } from '../../shared/model'
import type { Service } from './Credentials'
import { CredentialsServices } from './CredentialsServices'
import { LiveProviderEditor } from './LiveProviderEditor'
import { LiveProviderGrid } from './LiveProviderGrid'
import { LiveServiceEditor } from './LiveServiceEditor'
import { serviceFromLive } from './liveServiceMap'
import { useLiveCredentials } from './useLiveCredentials'

export function LiveCredentialsPanel({ spaceId, agents }: { spaceId: string; agents: Agent[] }) {
  const live = useLiveCredentials(spaceId)
  const [provider, setProvider] = useState<string>()
  const [service, setService] = useState<Service | null>()
  const services = live.services.map(serviceFromLive)
  return (
    <div data-testid="live-credentials-panel">
      {live.status && <p role="status">{live.status}</p>}
      <LiveProviderGrid accounts={live.accounts} open={setProvider} />
      <CredentialsServices
        agents={agents}
        services={services}
        pick={(next) => setService(next)}
      />
      {provider && (
        <LiveProviderEditor
          provider={provider}
          accounts={live.accounts}
          close={() => setProvider(undefined)}
          save={async (input) => {
            if (await live.saveProvider(input)) setProvider(undefined)
          }}
          remove={async (id) => {
            if (await live.deleteProvider(id)) setProvider(undefined)
          }}
        />
      )}
      {service !== undefined && (
        <LiveServiceEditor
          initial={service ?? undefined}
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
