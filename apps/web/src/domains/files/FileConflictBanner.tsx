import { Button } from '../../ui/Button'
export function FileConflictBanner({
  message,
  currentText,
  onReload,
  onCompare,
  comparing,
}: {
  message: string
  currentText?: string
  onReload: () => void
  onCompare: () => void
  comparing: boolean
}) {
  return (
    <div className="pv-error" role="alert">
      <div>
        <strong>File changed externally.</strong> {message} Your draft is still here.
        <div className="pv-error-repair">
          <Button variant="quiet" onClick={onReload}>
            Reload latest
          </Button>{' '}
          <Button variant="quiet" onClick={onCompare}>
            {comparing ? 'Hide comparison' : 'Compare'}
          </Button>
        </div>
        {comparing && currentText !== undefined && (
          <pre>
            <code>{currentText}</code>
          </pre>
        )}
      </div>
    </div>
  )
}
