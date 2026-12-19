import { useContext } from 'react'
import { updateAgent } from '../../api'
import type { Agent } from '../../shared/model'
import { ModelContext, ModelPicker } from '../credentials/Models'
import { harnessForAccount, selectionForAgent } from '../credentials/modelCatalog'
import { BackendContext } from './BackendProvider'

export function ChatModelPicker({ agent, spaceId }: { agent: Agent; spaceId: string }) {
  const live = useContext(BackendContext)
  const { accounts, defaultModel } = useContext(ModelContext)
  const value = selectionForAgent(agent, accounts, defaultModel, true)
  return (
    <div className="pv-content-model">
      <ModelPicker
        scope="chat"
        allowDefault
        value={value}
        change={(next) => {
          const account = accounts.find((item) => item.id === next.account)
          void updateAgent(spaceId, agent.id, {
            model: next.model,
            use_default_model: !!next.useDefault,
            account_alias: next.account ?? null,
            harness: next.useDefault ? 'crab' : harnessForAccount(account),
          }).then(() => live.refresh())
        }}
      />
    </div>
  )
}
