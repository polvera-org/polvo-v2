import { getSpaceUsage, useSpaceData } from '../../api'

/** An agent works while it has a run, and waits while a teammate it gave a task works. */
const CHANGES = ['run.queued', 'run.started', 'run.usage', 'run.finished', 'limits.changed']

export function useSpaceUsage(spaceId: string | null) {
  const [usage, , usageFailed] = useSpaceData(spaceId, CHANGES, getSpaceUsage)
  return { usage, usageFailed }
}
