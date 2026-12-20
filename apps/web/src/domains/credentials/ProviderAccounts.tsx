import { useState } from 'react'
import { ChatgptEditor } from './ChatgptEditor'
import { CodingAgentEditor } from './CodingAgentEditor'
import { ProviderEditor } from './ProviderEditor'
import { ProviderGrid } from './ProviderGrid'
import { codingAgent } from './providers'
import type { useCredentials } from './useCredentials'

/** The model providers and coding agents, each opening the editor that connects it. */
export function ProviderAccounts({ spaceId, live }: { spaceId: string; live: ReturnType<typeof useCredentials> }) {
  const [provider, setProvider] = useState<string>()
  const close = () => setProvider(undefined)
  const remove = async (id: string) => {
    if (await live.deleteProvider(id)) close()
  }
  const save = async (input: Parameters<typeof live.saveProvider>[0]) => {
    if (await live.saveProvider(input)) close()
  }
  return (
    <>
      <ProviderGrid accounts={live.accounts} open={setProvider} />
      {provider === 'chatgpt' && (
        <ChatgptEditor
          spaceId={spaceId}
          accounts={live.accounts}
          close={close}
          refresh={live.refresh}
          save={save}
          remove={remove}
        />
      )}
      {provider && codingAgent(provider) && (
        <CodingAgentEditor
          provider={provider}
          spaceId={spaceId}
          accounts={live.accounts}
          close={close}
          refresh={live.refresh}
          remove={remove}
        />
      )}
      {provider && provider !== 'chatgpt' && !codingAgent(provider) && (
        <ProviderEditor provider={provider} accounts={live.accounts} close={close} save={save} remove={remove} />
      )}
    </>
  )
}
