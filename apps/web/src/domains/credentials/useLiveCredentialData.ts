import { useCallback, useEffect, useState } from 'react'
import { listProviderAccounts, listServiceCredentials, type ProviderAccountInfo, type ServiceCredentialInfo } from '../../api'

export function useLiveCredentialData(spaceId: string) {
  const [accounts, setAccounts] = useState<ProviderAccountInfo[]>([])
  const [services, setServices] = useState<ServiceCredentialInfo[]>([])
  const [status, setStatus] = useState<string | null>(null)

  const refresh = useCallback(async () => {
    try {
      const [acctRes, svcRes] = await Promise.all([listProviderAccounts(), listServiceCredentials(spaceId)])
      setAccounts(acctRes.accounts)
      setServices(svcRes.credentials)
    } catch (err) {
      setStatus(err instanceof Error ? err.message : 'Failed to load credentials')
    }
  }, [spaceId])

  useEffect(() => {
    void refresh()
  }, [refresh])

  return { accounts, services, status, setStatus, refresh }
}