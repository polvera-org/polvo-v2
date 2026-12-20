import { CheckIcon } from '@phosphor-icons/react'
import { colors, type Agent } from '../../shared/model'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import { Field } from '../../ui/Field'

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
    <div className="stack">
      <Field label="Name">
        <Input value={agent.name} onChange={(e) => patch({ name: e.target.value })} />
      </Field>
      <Field label="Role">
        <Input value={agent.role} onChange={(e) => patch({ role: e.target.value })} />
      </Field>
      {!agent.avatar && (
        <div className="stack">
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