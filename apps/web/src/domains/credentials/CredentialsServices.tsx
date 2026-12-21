import { KeyIcon, PlusIcon, CaretRightIcon, PlugsConnectedIcon, GitBranchIcon } from '@phosphor-icons/react'
import type { SpaceGitAuthInfo } from '../../api'
import { Faces } from '../../shared/Preferences'
import type { Agent } from '../../shared/model'
import type { Service } from './serviceMap'
import { Button } from '../../ui/Button'

export function CredentialsServices({
  agents,
  services,
  pick,
  git,
  openGit,
}: {
  agents: Agent[]
  services: Service[]
  pick: (s: Service | null) => void
  git: SpaceGitAuthInfo | null
  openGit: () => void
}) {
  return (
    <section className="stack pref-group">
      <div className="pref-heading">
        <h3>Service credentials</h3>
        <Button variant="quiet" onClick={() => pick(null)}>
          <PlusIcon />
          Add credential
        </Button>
      </div>
      <p>The agents you assign get each credential as an environment variable.</p>
      <Button className="pref-row" onClick={openGit}>
        <GitBranchIcon size={20} />
        <span className="pref-copy">
          <strong>Git account</strong>
          <small>{git?.connected ? `Connected to ${git.provider_host}` : 'Not connected'}</small>
        </span>
        <span className="pref-faces">Every agent</span>
        <CaretRightIcon />
      </Button>
      {services.map((s) => (
        <Button key={s.id} className="pref-row" onClick={() => pick(s)}>
          <KeyIcon size={20} />
          <span className="pref-copy">
            <strong>{s.name}</strong>
            <small>
              <code>{s.variable}</code> · {s.origin}
            </small>
          </span>
          <Faces agents={agents.filter((a) => a.credentials?.includes(s.name))} />
          <CaretRightIcon />
        </Button>
      ))}
      {!services.length && (
        <div className="pref-empty">
          <PlugsConnectedIcon size={22} />
          No services connected
        </div>
      )}
    </section>
  )
}