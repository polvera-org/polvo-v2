import { useCallback, useEffect, useState } from 'react'
import {
  deleteProviderAccount,
  deleteServiceCredential,
  listProviderAccounts,
  listServiceCredentials,
  upsertProviderAccount,
  upsertServiceCredential,
  type ProviderAccountInfo,
} from '../../api'
import { ACCOUNTS_CHANGED } from './modelCatalog'
import { serviceFromCredential, type Service } from './serviceMap'

export type ServiceInput = {
  alias: string
  origin: string
  scheme: 'bearer' | 'api_key_header' | 'basic'
  header: string
  secret: string
}

export function useCredentials(spaceId: string) {
  const [accounts, setAccounts] = useState<ProviderAccountInfo[]>([])
  const [services, setServices] = useState<Service[]>([])
  const [status, setStatus] = useState<string | null>(null)
  const [loaded, setLoaded] = useState(false)

  const refresh = useCallback(async () => {
    try {
      const [provider, service] = await Promise.all([listProviderAccounts(), listServiceCredentials(spaceId)])
      setAccounts(provider.accounts)
      setServices(service.credentials.map(serviceFromCredential))
      setLoaded(true)
      window.dispatchEvent(new Event(ACCOUNTS_CHANGED))
    } catch (err) {
      setStatus(err instanceof Error ? err.message : 'Failed to load credentials')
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

  return {
    accounts,
    /** The first list arrived, so an empty `accounts` means none. */
    loaded,
    services,
    status,
    refresh,
    saveProvider: (input: { provider: string; alias: string; secret: string; monthlyFee: string }) =>
      run('Provider account saved.', 'Failed to save provider account', () =>
        upsertProviderAccount({
          provider: input.provider,
          alias: input.alias.trim(),
          secret: input.secret.trim(),
          billing_space_id: spaceId,
          monthly_fee_cents: Math.round((Number(input.monthlyFee) || 0) * 100),
        }),
      ),
    deleteProvider: (id: string) =>
      run('Provider account removed.', 'Failed to remove provider account', () => deleteProviderAccount(id)),
    saveService: (input: ServiceInput) =>
      run('Service credential saved.', 'Failed to save service credential', () =>
        upsertServiceCredential(spaceId, {
          alias: input.alias.trim(),
          upstream_origin: input.origin.trim(),
          scheme: input.scheme,
          header_name: input.header.trim() || undefined,
          secret: input.secret.trim(),
        }),
      ),
    deleteService: (id: string) =>
      run('Service credential deleted.', 'Failed to delete service credential', () =>
        deleteServiceCredential(spaceId, id),
      ),
  }
}
