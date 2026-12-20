import { CheckIcon } from '@phosphor-icons/react'
import { colors, type Agent } from '../../shared/model'
import { Button } from '../../ui/Button'

export function IdentityProfileFields({
  agent,
  patch,
  onCustomColor,
}: {
  agent: Agent
  patch: (p: Partial<Agent>) => void
  onCustomColor: () => void
}) {
  return (
    <div className="pref-stack">
      <label>
        Name
        <input value={agent.name} onChange={(e) => patch({ name: e.target.value })} />
      </label>
      <label>
        Role
        <input value={agent.role} onChange={(e) => patch({ role: e.target.value })} />
      </label>
      {!agent.avatar && (
        <div className="pref-stack">
          <strong>Character color</strong>
          <div className="swatches">
            {colors.map((c) => (
              <Button
                key={c}
                aria-label={c}
                title={c}
                aria-pressed={agent.color === c}
                style={{ background: c }}
                onClick={() => patch({ color: c })}
              >
                {agent.color === c && <CheckIcon weight="bold" />}
              </Button>
            ))}
            <Button title="Custom color" aria-label="Custom color" className="rainbow" onClick={onCustomColor}>
              {!colors.includes(agent.color) && <span style={{ background: agent.color }} />}
            </Button>
          </div>
        </div>
      )}
    </div>
  )
}