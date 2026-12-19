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
    <div className="pv-live-error" role="alert">
      <div>
        <strong>File changed externally.</strong> {message} Your draft is still here.
        <div className="pv-live-error-repair">
          <button type="button" className="quiet" onClick={onReload}>
            Reload latest
          </button>{' '}
          <button type="button" className="quiet" onClick={onCompare}>
            {comparing ? 'Hide comparison' : 'Compare'}
          </button>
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
