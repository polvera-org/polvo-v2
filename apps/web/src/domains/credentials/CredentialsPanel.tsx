import { useState } from 'react'
import type { Agent } from '../../shared/model'
import type { Service } from './serviceMap'
import { CredentialsServices } from './CredentialsServices'
import { ProviderAccounts } from './ProviderAccounts'
import { ConnectedServiceEditor } from './ConnectedServiceEditor'
import { GitAccountEditor } from './GitAccountEditor'
import { useGitAccount } from './useGitAccount'
import { useCredentials } from './useCredentials'
import { forgetTicks } from '../settings/unsavedEdits'

/**
 * `gitOpen`: the Git account modal is open. Settings holds it, so the Space tab can open it here. `provider`: the
 * provider whose editor opens at once, and `providerOpened` says that it did.
 */
export function CredentialsPanel({
  spaceId,
  agents,
  gitOpen,
  setGitOpen,
  provider,
  providerOpened,
}: {
  spaceId: string
  agents: Agent[]
  gitOpen: boolean
  setGitOpen: (open: boolean) => void
  provider?: string
  providerOpened: () => void
}) {
  const live = useCredentials(spaceId)
  const git = useGitAccount(spaceId)
  const [service, setService] = useState<Service | null>()
  return (
    <div data-testid="credentials-panel">
      {live.status && <p role="status">{live.status}</p>}
      {!(gitOpen && git.account) && git.status && <p role="status">{git.status}</p>}
      <ProviderAccounts spaceId={spaceId} live={live} start={provider} started={providerOpened} />
      <CredentialsServices
        agents={agents}
        services={live.services}
        pick={(next) => setService(next)}
        gitSummary={git.summary}
        gitReady={!!git.account}
        openGit={() => setGitOpen(true)}
      />
      {/* It waits for the account, so its fields start from the host that is connected. */}
      {gitOpen && git.account && (
        <GitAccountEditor
          account={git.account}
          status={git.status}
          connect={git.connect}
          disconnect={git.disconnect}
          close={() => setGitOpen(false)}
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
            if (!(await live.deleteService(id))) return
            if (service) forgetTicks(spaceId, 'credentials', service.name)
            setService(undefined)
          }}
        />
      )}
    </div>
  )
}
