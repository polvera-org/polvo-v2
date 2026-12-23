import { useContext, useEffect, useRef, useState } from 'react'
import { mapUnknownError } from '../../api'
import { BackendContext } from '../backend/BackendProvider'
import { ChatgptEditor } from './ChatgptEditor'
import { CodingAgentEditor } from './CodingAgentEditor'
import { pointMainAgentAt } from './pointMainAgent'
import { ProviderEditor } from './ProviderEditor'
import { ProviderGrid } from './ProviderGrid'
import { codingAgent } from './providers'
import type { useCredentials } from './useCredentials'

/**
 * The model providers and coding agents, each opening the editor that connects it. The first account
 * connected becomes the main agent's, so a space that had no model replies with it. `start` is a provider whose
 * editor opens at once, and `started` says that it did.
 */
export function ProviderAccounts({
  spaceId,
  live,
  start,
  started,
}: {
  spaceId: string
  live: ReturnType<typeof useCredentials>
  start?: string
  started?: () => void
}) {
  const { refresh } = useContext(BackendContext)
  const [picked, setProvider] = useState(start)
  useEffect(() => started?.(), [])
  // The fields start from the account, so an editor waits for the list.
  const provider = live.loaded || live.status ? picked : undefined
  const [error, setError] = useState<string | null>(null)
  const count = useRef<number | null>(null)

  useEffect(() => {
    if (!live.loaded) return
    const first = count.current === 0 && live.accounts.length === 1
    count.current = live.accounts.length
    if (!first) return
    pointMainAgentAt(spaceId, live.accounts[0]).then(refresh, (err) => setError(mapUnknownError(err).message))
  }, [live.loaded, live.accounts, spaceId, refresh])

  const close = () => setProvider(undefined)
  const remove = async (id: string) => {
    if (!(await live.deleteProvider(id))) return
    close()
    // Health says whether any model is left.
    await refresh()
  }
  const save = async (input: Parameters<typeof live.saveProvider>[0]) => {
    if (await live.saveProvider(input)) close()
  }
  return (
    <>
      <ProviderGrid accounts={live.accounts} open={setProvider} />
      {error && (
        <p className="pv-error" role="alert">
          {error}
        </p>
      )}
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
        <ProviderEditor
          provider={provider}
          accounts={live.accounts}
          close={close}
          refresh={live.refresh}
          save={save}
          remove={remove}
        />
      )}
    </>
  )
}
