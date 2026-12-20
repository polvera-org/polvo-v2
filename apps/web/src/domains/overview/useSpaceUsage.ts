import { getSpaceUsage, useSpaceData, type SpaceUsageSummaryResponse } from '../../api'

/** An agent works while it has a run, and waits while a plan that it started runs. */
const CHANGES = ['run.queued', 'run.started', 'run.usage', 'run.finished', 'plans.changed']

export function useSpaceUsage(spaceId: string | null): SpaceUsageSummaryResponse | null {
  const [usage] = useSpaceData(spaceId, CHANGES, getSpaceUsage)
  return usage
}
