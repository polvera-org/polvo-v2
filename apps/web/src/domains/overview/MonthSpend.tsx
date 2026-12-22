import { CaretRightIcon } from '@phosphor-icons/react'
import { Button } from '../../ui/Button'
import { EDITORS } from '../credentials/providers'
import type { AccountRow, Spend } from './spend'
import { count, fee, usd } from './words'

const listOf = new Intl.ListFormat('en')

function terms({ account, subscription, turns }: AccountRow) {
  const price = account.fee ? `${fee(account.fee)} a month` : subscription ? 'No fee entered' : ''
  const parts = [!subscription && 'Pay per use', price, turns ? count(turns, 'turn') : 'no turns']
  return parts.filter(Boolean).join(' · ')
}

/** What there is to know beyond the fee and the turns. */
function Detail({ row, month }: { row: AccountRow; month: string }) {
  const { account, subscription, turns, cost, turnsWithoutCost } = row
  if (!turns) return <>Not used in {month}.</>
  if (account.provider === 'ChatGPT')
    return (
      <>
        ChatGPT does not report its limits. See them at{' '}
        <a className="link" href="https://chatgpt.com/settings/usage" target="_blank" rel="noopener noreferrer">
          chatgpt.com
        </a>
      </>
    )
  // What says no cost is named beside the total.
  if (subscription || cost === undefined) return null
  return (
    <>
      <b>{usd(cost)}</b> so far in {month}
      {turnsWithoutCost > 0 && `, without ${count(turnsWithoutCost, 'turn')} that came with no price`}
    </>
  )
}

/** What this month costs, and which accounts it pays for. */
export function MonthSpend({
  spend: { fees, payPerUse, rows, silent, partly },
  month,
  openAccount,
}: {
  spend: Spend
  month: string
  openAccount: (provider?: string) => void
}) {
  return (
    <section className="overview-wide overview-month" aria-labelledby="overview-month">
      <div>
        <h2 id="overview-month">{month}</h2>
        <p className="overview-total">{usd(fees + payPerUse)}</p>
        <dl>
          <div>
            <dt>Fees</dt>
            <dd>{usd(fees)}</dd>
          </div>
          <div>
            <dt>Pay per use, so far</dt>
            <dd>{usd(payPerUse)}</dd>
          </div>
        </dl>
        {silent.length > 0 && (
          <p className="overview-left-out">
            Not in the total: {listOf.format(silent)}. {silent.length > 1 ? 'They do' : 'It does'} not say what a reply
            costs.
          </p>
        )}
        {partly.length > 0 && (
          <p className="overview-left-out">
            Not in the total:{' '}
            {listOf.format(partly.map(({ provider, turns }) => `${count(turns, 'turn')} on ${provider}`))} that came
            with no price.
          </p>
        )}
      </div>
      {rows.length ? (
        <ul>
          {rows.map((row) => (
            <li key={row.account.provider + row.account.id} className="overview-account">
              <Button
                aria-label={`${row.name}, ${terms(row)}. Opens the account in Settings`}
                onClick={() => openAccount(EDITORS[row.account.provider])}
              >
                <span className="provider-logo" data-provider={EDITORS[row.account.provider]} />
                <span className="overview-words">
                  <span className="overview-name">{row.name}</span>
                  <span className="overview-line">{terms(row)}</span>
                </span>
              </Button>
              <p>
                <Detail row={row} month={month} />
              </p>
              <CaretRightIcon className="overview-caret" weight="bold" />
            </li>
          ))}
        </ul>
      ) : (
        <div className="overview-no-account">
          <p>No account is billed to this space.</p>
          <Button variant="quiet" onClick={() => openAccount()}>
            Add one in Settings
          </Button>
        </div>
      )}
    </section>
  )
}
