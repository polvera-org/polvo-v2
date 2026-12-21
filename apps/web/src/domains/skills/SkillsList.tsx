import { CaretRightIcon, SparkleIcon, TrashIcon } from '@phosphor-icons/react'
import { Faces } from '../../shared/Preferences'
import type { Agent } from '../../shared/model'
import type { Skill } from './skill'
import { Button } from '../../ui/Button'

export function SkillsList({
  available,
  agents,
  open,
  onSelect,
  onDelete,
  emptyMessage = 'Create a skill or import a SKILL.md file.',
}: {
  available: Skill[]
  agents: Agent[]
  open: (item: { kind: 'file'; id: string }) => void
  onSelect: (s: Skill) => void
  onDelete: (s: Skill) => void
  emptyMessage?: string
}) {
  return (
    <>
      {available.map((s) => (
        <div className="skill-row" key={s.id}>
          <Button
            className="pref-row"
            onClick={() => {
              if ('invalid' in s) open({ kind: 'file', id: s.id })
              else onSelect(s)
            }}
          >
            <SparkleIcon size={20} />
            <span className="pref-copy">
              <strong>{s.name}</strong>
              <small>{s.description}</small>
            </span>
            <Faces agents={agents.filter((a) => a.skills?.includes(s.id))} />
            <CaretRightIcon />
          </Button>
          <Button
            variant="tool"
            aria-label={`Delete ${s.name}`}
            title="Delete skill"
            onClick={() => onDelete(s)}
          >
            <TrashIcon />
          </Button>
        </div>
      ))}
      {!available.length && <div className="pref-empty">{emptyMessage}</div>}
    </>
  )
}
