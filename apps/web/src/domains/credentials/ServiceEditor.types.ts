import type { Agent } from '../../shared/model'
import type { Connections, Service } from './Credentials'

export type ServiceEditorProps = {
  initial?: Service
  agents: Agent[]
  assignTo?: string
  save: Connections['saveService']
  remove?: Connections['removeService']
  close: () => void
}