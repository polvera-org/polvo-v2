import { useLiveCredentials } from './useLiveCredentials'
import { LiveProviderAccountsSection } from './LiveProviderAccountsSection'
import { LiveServiceCredentialsSection } from './LiveServiceCredentialsSection'

export function LiveCredentialsPanel({ spaceId }: { spaceId: string }) {
  const live = useLiveCredentials(spaceId)
  return (
    <section className="pref-group" data-testid="live-credentials-panel">
      <strong>Live Encrypted Credentials</strong>
      <p>Secrets are encrypted at rest on the host and never returned to the browser.</p>
      {live.status && <p role="status">{live.status}</p>}
      <LiveProviderAccountsSection
        accounts={live.accounts}
        provider={live.provider}
        setProvider={live.setProvider}
        acctAlias={live.acctAlias}
        setAcctAlias={live.setAcctAlias}
        acctSecret={live.acctSecret}
        setAcctSecret={live.setAcctSecret}
        monthlyFee={live.monthlyFee}
        setMonthlyFee={live.setMonthlyFee}
        onSaveProvider={live.onSaveProvider}
        onDeleteProvider={live.onDeleteProvider}
      />
      <LiveServiceCredentialsSection
        services={live.services}
        svcAlias={live.svcAlias}
        setSvcAlias={live.setSvcAlias}
        svcOrigin={live.svcOrigin}
        setSvcOrigin={live.setSvcOrigin}
        svcScheme={live.svcScheme}
        setSvcScheme={live.setSvcScheme}
        svcHeader={live.svcHeader}
        setSvcHeader={live.setSvcHeader}
        svcSecret={live.svcSecret}
        setSvcSecret={live.setSvcSecret}
        onSaveService={live.onSaveService}
        onDeleteService={live.onDeleteService}
      />
    </section>
  )
}