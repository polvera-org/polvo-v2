import { useState } from 'react'
import type { Agent } from '../../shared/model'
import type { Service } from './serviceMap'
import { CredentialsServices } from './CredentialsServices'
import { ChatgptEditor } from './ChatgptEditor'
import { CodingAgentEditor } from './CodingAgentEditor'
import { ProviderEditor } from './ProviderEditor'
import { ProviderGrid } from './ProviderGrid'
import { ConnectedServiceEditor } from './ConnectedServiceEditor'
import { codingAgent } from './providers'
import { useCredentials } from './useCredentials'

export function CredentialsPanel({ spaceId, agents }: { spaceId: string; agents: Agent[] }) {
  const live = useCredentials(spaceId)
  const [provider, setProvider] = useState<string>()
  const [service, setService] = useState<Service | null>()
  return (
    <div data-testid="credentials-panel">
      {live.status && <p role="status">{live.status}</p>}
      <ProviderGrid accounts={live.accounts} open={setProvider} />
      <CredentialsServices agents={agents} services={live.services} pick={(next) => setService(next)} />
      {provider === 'chatgpt' && (
        <ChatgptEditor
          spaceId={spaceId}
          accounts={live.accounts}
          close={() => setProvider(undefined)}
          refresh={live.refresh}
          save={async (input) => {
            if (await live.saveProvider(input)) setProvider(undefined)
          }}
          remove={async (id) => {
            if (await live.deleteProvider(id)) setProvider(undefined)
          }}
        />
      )}
      {provider && codingAgent(provider) && (
        <CodingAgentEditor
          provider={provider}
          spaceId={spaceId}
          accounts={live.accounts}
          close={() => setProvider(undefined)}
          refresh={live.refresh}
          remove={async (id) => {
            if (await live.deleteProvider(id)) setProvider(undefined)
          }}
        />
      )}
      {provider && provider !== 'chatgpt' && !codingAgent(provider) && (
        <ProviderEditor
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
