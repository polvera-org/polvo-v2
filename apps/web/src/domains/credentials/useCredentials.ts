import {
  removeProvider,
  removeService,
  saveProviderAccount,
  saveServiceCredential,
} from './credentialsHandlers'
import { useCredentialData } from './useCredentialData'

export function useCredentials(spaceId: string) {
  const { accounts, services, status, setStatus, refresh } = useCredentialData(spaceId)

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
      saveProviderAccount(spaceId, {
        provider: input.provider,
        acctAlias: input.alias,
        acctSecret: input.secret,
        monthlyFee: input.monthlyFee,
      }),
    )

  const deleteProvider = (id: string) =>
    run('Provider account removed.', 'Failed to remove provider account', () => removeProvider(id))

  const saveService = (input: {
    alias: string
    origin: string
    scheme: 'bearer' | 'api_key_header' | 'basic'
    header: string
    secret: string
  }) =>
    run('Service credential saved.', 'Failed to save service credential', () =>
      saveServiceCredential(spaceId, {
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
      () => removeService(spaceId, id),
    )

  return { accounts, services, status, refresh, saveProvider, deleteProvider, saveService, deleteService }
}
