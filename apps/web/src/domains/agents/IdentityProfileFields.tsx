import { CheckIcon } from '@phosphor-icons/react'
import { colors, type Agent } from '../../shared/model'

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
              <button
                key={c}
                aria-label={c}
                type="button"
                title={c}
                aria-pressed={agent.color === c}
                style={{ background: c }}
                onClick={() => patch({ color: c })}
              >
                {agent.color === c && <CheckIcon weight="bold" />}
              </button>
            ))}
            <button type="button" title="Custom color" aria-label="Custom color" className="rainbow" onClick={onCustomColor}>
              {!colors.includes(agent.color) && <span style={{ background: agent.color }} />}
            </button>
          </div>
        </div>
      )}
    </div>
  )
}