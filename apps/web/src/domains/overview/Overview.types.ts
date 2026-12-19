import type { Agent, Item } from '../../shared/model'

export type OverviewProps = {
  agents: Agent[]
  open: (item: Item) => void
  space: string
  fee: number
  demo: boolean
}
