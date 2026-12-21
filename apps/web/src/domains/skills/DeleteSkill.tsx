import { useState } from 'react'
import { Sheet } from '../../shared/Preferences'
import { Button } from '../../ui/Button'
import type { Skill } from './skill'

/** Asks before a skill and its files are deleted. */
export function DeleteSkill({
  skill,
  assigned,
  deleteSkill,
  close,
}: {
  skill: Skill
  /** How many agents have the skill. */
  assigned: number
  deleteSkill: (skill: Skill) => Promise<void>
  close: () => void
}) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  async function remove() {
    setBusy(true)
    setError('')
    try {
      await deleteSkill(skill)
      close()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not delete the skill.')
      setBusy(false)
    }
  }

  return (
    <Sheet title={`Delete ${skill.name}?`} close={close}>
      <div className="stack">
        <p>
          This removes the skill and its files from this space
          {assigned > 0 && `, and unassigns it from ${assigned} ${assigned === 1 ? 'agent' : 'agents'}`}. This
          cannot be undone.
        </p>
        {error && (
          <p className="pv-error" role="alert">
            {error}
          </p>
        )}
        <footer className="pref-actions">
          <Button variant="quiet" onClick={close}>
            Cancel
          </Button>
          <Button variant="danger" disabled={busy} onClick={() => void remove()}>
            Delete skill
          </Button>
        </footer>
      </div>
    </Sheet>
  )
}
