import { XIcon } from '@phosphor-icons/react'
import { Button } from '../../ui/Button'

/** A change that was not saved. It shows where the owner made it: in the list, or in the open task. */
export function NotSaved({ error, dismiss }: { error: string; dismiss: () => void }) {
  return (
    <div className="pv-error task-error" role="alert">
      <span>Not saved. {error}</span>
      <Button aria-label="Dismiss" onClick={dismiss}>
        <XIcon size={14} />
      </Button>
    </div>
  )
}

/** Changes that are kept until the server can be reached. */
export function Waiting({ why }: { why: string }) {
  return (
    <div className="pv-error task-error" role="alert">
      <span>Not saved yet. {why} Polvo tries again while this tab stays open.</span>
    </div>
  )
}

/** The titles of new tasks that were not saved, so that nobody has to type them again. */
export function NotAdded({ titles, retry, discard }: { titles: string[]; retry: () => void; discard: () => void }) {
  return (
    <div className="pv-error task-error" role="alert">
      <div>
        {titles.length === 1 ? 'This task was not added:' : 'These tasks were not added:'}
        <ul>
          {titles.map((title, i) => (
            <li key={i}>{title}</li>
          ))}
        </ul>
        <Button variant="link" onClick={retry}>
          Try again
        </Button>
      </div>
      <Button aria-label="Discard" title="Discard" onClick={discard}>
        <XIcon size={14} />
      </Button>
    </div>
  )
}

/** Files that did not reach the task. */
export function NotUploaded({
  files,
  retry,
  dismiss,
}: {
  files: { file: File; why: string; retry: boolean }[]
  retry: (files: File[]) => void
  dismiss: () => void
}) {
  const again = files.filter(({ retry }) => retry).map(({ file }) => file)
  return (
    <div className="pv-error task-error" role="alert">
      <div>
        {files.map(({ file, why }, i) => (
          <p key={i}>
            {file.name} was not added. {why}
          </p>
        ))}
        {again.length > 0 && (
          <Button variant="link" onClick={() => retry(again)}>
            Try again
          </Button>
        )}
      </div>
      <Button aria-label="Dismiss" onClick={dismiss}>
        <XIcon size={14} />
      </Button>
    </div>
  )
}

/** Only a slow save shows it. */
export const Saving = () => (
  <span className="task-saving" role="status">
    Saving…
  </span>
)
