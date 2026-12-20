import { useContext } from 'react'
import { updateAgent } from '../../api'
import type { Agent } from '../../shared/model'
import { ModelContext, ModelPicker } from '../credentials/Models'
import { harnessForAccount, selectionForAgent } from '../credentials/modelCatalog'
import { BackendContext } from '../backend/BackendProvider'
import { Button } from '../../ui/Button'

export function ChatModelPicker({ agent, spaceId }: { agent: Agent; spaceId: string }) {
  const live = useContext(BackendContext)
  const { accounts, defaultModel, noModel, connect } = useContext(ModelContext)
  const value = selectionForAgent(agent, defaultModel)
  if (noModel) {
    return (
      <div className="pv-content-model">
        <Button className="pv-connect-model" title="Connect a model in Settings › Credentials" onClick={connect}>
          No model connected
        </Button>
      </div>
    )
  }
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
