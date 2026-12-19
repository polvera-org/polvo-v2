import {
  removeLiveProvider,
  removeLiveService,
  saveLiveProvider,
  saveLiveService,
} from './liveCredentialsHandlers'
import { useLiveCredentialData } from './useLiveCredentialData'

export function useLiveCredentials(spaceId: string) {
  const { accounts, services, status, setStatus, refresh } = useLiveCredentialData(spaceId)

  const run = async (ok: string, fail: string, work: () => Promise<void>) => {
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

  const saveProvider = (input: {
    provider: string
    alias: string
    secret: string
    monthlyFee: string
  }) =>
    run('Provider account saved.', 'Failed to save provider account', () =>
      saveLiveProvider(spaceId, {
        provider: input.provider,
        acctAlias: input.alias,
        acctSecret: input.secret,
        monthlyFee: input.monthlyFee,
      }),
    )

  const deleteProvider = (id: string) =>
    run('Provider account removed.', 'Failed to remove provider account', () => removeLiveProvider(id))

  const saveService = (input: {
    alias: string
    origin: string
    scheme: 'bearer' | 'api_key_header' | 'basic'
    header: string
    secret: string
  }) =>
    run('Service credential saved.', 'Failed to save service credential', () =>
      saveLiveService(spaceId, {
        svcAlias: input.alias,
        svcOrigin: input.origin,
        svcScheme: input.scheme,
        svcHeader: input.header,
        svcSecret: input.secret,
      }),
    )

  const deleteService = (id: string) =>
    run(
      'Service credential deleted.',
      'Failed to delete service credential',
      () => removeLiveService(spaceId, id),
    )

  return { accounts, services, status, saveProvider, deleteProvider, saveService, deleteService }
}
