import { Button } from '../../ui/Button'

export function FileConflictBanner({
  deleted,
  currentText,
  comparing,
  onCompare,
  onSaveMine,
  onDiscard,
}: {
  deleted: boolean
  currentText: string
  comparing: boolean
  onCompare: () => void
  onSaveMine: () => void
  onDiscard: () => void
}) {
  return (
    <div className="pv-error pv-conflict" role="alert">
      <div>
        <strong>{deleted ? 'This file was deleted.' : 'This file changed on disk.'}</strong> Your draft is still
        here.
        <div className="pv-error-repair">
          <Button variant="quiet" onClick={onSaveMine}>
            Save mine
          </Button>
          <Button variant="quiet" onClick={onDiscard}>
            {deleted ? 'Discard mine' : 'Use version on disk'}
          </Button>
          {!deleted && (
            <Button variant="quiet" aria-expanded={comparing} onClick={onCompare}>
              {comparing ? 'Hide version on disk' : 'Show version on disk'}
            </Button>
          )}
        </div>
        {comparing && !deleted && (
          <pre>
            <code>{currentText}</code>
          </pre>
        )}
      </div>
    </div>
  )
}
