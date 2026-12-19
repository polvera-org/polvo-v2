import type { ReactNode } from 'react'
import type { Agent } from '../../shared/model'
import type { SpaceInfo, ThreadInfo } from '../../api'

export type ChatPaneProps = {
  agent: Agent
  space: SpaceInfo
  thread: ThreadInfo
  header: (tools?: ReactNode) => ReactNode
  previewPlan: (path: string) => void
}
