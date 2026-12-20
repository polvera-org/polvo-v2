import { KeyIcon, PlusIcon, CaretRightIcon, PlugsConnectedIcon } from '@phosphor-icons/react'
import { Faces } from '../../shared/Preferences'
import type { Agent } from '../../shared/model'
import { variableName, type Service } from './serviceMap'
import { Button } from '../../ui/Button'

export function CredentialsServices({
  agents,
  services,
  pick,
}: {
  agents: Agent[]
  services: Service[]
  pick: (s: Service | null) => void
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
      <p>
        The agents you assign get each credential as an environment variable. Git has its own account in Space
        settings.
      </p>
      {services.map((s) => (
        <Button key={s.id} className="pref-row" onClick={() => pick(s)}>
          <KeyIcon size={20} />
          <span className="pref-copy">
            <strong>{s.name}</strong>
            <small>
              <code>{variableName(s.name)}</code> · {s.origin}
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