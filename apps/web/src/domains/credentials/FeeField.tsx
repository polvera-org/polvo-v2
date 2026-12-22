import { updateProviderAccount, type ProviderAccountInfo } from '../../api'
import { Field } from '../../ui/Field'
import { Input } from '../../ui/Input'

/** The fixed monthly price of an account, which Overview adds to the space's costs. */
export function FeeField({
  value,
  change,
  disabled,
}: {
  value: string
  change: (fee: string) => void
  disabled?: boolean
}) {
  return (
    <Field label="Monthly fee (USD, optional)">
      <Input inputMode="decimal" value={value} disabled={disabled} onChange={(event) => change(event.target.value)} />
      <small>What the account costs each month, if it has a fixed price. Overview adds it to the space&apos;s costs.</small>
    </Field>
  )
}

export function feeCents(fee: string) {
  return Math.round((Number(fee) || 0) * 100)
}

/** A changed fee or model list of a connected account, which Save keeps without signing in again. */
export function useAccountChange(account: ProviderAccountInfo | undefined, fee: string, models?: string[]) {
  const cents = feeCents(fee)
  const feeChanged = !!account && account.monthly_fee_cents !== cents
  const modelsChanged = !!account && !!models && models.join('\n') !== account.models.join('\n')
  return {
    changed: feeChanged || modelsChanged,
    save: () =>
      updateProviderAccount(account!.id, {
        monthly_fee_cents: feeChanged ? cents : undefined,
        models: modelsChanged ? models : undefined,
      }),
  }
}
