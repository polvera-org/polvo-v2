import { useState } from 'react'
import { cancelPlanRun, retryPlanNode } from '../../api'
import { usePlanRunsContext } from './PlanRunsProvider'

export function PlanStopButton({
  runId,
  status,
}: {
  runId?: string
  status?: string
}) {
  const { live, spaceId, refresh } = usePlanRunsContext()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string>()
  if (!live || !spaceId || !runId || status !== 'running') return null
  return (
    <>
      <button
        type="button"
        className="quiet"
        disabled={busy}
        onClick={() => {
          setBusy(true)
          setError(undefined)
          void cancelPlanRun(spaceId, runId)
            .then(() => refresh())
            .catch((err: unknown) => setError(err instanceof Error ? err.message : 'Could not stop plan'))
            .finally(() => setBusy(false))
        }}
      >
        Stop plan
      </button>
      {error && <p role="alert">{error}</p>}
    </>
  )
}

export function PlanRetryButton({
  runId,
  nodeId,
  graphRevision,
  failed,
  runStatus,
}: {
  runId?: string
  nodeId?: string
  graphRevision?: number
  failed: boolean
  runStatus?: string
}) {
  const { live, spaceId, refresh } = usePlanRunsContext()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string>()
  if (!live || !spaceId || !runId || !nodeId || !failed || runStatus === 'cancelled') return null
  return (
    <>
      <button
        type="button"
        disabled={busy}
        onClick={() => {
          setBusy(true)
          setError(undefined)
          void retryPlanNode(spaceId, runId, nodeId, graphRevision)
            .then(() => refresh())
            .catch((err: unknown) => setError(err instanceof Error ? err.message : 'Could not retry step'))
            .finally(() => setBusy(false))
        }}
      >
        Retry step
      </button>
      {error && <p role="alert">{error}</p>}
    </>
  )
}
