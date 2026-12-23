import { getSpaceUsage, useSpaceData } from '../../api'

/** An agent works while it has a run, and waits while a plan that it started runs. */
const CHANGES = ['run.queued', 'run.started', 'run.usage', 'run.finished', 'plans.changed', 'limits.changed']

export function useSpaceUsage(spaceId: string | null) {
  const [usage, , usageFailed] = useSpaceData(spaceId, CHANGES, getSpaceUsage)
  return { usage, usageFailed }
}
