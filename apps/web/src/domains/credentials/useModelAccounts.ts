import { useEffect, useState } from 'react'
import { listProviderAccounts } from '../../api'
import type { Account } from './Models'
import { accountsFromProviders } from './modelAccounts'
import { ACCOUNTS_CHANGED } from './modelCatalog'

/**
 * `accounts` is null until a load succeeds. `ready` says that the first load ended, well or not.
 * They load while `wanted`, and from the start when it is true again.
 */
export function useModelAccounts(wanted: boolean) {
  const [accounts, setAccounts] = useState<Account[] | null>(null)
  const [ready, setReady] = useState(false)
  useEffect(() => {
    if (!wanted) return
    let stopped = false
    const load = () =>
      void listProviderAccounts()
        // A failed reload keeps the accounts.
        .then((res) => !stopped && setAccounts(accountsFromProviders(res.accounts)))
        .catch(() => {})
        .finally(() => !stopped && setReady(true))
    load()
    window.addEventListener(ACCOUNTS_CHANGED, load)
    window.addEventListener('focus', load)
    return () => {
      // An answer from before, such as the refusal of a signed-out owner, says nothing about the next load.
      stopped = true
      setReady(false)
      window.removeEventListener(ACCOUNTS_CHANGED, load)
      window.removeEventListener('focus', load)
    }
  }, [wanted])
  return { accounts, ready }
}
