import { useEffect, useRef, useState } from 'react'
import { cancelOAuth, getOAuthSession, startOAuth, submitOAuthCode, type OAuthSession } from '../../api/oauthClient'
import { feeCents } from './FeeField'

export function useOauth(provider: string, alias: string, monthlyFee: string, spaceId: string) {
  const [session, setSession] = useState<OAuthSession>()
  const [code, setCode] = useState('')
  const [busy, setBusy] = useState(false)
  const [confirming, setConfirming] = useState(false)
  const [error, setError] = useState<string>()
  // Whether the owner opened the sign-in link of this session.
  const [opened, setOpened] = useState(false)
  // A sign-in that the sheet leaves, by Cancel or by closing, stops on the server.
  const pending = useRef<string | undefined>(undefined)
  useEffect(() => {
    pending.current = session?.status === 'pending' ? session.id : undefined
  }, [session])
  useEffect(() => () => stop(pending.current), [])

  useEffect(() => {
    if (!session || session.status !== 'pending') {
      setConfirming(false)
      return
    }
    const timer = window.setInterval(() => {
      void getOAuthSession(session.id)
        .then((res) => {
          setSession(res.session)
          if (res.session.status !== 'pending') setConfirming(false)
        })
        .catch((err: unknown) => setError(err instanceof Error ? err.message : 'Sign-in status failed'))
    }, confirming ? 300 : 1000)
    return () => window.clearInterval(timer)
  }, [session, confirming])

  const start = async () => {
    stop(pending.current)
    setOpened(false)
    setBusy(true)
    setConfirming(false)
    setError(undefined)
    try {
      const res = await startOAuth({
        provider,
        alias: alias.trim() || provider,
        billing_space_id: spaceId,
        monthly_fee_cents: feeCents(monthlyFee),
      })
      setSession(res.session)
      setCode('')
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not start sign-in')
    } finally {
      setBusy(false)
    }
  }

  const waiting = session?.status === 'pending' && session.step === 'waiting'
  const canSubmit = waiting && !!session?.needs_code && !!code.trim() && !busy && !confirming

  const submit = async () => {
    if (!session || !canSubmit) return
    setBusy(true)
    setConfirming(true)
    setError(undefined)
    try {
      const res = await submitOAuthCode(session.id, code)
      setSession(res.session)
      setConfirming(res.session.status === 'pending')
    } catch (err) {
      setConfirming(false)
      setError(err instanceof Error ? err.message : 'Could not submit the sign-in code')
    } finally {
      setBusy(false)
    }
  }

  return { session, pending: session?.status === 'pending', code, setCode, busy, confirming, error, opened, open: () => setOpened(true), canSubmit, start, submit }
}

function stop(id: string | undefined) {
  if (id) void cancelOAuth(id).catch(() => undefined)
}
