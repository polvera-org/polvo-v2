import { useCallback, useEffect, useState } from 'react'
import { listProviderAccounts } from '../../api'
import type { Account } from './Models'
import { accountsFromProviders } from './modelAccounts'
import { ACCOUNTS_CHANGED } from './modelCatalog'

export function useModelAccounts(enabled: boolean) {
  const [accounts, setAccounts] = useState<Account[]>([])
  const [ready, setReady] = useState(!enabled)
  const refresh = useCallback(async () => {
    if (!enabled) {
      setAccounts([])
      setReady(true)
      return
    }
    try {
      const res = await listProviderAccounts()
      setAccounts(accountsFromProviders(res.accounts))
    } catch {
      setAccounts([])
    } finally {
      setReady(true)
    }
  }, [enabled])

  useEffect(() => {
    void refresh()
    if (!enabled) return
    const onChange = () => void refresh()
    window.addEventListener(ACCOUNTS_CHANGED, onChange)
    window.addEventListener('focus', onChange)
    return () => {
      window.removeEventListener(ACCOUNTS_CHANGED, onChange)
      window.removeEventListener('focus', onChange)
    }
  }, [enabled, refresh])

  return { accounts, ready }
}
