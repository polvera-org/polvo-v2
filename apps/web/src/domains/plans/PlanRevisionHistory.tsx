import type { PlanRevision } from './flow'

export function PlanRevisionHistory({
  graphRevision,
  revisions,
}: {
  graphRevision?: number
  revisions?: PlanRevision[]
}) {
  if (!graphRevision || graphRevision < 2) return null
  const latest = revisions?.at(-1)
  return (
    <div className="plan-updated" role="status">
      <strong>Plan updated</strong>
      {latest?.reason ? <span>{latest.reason}</span> : null}
      {revisions && revisions.length > 0 && (
        <ol className="plan-revisions" aria-label="Plan revision history">
          {revisions.map((revision) => (
            <li key={revision.graphRevision}>
              Revision {revision.graphRevision}: {revision.reason}
            </li>
          ))}
        </ol>
      )}
    </div>
  )
}
