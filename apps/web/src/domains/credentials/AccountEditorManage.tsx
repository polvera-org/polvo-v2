import type { Account } from './Models'

export function AccountEditorManage({
  tested,
  remove,
  disconnect,
  test,
  initial,
  accounts,
  setAccounts,
  close,
}: {
  tested: boolean
  remove: boolean
  disconnect: (v: boolean) => void
  test: (v: boolean) => void
  initial: Account
  accounts: Account[]
  setAccounts: (a: Account[]) => void
  close: () => void
}) {
  return (
    <>
      <div className="pref-actions">
        <button type="button" className="danger" onClick={() => disconnect(true)}>
          Disconnect
        </button>
        <button type="button" className="quiet" onClick={() => test(true)}>
          Test connection
        </button>
      </div>
      {tested && <p role="status">Simulated connection successful.</p>}
      {remove && (
        <div className="pref-stack">
          <p>Disconnect from all spaces? Agents using this account will need a new model connection.</p>
          <button
            type="button"
            className="danger"
            onClick={() => {
              setAccounts(accounts.filter((a) => a.id !== initial.id))
              close()
            }}
          >
            Disconnect from all spaces
          </button>
        </div>
      )}
    </>
  )
}