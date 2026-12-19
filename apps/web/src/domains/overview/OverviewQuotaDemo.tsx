import { ClockIcon } from '@phosphor-icons/react'

export function OverviewQuotaDemo() {
  return (
    <article className="overview-panel quota-panel">
      <div className="overview-panel-heading">
        <div>
          <h2>Subscription usage</h2>
          <p>Quota snapshots are examples only</p>
        </div>
      </div>
      <div className="overview-preview-label">PREVIEW · SAMPLE QUOTA</div>
      <div className="quota-account">
        <div className="quota-title">
          <span>
            <i className="quota-provider-dot" /> OpenAI
          </span>
          <small>Resets in 4 days</small>
        </div>
        <div className="quota-track">
          <i style={{ width: '68%' }} />
        </div>
        <div className="quota-numbers">
          <span>Weekly usage</span>
          <b>
            68% <em>sample</em>
          </b>
        </div>
      </div>
      <div className="quota-account">
        <div className="quota-title">
          <span>
            <i className="quota-provider-dot quota-anthropic" /> Anthropic
          </span>
          <small>Resets in 2 days</small>
        </div>
        <div className="quota-track">
          <i className="quota-fill-blue" style={{ width: '42%' }} />
        </div>
        <div className="quota-numbers">
          <span>Session usage</span>
          <b>
            42% <em>sample</em>
          </b>
        </div>
      </div>
      <div className="overview-quota-note">
        <ClockIcon size={14} /> Illustrative utilization, not connected account data.
      </div>
    </article>
  )
}