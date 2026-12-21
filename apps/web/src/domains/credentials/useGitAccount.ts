import { useCallback, useEffect, useState } from 'react'
import { deleteSpaceGitAuth, getSpaceGitAuth, upsertSpaceGitAuth, type SpaceGitAuthInfo } from '../../api'

export type GitAccountInput = { provider_host: string; username: string; token: string }

/** The Git account of a space: the token its agents use with git and gh. */
export function useGitAccount(spaceId: string) {
  const [account, setAccount] = useState<SpaceGitAuthInfo | null>(null)
  const [status, setStatus] = useState<string | null>(null)

  const refresh = useCallback(async () => {
    try {
      setAccount(await getSpaceGitAuth(spaceId))
    } catch (err) {
      setStatus(err instanceof Error ? err.message : 'Could not load the Git account')
    }
  }, [spaceId])

  useEffect(() => {
    void refresh()
  }, [refresh])

  const run = async (ok: string, fail: string, work: () => Promise<unknown>) => {
    setStatus(null)
    try {
      await work()
      setStatus(ok)
      await refresh()
      return true
    } catch (err) {
      setStatus(err instanceof Error ? err.message : fail)
      return false
    }
  }

  // Without an account it is still loading, or it could not load: never say "Not connected" then.
  let summary = status ? 'Could not load the Git account' : 'Loading…'
  if (account) summary = account.connected ? `Connected to ${account.provider_host}` : 'Not connected'

  return {
    account,
    summary,
    status,
    connect: (input: GitAccountInput) =>
      run(
        'Git account saved. The agents of this space get it on their next turn.',
        'Could not save the Git account',
        () => upsertSpaceGitAuth(spaceId, input),
      ),
    disconnect: () =>
      run(
        'Git account removed. A running turn keeps the token until it ends.',
        'Could not remove the Git account',
        () => deleteSpaceGitAuth(spaceId),
      ),
  }
}
