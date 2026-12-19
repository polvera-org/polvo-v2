import { useContext, useEffect, useState } from 'react'
import {
  ArrowUpRightIcon,
  LightningIcon,
  CoinsIcon,
  CircleNotchIcon,
  ClockIcon,
} from '@phosphor-icons/react'
import type { Agent, Item } from '../../shared/model'
import { Avatar } from '../../shared/Avatar'
import { LiveBackendContext } from '../chat/LiveChatPane'
import { getSpaceUsage, type SpaceUsageSummaryResponse } from '../../api'
import './overview.css'

export function Overview({
  agents,
  open,
  space,
  fee,
  demo,
}: {
  agents: Agent[]
  open: (item: Item) => void
  space: string
  fee: number
  demo: boolean
}) {
  const live = useContext(LiveBackendContext)
  const [liveUsage, setLiveUsage] = useState<SpaceUsageSummaryResponse | null>(null)

  useEffect(() => {
    if (live.status !== 'authed' || !live.space) {
      setLiveUsage(null)
      return
    }
    let cancelled = false
    void getSpaceUsage(live.space.id)
      .then((res) => {
        if (!cancelled) setLiveUsage(res)
      })
      .catch(() => {
        if (!cancelled) setLiveUsage(null)
      })
    return () => {
      cancelled = true
    }
  }, [live.status, live.space])

  const active = agents.filter((agent) => agent.status === 'working')
  const waiting = agents.filter((agent) => agent.status === 'attention').length
  const inputTokens = liveUsage ? liveUsage.total_input_tokens : demo ? 96_200 : 0
  const outputTokens = liveUsage ? liveUsage.total_output_tokens : demo ? 32_300 : 0
  const tokens = liveUsage ? inputTokens + outputTokens : demo ? 128_450 : 0
  const charges = liveUsage ? liveUsage.total_reported_cost_nanousd / 1_000_000_000 : demo ? 4.25 : 0
  const effectiveFee = liveUsage ? liveUsage.monthly_subscription_cents / 100 : fee
  const month = new Date().toLocaleDateString('en-US', { month: 'long', year: 'numeric' })
  return (
    <main className="overview">
      <header className="overview-heading">
        <div>
          <div className="overview-eyebrow">SPACE OVERVIEW</div>
          <h1>{space}</h1>
          <p>Your workspace at a glance</p>
        </div>
        <div className="overview-period">
          Month to date <span>{month}</span>
        </div>
      </header>
      <section className="overview-metrics" aria-label="Usage summary">
        <article className="overview-card token-card">
          <div className="overview-card-top">
            <span>Total tokens</span>
            <span className="overview-icon">
              <LightningIcon size={17} weight="duotone" />
            </span>
          </div>
          <strong>{tokens.toLocaleString()}</strong>
          <div className="overview-breakdown">
            <span>
              Input <b>{liveUsage ? inputTokens.toLocaleString() : demo ? '96.2k' : '0'}</b>
            </span>
            <span>
              Output <b>{liveUsage ? outputTokens.toLocaleString() : demo ? '32.3k' : '0'}</b>
            </span>
            <span>
              Cache <b>—</b>
            </span>
          </div>
          <div className="overview-card-note">All-time recorded usage</div>
        </article>
        <article className="overview-card">
          <div className="overview-card-top">
            <span>Monthly spend</span>
            <span className="overview-icon">
              <CoinsIcon size={17} weight="duotone" />
            </span>
          </div>
          <strong>${(effectiveFee + charges).toFixed(2)}</strong>
          <div className="overview-spend">
            <span>
              <i className="spend-dot api-dot" />
              API charges <b>${charges.toFixed(2)}</b>
            </span>
            <span>
              <i className="spend-dot fee-dot" />
              Subscription fees <b>${effectiveFee.toFixed(2)}</b>
            </span>
          </div>
          <div className="overview-card-note">Reported charges + configured fees · USD</div>
        </article>
        <article className="overview-card">
          <div className="overview-card-top">
            <span>Working now</span>
            <span className="overview-live">
              <i /> Live
            </span>
          </div>
          <strong>
            {active.length}
            <small> / {agents.length} agents</small>
          </strong>
          <div className="overview-active-avatars">
            {active.slice(0, 5).map((agent) => (
              <Avatar key={agent.id} agent={agent} size={27} />
            ))}
            {active.length === 0 && (
              <span className="overview-card-note">No agents currently active</span>
            )}
          </div>
          <div className="overview-card-note">
            {active.length} working · {waiting} awaiting your input
          </div>
        </article>
      </section>
      <section className="overview-lower">
        <article className="overview-panel roster-panel">
          <div className="overview-panel-heading">
            <div>
              <h2>Active agents</h2>
              <p>Working in this space</p>
            </div>
            <span className="overview-count">{active.length} active</span>
          </div>
          {active.length ? (
            <div className="overview-roster">
              {active.map((agent) => (
                <button
                  className="overview-agent"
                  key={agent.id}
                  onClick={() => open({ kind: 'chat', id: agent.id })}
                >
                  <Avatar agent={agent} size={42} />
                  <span className="overview-agent-info">
                    <b>{agent.name}</b>
                    <small>{agent.role}</small>
                  </span>
                  <span className="overview-agent-model">{agent.model}</span>
                  <ArrowUpRightIcon className="overview-agent-arrow" size={17} />
                </button>
              ))}
            </div>
          ) : (
            <div className="overview-empty">
              <span className="overview-empty-mark">
                <CircleNotchIcon size={20} />
              </span>
              <b>All quiet for now</b>
              <span>Start a conversation to see your agents here.</span>
            </div>
          )}
        </article>
        <div className="overview-side">
          {demo ? (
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
          ) : (
            <article className="overview-panel">
              <h2>Subscription usage</h2>
              <p>No subscriptions connected in this space.</p>
            </article>
          )}
          <div className="overview-footnote">
            <span>
              Numbers reflect available records for <b>{space}</b>.
            </span>
            <span>Demo data · {month}</span>
          </div>
        </div>
      </section>
    </main>
  )
}
