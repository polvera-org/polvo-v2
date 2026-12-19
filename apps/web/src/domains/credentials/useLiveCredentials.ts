import {
  removeLiveProvider,
  removeLiveService,
  saveLiveProvider,
  saveLiveService,
} from './liveCredentialsHandlers'
import { useLiveCredentialData } from './useLiveCredentialData'
import { useLiveCredentialForm } from './useLiveCredentialForm'

export const LIVE_CREDENTIAL_PROVIDERS = ['subq', 'openrouter', 'opencode_go', 'openai', 'anthropic'] as const

export function useLiveCredentials(spaceId: string) {
  const { accounts, services, status, setStatus, refresh } = useLiveCredentialData(spaceId)
  const form = useLiveCredentialForm()

  const run = async (ok: string, fail: string, work: () => Promise<void>) => {
    setStatus(null)
    try {
      await work()
      setStatus(ok)
      await refresh()
    } catch (err) {
      setStatus(err instanceof Error ? err.message : fail)
    }
  }

  async function onSaveProvider(e: React.FormEvent) {
    e.preventDefault()
    if (!form.acctAlias.trim() || !form.acctSecret.trim()) return
    await run(
      'Provider account saved to encrypted local storage.',
      'Failed to save provider account',
      async () => {
        await saveLiveProvider(spaceId, {
          provider: form.provider,
          acctAlias: form.acctAlias,
          acctSecret: form.acctSecret,
          monthlyFee: form.monthlyFee,
        })
        form.setAcctAlias('')
        form.setAcctSecret('')
      },
    )
  }

  const onDeleteProvider = (id: string) =>
    void run('Provider account removed.', 'Failed to remove provider account', () => removeLiveProvider(id))

  async function onSaveService(e: React.FormEvent) {
    e.preventDefault()
    if (!form.svcAlias.trim() || !form.svcOrigin.trim() || !form.svcSecret.trim()) return
    await run(
      'Service credential saved (broker-proxied; secret never enters sandbox).',
      'Failed to save service credential',
      async () => {
        await saveLiveService(spaceId, {
          svcAlias: form.svcAlias,
          svcOrigin: form.svcOrigin,
          svcScheme: form.svcScheme,
          svcHeader: form.svcHeader,
          svcSecret: form.svcSecret,
        })
        form.setSvcAlias('')
        form.setSvcSecret('')
      },
    )
  }

  const onDeleteService = (id: string) =>
    void run(
      'Service credential deleted and active broker handles revoked immediately.',
      'Failed to delete service credential',
      () => removeLiveService(spaceId, id),
    )

  return { accounts, services, status, ...form, onSaveProvider, onDeleteProvider, onSaveService, onDeleteService }
}