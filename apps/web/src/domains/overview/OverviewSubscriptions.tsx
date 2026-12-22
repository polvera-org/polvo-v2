import type { Account, Provider } from '../credentials/Models'
import { usd } from './usd'

const SUBSCRIPTIONS: Partial<Record<Provider, string>> = {
  Claude: 'Claude Code',
  Google: 'Antigravity',
  ChatGPT: 'ChatGPT',
  'OpenCode Go': 'OpenCode Go',
}

/** An alias says something only when it is not the provider's name again, as in `opencode_go`. */
function ownAlias(account: Account, name: string) {
  const plain = (text: string) => text.toLowerCase().replace(/[^a-z0-9]/g, '')
  return [name, account.provider].some((known) => plain(known) === plain(account.name)) ? '' : account.name
}

export function OverviewSubscriptions({ accounts }: { accounts: Account[] }) {
  // A pay-per-use account with a fee is listed too, so the list adds up to the fees.
  const subscriptions = accounts.flatMap((account) => {
    const name = SUBSCRIPTIONS[account.provider] ?? (account.fee ? account.provider : null)
    return name ? [{ account, name, alias: ownAlias(account, name) }] : []
  })
  return (
    <article className="overview-panel">
      <div className="overview-panel-heading">
        <div>
          <h2>Subscriptions</h2>
          <p>
            {subscriptions.length
              ? 'Billed to this space each month'
              : 'None is billed to this space. Connect one in Settings › Credentials.'}
          </p>
        </div>
      </div>
      {subscriptions.map(({ account, name, alias }) => (
        <div className="overview-subscription" key={account.provider + account.id}>
          <div>
            <b>{name}</b>
            {alias && <span>{alias}</span>}
            <b>{account.fee ? usd(account.fee) : 'No fee entered'}</b>
          </div>
          {account.provider === 'ChatGPT' ? (
            <p>
              ChatGPT does not share its usage with Polvo.{' '}
              <a className="link" href="https://chatgpt.com/settings/usage" target="_blank" rel="noopener noreferrer">
                See it in ChatGPT
              </a>
            </p>
          ) : (
            <p>{SUBSCRIPTIONS[account.provider] ? 'No usage reading yet' : 'Pay per use, with a monthly fee'}</p>
          )}
        </div>
      ))}
    </article>
  )
}
