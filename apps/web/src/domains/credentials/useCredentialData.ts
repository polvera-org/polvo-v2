import { useCallback, useEffect, useState } from 'react'
import { listProviderAccounts, listServiceCredentials, type ProviderAccountInfo, type ServiceCredentialInfo } from '../../api'
import { ACCOUNTS_CHANGED } from './modelCatalog'

export function useCredentialData(spaceId: string) {
  const [accounts, setAccounts] = useState<ProviderAccountInfo[]>([])
  const [services, setServices] = useState<ServiceCredentialInfo[]>([])
  const [status, setStatus] = useState<string | null>(null)

  const refresh = useCallback(async () => {
    try {
      const [acctRes, svcRes] = await Promise.all([listProviderAccounts(), listServiceCredentials(spaceId)])
      setAccounts(acctRes.accounts)
      setServices(svcRes.credentials)
      window.dispatchEvent(new Event(ACCOUNTS_CHANGED))
    } catch (err) {
      setStatus(err instanceof Error ? err.message : 'Failed to load credentials')
    }
  }, [spaceId])

  useEffect(() => {
    void refresh()
  }, [refresh])

  return { accounts, services, status, setStatus, refresh }
}