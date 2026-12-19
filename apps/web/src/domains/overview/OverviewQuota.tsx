import { useEffect, useState } from 'react'
import { ClockIcon } from '@phosphor-icons/react'
import { listProviderAccounts, type ProviderAccountInfo } from '../../api'

const SAMPLE = [
  { used: 68, window: 'Weekly usage', reset: 'Resets in 4 days' },
  { used: 42, window: 'Session usage', reset: 'Resets in 2 days' },
]

export function OverviewQuota({ spaceId }: { spaceId?: string }) {
  const [accounts, setAccounts] = useState<ProviderAccountInfo[]>([])
  useEffect(() => {
    let active = true
    void listProviderAccounts()
      .then((res) => {
        if (!active) return
        const scoped = res.accounts.filter(
          (account) => !spaceId || !account.billing_space_id || account.billing_space_id === spaceId,
        )
        setAccounts(scoped)
      })
      .catch(() => {
        if (active) setAccounts([])
      })
    return () => {
      active = false
    }
  }, [spaceId])

  if (accounts.length === 0) {
    return (
      <article className="overview-panel">
        <h2>Subscription usage</h2>
        <p>No subscriptions connected in this space. Connect an account in Settings.</p>
      </article>
    )
  }

  return (
    <article className="overview-panel quota-panel">
      <div className="overview-panel-heading">
        <div>
          <h2>Subscription usage</h2>
          <p>Connected accounts with sample quota windows</p>
        </div>
      </div>
      {accounts.map((account, index) => {
        const sample = SAMPLE[index % SAMPLE.length]
        return (
          <div className="quota-account" key={account.id}>
            <div className="overview-preview-label">PREVIEW · SAMPLE QUOTA</div>
            <div className="quota-title">
              <span>
                <i className="quota-provider-dot" /> {account.alias} · {account.provider}
              </span>
              <small>{sample.reset}</small>
            </div>
            <div className="quota-track">
              <i style={{ width: `${sample.used}%` }} />
            </div>
            <div className="quota-numbers">
              <span>{sample.window}</span>
              <b>
                {sample.used}% <em>sample</em>
              </b>
            </div>
          </div>
        )
      })}
      <div className="overview-quota-note">
        <ClockIcon size={14} /> Illustrative utilization, not connected account data.
      </div>
    </article>
  )
}
