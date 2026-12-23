import { getActivity, useSpaceData } from '../../api'
import { firstDay } from './days'

const CHANGES = ['run.queued', 'run.started', 'run.finished', 'tasks.changed']
const load = (spaceId: string) => getActivity(spaceId, firstDay(Date.now()))

/** The turns and the changes of tasks of the last 14 days. */
export function useActivity(spaceId: string) {
  const [activity, , failed] = useSpaceData(spaceId, CHANGES, load)
  return { activity, activityFailed: failed && !activity }
}
