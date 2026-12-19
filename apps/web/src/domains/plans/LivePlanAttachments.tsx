import { latestRunsForThread } from './planProgress'
import { PlanRunAttachment } from './PlanDocument'
import { usePlanRunsContext } from './PlanRunsProvider'

export function LivePlanAttachments({
  threadId,
  preview,
}: {
  threadId: string
  preview: (path: string) => void
}) {
  const { live, runs } = usePlanRunsContext()
  if (!live) return null
  const attached = latestRunsForThread(runs, threadId)
  if (!attached.length) return null
  return (
    <>
      {attached.map((snapshot) => (
        <PlanRunAttachment key={snapshot.plan_run_id} snapshot={snapshot} preview={preview} />
      ))}
    </>
  )
}
