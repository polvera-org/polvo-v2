import { useEffect, useState } from 'react'
import { listProviderAccounts } from '../../api'
import type { Account } from './Models'
import { accountsFromProviders } from './modelAccounts'
import { ACCOUNTS_CHANGED } from './modelCatalog'

export function useModelAccounts() {
  const [accounts, setAccounts] = useState<Account[]>([])
  const [ready, setReady] = useState(false)
  useEffect(() => {
    const load = () =>
      void listProviderAccounts()
        .then((res) => setAccounts(accountsFromProviders(res.accounts)))
        // A failed reload keeps the accounts.
        .catch(() => {})
        .finally(() => setReady(true))
    load()
    window.addEventListener(ACCOUNTS_CHANGED, load)
    window.addEventListener('focus', load)
    return () => {
      window.removeEventListener(ACCOUNTS_CHANGED, load)
      window.removeEventListener('focus', load)
    }
  }, [])
  return { accounts, ready }
}
