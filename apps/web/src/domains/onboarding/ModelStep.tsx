import { useEffect, useState } from 'react'
import { CheckCircleIcon, SpinnerIcon, WarningCircleIcon } from '@phosphor-icons/react'
import { checkProviderAccount, mapUnknownError, type SpaceDetailResponse } from '../../api'
import { pointMainAgentAt, targetFor } from '../credentials/pointMainAgent'
import { ProviderAccounts } from '../credentials/ProviderAccounts'
import { useCredentials } from '../credentials/useCredentials'
import { Button } from '../../ui/Button'
import { WelcomeFrame } from './WelcomeFrame'

// A coding-agent login has no small call to check; its first turn checks it.
type Check = { state: 'checking' } | { state: 'ok' } | { state: 'login' } | { state: 'failed'; message: string }

/** Connects one model account, checks that it answers, and points the main agent at it. Skippable. */
export function ModelStep({ space, next }: { space: SpaceDetailResponse; next: () => void }) {
  const live = useCredentials(space.id)
  const newest = [...live.accounts].sort((a, b) => b.created_at.localeCompare(a.created_at))[0]
  const target = newest && targetFor(newest)
  const [check, setCheck] = useState<Check | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    if (!newest || !target) {
      setCheck(null)
      return
    }
    if (target.harness !== 'crab') {
      setCheck({ state: 'login' })
      return
    }
    let current = true
    setCheck({ state: 'checking' })
    checkProviderAccount(newest.id, target.model).then(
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
    if (!newest) return next()
    setBusy(true)
    setError(null)
    try {
      await pointMainAgentAt(space.id, newest)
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
      {newest && check && (
        <p className="welcome-check" data-state={check.state} role="status">
          {check.state === 'checking' && <SpinnerIcon aria-hidden="true" />}
          {(check.state === 'ok' || check.state === 'login') && <CheckCircleIcon weight="fill" aria-hidden="true" />}
          {check.state === 'failed' && <WarningCircleIcon weight="fill" aria-hidden="true" />}
          {check.state === 'checking' && <>Checking {newest.alias}…</>}
          {check.state === 'ok' && <>{newest.alias} answers. Polvo will use it.</>}
          {check.state === 'login' && <>{newest.alias} is connected. Polvo will use it; its first reply checks the login.</>}
          {check.state === 'failed' && (
            <>
              {newest.alias} did not answer: {check.message}
            </>
          )}
        </p>
      )}
      <ProviderAccounts spaceId={space.id} live={live} />
      {live.status && <p className="welcome-note">{live.status}</p>}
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
