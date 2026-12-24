import { XIcon } from '@phosphor-icons/react'
import type { Space } from '../../shared/model'
import { Button } from '../../ui/Button'
import { dismissTaskErrors, quietTaskSaves, useAllTaskSaves } from './taskSaves'

/** Says, away from the tasks of a space, that changes to them are not saved. */
export function TasksNotice({ spaces, seen }: { spaces: Space[]; seen: string | null }) {
  const saves = useAllTaskSaves()
  for (const [id, { waiting, quiet, errors }] of saves) {
    const failed = errors.at(-1)
    if (id === seen || !((waiting && !quiet) || failed)) continue
    const name = spaces.find((space) => space.id === id)?.name ?? 'a space'
    return (
      <div className="pv-error app-failure" role="alert">
        <span>
          {failed
            ? `A task change in ${name} was not saved. ${failed.why}`
            : `Task changes in ${name} are not saved yet. ${waiting}`}
        </span>
        <Button aria-label="Dismiss" onClick={() => (failed ? dismissTaskErrors(id) : quietTaskSaves(id))}>
          <XIcon />
        </Button>
      </div>
    )
  }
  return null
}
