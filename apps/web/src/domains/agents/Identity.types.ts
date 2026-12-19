import type { Agent } from '../../shared/model'

export type IdentityProps = {
  agent: Agent
  patch: (p: Partial<Agent>) => void
}
