import type { OverviewProps } from './Overview.types'
import { OverviewBody } from './OverviewBody'
import './overview.css'

export function Overview(props: OverviewProps) {
  return <OverviewBody {...props} />
}
