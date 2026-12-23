import { CaretRightIcon } from '@phosphor-icons/react'
import { Button } from '../../ui/Button'
import { EDITORS } from '../credentials/providers'
import { Limits } from './Limits'
import { gaugesOf } from './limitGauges'
import type { AccountRow, Spend } from './spend'
import { capital, count, fee, usd } from './words'

const listOf = new Intl.ListFormat('en')

/** An account that is billed to no space says nothing about it. */
export function terms({ account, billed, subscription, turns }: AccountRow, withLimits = false) {
  const price = billed && account?.fee ? `${fee(account.fee)} a month` : billed && subscription && 'No fee entered'
  const elsewhere = account?.billingSpace && !billed && 'billed to another space'
  const parts = [!subscription && 'Pay per use', price, elsewhere, turns > 0 ? count(turns, 'turn') : withLimits && 'no turns']
  const text = parts.filter(Boolean).join(' · ')
  return text && capital(text)
}

function Name({ row, terms }: { row: AccountRow; terms: string | false }) {
  return (
    <>
      <span className="provider-logo" data-provider={row.provider && EDITORS[row.provider]} />
      <span className="overview-words">
        <span className="overview-name">{row.name}</span>
        <span className="overview-line">{terms}</span>
      </span>
    </>
  )
}

/** What there is to know beyond the fee and the turns. */
function Detail({ row, month }: { row: AccountRow; month: string }) {
  const { provider, account, subscription, turns, cost, turnsWithoutCost } = row
  if (provider === 'ChatGPT')
    return (
      <>
        ChatGPT does not report its limits. See them at{' '}
        <a className="link" href="https://chatgpt.com/settings/usage" target="_blank" rel="noopener noreferrer">
          chatgpt.com
        </a>
      </>
    )
  if (!turns) return <>No turns in this space in {month}.</>
  if (subscription && account) return <>No current reading of its limits.</>
  // What says no cost is named beside the total.
  if (subscription || cost === undefined) return null
  return (
    <>
      <b>{usd(cost)}</b> so far in {month}
      {turnsWithoutCost > 0 && `, without ${count(turnsWithoutCost, 'turn')} that came with no price`}
    </>
  )
}

/** What this month costs, and which accounts it pays for or used. */
export function MonthSpend({
  spend: { fees, payPerUse, rows, silent, partly },
  month,
  now,
  openAccount,
}: {
  spend: Spend
  month: string
  now: number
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
      <div className="overview-accounts">
        {rows.length > 0 && (
          <ul>
            {rows.map((row) => {
              const gauges = gaugesOf(row.limits, now)
              const line = terms(row, gauges.length > 0)
              return (
                <li key={row.key} className="overview-account">
                  {row.account ? (
                    <Button
                      aria-label={`${row.name}, ${line}. Opens the account in Settings`}
                      onClick={() => openAccount(row.provider && EDITORS[row.provider])}
                    >
                      <Name row={row} terms={line} />
                    </Button>
                  ) : (
                    <div className="overview-plain">
                      <Name row={row} terms={line} />
                    </div>
                  )}
                  {gauges.length > 0 ? (
                    <Limits gauges={gauges} />
                  ) : (
                    <p>
                      <Detail row={row} month={month} />
                    </p>
                  )}
                  {row.account && <CaretRightIcon className="overview-caret" weight="bold" />}
                </li>
              )
            })}
          </ul>
        )}
        {!rows.some(({ billed }) => billed) && (
          <div className="overview-no-account">
            <p>No account is billed to this space.</p>
            <Button variant="quiet" onClick={() => openAccount()}>
              Add one in Settings
            </Button>
          </div>
        )}
      </div>
    </section>
  )
}
