import { useEffect, useState } from 'react'
import { CheckCircleIcon, SpinnerIcon, WarningCircleIcon } from '@phosphor-icons/react'
import {
  checkProviderAccount,
  mapUnknownError,
  updateAgent,
  updateSpace,
  type ProviderAccountInfo,
  type SpaceDetailResponse,
} from '../../api'
import { accountsFromProviders } from '../credentials/modelAccounts'
import { ANTIGRAVITY_DEFAULT_MODEL, CLAUDE_DEFAULT_MODEL, catalog, harnessForAccount } from '../credentials/modelCatalog'
import { ProviderAccounts } from '../credentials/ProviderAccounts'
import { useCredentials } from '../credentials/useCredentials'
import { Button } from '../../ui/Button'
import { WelcomeFrame } from './WelcomeFrame'

type Check = { state: 'checking' } | { state: 'ok' } | { state: 'failed'; message: string }

/** Connects one model account, checks that it answers, and points the main agent at it. Skippable. */
export function ModelStep({ space, next }: { space: SpaceDetailResponse; next: () => void }) {
  const live = useCredentials(space.id)
  const newest = [...live.accounts].sort((a, b) => b.created_at.localeCompare(a.created_at))[0]
  const target = newest && pointAt(newest)
  const [check, setCheck] = useState<Check | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    if (!newest || !target) {
      setCheck(null)
      return
    }
    let current = true
    setCheck({ state: 'checking' })
    checkProviderAccount(newest.id, target.harness === 'crab' ? target.model : undefined).then(
      () => {
        if (current) setCheck({ state: 'ok' })
      },
      (err) => {
        if (current) setCheck({ state: 'failed', message: mapUnknownError(err).message })
      },
    )
    return () => {
      current = false
    }
    // Check again only when another account becomes the newest.
  }, [newest?.id])

  async function use() {
    if (!newest || !target) return next()
    setBusy(true)
    setError(null)
    try {
      if (target.harness === 'crab') {
        await updateSpace(space.id, { default_model: target.model })
      } else {
        await updateAgent(space.id, space.main_agent_id, {
          harness: target.harness,
          account_alias: newest.alias,
          model: target.model,
          use_default_model: false,
        })
      }
      next()
    } catch (err) {
      setError(mapUnknownError(err).message)
      setBusy(false)
    }
  }

  return (
    <WelcomeFrame
      title="Connect a model"
      lead="Agents think with a model you bring. Connect one account now, or skip and do it later in Settings › Credentials."
    >
      <ProviderAccounts spaceId={space.id} live={live} />
      {live.status && <p className="welcome-note">{live.status}</p>}
      {newest && check && (
        <p className="welcome-check" data-state={check.state} role="status">
          {check.state === 'checking' && <SpinnerIcon aria-hidden="true" />}
          {check.state === 'ok' && <CheckCircleIcon weight="fill" aria-hidden="true" />}
          {check.state === 'failed' && <WarningCircleIcon weight="fill" aria-hidden="true" />}
          {check.state === 'checking' && <>Checking {newest.alias}…</>}
          {check.state === 'ok' && <>{newest.alias} answers. Polvo will use it.</>}
          {check.state === 'failed' && (
            <>
              {newest.alias} did not answer: {check.message}
            </>
          )}
        </p>
      )}
      {error && (
        <p className="pv-error" role="alert">
          {error}
        </p>
      )}
      <div className="welcome-actions">
        <Button variant="quiet" onClick={next}>
          Skip for now
        </Button>
        <span className="spacer" />
        <Button variant="primary" disabled={!newest || busy || check?.state === 'checking'} onClick={() => void use()}>
          Continue
        </Button>
      </div>
    </WelcomeFrame>
  )
}

/** The harness and model an account runs: a coding agent login runs its own agent, an API account the space default. */
function pointAt(account: ProviderAccountInfo) {
  const mapped = accountsFromProviders([account])[0]
  if (!mapped) return undefined
  const harness = harnessForAccount(mapped)
  if (harness === 'claude') return { harness, model: CLAUDE_DEFAULT_MODEL }
  if (harness === 'antigravity') return { harness, model: ANTIGRAVITY_DEFAULT_MODEL }
  return { harness, model: catalog(mapped.provider)[0].id }
}
